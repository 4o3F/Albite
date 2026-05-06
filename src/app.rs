use std::sync::Arc;

use crate::{
    config::Config,
    domain::{
        provider::{SearchCapability, WritingCapability},
        search::SearchService,
        writing::WritingService,
    },
    error::FatalError,
    mcp::server::McpServer,
    observability,
    providers::registry::ProviderRegistry,
};

#[derive(Clone)]
pub struct AppServices {
    pub search: SearchService,
    pub xai_writing: Option<WritingService>,
    pub kimi_writing: Option<WritingService>,
    pub deepseek_writing: Option<WritingService>,
}

impl AppServices {
    pub fn new(
        search: Arc<dyn SearchCapability>,
        xai_writing: Option<Arc<dyn WritingCapability>>,
        kimi_writing: Option<Arc<dyn WritingCapability>>,
        deepseek_writing: Option<Arc<dyn WritingCapability>>,
    ) -> Self {
        Self {
            search: SearchService::new(search),
            xai_writing: xai_writing.map(WritingService::new),
            kimi_writing: kimi_writing.map(WritingService::new),
            deepseek_writing: deepseek_writing.map(WritingService::new),
        }
    }

    pub fn xai_writing(&self) -> Option<&WritingService> {
        self.xai_writing.as_ref()
    }

    pub fn kimi_writing(&self) -> Option<&WritingService> {
        self.kimi_writing.as_ref()
    }

    pub fn deepseek_writing(&self) -> Option<&WritingService> {
        self.deepseek_writing.as_ref()
    }
}

pub async fn run() -> Result<(), FatalError> {
    let config = Arc::new(Config::load()?);
    observability::init()?;
    let services = ProviderRegistry::new(config.clone()).build()?;
    let server = McpServer::new(config, services);
    server.run_stdio().await
}
