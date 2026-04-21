use std::{io, path::PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum FatalError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    RmcpInit(#[from] Box<rmcp::service::ServerInitializeError>),
    #[error(transparent)]
    Runtime(#[from] tokio::task::JoinError),
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config file not found at {0}")]
    MissingConfigFile(PathBuf),
    #[error("failed to read config file at {path}: {source}")]
    ReadConfig {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to parse config file at {path}: {source}")]
    ParseConfig {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("failed to serialize config file: {0}")]
    SerializeConfig(#[from] toml::ser::Error),
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
    #[error("unsupported provider `{0}`")]
    UnsupportedProvider(String),
    #[error("failed to persist config file at {path}: {source}")]
    PersistConfig {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[derive(Debug, Error)]
#[error("{message}")]
pub struct ValidationError {
    message: String,
}

impl ValidationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

#[derive(Debug, Error, Clone)]
pub enum ProviderError {
    #[error("provider rejected the API key: {0}")]
    Authentication(String),
    #[error("provider rate limited the request: {0}")]
    RateLimited(String),
    #[error("provider request timed out")]
    Timeout,
    #[error("provider is temporarily unavailable: {0}")]
    Unavailable(String),
    #[error("provider rejected the request: {0}")]
    BadRequest(String),
    #[error("provider returned an invalid response: {0}")]
    InvalidResponse(String),
    #[error("transport error talking to provider: {0}")]
    Transport(String),
    #[error("no healthy API keys are currently available")]
    NoHealthyCredentials,
    #[error("provider configuration error: {0}")]
    Configuration(String),
}

impl ProviderError {
    pub fn affects_key_permanently(&self) -> bool {
        matches!(self, Self::Authentication(_))
    }

    pub fn affects_key_temporarily(&self) -> bool {
        matches!(
            self,
            Self::RateLimited(_) | Self::Timeout | Self::Unavailable(_) | Self::Transport(_)
        )
    }
}

#[derive(Debug, Error)]
pub enum ToolError {
    #[error(transparent)]
    Validation(#[from] ValidationError),
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error("{0}")]
    Internal(String),
}

impl ToolError {
    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }
}

impl From<ToolError> for rmcp::ErrorData {
    fn from(value: ToolError) -> Self {
        match value {
            ToolError::Validation(error) => {
                rmcp::ErrorData::invalid_params(error.to_string(), None)
            }
            ToolError::Provider(error) => rmcp::ErrorData::internal_error(error.to_string(), None),
            ToolError::Internal(message) => rmcp::ErrorData::internal_error(message, None),
        }
    }
}
