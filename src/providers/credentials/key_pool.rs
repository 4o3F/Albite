use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use secrecy::SecretString;

use crate::error::{ConfigError, ProviderError};

pub type KeyRemovalCallback = Arc<dyn Fn(&str, &str) -> Result<(), ConfigError> + Send + Sync>;

#[derive(Clone)]
pub struct KeyRecord {
    pub id: String,
    pub value: SecretString,
}

#[derive(Clone)]
pub struct KeyLease {
    pub id: String,
    pub value: SecretString,
}

pub struct KeyPool {
    provider: String,
    state: Mutex<KeyPoolState>,
    base_cooldown: Duration,
    removal_callback: KeyRemovalCallback,
}

struct KeyPoolState {
    next_index: usize,
    entries: Vec<KeyState>,
}

struct KeyState {
    id: String,
    value: SecretString,
    cooldown_until: Option<Instant>,
    consecutive_failures: u32,
    permanently_removed: bool,
}

impl KeyPool {
    pub fn new(
        provider: impl Into<String>,
        keys: Vec<KeyRecord>,
        base_cooldown: Duration,
        removal_callback: KeyRemovalCallback,
    ) -> Result<Self, ConfigError> {
        if keys.is_empty() {
            return Err(ConfigError::InvalidConfig(
                "at least one API key must be configured".to_string(),
            ));
        }

        Ok(Self {
            provider: provider.into(),
            state: Mutex::new(KeyPoolState {
                next_index: 0,
                entries: keys
                    .into_iter()
                    .map(|key| KeyState {
                        id: key.id,
                        value: key.value,
                        cooldown_until: None,
                        consecutive_failures: 0,
                        permanently_removed: false,
                    })
                    .collect(),
            }),
            base_cooldown,
            removal_callback,
        })
    }

    pub fn active_count(&self) -> usize {
        let state = self.state.lock().expect("key pool lock poisoned");
        state
            .entries
            .iter()
            .filter(|entry| !entry.permanently_removed)
            .count()
    }

    pub fn active_ids(&self) -> Vec<String> {
        let state = self.state.lock().expect("key pool lock poisoned");
        state
            .entries
            .iter()
            .filter(|entry| !entry.permanently_removed)
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub fn acquire(&self, excluded: &HashSet<String>) -> Result<KeyLease, ProviderError> {
        let now = Instant::now();
        let mut state = self.state.lock().expect("key pool lock poisoned");
        let len = state.entries.len();

        for offset in 0..len {
            let index = (state.next_index + offset) % len;
            let entry = &state.entries[index];
            if entry.permanently_removed || excluded.contains(&entry.id) {
                continue;
            }

            let cooling = entry
                .cooldown_until
                .map(|until| until > now)
                .unwrap_or(false);
            if cooling {
                continue;
            }

            let lease = KeyLease {
                id: entry.id.clone(),
                value: entry.value.clone(),
            };
            state.next_index = (index + 1) % len;
            return Ok(lease);
        }

        Err(ProviderError::NoHealthyCredentials)
    }

    pub fn mark_success(&self, key_id: &str) {
        if let Some(entry) = self
            .state
            .lock()
            .expect("key pool lock poisoned")
            .entries
            .iter_mut()
            .find(|entry| entry.id == key_id && !entry.permanently_removed)
        {
            entry.cooldown_until = None;
            entry.consecutive_failures = 0;
        }
    }

    pub fn mark_temporary_failure(&self, key_id: &str) {
        if let Some(entry) = self
            .state
            .lock()
            .expect("key pool lock poisoned")
            .entries
            .iter_mut()
            .find(|entry| entry.id == key_id && !entry.permanently_removed)
        {
            entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
            let backoff = cooldown_backoff(self.base_cooldown, entry.consecutive_failures);
            entry.cooldown_until = Some(Instant::now() + backoff);
        }
    }

    pub fn mark_permanent_failure(&self, key_id: &str) -> Result<(), ProviderError> {
        let removed = {
            let mut state = self.state.lock().expect("key pool lock poisoned");
            if let Some(entry) = state
                .entries
                .iter_mut()
                .find(|entry| entry.id == key_id && !entry.permanently_removed)
            {
                entry.permanently_removed = true;
                true
            } else {
                false
            }
        };

        if removed && let Err(error) = (self.removal_callback)(&self.provider, key_id) {
            if let Some(entry) = self
                .state
                .lock()
                .expect("key pool lock poisoned")
                .entries
                .iter_mut()
                .find(|entry| entry.id == key_id && entry.permanently_removed)
            {
                entry.permanently_removed = false;
            }
            return Err(ProviderError::Configuration(error.to_string()));
        }

        Ok(())
    }
}

fn cooldown_backoff(base_cooldown: Duration, consecutive_failures: u32) -> Duration {
    let exponent = consecutive_failures.saturating_sub(1).min(5);
    let multiplier = 1u128 << exponent;
    let base_ms = base_cooldown.as_millis().max(1);
    let total_ms = base_ms.saturating_mul(multiplier);
    Duration::from_millis(total_ms.min(u64::MAX as u128) as u64)
}
