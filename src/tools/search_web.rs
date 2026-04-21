use rmcp::{
    ErrorData, Json,
    handler::server::router::tool::{AsyncTool, ToolBase},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

use crate::{
    domain::search::{SearchRequest, SearchResponse},
    error::{ToolError, ValidationError},
    mcp::server::McpServer,
};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct SearchWebArgs {
    pub query: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_domains: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_domains: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_citations: Option<u8>,
}

impl SearchWebArgs {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.query.trim().is_empty() {
            return Err(ValidationError::new("`query` must not be empty"));
        }
        if let Some(max_citations) = self.max_citations
            && (max_citations == 0 || max_citations > 10)
        {
            return Err(ValidationError::new(
                "`max_citations` must be between 1 and 10",
            ));
        }
        if self
            .allowed_domains
            .iter()
            .chain(self.excluded_domains.iter())
            .any(|domain| domain.trim().is_empty())
        {
            return Err(ValidationError::new(
                "domain filters must not contain empty strings",
            ));
        }
        Ok(())
    }
}

impl From<SearchWebArgs> for SearchRequest {
    fn from(value: SearchWebArgs) -> Self {
        Self {
            query: value.query.trim().to_string(),
            allowed_domains: value
                .allowed_domains
                .into_iter()
                .map(|domain| domain.trim().to_string())
                .collect(),
            excluded_domains: value
                .excluded_domains
                .into_iter()
                .map(|domain| domain.trim().to_string())
                .collect(),
            max_citations: usize::from(value.max_citations.unwrap_or(5)),
        }
    }
}

pub struct SearchWebTool;

impl ToolBase for SearchWebTool {
    type Parameter = SearchWebArgs;
    type Output = SearchResponse;
    type Error = ErrorData;

    fn name() -> Cow<'static, str> {
        "xai_search_web".into()
    }

    fn title() -> Option<String> {
        Some("xAI Web Search".to_string())
    }

    fn description() -> Option<Cow<'static, str>> {
        Some("Use this for web search tasks that need current information, external facts, or cited results through xAI. Returns a structured summary with citations.".into())
    }

    fn annotations() -> Option<rmcp::model::ToolAnnotations> {
        Some(
            rmcp::model::ToolAnnotations::new()
                .read_only(true)
                .destructive(false)
                .idempotent(false)
                .open_world(true),
        )
    }
}

impl AsyncTool<McpServer> for SearchWebTool {
    async fn invoke(
        service: &McpServer,
        args: Self::Parameter,
    ) -> Result<Self::Output, Self::Error> {
        args.validate()
            .map_err(ToolError::from)
            .map_err(ErrorData::from)?;
        service
            .services()
            .search
            .execute(args.into())
            .await
            .map_err(ToolError::from)
            .map_err(ErrorData::from)
    }
}

pub async fn handle(
    args: SearchWebArgs,
    service: &crate::domain::search::SearchService,
) -> Result<SearchResponse, ToolError> {
    args.validate()?;
    Ok(service.execute(args.into()).await?)
}

pub fn into_result(output: SearchResponse) -> Json<SearchResponse> {
    Json(output)
}
