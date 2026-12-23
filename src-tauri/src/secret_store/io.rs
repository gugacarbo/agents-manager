//! The keyring as the provider accounts use it, replaceable in tests.

/// Entries of one application, addressed by account key.
pub(crate) trait SecretIo: Send + Sync {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String>;
    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String>;
    fn remove(&self, key: &str) -> Result<(), String>;

    /// Like [`SecretIo::lookup_optional`], failing when the entry is missing.
    fn lookup(&self, key: &str) -> Result<String, String> {
        self.lookup_optional(key)?.ok_or_else(|| {
            "System keyring does not contain this key. Add the account again.".to_owned()
        })
    }
}

/// The system keyring, under the named application.
pub(crate) struct Keyring(pub(crate) &'static str);

impl SecretIo for Keyring {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        super::lookup_optional(self.0, key)
    }

    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String> {
        super::store(self.0, key, label, secret)
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        super::remove(self.0, key)
    }
}
