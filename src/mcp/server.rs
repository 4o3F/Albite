use std::sync::Arc;

use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::router::tool::ToolRouter,
    model::{Implementation, InitializeResult, ProtocolVersion, ServerCapabilities, ServerInfo},
    tool_handler,
    transport::stdio,
};

use crate::{
    app::AppServices,
    config::Config,
    error::FatalError,
    tools::{
        deepseek_write_text::DeepSeekWriteTextTool, kimi_write_text::KimiWriteTextTool,
        search_web::SearchWebTool, write_text::WriteTextTool,
    },
};

#[derive(Clone)]
pub struct McpServer {
    config: Arc<Config>,
    services: AppServices,
    tool_router: ToolRouter<Self>,
}

impl McpServer {
    pub fn new(config: Arc<Config>, services: AppServices) -> Self {
        let tool_router = ToolRouter::new()
            .with_async_tool::<SearchWebTool>()
            .with_async_tool::<WriteTextTool>()
            .with_async_tool::<KimiWriteTextTool>()
            .with_async_tool::<DeepSeekWriteTextTool>();

        Self {
            config,
            services,
            tool_router,
        }
    }

    pub async fn run_stdio(self) -> Result<(), FatalError> {
        let running = self
            .serve(stdio())
            .await
            .map_err(|error| FatalError::from(Box::new(error)))?;
        running.waiting().await?;
        Ok(())
    }

    pub fn tool_definitions(&self) -> Vec<rmcp::model::Tool> {
        self.tool_router.list_all()
    }

    pub fn services(&self) -> &AppServices {
        &self.services
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerInfo {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                self.config.server.name.clone(),
                self.config.server.version.clone(),
            ))
            .with_instructions(concat!(
                "Use Albite for web search and writing tasks. ",
                "Use `xai_search_web` for xAI-backed web search, ",
                "`xai_write_text` for xAI-backed writing, ",
                "`kimi_write_text` for Kimi Code-backed writing, and ",
                "`deepseek_write_text` for DeepSeek v4-backed writing."
            ))
            .with_protocol_version(protocol_version(&self.config.server.protocol_version))
    }
}

fn protocol_version(value: &ProtocolVersion) -> ProtocolVersion {
    match value.as_str() {
        "2025-11-25" => ProtocolVersion::V_2025_11_25,
        "2025-06-18" => ProtocolVersion::V_2025_06_18,
        "2025-03-26" => ProtocolVersion::V_2025_03_26,
        "2024-11-05" => ProtocolVersion::V_2024_11_05,
        _ => ProtocolVersion::LATEST,
    }
}
