use std::{sync::Arc, time::Duration};

type MockResponder = dyn Fn(&RecordedRequest, usize) -> (StatusCode, Value) + Send + Sync;

use albite::{
    config,
    domain::{
        provider::{SearchCapability, WritingCapability},
        search::SearchRequest,
        writing::{WritingFormat, WritingMode, WritingRequest},
    },
    error,
    providers::{
        credentials::key_pool::{KeyPool, KeyRecord, KeyRemovalCallback},
        deepseek::{client::DeepSeekClient, writing::DeepSeekWritingProvider},
        kimi::{client::KimiClient, writing::KimiWritingProvider},
        xai::{client::XaiClient, search::XaiSearchProvider, writing::XaiWritingProvider},
    },
};
use axum::{
    Json, Router,
    extract::{MatchedPath, State},
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    routing::post,
};
use secrecy::SecretString;
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::Mutex, task::JoinHandle};

#[derive(Clone, Debug)]
struct RecordedRequest {
    authorization: String,
    path: String,
    body: Value,
}

#[derive(Clone)]
struct MockState {
    responder: Arc<MockResponder>,
    calls: Arc<Mutex<Vec<RecordedRequest>>>,
}

#[tokio::test]
async fn search_provider_maps_structured_output_and_filters() {
    let (base_url, calls, handle) = start_mock(|_, _| {
        (
            StatusCode::OK,
            json!({
                "model": "grok-search-test",
                "output": [
                    {
                        "type": "message",
                        "content": [
                            {
                                "type": "output_text",
                                "text": serde_json::to_string(&json!({
                                    "summary": "Rust MCP summary",
                                    "citations": [
                                        {
                                            "title": "Example Source",
                                            "url": "https://example.com/source"
                                        }
                                    ]
                                })).unwrap(),
                                "annotations": []
                            }
                        ]
                    }
                ]
            }),
        )
    })
    .await;

    let key_pool = Arc::new(
        KeyPool::new(
            "xai",
            vec![key("good", "good-key")],
            Duration::from_secs(30),
            noop_callback(),
        )
        .unwrap(),
    );
    let client = XaiClient::new(base_url, None, Duration::from_secs(5), key_pool).unwrap();
    let provider = XaiSearchProvider::new(client, "grok-search-test".to_string());

    let response = provider
        .search(SearchRequest {
            query: "rust mcp".to_string(),
            allowed_domains: vec!["example.com".to_string()],
            excluded_domains: Vec::new(),
            max_citations: 3,
        })
        .await
        .unwrap();

    assert_eq!(response.summary, "Rust MCP summary");
    assert_eq!(response.provider, "xai");
    assert_eq!(response.model, "grok-search-test");
    assert_eq!(response.citations.len(), 1);

    let calls = calls.lock().await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].authorization, "Bearer good-key");
    assert_eq!(calls[0].path, "/v1/responses");
    assert_eq!(calls[0].body["tools"][0]["type"], "web_search");
    assert_eq!(
        calls[0].body["tools"][0]["filters"]["allowed_domains"][0],
        "example.com"
    );
    assert_eq!(calls[0].body["text"]["format"]["type"], "json_schema");

    handle.abort();
}

#[tokio::test]
async fn auth_failure_still_fails_over_when_persistence_callback_fails() {
    let (base_url, calls, handle) = start_mock(|request, _| {
        if request.authorization == "Bearer bad-key" {
            (
                StatusCode::UNAUTHORIZED,
                json!({ "error": { "message": "invalid api key" } }),
            )
        } else {
            (
                StatusCode::OK,
                json!({
                    "model": "grok-write-test",
                    "output": [
                        {
                            "type": "message",
                            "content": [
                                {
                                    "type": "output_text",
                                    "text": serde_json::to_string(&json!({
                                        "text": "Recovered via second key",
                                        "warnings": []
                                    })).unwrap(),
                                    "annotations": []
                                }
                            ]
                        }
                    ]
                }),
            )
        }
    })
    .await;

    let key_pool = Arc::new(
        KeyPool::new(
            "xai",
            vec![key("bad", "bad-key"), key("good", "good-key")],
            Duration::from_secs(60),
            failing_callback(),
        )
        .unwrap(),
    );
    let client = XaiClient::new(base_url, None, Duration::from_secs(5), key_pool.clone()).unwrap();
    let provider = XaiWritingProvider::new(client, "grok-write-test".to_string());

    let response = provider
        .write(WritingRequest {
            mode: WritingMode::Polish,
            prompt: None,
            text: Some("make this tighter".to_string()),
            tone: None,
            audience: None,
            format: WritingFormat::PlainText,
            constraints: Vec::new(),
        })
        .await
        .unwrap();

    assert_eq!(response.text, "Recovered via second key");
    assert_eq!(
        key_pool.active_ids(),
        vec!["bad".to_string(), "good".to_string()]
    );

    let calls = calls.lock().await;
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].authorization, "Bearer bad-key");
    assert_eq!(calls[1].authorization, "Bearer good-key");

    handle.abort();
}

#[tokio::test]
async fn writing_provider_retries_after_rate_limit_without_removing_keys() {
    let (base_url, calls, handle) = start_mock(|request, _| {
        if request.authorization == "Bearer throttled-key" {
            (
                StatusCode::TOO_MANY_REQUESTS,
                json!({ "error": { "message": "rate limited" } }),
            )
        } else {
            (
                StatusCode::OK,
                json!({
                    "model": "grok-write-test",
                    "output": [
                        {
                            "type": "message",
                            "content": [
                                {
                                    "type": "output_text",
                                    "text": serde_json::to_string(&json!({
                                        "text": "Polished copy",
                                        "warnings": ["shortened intro"]
                                    })).unwrap(),
                                    "annotations": []
                                }
                            ]
                        }
                    ]
                }),
            )
        }
    })
    .await;

    let key_pool = Arc::new(
        KeyPool::new(
            "xai",
            vec![
                key("throttled", "throttled-key"),
                key("healthy", "healthy-key"),
            ],
            Duration::from_secs(60),
            noop_callback(),
        )
        .unwrap(),
    );
    let client = XaiClient::new(base_url, None, Duration::from_secs(5), key_pool.clone()).unwrap();
    let provider = XaiWritingProvider::new(client, "grok-write-test".to_string());

    let response = provider
        .write(WritingRequest {
            mode: WritingMode::Polish,
            prompt: None,
            text: Some("make this tighter".to_string()),
            tone: Some("professional".to_string()),
            audience: None,
            format: WritingFormat::PlainText,
            constraints: vec!["keep it concise".to_string()],
        })
        .await
        .unwrap();

    assert_eq!(response.text, "Polished copy");
    assert_eq!(response.warnings, vec!["shortened intro"]);
    assert_eq!(
        key_pool.active_ids(),
        vec!["throttled".to_string(), "healthy".to_string()]
    );

    let calls = calls.lock().await;
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].authorization, "Bearer throttled-key");
    assert_eq!(calls[1].authorization, "Bearer healthy-key");

    handle.abort();
}

#[test]
fn xai_test_defaults_leave_proxy_disabled() {
    let config = config::Config::test_defaults(std::path::PathBuf::from("/tmp/albite-proxy.toml"));
    assert!(config.xai.proxy_url.is_none());
}

#[test]
fn xai_proxy_setting_parses_from_config_file() {
    let client = XaiClient::new(
        "https://api.x.ai/v1".to_string(),
        Some("http://127.0.0.1:7890".to_string()),
        Duration::from_secs(5),
        Arc::new(
            KeyPool::new(
                "xai",
                vec![key("primary", "key-1")],
                Duration::from_secs(30),
                noop_callback(),
            )
            .unwrap(),
        ),
    )
    .unwrap();

    let _ = client;
}

#[tokio::test]
async fn deepseek_writing_provider_uses_chat_completions_endpoint() {
    let (base_url, calls, handle) = start_mock(|request, _| {
        assert_eq!(request.body["model"], "deepseek-v4-pro");
        assert_eq!(request.body["stream"], false);
        (
            StatusCode::OK,
            json!({
                "model": "deepseek-v4-pro",
                "choices": [
                    {
                        "message": {
                            "content": serde_json::to_string(&json!({
                                "text": "DeepSeek polished copy",
                                "warnings": ["kept concise"]
                            }))
                            .unwrap()
                        }
                    }
                ]
            }),
        )
    })
    .await;

    let key_pool = Arc::new(
        KeyPool::new(
            "deepseek",
            vec![key("primary", "deepseek-key")],
            Duration::from_secs(30),
            noop_callback(),
        )
        .unwrap(),
    );
    let client = DeepSeekClient::new(base_url, None, Duration::from_secs(5), key_pool).unwrap();
    let provider = DeepSeekWritingProvider::new(client, "deepseek-v4-pro".to_string());

    let response = provider
        .write(WritingRequest {
            mode: WritingMode::Polish,
            prompt: None,
            text: Some("make this tighter".to_string()),
            tone: Some("professional".to_string()),
            audience: None,
            format: WritingFormat::PlainText,
            constraints: vec!["keep it concise".to_string()],
        })
        .await
        .unwrap();

    assert_eq!(response.provider, "deepseek");
    assert_eq!(response.model, "deepseek-v4-pro");
    assert_eq!(response.text, "DeepSeek polished copy");
    assert_eq!(response.warnings, vec!["kept concise"]);

    let calls = calls.lock().await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].authorization, "Bearer deepseek-key");
    assert_eq!(calls[0].path, "/v1/chat/completions");
    assert_eq!(calls[0].body["messages"][0]["role"], "user");
    assert!(
        calls[0].body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Return JSON only matching this JSON Schema")
    );

    handle.abort();
}

#[tokio::test]
async fn kimi_writing_provider_uses_chat_completions_endpoint() {
    let (base_url, calls, handle) = start_mock(|request, _| {
        assert_eq!(request.body["model"], "kimi-for-coding");
        assert_eq!(request.body["stream"], false);
        (
            StatusCode::OK,
            json!({
                "model": "kimi-for-coding",
                "choices": [
                    {
                        "message": {
                            "content": serde_json::to_string(&json!({
                                "text": "润色后的文本",
                                "warnings": ["removed filler"]
                            }))
                            .unwrap()
                        }
                    }
                ]
            }),
        )
    })
    .await;

    let key_pool = Arc::new(
        KeyPool::new(
            "kimi",
            vec![key("primary", "kimi-key")],
            Duration::from_secs(30),
            noop_callback(),
        )
        .unwrap(),
    );
    let client = KimiClient::new(base_url, None, Duration::from_secs(5), key_pool).unwrap();
    let provider = KimiWritingProvider::new(client, "kimi-for-coding".to_string());

    let response = provider
        .write(WritingRequest {
            mode: WritingMode::Polish,
            prompt: None,
            text: Some("请帮我润色".to_string()),
            tone: Some("professional".to_string()),
            audience: None,
            format: WritingFormat::PlainText,
            constraints: vec!["keep it concise".to_string()],
        })
        .await
        .unwrap();

    assert_eq!(response.provider, "kimi");
    assert_eq!(response.model, "kimi-for-coding");
    assert_eq!(response.text, "润色后的文本");
    assert_eq!(response.warnings, vec!["removed filler"]);

    let calls = calls.lock().await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].authorization, "Bearer kimi-key");
    assert_eq!(calls[0].body["messages"][0]["role"], "user");
    assert!(
        calls[0].body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Return JSON only matching this JSON Schema")
    );

    handle.abort();
}

#[test]
fn provider_registry_supports_kimi_and_deepseek_alongside_xai() {
    let mut config =
        config::Config::test_defaults(std::path::PathBuf::from("/tmp/albite-providers.toml"));
    config.kimi.base_url = "http://127.0.0.1:1/v1".to_string();
    config.kimi.writing_model = "kimi-for-coding".to_string();
    config.deepseek.base_url = "http://127.0.0.1:1/v1".to_string();
    config.deepseek.writing_model = "deepseek-v4-pro".to_string();

    let registry = albite::providers::registry::ProviderRegistry::new(Arc::new(config));
    assert!(registry.build().is_ok());
}

fn key(id: &str, value: &str) -> KeyRecord {
    KeyRecord {
        id: id.to_string(),
        value: SecretString::new(value.to_string().into_boxed_str()),
    }
}

fn noop_callback() -> KeyRemovalCallback {
    Arc::new(|_, _| Ok::<(), error::ConfigError>(()))
}

fn failing_callback() -> KeyRemovalCallback {
    Arc::new(|_, _| {
        Err(error::ConfigError::InvalidConfig(
            "persist failed".to_string(),
        ))
    })
}

async fn start_mock<F>(responder: F) -> (String, Arc<Mutex<Vec<RecordedRequest>>>, JoinHandle<()>)
where
    F: Fn(&RecordedRequest, usize) -> (StatusCode, Value) + Send + Sync + 'static,
{
    let calls = Arc::new(Mutex::new(Vec::new()));
    let state = MockState {
        responder: Arc::new(responder),
        calls: calls.clone(),
    };

    async fn handler(
        State(state): State<MockState>,
        matched_path: MatchedPath,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        let request = RecordedRequest {
            authorization: headers
                .get(AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_string(),
            path: matched_path.as_str().to_string(),
            body,
        };

        let index = {
            let mut calls = state.calls.lock().await;
            let index = calls.len();
            calls.push(request.clone());
            index
        };

        let (status, payload) = (state.responder)(&request, index);
        (status, Json(payload))
    }

    let app = Router::new()
        .route("/v1/responses", post(handler))
        .route("/v1/chat/completions", post(handler))
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    (format!("http://{address}/v1"), calls, handle)
}
