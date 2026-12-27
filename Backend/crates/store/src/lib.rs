//! OS keychain vault for API keys and secrets.
//! Nothing is ever written to disk in plain text.

use anyhow::{Context, Result};
use keyring::Entry;

const SERVICE: &str = "taricha";
/// Before the app was called Taricha.
const FIRST_SERVICE: &str = "universal-creation-studio";

#[derive(Default)]
pub struct Vault;

impl Vault {
    pub fn new() -> Self {
        Self
    }

    /// Store an API key for a provider. Returns an error if the keychain is locked.
    pub fn set_key(&self, provider: &str, key: &str) -> Result<()> {
        Entry::new(SERVICE, provider)?
            .set_password(key)
            .with_context(|| format!("failed to store key for provider {provider}"))?;
        Ok(())
    }

    /// Retrieve an API key for a provider. Returns Err if no key is stored.
    pub fn get_key(&self, provider: &str) -> Result<String> {
        if let Ok(key) = Entry::new(SERVICE, provider)?.get_password() {
            return Ok(key);
        }
        let first = Entry::new(FIRST_SERVICE, provider)?;
        let key = first.get_password().with_context(|| format!("no key stored for provider {provider}"))?;
        // Only when it is in its new place does the old one go.
        if self.set_key(provider, &key).is_ok() {
            let _ = first.delete_credential();
        }
        Ok(key)
    }

    /// Remove a stored key (logout / revoke).
    pub fn delete_key(&self, provider: &str) -> Result<()> {
        let first = Entry::new(FIRST_SERVICE, provider)?.delete_credential();
        Entry::new(SERVICE, provider)?
            .delete_credential()
            .or(first)
            .with_context(|| format!("failed to delete key for provider {provider}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a system keychain, which WSL and CI machines lack"]
    fn round_trip_key() {
        let vault = Vault::new();
        vault.set_key("test-provider", "sk-test-123").unwrap();
        let got = vault.get_key("test-provider").unwrap();
        assert_eq!(got, "sk-test-123");
        vault.delete_key("test-provider").unwrap();
        assert!(vault.get_key("test-provider").is_err());
    }
}
