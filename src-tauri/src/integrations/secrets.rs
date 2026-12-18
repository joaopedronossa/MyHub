use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};

pub const TURSO_AUTH_TOKEN: &str = "turso.auth_token";
pub const GOOGLE_SECRET: &str = "google.client_secret";
pub const STEAM_API_KEY: &str = "steam.api_key";
pub const XBOX_API_KEY: &str = "xbox.api_key";

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
}

#[derive(Serialize, Deserialize)]
pub struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

pub struct KeyringStore;

fn entry(key: &str) -> Result<keyring::Entry> {
    keyring::Entry::new("com.myhub.app", key).map_err(|_| AppError::Keyring)
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        match entry(key)?.get_secret() {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| AppError::Keyring),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(AppError::Keyring),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        entry(key)?
            .set_secret(value.as_bytes())
            .map_err(|_| AppError::Keyring)
    }

    fn delete(&self, key: &str) -> Result<()> {
        match entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(AppError::Keyring),
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct MemorySecretStore(std::sync::Mutex<std::collections::HashMap<String, String>>);

#[cfg(test)]
impl SecretStore for MemorySecretStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}
