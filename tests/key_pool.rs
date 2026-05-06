use std::{collections::HashSet, fs, sync::Arc, time::Duration};

use albite::{
    config, error,
    providers::credentials::key_pool::{KeyPool, KeyRecord, KeyRemovalCallback},
};
use secrecy::SecretString;
use tempfile::tempdir;

#[test]
fn temporary_failures_only_cool_keys() {
    let pool = KeyPool::new(
        "xai",
        vec![key("primary", "key-1"), key("secondary", "key-2")],
        Duration::from_secs(60),
        noop_callback(),
    )
    .unwrap();

    let first = pool.acquire(&HashSet::new()).unwrap();
    assert_eq!(first.id, "primary");
    pool.mark_temporary_failure(&first.id);

    let second = pool.acquire(&HashSet::new()).unwrap();
    assert_eq!(second.id, "secondary");
    assert_eq!(
        pool.active_ids(),
        vec!["primary".to_string(), "secondary".to_string()]
    );
}

#[test]
fn all_cooling_keys_are_treated_as_unavailable() {
    let pool = KeyPool::new(
        "xai",
        vec![key("primary", "key-1"), key("secondary", "key-2")],
        Duration::from_secs(60),
        noop_callback(),
    )
    .unwrap();

    let first = pool.acquire(&HashSet::new()).unwrap();
    pool.mark_temporary_failure(&first.id);
    let second = pool.acquire(&HashSet::new()).unwrap();
    pool.mark_temporary_failure(&second.id);

    let result = pool.acquire(&HashSet::new());
    assert!(matches!(
        result,
        Err(error::ProviderError::NoHealthyCredentials)
    ));
}

#[test]
fn failed_persistence_restores_removed_key() {
    let pool = KeyPool::new(
        "xai",
        vec![key("primary", "key-1")],
        Duration::from_secs(30),
        Arc::new(|_, _| Err(error::ConfigError::InvalidConfig("boom".to_string()))),
    )
    .unwrap();

    let error = pool.mark_permanent_failure("primary").unwrap_err();
    assert!(matches!(error, error::ProviderError::Configuration(_)));
    assert_eq!(pool.active_ids(), vec!["primary".to_string()]);
}

#[test]
fn permanent_failures_remove_xai_keys_and_rewrite_config_atomically() {
    let directory = tempdir().unwrap();
    let config_path = directory.path().join("albite.toml");
    fs::write(
        &config_path,
        r#"[xai]
base_url = "https://api.x.ai/v1"
search_model = "grok-search"
writing_model = "grok-write"

[[xai.api_keys]]
id = "primary"
value = "key-1"

[[xai.api_keys]]
id = "secondary"
value = "key-2"
"#,
    )
    .unwrap();

    let store = config::ConfigStore::new(config_path.clone());
    let pool = KeyPool::new(
        "xai",
        vec![key("primary", "key-1"), key("secondary", "key-2")],
        Duration::from_secs(30),
        store.removal_callback(),
    )
    .unwrap();

    pool.mark_permanent_failure("primary").unwrap();

    let updated = fs::read_to_string(&config_path).unwrap();
    assert!(!updated.contains("id = \"primary\""));
    assert!(updated.contains("id = \"secondary\""));
    assert_eq!(pool.active_ids(), vec!["secondary".to_string()]);
    assert!(toml::from_str::<toml::Value>(&updated).is_ok());
}

#[test]
fn permanent_failures_remove_deepseek_keys_and_rewrite_config_atomically() {
    let directory = tempdir().unwrap();
    let config_path = directory.path().join("albite.toml");
    fs::write(
        &config_path,
        r#"[deepseek]
base_url = "https://api.deepseek.com"
writing_model = "deepseek-v4-pro"

[[deepseek.api_keys]]
id = "primary"
value = "key-1"

[[deepseek.api_keys]]
id = "secondary"
value = "key-2"
"#,
    )
    .unwrap();

    let store = config::ConfigStore::new(config_path.clone());
    let pool = KeyPool::new(
        "deepseek",
        vec![key("primary", "key-1"), key("secondary", "key-2")],
        Duration::from_secs(30),
        store.removal_callback(),
    )
    .unwrap();

    pool.mark_permanent_failure("primary").unwrap();

    let updated = fs::read_to_string(&config_path).unwrap();
    assert!(!updated.contains("id = \"primary\""));
    assert!(updated.contains("id = \"secondary\""));
    assert_eq!(pool.active_ids(), vec!["secondary".to_string()]);
    assert!(toml::from_str::<toml::Value>(&updated).is_ok());
}

#[test]
fn permanent_failures_remove_kimi_keys_and_rewrite_config_atomically() {
    let directory = tempdir().unwrap();
    let config_path = directory.path().join("albite.toml");
    fs::write(
        &config_path,
        r#"[kimi]
base_url = "https://api.kimi.com/coding/v1"
writing_model = "kimi-for-coding"

[[kimi.api_keys]]
id = "primary"
value = "key-1"

[[kimi.api_keys]]
id = "secondary"
value = "key-2"
"#,
    )
    .unwrap();

    let store = config::ConfigStore::new(config_path.clone());
    let pool = KeyPool::new(
        "kimi",
        vec![key("primary", "key-1"), key("secondary", "key-2")],
        Duration::from_secs(30),
        store.removal_callback(),
    )
    .unwrap();

    pool.mark_permanent_failure("primary").unwrap();

    let updated = fs::read_to_string(&config_path).unwrap();
    assert!(!updated.contains("id = \"primary\""));
    assert!(updated.contains("id = \"secondary\""));
    assert_eq!(pool.active_ids(), vec!["secondary".to_string()]);
    assert!(toml::from_str::<toml::Value>(&updated).is_ok());
}

fn key(id: &str, value: &str) -> KeyRecord {
    KeyRecord {
        id: id.to_string(),
        value: SecretString::new(value.to_string().into_boxed_str()),
    }
}

fn noop_callback() -> KeyRemovalCallback {
    Arc::new(|_, _| Ok::<(), error::ConfigError>(()))
}
