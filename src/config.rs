use std::{
    collections::HashSet,
    env,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use fs2::FileExt;
use rmcp::model::ProtocolVersion;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::{error::ConfigError, providers::credentials::key_pool::KeyRemovalCallback};

#[derive(Clone)]
pub struct Config {
    pub server: ServerSettings,
    pub request_timeout: Duration,
    pub max_concurrent_calls: usize,
    pub key_cooldown: Duration,
    pub xai: XaiConfig,
    pub kimi: KimiConfig,
    pub deepseek: DeepSeekConfig,
    pub store: Arc<ConfigStore>,
}

#[derive(Clone)]
pub struct ServerSettings {
    pub name: String,
    pub version: String,
    pub protocol_version: ProtocolVersion,
}

#[derive(Clone)]
pub struct XaiConfig {
    pub base_url: String,
    pub proxy_url: Option<String>,
    pub search_model: String,
    pub writing_model: String,
    pub api_keys: Vec<ApiKeyConfig>,
}

#[derive(Clone)]
pub struct KimiConfig {
    pub base_url: String,
    pub proxy_url: Option<String>,
    pub writing_model: String,
    pub api_keys: Vec<ApiKeyConfig>,
}

#[derive(Clone)]
pub struct DeepSeekConfig {
    pub base_url: String,
    pub proxy_url: Option<String>,
    pub writing_model: String,
    pub api_keys: Vec<ApiKeyConfig>,
}

#[derive(Clone)]
pub struct ApiKeyConfig {
    pub id: String,
    pub value: SecretString,
}

#[derive(Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn removal_callback(&self) -> KeyRemovalCallback {
        let store = self.clone();
        Arc::new(move |provider, key_id| store.remove_key(provider, key_id))
    }

    fn load(&self) -> Result<PersistedConfig, ConfigError> {
        let body = fs::read_to_string(&self.path).map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                ConfigError::MissingConfigFile(self.path.clone())
            } else {
                ConfigError::ReadConfig {
                    path: self.path.clone(),
                    source,
                }
            }
        })?;

        toml::from_str(&body).map_err(|source| ConfigError::ParseConfig {
            path: self.path.clone(),
            source,
        })
    }

    pub fn remove_key(&self, provider: &str, key_id: &str) -> Result<(), ConfigError> {
        let parent = self
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        fs::create_dir_all(&parent).map_err(|source| ConfigError::PersistConfig {
            path: parent.clone(),
            source,
        })?;

        let lock_path = self.path.with_extension("lock");
        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|source| ConfigError::PersistConfig {
                path: lock_path.clone(),
                source,
            })?;
        lock_file
            .lock_exclusive()
            .map_err(|source| ConfigError::PersistConfig {
                path: lock_path.clone(),
                source,
            })?;

        let result = self.remove_key_locked(provider, key_id);
        let _ = lock_file.unlock();
        result
    }

    fn remove_key_locked(&self, provider: &str, key_id: &str) -> Result<(), ConfigError> {
        let mut persisted = self.load()?;
        let changed = match provider {
            "xai" => {
                let before = persisted.xai.api_keys.len();
                persisted.xai.api_keys.retain(|key| key.id != key_id);
                before != persisted.xai.api_keys.len()
            }
            "kimi" => {
                let before = persisted.kimi.api_keys.len();
                persisted.kimi.api_keys.retain(|key| key.id != key_id);
                before != persisted.kimi.api_keys.len()
            }
            "deepseek" => {
                let before = persisted.deepseek.api_keys.len();
                persisted.deepseek.api_keys.retain(|key| key.id != key_id);
                before != persisted.deepseek.api_keys.len()
            }
            other => return Err(ConfigError::UnsupportedProvider(other.to_string())),
        };

        if !changed {
            return Ok(());
        }

        let rendered = toml::to_string_pretty(&persisted)?;
        let parent = self
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let mut temp =
            NamedTempFile::new_in(&parent).map_err(|source| ConfigError::PersistConfig {
                path: self.path.clone(),
                source,
            })?;
        temp.write_all(rendered.as_bytes())
            .map_err(|source| ConfigError::PersistConfig {
                path: self.path.clone(),
                source,
            })?;
        temp.flush().map_err(|source| ConfigError::PersistConfig {
            path: self.path.clone(),
            source,
        })?;
        temp.as_file()
            .sync_all()
            .map_err(|source| ConfigError::PersistConfig {
                path: self.path.clone(),
                source,
            })?;
        temp.persist(&self.path)
            .map_err(|error| ConfigError::PersistConfig {
                path: self.path.clone(),
                source: error.error,
            })?;
        File::open(&parent)
            .and_then(|file| file.sync_all())
            .map_err(|source| ConfigError::PersistConfig {
                path: parent,
                source,
            })?;
        Ok(())
    }
}

impl Config {
    pub fn load() -> Result<Self, ConfigError> {
        let config_path = env::var("ALBITE_CONFIG_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| default_config_path());
        let store = Arc::new(ConfigStore::new(config_path));
        let persisted = store.load()?;

        let request_timeout_secs = parse_env_u64("ALBITE_REQUEST_TIMEOUT_SECS")?
            .unwrap_or(persisted.server.request_timeout_secs);
        let max_concurrent_calls = parse_env_usize("ALBITE_MAX_CONCURRENT_CALLS")?
            .unwrap_or(persisted.server.max_concurrent_calls);
        let key_cooldown_secs = parse_env_u64("ALBITE_KEY_COOLDOWN_SECS")?
            .unwrap_or(persisted.server.key_cooldown_secs);

        if request_timeout_secs == 0 {
            return Err(ConfigError::InvalidConfig(
                "`request_timeout_secs` must be greater than zero".to_string(),
            ));
        }
        if max_concurrent_calls == 0 {
            return Err(ConfigError::InvalidConfig(
                "`max_concurrent_calls` must be greater than zero".to_string(),
            ));
        }
        if key_cooldown_secs == 0 {
            return Err(ConfigError::InvalidConfig(
                "`key_cooldown_secs` must be greater than zero".to_string(),
            ));
        }

        let mut seen = HashSet::new();
        let xai_api_keys = persisted
            .xai
            .api_keys
            .into_iter()
            .map(|entry| {
                if entry.id.trim().is_empty() {
                    return Err(ConfigError::InvalidConfig(
                        "xai.api_keys entries require a non-empty `id`".to_string(),
                    ));
                }
                if entry.value.trim().is_empty() {
                    return Err(ConfigError::InvalidConfig(format!(
                        "xai.api_keys entry `{}` requires a non-empty `value`",
                        entry.id
                    )));
                }
                if !seen.insert(entry.id.clone()) {
                    return Err(ConfigError::InvalidConfig(format!(
                        "duplicate xai API key id `{}`",
                        entry.id
                    )));
                }
                Ok(ApiKeyConfig {
                    id: entry.id,
                    value: SecretString::new(entry.value.into_boxed_str()),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let mut seen = HashSet::new();
        let kimi_api_keys = persisted
            .kimi
            .api_keys
            .into_iter()
            .map(|entry| {
                if entry.id.trim().is_empty() {
                    return Err(ConfigError::InvalidConfig(
                        "kimi.api_keys entries require a non-empty `id`".to_string(),
                    ));
                }
                if entry.value.trim().is_empty() {
                    return Err(ConfigError::InvalidConfig(format!(
                        "kimi.api_keys entry `{}` requires a non-empty `value`",
                        entry.id
                    )));
                }
                if !seen.insert(entry.id.clone()) {
                    return Err(ConfigError::InvalidConfig(format!(
                        "duplicate kimi API key id `{}`",
                        entry.id
                    )));
                }
                Ok(ApiKeyConfig {
                    id: entry.id,
                    value: SecretString::new(entry.value.into_boxed_str()),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let mut seen = HashSet::new();
        let deepseek_api_keys = persisted
            .deepseek
            .api_keys
            .into_iter()
            .map(|entry| {
                if entry.id.trim().is_empty() {
                    return Err(ConfigError::InvalidConfig(
                        "deepseek.api_keys entries require a non-empty `id`".to_string(),
                    ));
                }
                if entry.value.trim().is_empty() {
                    return Err(ConfigError::InvalidConfig(format!(
                        "deepseek.api_keys entry `{}` requires a non-empty `value`",
                        entry.id
                    )));
                }
                if !seen.insert(entry.id.clone()) {
                    return Err(ConfigError::InvalidConfig(format!(
                        "duplicate deepseek API key id `{}`",
                        entry.id
                    )));
                }
                Ok(ApiKeyConfig {
                    id: entry.id,
                    value: SecretString::new(entry.value.into_boxed_str()),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let protocol_version = match env_override("ALBITE_PROTOCOL_VERSION") {
            Some(value) => parse_protocol_version(&value)?,
            None => persisted.server.protocol_version,
        };
        let base_url = env_override("ALBITE_XAI_BASE_URL").unwrap_or(persisted.xai.base_url);
        let proxy_url = env_override("ALBITE_XAI_PROXY_URL").or(persisted.xai.proxy_url);
        let search_model =
            env_override("ALBITE_XAI_SEARCH_MODEL").unwrap_or(persisted.xai.search_model);
        let writing_model =
            env_override("ALBITE_XAI_WRITING_MODEL").unwrap_or(persisted.xai.writing_model);
        let kimi_base_url = env_override("ALBITE_KIMI_BASE_URL").unwrap_or(persisted.kimi.base_url);
        let kimi_proxy_url = env_override("ALBITE_KIMI_PROXY_URL").or(persisted.kimi.proxy_url);
        let kimi_writing_model =
            env_override("ALBITE_KIMI_WRITING_MODEL").unwrap_or(persisted.kimi.writing_model);
        let deepseek_base_url =
            env_override("ALBITE_DEEPSEEK_BASE_URL").unwrap_or(persisted.deepseek.base_url);
        let deepseek_proxy_url =
            env_override("ALBITE_DEEPSEEK_PROXY_URL").or(persisted.deepseek.proxy_url);
        let deepseek_writing_model = env_override("ALBITE_DEEPSEEK_WRITING_MODEL")
            .unwrap_or(persisted.deepseek.writing_model);

        if xai_api_keys.is_empty() {
            return Err(ConfigError::InvalidConfig(
                "at least one xAI API key must be configured".to_string(),
            ));
        }

        if base_url.trim().is_empty()
            || search_model.trim().is_empty()
            || writing_model.trim().is_empty()
        {
            return Err(ConfigError::InvalidConfig(
                "xAI base URL and model names must be non-empty".to_string(),
            ));
        }

        if !kimi_api_keys.is_empty()
            && (kimi_base_url.trim().is_empty() || kimi_writing_model.trim().is_empty())
        {
            return Err(ConfigError::InvalidConfig(
                "Kimi base URL and writing model must be non-empty".to_string(),
            ));
        }

        if !deepseek_api_keys.is_empty()
            && (deepseek_base_url.trim().is_empty() || deepseek_writing_model.trim().is_empty())
        {
            return Err(ConfigError::InvalidConfig(
                "DeepSeek base URL and writing model must be non-empty".to_string(),
            ));
        }

        Ok(Self {
            server: ServerSettings {
                name: env_override("ALBITE_SERVER_NAME").unwrap_or(persisted.server.name),
                version: env_override("ALBITE_SERVER_VERSION").unwrap_or(persisted.server.version),
                protocol_version,
            },
            request_timeout: Duration::from_secs(request_timeout_secs),
            max_concurrent_calls,
            key_cooldown: Duration::from_secs(key_cooldown_secs),
            xai: XaiConfig {
                base_url,
                proxy_url,
                search_model,
                writing_model,
                api_keys: xai_api_keys,
            },
            kimi: KimiConfig {
                base_url: kimi_base_url,
                proxy_url: kimi_proxy_url,
                writing_model: kimi_writing_model,
                api_keys: kimi_api_keys,
            },
            deepseek: DeepSeekConfig {
                base_url: deepseek_base_url,
                proxy_url: deepseek_proxy_url,
                writing_model: deepseek_writing_model,
                api_keys: deepseek_api_keys,
            },
            store,
        })
    }

    pub fn key_removal_callback(&self) -> KeyRemovalCallback {
        self.store.removal_callback()
    }

    pub fn test_defaults(config_path: PathBuf) -> Self {
        Self {
            server: ServerSettings {
                name: "Albite".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                protocol_version: ProtocolVersion::V_2025_11_25,
            },
            request_timeout: Duration::from_secs(default_request_timeout_secs()),
            max_concurrent_calls: default_max_concurrent_calls(),
            key_cooldown: Duration::from_secs(default_key_cooldown_secs()),
            xai: XaiConfig {
                base_url: "http://127.0.0.1:1/v1".to_string(),
                proxy_url: None,
                search_model: default_search_model(),
                writing_model: default_writing_model(),
                api_keys: vec![ApiKeyConfig {
                    id: "test".to_string(),
                    value: SecretString::new("test-key".to_string().into_boxed_str()),
                }],
            },
            kimi: KimiConfig {
                base_url: "http://127.0.0.1:1/v1".to_string(),
                proxy_url: None,
                writing_model: default_kimi_writing_model(),
                api_keys: vec![ApiKeyConfig {
                    id: "kimi-test".to_string(),
                    value: SecretString::new("kimi-test-key".to_string().into_boxed_str()),
                }],
            },
            deepseek: DeepSeekConfig {
                base_url: "http://127.0.0.1:1/v1".to_string(),
                proxy_url: None,
                writing_model: default_deepseek_writing_model(),
                api_keys: vec![ApiKeyConfig {
                    id: "deepseek-test".to_string(),
                    value: SecretString::new("deepseek-test-key".to_string().into_boxed_str()),
                }],
            },
            store: Arc::new(ConfigStore::new(config_path)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedConfig {
    #[serde(default)]
    server: PersistedServerConfig,
    #[serde(default)]
    xai: PersistedXaiConfig,
    #[serde(default)]
    kimi: PersistedKimiConfig,
    #[serde(default)]
    deepseek: PersistedDeepSeekConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedServerConfig {
    #[serde(default = "default_server_name")]
    name: String,
    #[serde(default = "default_server_version")]
    version: String,
    #[serde(default = "default_protocol_version")]
    protocol_version: ProtocolVersion,
    #[serde(default = "default_request_timeout_secs")]
    request_timeout_secs: u64,
    #[serde(default = "default_max_concurrent_calls")]
    max_concurrent_calls: usize,
    #[serde(default = "default_key_cooldown_secs")]
    key_cooldown_secs: u64,
}

impl Default for PersistedServerConfig {
    fn default() -> Self {
        Self {
            name: default_server_name(),
            version: default_server_version(),
            protocol_version: default_protocol_version(),
            request_timeout_secs: default_request_timeout_secs(),
            max_concurrent_calls: default_max_concurrent_calls(),
            key_cooldown_secs: default_key_cooldown_secs(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedXaiConfig {
    #[serde(default = "default_base_url")]
    base_url: String,
    #[serde(default)]
    proxy_url: Option<String>,
    #[serde(default = "default_search_model")]
    search_model: String,
    #[serde(default = "default_writing_model")]
    writing_model: String,
    #[serde(default)]
    api_keys: Vec<PersistedApiKey>,
}

impl Default for PersistedXaiConfig {
    fn default() -> Self {
        Self {
            base_url: default_base_url(),
            proxy_url: None,
            search_model: default_search_model(),
            writing_model: default_writing_model(),
            api_keys: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedKimiConfig {
    #[serde(default = "default_kimi_base_url")]
    base_url: String,
    #[serde(default)]
    proxy_url: Option<String>,
    #[serde(default = "default_kimi_writing_model")]
    writing_model: String,
    #[serde(default)]
    api_keys: Vec<PersistedApiKey>,
}

impl Default for PersistedKimiConfig {
    fn default() -> Self {
        Self {
            base_url: default_kimi_base_url(),
            proxy_url: None,
            writing_model: default_kimi_writing_model(),
            api_keys: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedDeepSeekConfig {
    #[serde(default = "default_deepseek_base_url")]
    base_url: String,
    #[serde(default)]
    proxy_url: Option<String>,
    #[serde(default = "default_deepseek_writing_model")]
    writing_model: String,
    #[serde(default)]
    api_keys: Vec<PersistedApiKey>,
}

impl Default for PersistedDeepSeekConfig {
    fn default() -> Self {
        Self {
            base_url: default_deepseek_base_url(),
            proxy_url: None,
            writing_model: default_deepseek_writing_model(),
            api_keys: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedApiKey {
    id: String,
    value: String,
}

fn env_override(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn parse_env_u64(name: &str) -> Result<Option<u64>, ConfigError> {
    match env::var(name) {
        Ok(value) => value
            .parse::<u64>()
            .map(Some)
            .map_err(|_| ConfigError::InvalidConfig(format!("`{name}` must be an integer"))),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(ConfigError::InvalidConfig(format!(
            "`{name}` contains non-unicode data"
        ))),
    }
}

fn parse_env_usize(name: &str) -> Result<Option<usize>, ConfigError> {
    match env::var(name) {
        Ok(value) => value
            .parse::<usize>()
            .map(Some)
            .map_err(|_| ConfigError::InvalidConfig(format!("`{name}` must be an integer"))),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(ConfigError::InvalidConfig(format!(
            "`{name}` contains non-unicode data"
        ))),
    }
}

fn parse_protocol_version(value: &str) -> Result<ProtocolVersion, ConfigError> {
    match value.trim() {
        "2025-11-25" => Ok(ProtocolVersion::V_2025_11_25),
        "2025-06-18" => Ok(ProtocolVersion::V_2025_06_18),
        "2025-03-26" => Ok(ProtocolVersion::V_2025_03_26),
        "2024-11-05" => Ok(ProtocolVersion::V_2024_11_05),
        other => Err(ConfigError::InvalidConfig(format!(
            "unsupported protocol version `{other}`"
        ))),
    }
}

fn default_config_path() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".albite")
        .join("albite.toml")
}

fn default_server_name() -> String {
    "Albite".to_string()
}

fn default_server_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn default_protocol_version() -> ProtocolVersion {
    ProtocolVersion::V_2025_11_25
}

fn default_kimi_base_url() -> String {
    "https://api.kimi.com/coding/v1".to_string()
}

fn default_kimi_writing_model() -> String {
    "kimi-for-coding".to_string()
}

fn default_deepseek_base_url() -> String {
    "https://api.deepseek.com".to_string()
}

fn default_deepseek_writing_model() -> String {
    "deepseek-v4-pro".to_string()
}

fn default_base_url() -> String {
    "https://api.x.ai/v1".to_string()
}

fn default_search_model() -> String {
    "grok-4-latest".to_string()
}

fn default_writing_model() -> String {
    "grok-4-latest".to_string()
}

fn default_request_timeout_secs() -> u64 {
    30
}

fn default_max_concurrent_calls() -> usize {
    4
}

fn default_key_cooldown_secs() -> u64 {
    30
}
