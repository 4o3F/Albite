use rmcp::{
    ErrorData,
    handler::server::router::tool::{AsyncTool, ToolBase},
};
use std::borrow::Cow;

use crate::{error::ToolError, mcp::server::McpServer, tools::write_text::WriteTextArgs};

pub struct KimiWriteTextTool;

impl ToolBase for KimiWriteTextTool {
    type Parameter = WriteTextArgs;
    type Output = crate::domain::writing::WritingResponse;
    type Error = ErrorData;

    fn name() -> Cow<'static, str> {
        "kimi_write_text".into()
    }

    fn title() -> Option<String> {
        Some("Kimi Text Writing".to_string())
    }

    fn description() -> Option<Cow<'static, str>> {
        Some("Use this for drafting, rewriting, polishing, and summarizing text through Kimi Code. Returns structured output for writing-oriented requests.".into())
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

impl AsyncTool<McpServer> for KimiWriteTextTool {
    async fn invoke(
        service: &McpServer,
        args: Self::Parameter,
    ) -> Result<Self::Output, Self::Error> {
        args.validate()
            .map_err(ToolError::from)
            .map_err(ErrorData::from)?;
        service
            .services()
            .kimi_writing()
            .ok_or_else(|| {
                ErrorData::internal_error("Kimi writing provider is not configured", None)
            })?
            .execute(args.into())
            .await
            .map_err(ToolError::from)
            .map_err(ErrorData::from)
    }
}
