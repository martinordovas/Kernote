//! Storage abstraction for the bearer session token.
//!
//! Desktop builds use the freedesktop Secret Service through `keyring`, with a
//! permission-restricted fallback file for environments without a keyring
//! daemon (for example minimal test/CI sessions).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::error::CoreError;

pub trait TokenStore: Send + Sync {
    fn get(&self) -> Option<String>;
    fn set(&self, token: &str) -> Result<(), CoreError>;
    fn clear(&self);
}

#[derive(Default)]
pub struct MemoryTokenStore {
    token: Mutex<Option<String>>,
}

impl MemoryTokenStore {
    pub fn new(token: Option<String>) -> Self {
        Self {
            token: Mutex::new(token),
        }
    }
}

impl TokenStore for MemoryTokenStore {
    fn get(&self) -> Option<String> {
        self.token.lock().ok().and_then(|guard| guard.clone())
    }

    fn set(&self, token: &str) -> Result<(), CoreError> {
        *self
            .token
            .lock()
            .map_err(|error| CoreError::Storage(error.to_string()))? = Some(token.to_owned());
        Ok(())
    }

    fn clear(&self) {
        if let Ok(mut guard) = self.token.lock() {
            *guard = None;
        }
    }
}

pub struct KeyringTokenStore {
    service: String,
    account: String,
    fallback_path: PathBuf,
}

impl KeyringTokenStore {
    pub fn new(fallback_path: &Path) -> Self {
        Self {
            service: "org.kernote.Kernote".into(),
            account: "auth-token".into(),
            fallback_path: fallback_path.to_owned(),
        }
    }

    fn entry(&self) -> Result<keyring::Entry, keyring::Error> {
        keyring::Entry::new(&self.service, &self.account)
    }

    fn read_fallback(&self) -> Option<String> {
        std::fs::read_to_string(&self.fallback_path)
            .ok()
            .map(|token| token.trim().to_owned())
            .filter(|token| !token.is_empty())
    }

    fn write_fallback(&self, token: &str) {
        if let Some(parent) = self.fallback_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&self.fallback_path, token);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                &self.fallback_path,
                std::fs::Permissions::from_mode(0o600),
            );
        }
    }

    fn remove_fallback(&self) {
        let _ = std::fs::remove_file(&self.fallback_path);
    }
}

impl TokenStore for KeyringTokenStore {
    fn get(&self) -> Option<String> {
        if let Ok(entry) = self.entry() {
            if let Ok(token) = entry.get_password() {
                if !token.is_empty() {
                    return Some(token);
                }
            }
        }
        self.read_fallback()
    }

    fn set(&self, token: &str) -> Result<(), CoreError> {
        if let Ok(entry) = self.entry() {
            if entry.set_password(token).is_ok() {
                self.remove_fallback();
                return Ok(());
            }
        }
        tracing::warn!("Secret Service unavailable; storing session token in fallback file");
        self.write_fallback(token);
        Ok(())
    }

    fn clear(&self) {
        if let Ok(entry) = self.entry() {
            let _ = entry.delete_credential();
        }
        self.remove_fallback();
    }
}
