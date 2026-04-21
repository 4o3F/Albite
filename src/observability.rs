use std::sync::OnceLock;

use tracing_subscriber::{EnvFilter, fmt};

use crate::error::FatalError;

static INIT: OnceLock<()> = OnceLock::new();

pub fn init() -> Result<(), FatalError> {
    if INIT.get().is_some() {
        return Ok(());
    }

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();

    let _ = INIT.set(());
    Ok(())
}
