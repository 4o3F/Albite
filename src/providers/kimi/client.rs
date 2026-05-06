use std::{collections::HashSet, sync::Arc, time::Duration};

use reqwest::StatusCode;
use secrecy::ExposeSecret;

use crate::{
    error::{ConfigError, ProviderError},
    providers::{
        credentials::key_pool::{KeyLease, KeyPool},
        kimi::types::{ChatCompletionsRequest, ChatCompletionsResponse},
    },
};

#[derive(Clone)]
pub struct KimiClient {
    http: reqwest::Client,
    base_url: String,
    key_pool: Arc<KeyPool>,
}

impl KimiClient {
    pub fn new(
        base_url: String,
        proxy_url: Option<String>,
        timeout: Duration,
        key_pool: Arc<KeyPool>,
    ) -> Result<Self, ConfigError> {
        let mut builder = reqwest::Client::builder().timeout(timeout);
        if let Some(proxy_url) = proxy_url {
            let proxy = reqwest::Proxy::all(&proxy_url).map_err(|error| {
                ConfigError::InvalidConfig(format!("failed to build HTTP proxy: {error}"))
            })?;
            builder = builder.proxy(proxy);
        }
        let http = builder.build().map_err(|error| {
            ConfigError::InvalidConfig(format!("failed to build HTTP client: {error}"))
        })?;

        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            key_pool,
        })
    }

    pub async fn chat_completions(
        &self,
        request: &ChatCompletionsRequest,
    ) -> Result<ChatCompletionsResponse, ProviderError> {
        let mut attempted = HashSet::new();
        let attempts = self.key_pool.active_count().max(1);
        let mut last_error = None;

        for _ in 0..attempts {
            let lease = match self.key_pool.acquire(&attempted) {
                Ok(lease) => lease,
                Err(error) => return Err(last_error.unwrap_or(error)),
            };
            attempted.insert(lease.id.clone());

            match self.send_once(&lease, request).await {
                Ok(response) => {
                    self.key_pool.mark_success(&lease.id);
                    return Ok(response);
                }
                Err(error) if error.affects_key_permanently() => {
                    if let Err(mark_error) = self.key_pool.mark_permanent_failure(&lease.id) {
                        self.key_pool.mark_temporary_failure(&lease.id);
                        last_error = Some(mark_error);
                    } else {
                        last_error = Some(error);
                    }
                }
                Err(error) if error.affects_key_temporarily() => {
                    self.key_pool.mark_temporary_failure(&lease.id);
                    last_error = Some(error);
                }
                Err(error) => return Err(error),
            }
        }

        Err(last_error.unwrap_or(ProviderError::NoHealthyCredentials))
    }

    async fn send_once(
        &self,
        lease: &KeyLease,
        request: &ChatCompletionsRequest,
    ) -> Result<ChatCompletionsResponse, ProviderError> {
        let response = self
            .http
            .post(format!("{}/chat/completions", self.base_url))
            .bearer_auth(lease.value.expose_secret())
            .header(reqwest::header::USER_AGENT, "KimiCLI/1.3")
            .header("x-client-name", "claude-code")
            .header("x-client-version", env!("CARGO_PKG_VERSION"))
            .header("anthropic-client", "claude-code")
            .json(request)
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| ProviderError::Transport(error.to_string()))?;

        if !status.is_success() {
            return Err(classify_http_error(status, &body));
        }

        serde_json::from_str::<ChatCompletionsResponse>(&body)
            .map_err(|error| ProviderError::InvalidResponse(error.to_string()))
    }
}

fn map_transport_error(error: reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::Timeout
    } else {
        ProviderError::Transport(error.to_string())
    }
}

fn classify_http_error(status: StatusCode, body: &str) -> ProviderError {
    let normalized = body.to_ascii_lowercase();
    let summary = summarize_body(status, body);

    if status == StatusCode::UNAUTHORIZED
        || status == StatusCode::FORBIDDEN
        || normalized.contains("invalid_authentication_error")
        || normalized.contains("invalid api key")
        || normalized.contains("invalid key")
        || normalized.contains("revoked")
    {
        return ProviderError::Authentication(summary);
    }

    if status == StatusCode::TOO_MANY_REQUESTS {
        return ProviderError::RateLimited(summary);
    }

    if status.is_server_error() {
        return ProviderError::Unavailable(summary);
    }

    ProviderError::BadRequest(summary)
}

fn summarize_body(status: StatusCode, body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        status.to_string()
    } else {
        format!(
            "{status}: {}",
            trimmed.chars().take(240).collect::<String>()
        )
    }
}
