use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        provider::SearchCapability,
        search::{Citation, SearchRequest, SearchResponse},
    },
    error::ProviderError,
    providers::xai::{
        client::XaiClient,
        types::{
            InputMessage, ResponseTextSettings, ResponseTool, ResponsesRequest, WebSearchFilters,
        },
    },
};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SearchModelOutput {
    pub summary: String,
    #[serde(default)]
    pub citations: Vec<Citation>,
}

pub struct XaiSearchProvider {
    client: XaiClient,
    model: String,
}

impl XaiSearchProvider {
    pub fn new(client: XaiClient, model: String) -> Self {
        Self { client, model }
    }
}

#[async_trait]
impl SearchCapability for XaiSearchProvider {
    async fn search(&self, request: SearchRequest) -> Result<SearchResponse, ProviderError> {
        let schema = serde_json::to_value(schemars::schema_for!(SearchModelOutput))
            .map_err(|error| ProviderError::InvalidResponse(error.to_string()))?;

        let mut prompt = format!(
            "Search the web and return JSON only matching the provided schema. Query: {}. Max citations: {}.",
            request.query, request.max_citations
        );
        if !request.allowed_domains.is_empty() {
            prompt.push_str(&format!(
                " Allowed domains: {}.",
                request.allowed_domains.join(", ")
            ));
        }
        if !request.excluded_domains.is_empty() {
            prompt.push_str(&format!(
                " Excluded domains: {}.",
                request.excluded_domains.join(", ")
            ));
        }

        let payload = ResponsesRequest {
            model: self.model.clone(),
            input: vec![InputMessage::user(prompt)],
            tools: vec![ResponseTool::web_search(WebSearchFilters {
                allowed_domains: optional_vec(request.allowed_domains.clone()),
                excluded_domains: optional_vec(request.excluded_domains.clone()),
            })],
            text: Some(ResponseTextSettings::json_schema(
                "search_web_output",
                schema,
            )),
        };

        let raw = self.client.responses(&payload).await?;
        let raw_text = raw.output_text().ok_or_else(|| {
            ProviderError::InvalidResponse("xAI response did not include output text".to_string())
        })?;
        let mut parsed: SearchModelOutput = serde_json::from_str(raw_text).map_err(|error| {
            ProviderError::InvalidResponse(format!("failed to parse search output: {error}"))
        })?;

        if parsed.citations.is_empty() {
            parsed.citations = raw
                .citation_urls()
                .into_iter()
                .take(request.max_citations)
                .map(|url| Citation {
                    title: None,
                    url,
                    snippet: None,
                    published_at: None,
                })
                .collect();
        } else if parsed.citations.len() > request.max_citations {
            parsed.citations.truncate(request.max_citations);
        }

        Ok(SearchResponse {
            query: request.query,
            summary: parsed.summary,
            citations: parsed.citations,
            provider: "xai".to_string(),
            model: raw.model.unwrap_or_else(|| self.model.clone()),
        })
    }
}

fn optional_vec(values: Vec<String>) -> Option<Vec<String>> {
    if values.is_empty() {
        None
    } else {
        Some(values)
    }
}
