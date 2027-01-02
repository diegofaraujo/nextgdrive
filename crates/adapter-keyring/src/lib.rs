//! Credential storage in the system keyring, through the Secret Service API
//! (GNOME Keyring, KWallet) or the secret portal inside Flatpak.

use nextgdrive_application::ports::{CredentialStore, PortError, RefreshToken};
use nextgdrive_domain::AccountId;

const APPLICATION: &str = "io.github.diegofaraujo.NextGDrive";

pub struct KeyringCredentialStore {
    keyring: oo7::Keyring,
}

impl KeyringCredentialStore {
    /// Connects to the keyring, asking the user to unlock it if needed.
    ///
    /// Inside Flatpak the tokens are in a file encrypted with a secret the
    /// system's keyring keeps for the app, which changes if that keyring is
    /// lost (the system was reinstalled, the home folder kept). `unchecked`:
    /// what the old secret encrypted then counts as missing, so the user is
    /// asked to sign in again, instead of nothing opening at all. It stays in
    /// the file, readable again if the old secret comes back.
    pub async fn new() -> Result<Self, PortError> {
        let keyring = oo7::Keyring::new_unchecked()
            .await
            .map_err(PortError::new)?;
        keyring.unlock().await.map_err(PortError::new)?;
        Ok(Self { keyring })
    }
}

fn attributes(account: &AccountId) -> [(&'static str, &str); 2] {
    [
        ("application", APPLICATION),
        ("account-id", account.as_str()),
    ]
}

impl CredentialStore for KeyringCredentialStore {
    async fn store(&self, account: &AccountId, token: &RefreshToken) -> Result<(), PortError> {
        // The label is what users see in password managers such as Seahorse.
        let label = format!("Next GDrive ({account})");
        self.keyring
            .create_item(&label, &attributes(account), token.secret(), true)
            .await
            .map_err(PortError::new)
    }

    async fn load(&self, account: &AccountId) -> Result<Option<RefreshToken>, PortError> {
        let items = self
            .keyring
            .search_items(&attributes(account))
            .await
            .map_err(PortError::new)?;
        let Some(item) = items.first() else {
            return Ok(None);
        };
        let secret = item.secret().await.map_err(PortError::new)?;
        let token = std::str::from_utf8(secret.as_bytes()).map_err(PortError::new)?;
        Ok(Some(RefreshToken::new(token)))
    }

    async fn delete(&self, account: &AccountId) -> Result<(), PortError> {
        self.keyring
            .delete(&attributes(account))
            .await
            .map_err(PortError::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The store as inside Flatpak, where `secret` comes from the portal.
    async fn in_file(path: &std::path::Path, secret: u8) -> KeyringCredentialStore {
        let secret = oo7::Secret::blob([secret; 64]);
        let keyring = oo7::Keyring::sandboxed_with_path_unchecked(path, secret)
            .await
            .unwrap();
        keyring.unlock().await.unwrap();
        KeyringCredentialStore { keyring }
    }

    #[tokio::test]
    async fn tokens_of_a_lost_secret_are_missing_and_can_be_stored_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("default.keyring");
        let (ana, bob) = (AccountId::new("ana"), AccountId::new("bob"));
        let token = |t: &str| Some(RefreshToken::new(t));
        let before = in_file(&path, 1).await;
        before.store(&ana, &RefreshToken::new("old")).await.unwrap();
        before.store(&bob, &RefreshToken::new("bob")).await.unwrap();

        let after = in_file(&path, 2).await;
        assert_eq!(after.load(&ana).await.unwrap(), None);
        after.store(&ana, &RefreshToken::new("new")).await.unwrap();
        after.delete(&bob).await.unwrap();

        // Also once restarted, with tokens of both secrets in the file.
        let after = in_file(&path, 2).await;
        assert_eq!(after.load(&ana).await.unwrap(), token("new"));
        // Nothing was lost for the old secret.
        let before = in_file(&path, 1).await;
        assert_eq!(before.load(&ana).await.unwrap(), token("old"));
        assert_eq!(before.load(&bob).await.unwrap(), token("bob"));
    }

    /// Uses the real keyring of the current session.
    #[tokio::test]
    #[ignore = "needs a running Secret Service; run with --ignored"]
    async fn stores_loads_and_deletes_token() {
        let store = KeyringCredentialStore::new().await.unwrap();
        let account = AccountId::new(format!("test-{}", std::process::id()));

        store
            .store(&account, &RefreshToken::new("first"))
            .await
            .unwrap();
        store
            .store(&account, &RefreshToken::new("second"))
            .await
            .unwrap();
        assert_eq!(
            store.load(&account).await.unwrap(),
            Some(RefreshToken::new("second"))
        );

        store.delete(&account).await.unwrap();
        assert_eq!(store.load(&account).await.unwrap(), None);
        store.delete(&account).await.unwrap();
    }
}
