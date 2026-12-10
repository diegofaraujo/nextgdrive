use std::path::{Path, PathBuf};

use nextgdrive_domain::SyncMode;

use crate::ports::{
    AccountRepository, Authenticator, CredentialStore, DriveAccountInfo, DriveService,
    LocalFileSystem, SettingsRepository,
};
use crate::{AppError, TokenProvider};

/// A linked account.
#[derive(Debug)]
pub struct AddedAccount {
    pub info: DriveAccountInfo,
    /// How its files are on this computer.
    pub mode: SyncMode,
    /// Its folder, which shows the whole Drive once mounted if streamed.
    pub folder: PathBuf,
}

/// Links a Google account, in two steps so front-ends can show the sign-in
/// URL: [`start`](Self::start), then [`finish`](Self::finish).
///
/// New accounts stream their whole Drive. Adding an account that is already
/// linked refreshes its stored details and credentials, and keeps its mode.
pub struct AddAccount<'a, A, C, D, R, S, F> {
    tokens: &'a TokenProvider<A, C>,
    drive: &'a D,
    accounts: &'a R,
    settings: &'a S,
    fs: &'a F,
}

impl<'a, A, C, D, R, S, F> AddAccount<'a, A, C, D, R, S, F>
where
    A: Authenticator,
    C: CredentialStore,
    D: DriveService,
    R: AccountRepository,
    S: SettingsRepository,
    F: LocalFileSystem,
{
    pub fn new(
        tokens: &'a TokenProvider<A, C>,
        drive: &'a D,
        accounts: &'a R,
        settings: &'a S,
        fs: &'a F,
    ) -> Self {
        Self {
            tokens,
            drive,
            accounts,
            settings,
            fs,
        }
    }

    /// The user must then open [`url`](crate::ports::PendingAuthorization::url) to sign in.
    pub async fn start(&self) -> Result<A::Pending, AppError> {
        self.tokens.auth().start().await.map_err(AppError::Auth)
    }

    /// Waits for the user to sign in, then stores the account and its credentials.
    pub async fn finish(&self, pending: A::Pending) -> Result<AddedAccount, AppError> {
        let tokens = self
            .tokens
            .auth()
            .finish(pending)
            .await
            .map_err(AppError::Auth)?;
        let info = self
            .drive
            .account_info(&tokens.access)
            .await
            .map_err(AppError::Drive)?;
        self.tokens
            .credentials()
            .store(&info.account.id, &tokens.refresh)
            .await
            .map_err(AppError::Credentials)?;
        self.tokens.forget(&info.account);
        let linked = self
            .accounts
            .list()
            .map_err(AppError::Storage)?
            .iter()
            .any(|a| a.id == info.account.id);
        let mut settings = self.settings.load().map_err(AppError::Storage)?;
        let folder = settings.account_dir(&info.account);
        // A folder left from an earlier link stays mirrored: a mount would
        // hide what is in it (and refuses a folder that is not empty).
        if !linked && self.is_empty_or_missing(&folder) {
            settings.set_mode(&info.account.id, SyncMode::Stream);
            self.settings.save(&settings).map_err(AppError::Storage)?;
        }
        self.accounts
            .save(&info.account)
            .map_err(AppError::Storage)?;
        let mode = settings.mode(&info.account.id);
        Ok(AddedAccount { info, mode, folder })
    }

    /// Unreadable counts as not empty.
    fn is_empty_or_missing(&self, dir: &Path) -> bool {
        match self.fs.metadata(dir) {
            Ok(None) => true,
            Ok(Some(_)) => self
                .fs
                .list_dir(dir)
                .is_ok_and(|entries| entries.is_empty()),
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{PendingAuthorization, RefreshToken};
    use crate::use_cases::fakes::{
        FakeAuth, FakeDrive, FakeFileSystem, InMemoryAccounts, InMemoryCredentials,
        InMemorySettings, account,
    };

    struct World {
        tokens: TokenProvider<FakeAuth, InMemoryCredentials>,
        drive: FakeDrive,
        accounts: InMemoryAccounts,
        settings: InMemorySettings,
        fs: FakeFileSystem,
    }

    fn world() -> World {
        World {
            tokens: TokenProvider::new(FakeAuth::default(), InMemoryCredentials::default()),
            drive: FakeDrive::new(account("1", "ana@x.com")),
            accounts: InMemoryAccounts::default(),
            settings: InMemorySettings::default(),
            fs: FakeFileSystem::default(),
        }
    }

    impl World {
        async fn add(&self) -> AddedAccount {
            let add = AddAccount::new(
                &self.tokens,
                &self.drive,
                &self.accounts,
                &self.settings,
                &self.fs,
            );
            let pending = add.start().await.unwrap();
            assert_eq!(pending.url(), FakeAuth::URL);
            add.finish(pending).await.unwrap()
        }

        fn mode(&self) -> SyncMode {
            self.settings
                .load()
                .unwrap()
                .mode(&nextgdrive_domain::AccountId::new("1"))
        }
    }

    #[tokio::test]
    async fn links_account_after_sign_in() {
        let w = world();

        let added = w.add().await;

        assert_eq!(added.info.account, account("1", "ana@x.com"));
        assert_eq!(w.accounts.list().unwrap(), [account("1", "ana@x.com")]);
        assert_eq!(
            w.tokens.credentials().token("1"),
            Some(RefreshToken::new(FakeAuth::REFRESH_TOKEN))
        );
    }

    #[tokio::test]
    async fn new_accounts_stream_their_whole_drive() {
        let w = world();

        let added = w.add().await;

        assert_eq!(added.mode, SyncMode::Stream);
        assert_eq!(w.mode(), SyncMode::Stream);
        assert_eq!(
            added.folder,
            std::path::Path::new("/home/ana/GoogleDrive/ana@x.com")
        );
    }

    #[tokio::test]
    async fn adding_a_linked_account_again_keeps_its_mode() {
        let w = world();
        w.accounts.save(&account("1", "ana@x.com")).unwrap();

        assert_eq!(w.add().await.mode, SyncMode::Mirror);
        assert_eq!(w.mode(), SyncMode::Mirror);
    }

    #[tokio::test]
    async fn a_folder_left_from_an_earlier_link_stays_mirrored() {
        let w = world();
        w.fs.write_local("/home/ana/GoogleDrive/ana@x.com/My Drive/notes.txt", "kept");

        assert_eq!(w.add().await.mode, SyncMode::Mirror);
        assert_eq!(w.mode(), SyncMode::Mirror);
    }
}
