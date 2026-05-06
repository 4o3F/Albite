use std::sync::Arc;

use crate::{
    app::AppServices,
    config::Config,
    domain::provider::{SearchCapability, WritingCapability},
    error::FatalError,
    providers::{
        credentials::key_pool::{KeyPool, KeyRecord},
        deepseek::{client::DeepSeekClient, writing::DeepSeekWritingProvider},
        kimi::{client::KimiClient, writing::KimiWritingProvider},
        xai::{client::XaiClient, search::XaiSearchProvider, writing::XaiWritingProvider},
    },
};

pub struct ProviderRegistry {
    config: Arc<Config>,
}

impl ProviderRegistry {
    pub fn new(config: Arc<Config>) -> Self {
        Self { config }
    }

    pub fn build(&self) -> Result<AppServices, FatalError> {
        let search: Arc<dyn SearchCapability> = Arc::new(XaiSearchProvider::new(
            self.build_xai_client()?,
            self.config.xai.search_model.clone(),
        ));

        let xai_writing = if self.config.xai.api_keys.is_empty() {
            None
        } else {
            Some(Arc::new(XaiWritingProvider::new(
                self.build_xai_client()?,
                self.config.xai.writing_model.clone(),
            )) as Arc<dyn WritingCapability>)
        };

        let kimi_writing = if self.config.kimi.api_keys.is_empty() {
            None
        } else {
            Some(Arc::new(KimiWritingProvider::new(
                self.build_kimi_client()?,
                self.config.kimi.writing_model.clone(),
            )) as Arc<dyn WritingCapability>)
        };

        let deepseek_writing = if self.config.deepseek.api_keys.is_empty() {
            None
        } else {
            Some(Arc::new(DeepSeekWritingProvider::new(
                self.build_deepseek_client()?,
                self.config.deepseek.writing_model.clone(),
            )) as Arc<dyn WritingCapability>)
        };

        Ok(AppServices::new(
            search,
            xai_writing,
            kimi_writing,
            deepseek_writing,
        ))
    }

    fn build_xai_client(&self) -> Result<XaiClient, FatalError> {
        let keys = self
            .config
            .xai
            .api_keys
            .iter()
            .cloned()
            .map(|key| KeyRecord {
                id: key.id,
                value: key.value,
            })
            .collect();

        let key_pool = Arc::new(KeyPool::new(
            "xai",
            keys,
            self.config.key_cooldown,
            self.config.key_removal_callback(),
        )?);

        Ok(XaiClient::new(
            self.config.xai.base_url.clone(),
            self.config.xai.proxy_url.clone(),
            self.config.request_timeout,
            key_pool,
        )?)
    }

    fn build_kimi_client(&self) -> Result<KimiClient, FatalError> {
        let keys = self
            .config
            .kimi
            .api_keys
            .iter()
            .cloned()
            .map(|key| KeyRecord {
                id: key.id,
                value: key.value,
            })
            .collect();

        let key_pool = Arc::new(KeyPool::new(
            "kimi",
            keys,
            self.config.key_cooldown,
            self.config.key_removal_callback(),
        )?);

        Ok(KimiClient::new(
            self.config.kimi.base_url.clone(),
            self.config.kimi.proxy_url.clone(),
            self.config.request_timeout,
            key_pool,
        )?)
    }

    fn build_deepseek_client(&self) -> Result<DeepSeekClient, FatalError> {
        let keys = self
            .config
            .deepseek
            .api_keys
            .iter()
            .cloned()
            .map(|key| KeyRecord {
                id: key.id,
                value: key.value,
            })
            .collect();

        let key_pool = Arc::new(KeyPool::new(
            "deepseek",
            keys,
            self.config.key_cooldown,
            self.config.key_removal_callback(),
        )?);

        Ok(DeepSeekClient::new(
            self.config.deepseek.base_url.clone(),
            self.config.deepseek.proxy_url.clone(),
            self.config.request_timeout,
            key_pool,
        )?)
    }
}
