use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct ResponsesRequest {
    pub model: String,
    pub input: Vec<InputMessage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ResponseTool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<ResponseTextSettings>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InputMessage {
    pub role: String,
    pub content: String,
}

impl InputMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseTool {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filters: Option<WebSearchFilters>,
}

impl ResponseTool {
    pub fn web_search(filters: WebSearchFilters) -> Self {
        Self {
            kind: "web_search".to_string(),
            filters: Some(filters),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct WebSearchFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_domains: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excluded_domains: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseTextSettings {
    pub format: ResponseFormat,
}

impl ResponseTextSettings {
    pub fn json_schema(name: impl Into<String>, schema: Value) -> Self {
        Self {
            format: ResponseFormat {
                kind: "json_schema".to_string(),
                name: name.into(),
                schema,
                strict: true,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseFormat {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub schema: Value,
    pub strict: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResponsesResponse {
    pub model: Option<String>,
    #[serde(default)]
    pub output: Vec<ResponseOutput>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResponseOutput {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub content: Vec<ResponseContent>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResponseContent {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub annotations: Vec<ResponseAnnotation>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResponseAnnotation {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

impl ResponsesResponse {
    pub fn output_text(&self) -> Option<&str> {
        self.output
            .iter()
            .flat_map(|item| item.content.iter())
            .find(|content| content.kind == "output_text")
            .and_then(|content| content.text.as_deref())
    }

    pub fn citation_urls(&self) -> Vec<String> {
        self.output
            .iter()
            .flat_map(|item| item.content.iter())
            .flat_map(|content| content.annotations.iter())
            .filter_map(|annotation| annotation.url.clone())
            .collect()
    }
}
