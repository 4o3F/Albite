use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{domain::provider::SearchCapability, error::ProviderError};

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    pub allowed_domains: Vec<String>,
    pub excluded_domains: Vec<String>,
    pub max_citations: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Citation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchResponse {
    pub query: String,
    pub summary: String,
    pub citations: Vec<Citation>,
    pub provider: String,
    pub model: String,
}

#[derive(Clone)]
pub struct SearchService {
    provider: Arc<dyn SearchCapability>,
}

impl SearchService {
    pub fn new(provider: Arc<dyn SearchCapability>) -> Self {
        Self { provider }
    }

    pub async fn execute(&self, request: SearchRequest) -> Result<SearchResponse, ProviderError> {
        self.provider.search(request).await
    }
}
