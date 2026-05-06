use std::sync::Arc;

use albite::{
    AppServices, config,
    domain::{
        provider::{SearchCapability, WritingCapability},
        search::{Citation, SearchRequest, SearchResponse},
        writing::{WritingRequest, WritingResponse},
    },
    error, mcp,
};
use async_trait::async_trait;
use rmcp::{
    ClientHandler, ServiceExt,
    model::{CallToolRequestParams, ClientInfo},
};

#[derive(Debug, Clone, Default)]
struct DummyClient;

impl ClientHandler for DummyClient {
    fn get_info(&self) -> ClientInfo {
        ClientInfo::default()
    }
}

struct MockSearchProvider;
struct MockXaiWritingProvider;
struct MockKimiWritingProvider;
struct MockDeepSeekWritingProvider;

#[async_trait]
impl SearchCapability for MockSearchProvider {
    async fn search(&self, request: SearchRequest) -> Result<SearchResponse, error::ProviderError> {
        Ok(SearchResponse {
            query: request.query,
            summary: "mock summary".to_string(),
            citations: vec![Citation {
                title: Some("Example".to_string()),
                url: "https://example.com".to_string(),
                snippet: Some("Example snippet".to_string()),
                published_at: None,
            }],
            provider: "mock".to_string(),
            model: "mock-search-model".to_string(),
        })
    }
}

#[async_trait]
impl WritingCapability for MockXaiWritingProvider {
    async fn write(
        &self,
        request: WritingRequest,
    ) -> Result<WritingResponse, error::ProviderError> {
        Ok(WritingResponse {
            mode: request.mode,
            text: "Polished message".to_string(),
            warnings: vec!["trimmed filler".to_string()],
            provider: "mock-xai".to_string(),
            model: "mock-writing-model".to_string(),
        })
    }
}

#[async_trait]
impl WritingCapability for MockKimiWritingProvider {
    async fn write(
        &self,
        request: WritingRequest,
    ) -> Result<WritingResponse, error::ProviderError> {
        Ok(WritingResponse {
            mode: request.mode,
            text: "Kimi polished message".to_string(),
            warnings: vec!["localized tone".to_string()],
            provider: "mock-kimi".to_string(),
            model: "mock-kimi-model".to_string(),
        })
    }
}

#[async_trait]
impl WritingCapability for MockDeepSeekWritingProvider {
    async fn write(
        &self,
        request: WritingRequest,
    ) -> Result<WritingResponse, error::ProviderError> {
        Ok(WritingResponse {
            mode: request.mode,
            text: "DeepSeek polished message".to_string(),
            warnings: vec!["structured output".to_string()],
            provider: "mock-deepseek".to_string(),
            model: "mock-deepseek-model".to_string(),
        })
    }
}

#[tokio::test]
async fn stdio_server_supports_initialize_list_and_call() -> anyhow::Result<()> {
    let config = Arc::new(config::Config::test_defaults(std::path::PathBuf::from(
        "/tmp/albite-e2e.toml",
    )));
    let search: Arc<dyn SearchCapability> = Arc::new(MockSearchProvider);
    let xai_writing: Arc<dyn WritingCapability> = Arc::new(MockXaiWritingProvider);
    let kimi_writing: Arc<dyn WritingCapability> = Arc::new(MockKimiWritingProvider);
    let deepseek_writing: Arc<dyn WritingCapability> = Arc::new(MockDeepSeekWritingProvider);
    let services = AppServices::new(
        search,
        Some(xai_writing),
        Some(kimi_writing),
        Some(deepseek_writing),
    );
    let server = mcp::server::McpServer::new(config, services);

    let (server_transport, client_transport) = tokio::io::duplex(16 * 1024);
    let server_handle = tokio::spawn(async move {
        server.serve(server_transport).await?.waiting().await?;
        anyhow::Ok(())
    });

    let client = DummyClient.serve(client_transport).await?;

    let list = client.peer().list_all_tools().await?;
    assert_eq!(list.len(), 4);
    assert!(list.iter().any(|tool| tool.name == "xai_search_web"));
    assert!(list.iter().any(|tool| tool.name == "xai_write_text"));
    assert!(list.iter().any(|tool| tool.name == "kimi_write_text"));
    assert!(list.iter().any(|tool| tool.name == "deepseek_write_text"));

    let search = client
        .peer()
        .call_tool(
            CallToolRequestParams::new("xai_search_web").with_arguments(
                serde_json::json!({
                    "query": "rust mcp",
                    "allowed_domains": ["example.com"],
                    "excluded_domains": ["bad.example"],
                    "max_citations": 3
                })
                .as_object()
                .unwrap()
                .clone(),
            ),
        )
        .await?;
    assert_eq!(search.is_error, Some(false));
    assert_eq!(
        search.structured_content.as_ref().unwrap()["summary"],
        "mock summary"
    );

    let write = client
        .peer()
        .call_tool(
            CallToolRequestParams::new("xai_write_text").with_arguments(
                serde_json::json!({
                    "mode": "draft",
                    "prompt": "Write a concise note",
                    "format": "plain_text"
                })
                .as_object()
                .unwrap()
                .clone(),
            ),
        )
        .await?;
    assert_eq!(write.is_error, Some(false));
    assert_eq!(
        write.structured_content.as_ref().unwrap()["text"],
        "Polished message"
    );
    assert_eq!(
        write.structured_content.as_ref().unwrap()["provider"],
        "mock-xai"
    );

    let kimi_write = client
        .peer()
        .call_tool(
            CallToolRequestParams::new("kimi_write_text").with_arguments(
                serde_json::json!({
                    "mode": "draft",
                    "prompt": "Write a concise Chinese note",
                    "format": "plain_text"
                })
                .as_object()
                .unwrap()
                .clone(),
            ),
        )
        .await?;
    assert_eq!(kimi_write.is_error, Some(false));
    assert_eq!(
        kimi_write.structured_content.as_ref().unwrap()["text"],
        "Kimi polished message"
    );
    assert_eq!(
        kimi_write.structured_content.as_ref().unwrap()["provider"],
        "mock-kimi"
    );

    let deepseek_write = client
        .peer()
        .call_tool(
            CallToolRequestParams::new("deepseek_write_text").with_arguments(
                serde_json::json!({
                    "mode": "draft",
                    "prompt": "Write a concise technical note",
                    "format": "plain_text"
                })
                .as_object()
                .unwrap()
                .clone(),
            ),
        )
        .await?;
    assert_eq!(deepseek_write.is_error, Some(false));
    assert_eq!(
        deepseek_write.structured_content.as_ref().unwrap()["text"],
        "DeepSeek polished message"
    );
    assert_eq!(
        deepseek_write.structured_content.as_ref().unwrap()["provider"],
        "mock-deepseek"
    );

    let invalid = client
        .peer()
        .call_tool(
            CallToolRequestParams::new("kimi_write_text").with_arguments(
                serde_json::json!({
                    "mode": "summarize",
                    "format": "plain_text"
                })
                .as_object()
                .unwrap()
                .clone(),
            ),
        )
        .await;
    assert!(invalid.is_err());

    client.cancel().await?;
    server_handle.await??;
    Ok(())
}
