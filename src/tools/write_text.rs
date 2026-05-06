use rmcp::{
    ErrorData,
    handler::server::router::tool::{AsyncTool, ToolBase},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

use crate::{
    domain::writing::{WritingFormat, WritingMode, WritingRequest, WritingResponse},
    error::{ToolError, ValidationError},
    mcp::server::McpServer,
};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct WriteTextArgs {
    pub mode: WritingMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<WritingFormat>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<String>,
}

impl WriteTextArgs {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.mode.requires_source_text() {
            if self
                .text
                .as_deref()
                .map(str::trim)
                .unwrap_or_default()
                .is_empty()
            {
                return Err(ValidationError::new(
                    "`text` is required for rewrite, polish, and summarize modes",
                ));
            }
        } else if self
            .prompt
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .is_empty()
        {
            return Err(ValidationError::new("`prompt` is required for draft mode"));
        }

        if self.constraints.iter().any(|value| value.trim().is_empty()) {
            return Err(ValidationError::new(
                "`constraints` must not contain empty strings",
            ));
        }

        Ok(())
    }
}

impl From<WriteTextArgs> for WritingRequest {
    fn from(value: WriteTextArgs) -> Self {
        Self {
            mode: value.mode,
            prompt: value.prompt.map(|prompt| prompt.trim().to_string()),
            text: value.text.map(|text| text.trim().to_string()),
            tone: value.tone.map(|tone| tone.trim().to_string()),
            audience: value.audience.map(|audience| audience.trim().to_string()),
            format: value.format.unwrap_or(WritingFormat::PlainText),
            constraints: value
                .constraints
                .into_iter()
                .map(|constraint| constraint.trim().to_string())
                .collect(),
        }
    }
}

pub struct WriteTextTool;

impl ToolBase for WriteTextTool {
    type Parameter = WriteTextArgs;
    type Output = WritingResponse;
    type Error = ErrorData;

    fn name() -> Cow<'static, str> {
        "xai_write_text".into()
    }

    fn title() -> Option<String> {
        Some("xAI Text Writing".to_string())
    }

    fn description() -> Option<Cow<'static, str>> {
        Some("Use this for drafting, rewriting, polishing, and summarizing text through xAI. Returns structured output for writing-oriented requests.".into())
    }

    fn annotations() -> Option<rmcp::model::ToolAnnotations> {
        Some(
            rmcp::model::ToolAnnotations::new()
                .read_only(true)
                .destructive(false)
                .idempotent(false)
                .open_world(false),
        )
    }
}

impl AsyncTool<McpServer> for WriteTextTool {
    async fn invoke(
        service: &McpServer,
        args: Self::Parameter,
    ) -> Result<Self::Output, Self::Error> {
        args.validate()
            .map_err(ToolError::from)
            .map_err(ErrorData::from)?;
        service
            .services()
            .xai_writing()
            .ok_or_else(|| {
                ErrorData::internal_error("xAI writing provider is not configured", None)
            })?
            .execute(args.into())
            .await
            .map_err(ToolError::from)
            .map_err(ErrorData::from)
    }
}
