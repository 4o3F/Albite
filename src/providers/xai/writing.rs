use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        provider::WritingCapability,
        writing::{WritingRequest, WritingResponse},
    },
    error::ProviderError,
    providers::xai::{
        client::XaiClient,
        types::{InputMessage, ResponseTextSettings, ResponsesRequest},
    },
};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WritingModelOutput {
    pub text: String,
    #[serde(default)]
    pub warnings: Vec<String>,
}

pub struct XaiWritingProvider {
    client: XaiClient,
    model: String,
}

impl XaiWritingProvider {
    pub fn new(client: XaiClient, model: String) -> Self {
        Self { client, model }
    }
}

#[async_trait]
impl WritingCapability for XaiWritingProvider {
    async fn write(&self, request: WritingRequest) -> Result<WritingResponse, ProviderError> {
        let schema = serde_json::to_value(schemars::schema_for!(WritingModelOutput))
            .map_err(|error| ProviderError::InvalidResponse(error.to_string()))?;

        let mut prompt = format!(
            "Return JSON only matching the provided schema. Mode: {}. Format: {}.",
            request.mode.as_str(),
            request.format.as_str()
        );

        if let Some(prompt_text) = &request.prompt {
            prompt.push_str(" Prompt: ");
            prompt.push_str(prompt_text.trim());
        }
        if let Some(source_text) = &request.text {
            prompt.push_str(" Source text: ");
            prompt.push_str(source_text.trim());
        }
        if let Some(tone) = &request.tone {
            prompt.push_str(" Tone: ");
            prompt.push_str(tone.trim());
        }
        if let Some(audience) = &request.audience {
            prompt.push_str(" Audience: ");
            prompt.push_str(audience.trim());
        }
        if !request.constraints.is_empty() {
            prompt.push_str(" Constraints:");
            for constraint in &request.constraints {
                prompt.push_str(" - ");
                prompt.push_str(constraint);
            }
        }

        let payload = ResponsesRequest {
            model: self.model.clone(),
            input: vec![InputMessage::user(prompt)],
            tools: Vec::new(),
            text: Some(ResponseTextSettings::json_schema(
                "write_text_output",
                schema,
            )),
        };

        let raw = self.client.responses(&payload).await?;
        let raw_text = raw.output_text().ok_or_else(|| {
            ProviderError::InvalidResponse("xAI response did not include output text".to_string())
        })?;
        let parsed: WritingModelOutput = serde_json::from_str(raw_text).map_err(|error| {
            ProviderError::InvalidResponse(format!("failed to parse writing output: {error}"))
        })?;

        Ok(WritingResponse {
            mode: request.mode,
            text: parsed.text,
            warnings: parsed.warnings,
            provider: "xai".to_string(),
            model: raw.model.unwrap_or_else(|| self.model.clone()),
        })
    }
}
