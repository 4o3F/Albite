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
use serde_json::json;

#[test]
fn tool_schemas_expose_stable_contracts() {
    let config = Arc::new(config::Config::test_defaults(std::path::PathBuf::from(
        "/tmp/albite-test.toml",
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
    let definitions = server.tool_definitions();
    assert_eq!(definitions.len(), 4);

    let search = definitions
        .iter()
        .find(|definition| definition.name == "xai_search_web")
        .expect("xai_search_web definition must exist");
    assert_eq!(search.title.as_deref(), Some("xAI Web Search"));
    assert!(
        search.input_schema["required"]
            .as_array()
            .unwrap()
            .contains(&json!("query"))
    );
    assert!(
        search.input_schema["properties"]
            .get("allowed_domains")
            .is_some()
    );
    assert!(
        search.output_schema.as_ref().unwrap()["properties"]
            .get("citations")
            .is_some()
    );

    let write = definitions
        .iter()
        .find(|definition| definition.name == "xai_write_text")
        .expect("xai_write_text definition must exist");
    assert_eq!(write.title.as_deref(), Some("xAI Text Writing"));
    let input_schema = serde_json::to_string(&write.input_schema).unwrap();
    assert!(input_schema.contains("mode"));
    assert!(input_schema.contains("draft"));
    assert!(input_schema.contains("summarize"));
    assert!(
        write.output_schema.as_ref().unwrap()["properties"]
            .get("text")
            .is_some()
    );

    let kimi_write = definitions
        .iter()
        .find(|definition| definition.name == "kimi_write_text")
        .expect("kimi_write_text definition must exist");
    assert_eq!(kimi_write.title.as_deref(), Some("Kimi Text Writing"));
    let kimi_input_schema = serde_json::to_string(&kimi_write.input_schema).unwrap();
    assert!(kimi_input_schema.contains("mode"));
    assert!(kimi_input_schema.contains("draft"));
    assert!(
        kimi_write.output_schema.as_ref().unwrap()["properties"]
            .get("text")
            .is_some()
    );

    let deepseek_write = definitions
        .iter()
        .find(|definition| definition.name == "deepseek_write_text")
        .expect("deepseek_write_text definition must exist");
    assert_eq!(
        deepseek_write.title.as_deref(),
        Some("DeepSeek Text Writing")
    );
    let deepseek_input_schema = serde_json::to_string(&deepseek_write.input_schema).unwrap();
    assert!(deepseek_input_schema.contains("mode"));
    assert!(deepseek_input_schema.contains("draft"));
    assert!(
        deepseek_write.output_schema.as_ref().unwrap()["properties"]
            .get("text")
            .is_some()
    );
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
            summary: "summary".to_string(),
            citations: vec![Citation {
                title: None,
                url: "https://example.com".to_string(),
                snippet: None,
                published_at: None,
            }],
            provider: "mock".to_string(),
            model: "mock-model".to_string(),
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
            text: "text".to_string(),
            warnings: Vec::new(),
            provider: "mock-xai".to_string(),
            model: "mock-model".to_string(),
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
            text: "kimi text".to_string(),
            warnings: Vec::new(),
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
            text: "deepseek text".to_string(),
            warnings: Vec::new(),
            provider: "mock-deepseek".to_string(),
            model: "mock-deepseek-model".to_string(),
        })
    }
}
