use async_trait::async_trait;

use crate::{
    domain::{
        search::{SearchRequest, SearchResponse},
        writing::{WritingRequest, WritingResponse},
    },
    error::ProviderError,
};

#[async_trait]
pub trait SearchCapability: Send + Sync {
    async fn search(&self, request: SearchRequest) -> Result<SearchResponse, ProviderError>;
}

#[async_trait]
pub trait WritingCapability: Send + Sync {
    async fn write(&self, request: WritingRequest) -> Result<WritingResponse, ProviderError>;
}
