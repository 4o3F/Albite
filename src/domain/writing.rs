use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{domain::provider::WritingCapability, error::ProviderError};

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WritingMode {
    #[default]
    Draft,
    Rewrite,
    Polish,
    Summarize,
}

impl WritingMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Rewrite => "rewrite",
            Self::Polish => "polish",
            Self::Summarize => "summarize",
        }
    }

    pub fn requires_source_text(&self) -> bool {
        !matches!(self, Self::Draft)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WritingFormat {
    #[default]
    PlainText,
    Markdown,
    Bullets,
    Email,
}

impl WritingFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PlainText => "plain_text",
            Self::Markdown => "markdown",
            Self::Bullets => "bullets",
            Self::Email => "email",
        }
    }
}

#[derive(Debug, Clone)]
pub struct WritingRequest {
    pub mode: WritingMode,
    pub prompt: Option<String>,
    pub text: Option<String>,
    pub tone: Option<String>,
    pub audience: Option<String>,
    pub format: WritingFormat,
    pub constraints: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WritingResponse {
    pub mode: WritingMode,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub provider: String,
    pub model: String,
}

#[derive(Clone)]
pub struct WritingService {
    provider: Arc<dyn WritingCapability>,
}

impl WritingService {
    pub fn new(provider: Arc<dyn WritingCapability>) -> Self {
        Self { provider }
    }

    pub async fn execute(&self, request: WritingRequest) -> Result<WritingResponse, ProviderError> {
        self.provider.write(request).await
    }
}
