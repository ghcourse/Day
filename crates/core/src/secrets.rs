//! API keys and OAuth tokens live in the operating-system keychain
//! (macOS Keychain / Windows Credential Manager) — never in config files or
//! the database.

use crate::error::{Error, Result};

const SERVICE: &str = "co.northbeam.daybreak";

pub const PROVIDER_API_KEY: &str = "provider_api_key";
pub const GRAPH_REFRESH_TOKEN: &str = "graph_refresh_token";

pub fn set(name: &str, value: &str) -> Result<()> {
    let entry = keyring::Entry::new(SERVICE, name).map_err(|e| Error::Keychain(e.to_string()))?;
    if value.is_empty() {
        // Empty value means "forget it".
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(Error::Keychain(e.to_string())),
        }
    } else {
        entry.set_password(value).map_err(|e| Error::Keychain(e.to_string()))
    }
}

pub fn get(name: &str) -> Result<Option<String>> {
    let entry = keyring::Entry::new(SERVICE, name).map_err(|e| Error::Keychain(e.to_string()))?;
    match entry.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::Keychain(e.to_string())),
    }
}

pub fn delete(name: &str) -> Result<()> {
    set(name, "")
}
