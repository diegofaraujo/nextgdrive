//! Writing through the streaming tree.
//!
//! Rules, the same as two-way sync's:
//! - Written content goes to the staging area first and stays there until it
//!   is in Drive; a failed upload is retried later, also after a restart.
//! - If the file changed in Drive since editing began, the edit is uploaded
//!   as a conflict copy next to it instead of overwriting.
//! - Deleting trashes (or, for others' items, removes from My Drive).
//! - Editors' temporary files are never uploaded; renaming one over a file
//!   uploads its content as a new version of that file.
//! - A file open for writing stays staged, also once uploaded (on `fsync`, or
//!   in a pause between writes), until the last program writing to it closes
//!   it: the next write may come at any time.
//! - A file uploads once at a time, and so does each Drive file. What
//!   happens to it meanwhile (deleting, renaming, saving over it) is applied
//!   when that upload ends.

use std::time::{Instant, SystemTime};

use md5::{Digest, Md5};
use nextgdrive_domain::local_name::{conflict_copy_name, drive_name, is_ignored};
use nextgdrive_domain::{DriveItem, DriveItemId, ItemKind};

use super::{
    Content, Entry, Node, NodeId, Staging, StreamError, StreamState, StreamingDrive, content_of,
    version_of,
};
use crate::AppError;
use crate::ports::{
    AccessToken, Authenticator, BlockCache, BlockKey, CredentialStore, DriveService, FileReader,
    Lookup, PortError, SettingsRepository, StagedFile, StagedTarget, StagingArea, UploadTarget,
};

/// What uploading a staged file did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UploadOutcome {
    /// Name of the conflict copy created because the file had changed in Drive.
    pub conflict_copy: Option<String>,
}

/// What closing (or syncing) a file did.
#[derive(Debug)]
pub enum Flushed {
    /// Nothing to upload, or not yet (see `new_file_quiet`).
    Nothing,
    Uploaded {
        name: String,
        outcome: UploadOutcome,
    },
    /// Uploading failed: the edit is kept here and retried later.
    Postponed { name: String, error: AppError },
}

/// See `reserve`.
enum Reserved {
    New(DriveItemId),
    Arrived(DriveItem),
}

/// Reads a staged file for uploading.
struct StagedReader<'a, G> {
    staging: &'a G,
    key: String,
    offset: u64,
}

impl<G: StagingArea> FileReader for StagedReader<'_, G> {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, PortError> {
        let data = self.staging.read_at(&self.key, self.offset, buf.len())?;
        buf[..data.len()].copy_from_slice(&data);
        self.offset += data.len() as u64;
        Ok(data.len())
    }
}

/// A staged file's content as sent to Drive, not recorded yet.
struct Sent {
    token: AccessToken,
    item: DriveItem,
    /// Parent and name of the file the upload created, if it created one.
    created: Option<(DriveItemId, String)>,
    /// The original file, when the upload became a conflict copy of it.
    current: Option<DriveItem>,
}

/// Marks a staged file as uploading until dropped (see `claim_upload`).
struct UploadClaim<'a> {
    state: &'a StreamState,
    key: String,
}

impl Drop for UploadClaim<'_> {
    fn drop(&mut self) {
        // Not `table()`: a lock poisoned by a panic must not panic again here.
        if let Ok(mut table) = self.state.table.lock() {
            table.uploading.remove(&self.key);
        }
    }
}

impl<A, C, D, K, S, G> StreamingDrive<'_, A, C, D, K, S, G>
where
    A: Authenticator,
    C: CredentialStore,
    D: DriveService,
    K: BlockCache,
    S: SettingsRepository,
    G: StagingArea,
{
    /// Picks up files staged before a restart, so they are shown and uploaded.
    /// Returns how many are to be uploaded.
    pub fn recover(&self) -> Result<usize, AppError> {
        let mut files = Vec::new();
        for file in self.staging.list().map_err(AppError::Storage)? {
            if self.is_base(&file)? {
                self.staging.remove(&file.key).map_err(AppError::Storage)?;
            } else {
                files.push(file);
            }
        }
        let mut lens = Vec::with_capacity(files.len());
        for file in &files {
            lens.push(self.staging.len(&file.key).map_err(AppError::Storage)?);
        }
        let mut table = self.state.table();
        for (file, len) in files.iter().zip(lens) {
            if let StagedTarget::Existing { id, .. } = &file.target {
                table.staged_by_drive.insert(id.clone(), file.key.clone());
            }
            table.staged.insert(
                file.key.clone(),
                Staging {
                    file: file.clone(),
                    len,
                    // Not known to be in Drive: upload.
                    generation: 1,
                    uploaded: 0,
                    changed: Instant::now(),
                    retry_after: None,
                    saved: None,
                },
            );
        }
        table.invalidate_all();
        Ok(files.iter().filter(|f| f.is_uploaded()).count())
    }

    /// Whether a staged file holds just the version it was begun from: still
    /// open, but with everything uploaded, when the mount ended. Uploading it
    /// again could only make a conflict copy of old content.
    fn is_base(&self, file: &StagedFile) -> Result<bool, AppError> {
        let StagedTarget::Existing { base_version, .. } = &file.target else {
            return Ok(false);
        };
        Ok(self.staged_md5(&file.key)? == *base_version)
    }

    fn staged_md5(&self, key: &str) -> Result<String, AppError> {
        let mut hash = Md5::new();
        let mut offset = 0;
        loop {
            let data = self
                .staging
                .read_at(key, offset, 1 << 20)
                .map_err(AppError::Storage)?;
            if data.is_empty() {
                break;
            }
            hash.update(&data);
            offset += data.len() as u64;
        }
        Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }

    /// Uploads staged files with changes not in Drive yet: edits of existing
    /// files, and new files left unchanged for `new_file_quiet`. So do files
    /// still open for writing, not to upload every stage of a long write.
    /// Files whose last upload failed wait for `retry_backoff`.
    pub async fn upload_pending(&self) -> Vec<(String, Result<UploadOutcome, AppError>)> {
        let config = self.state.config;
        let keys: Vec<(String, String)> = {
            let table = self.state.table();
            table
                .staged
                .values()
                .filter(|s| s.dirty() && s.file.is_uploaded())
                .filter(|s| s.retry_after.is_none_or(|at| Instant::now() >= at))
                .filter(|s| {
                    let closed_edit = matches!(s.file.target, StagedTarget::Existing { .. })
                        && !table.is_open(&s.file.key);
                    closed_edit || s.changed.elapsed() >= config.new_file_quiet
                })
                .map(|s| (s.file.key.clone(), s.file.name.clone()))
                .collect()
        };
        let mut results = Vec::new();
        for (key, name) in keys {
            results.push((name, self.upload(&key).await));
        }
        results
    }

    /// Creates a file and opens it for writing, until [`release`](Self::release).
    pub async fn create(&self, dir: NodeId, name: &str) -> Result<Entry, StreamError> {
        if let Some(result) = self.create_local(dir, name) {
            if let Ok(entry) = &result {
                self.add_writer(entry.attr.id);
            }
            return result;
        }
        let parent = self.folder_of(dir)?;
        let file = StagedFile {
            key: self.new_key(),
            name: name.to_owned(),
            target: StagedTarget::New { parent },
            modified: SystemTime::now(),
            reserved: None,
        };
        self.staging.create(&file).map_err(AppError::Storage)?;
        let mut table = self.state.table();
        let id = table.node_for(dir, format!("staged:{}", file.key));
        table.nodes.insert(
            id,
            Node {
                content: Content::Staged(file.key.clone()),
                modified: file.modified,
            },
        );
        table.staged.insert(
            file.key.clone(),
            Staging {
                file,
                len: 0,
                // Even an empty new file is uploaded.
                generation: 1,
                uploaded: 0,
                changed: Instant::now(),
                retry_after: None,
                saved: None,
            },
        );
        *table.writers.entry(id).or_default() += 1;
        table.invalidate(dir);
        let attr = table.attr(id).expect("just added");
        Ok(Entry {
            name: name.to_owned(),
            attr,
        })
    }

    /// Opens a file for writing, until [`release`](Self::release).
    pub async fn open_write(&self, node: NodeId, truncate: bool) -> Result<(), StreamError> {
        // Counted first, so an upload ending meanwhile does not unstage it.
        self.add_writer(node);
        let result = self.stage(node, truncate).await;
        if result.is_err() {
            let _ = self.release(node);
        }
        result
    }

    /// A program closed a file it had open for writing. After the last one,
    /// a file with nothing left to upload stops being staged.
    pub fn release(&self, node: NodeId) -> Result<(), StreamError> {
        let settled = {
            let mut table = self.state.table();
            match table.writers.get_mut(&node) {
                Some(count) if *count > 1 => *count -= 1,
                _ => {
                    table.writers.remove(&node);
                }
            }
            match table.content(node) {
                Some(Content::Staged(key)) => table.settle(&key).map(|saved| (key, saved)),
                _ => None,
            }
        };
        if let Some((key, saved)) = settled {
            self.cache_staged(&key, &saved);
            self.staging.remove(&key).map_err(AppError::Storage)?;
        }
        Ok(())
    }

    fn add_writer(&self, node: NodeId) {
        *self.state.table().writers.entry(node).or_default() += 1;
    }

    /// Prepares a file for writing: its content moves to the staging area
    /// (none of it if `truncate`).
    async fn stage(&self, node: NodeId, truncate: bool) -> Result<(), StreamError> {
        if self.resize_local(node, if truncate { 0 } else { u64::MAX }) {
            return Ok(());
        }
        let content = self
            .state
            .table()
            .content(node)
            .ok_or(StreamError::NotFound)?;
        match content {
            Content::Staged(key) => {
                if truncate {
                    self.resize(&key, 0)?;
                }
                Ok(())
            }
            Content::File { id, size, version } => {
                // Nothing is asked of Drive, so cached files can be edited
                // offline: whether the file changed there is checked when
                // uploading.
                let file = {
                    let key = self.new_key();
                    let table = self.state.table();
                    let node_info = table.nodes.get(&node);
                    StagedFile {
                        key,
                        // Only to tell the user about it: uploads name what
                        // they create after the file in Drive.
                        name: table
                            .shown
                            .get(&node)
                            .cloned()
                            .unwrap_or_else(|| id.to_string()),
                        target: StagedTarget::Existing {
                            id: id.clone(),
                            base_version: version.clone(),
                        },
                        modified: node_info.map_or_else(SystemTime::now, |n| n.modified),
                        reserved: None,
                    }
                };
                let len = if truncate { 0 } else { size };
                // Described only once its content is all here: a part of it,
                // left by a failure or a crash, would be taken for an edit
                // and cut the file short in Drive.
                if let Err(e) = self.copy_to_staging(&file.key, &id, &version, len).await {
                    let _ = self.staging.remove(&file.key);
                    return Err(e.into());
                }
                self.staging.update(&file).map_err(AppError::Storage)?;
                let mut table = self.state.table();
                table.staged_by_drive.insert(id, file.key.clone());
                let saved = table.nodes.get(&node).cloned();
                if let Some(node) = table.nodes.get_mut(&node) {
                    node.content = Content::Staged(file.key.clone());
                }
                table.staged.insert(
                    file.key.clone(),
                    Staging {
                        file,
                        len,
                        generation: u64::from(truncate),
                        uploaded: 0,
                        changed: Instant::now(),
                        retry_after: None,
                        saved,
                    },
                );
                Ok(())
            }
            Content::Shortcut { .. } => Err(StreamError::NotPermitted),
            _ => Err(StreamError::IsDir),
        }
    }

    /// Starts a staged content with the first `len` bytes of a Drive file,
    /// copied in large pieces through the block cache.
    async fn copy_to_staging(
        &self,
        key: &str,
        id: &DriveItemId,
        version: &str,
        len: u64,
    ) -> Result<(), AppError> {
        self.staging.begin(key).map_err(AppError::Storage)?;
        let ahead = self.state.config.readahead_blocks;
        let piece = self.state.config.block_size * ahead.max(1);
        let mut offset = 0;
        while offset < len {
            let end = (offset + piece).min(len);
            let data = self
                .read_range(id, version, len, offset, end, ahead)
                .await?;
            self.staging
                .write_at(key, offset, &data)
                .map_err(AppError::Storage)?;
            offset = end;
        }
        Ok(())
    }

    /// Writes into a file opened with [`open_write`](Self::open_write).
    pub fn write(&self, node: NodeId, offset: u64, data: &[u8]) -> Result<u32, StreamError> {
        if let Some(written) = self.write_local(node, offset, data) {
            return Ok(written);
        }
        let key = self.staged_key(node)?;
        self.staging
            .write_at(&key, offset, data)
            .map_err(AppError::Storage)?;
        let mut table = self.state.table();
        if let Some(staging) = table.staged.get_mut(&key) {
            staging.len = staging.len.max(offset + data.len() as u64);
            staging.generation += 1;
            staging.changed = Instant::now();
            staging.file.modified = SystemTime::now();
        }
        Ok(u32::try_from(data.len()).unwrap_or(u32::MAX))
    }

    pub async fn set_len(&self, node: NodeId, len: u64) -> Result<(), StreamError> {
        if self.resize_local(node, len) {
            return Ok(());
        }
        if self.staged_key(node).is_err() {
            self.stage(node, len == 0).await?;
        }
        let key = self.staged_key(node)?;
        self.resize(&key, len)
    }

    /// Called when a program closes or syncs the file: uploads edits of
    /// existing files. Failing to (e.g. offline) is not the program's
    /// failure to save: the content is safe here, and is uploaded later.
    pub async fn flush(&self, node: NodeId) -> Result<Flushed, StreamError> {
        let Ok(key) = self.staged_key(node) else {
            return Ok(Flushed::Nothing);
        };
        // New files wait for `upload_pending` (see `new_file_quiet`).
        let edited = self
            .state
            .table()
            .staged
            .get(&key)
            .filter(|s| s.dirty() && matches!(s.file.target, StagedTarget::Existing { .. }))
            .map(|s| s.file.name.clone());
        let Some(name) = edited else {
            return Ok(Flushed::Nothing);
        };
        match self.upload(&key).await {
            Ok(outcome) => Ok(Flushed::Uploaded { name, outcome }),
            Err(e @ AppError::Storage(_)) => Err(e.into()),
            Err(error) => Ok(Flushed::Postponed { name, error }),
        }
    }

    pub async fn mkdir(&self, dir: NodeId, name: &str) -> Result<Entry, StreamError> {
        if let Some(result) = self.mkdir_local(dir, name) {
            return result;
        }
        let parent = self.folder_of(dir)?;
        let token = self.tokens.access_token(self.account).await?;
        let item = self
            .drive
            .create_folder(&token, &parent, name)
            .await
            .map_err(AppError::Drive)?;
        let mut table = self.state.table();
        let id = table.node_for(dir, item.id.to_string());
        table.nodes.insert(
            id,
            Node {
                content: Content::Folder(item.id),
                modified: item.modified,
            },
        );
        table.invalidate(dir);
        let attr = table.attr(id).expect("just added");
        Ok(Entry {
            name: name.to_owned(),
            attr,
        })
    }

    pub async fn unlink(&self, dir: NodeId, name: &str) -> Result<(), StreamError> {
        // Emptying the desktop trash only forgets its entries.
        if self.local_dir(dir).is_some() {
            return if self.remove_local(dir, name) {
                Ok(())
            } else {
                Err(StreamError::NotFound)
            };
        }
        let entry = self.lookup(dir, name).await?.ok_or(StreamError::NotFound)?;
        let content = self
            .state
            .table()
            .content(entry.attr.id)
            .ok_or(StreamError::NotFound)?;
        match content {
            Content::Staged(key) => {
                let target = self
                    .state
                    .table()
                    .staged
                    .get(&key)
                    .map(|s| s.file.target.clone());
                if let Some(StagedTarget::Existing { id, .. }) = target {
                    self.trash_item(&id, &self.folder_of(dir)?).await?;
                }
                self.discard_created(&key).await;
                self.drop_staged(&key)?;
            }
            Content::File { id, .. } | Content::Shortcut { id, .. } => {
                self.trash_item(&id, &self.folder_of(dir)?).await?;
            }
            _ => return Err(StreamError::IsDir),
        }
        self.state.table().invalidate(dir);
        Ok(())
    }

    pub async fn rmdir(&self, dir: NodeId, name: &str) -> Result<(), StreamError> {
        if self.local_dir(dir).is_some()
            || (dir == super::ROOT && super::trash_dir::is_trash_name(name))
        {
            return if self.remove_local(dir, name) {
                Ok(())
            } else {
                Err(StreamError::NotFound)
            };
        }
        let entry = self.lookup(dir, name).await?.ok_or(StreamError::NotFound)?;
        let content = self
            .state
            .table()
            .content(entry.attr.id)
            .ok_or(StreamError::NotFound)?;
        match content {
            Content::Folder(id) => {
                if !self.list(entry.attr.id).await?.is_empty() {
                    return Err(StreamError::NotEmpty);
                }
                self.trash_item(&id, &self.folder_of(dir)?).await?;
            }
            Content::Root | Content::SharedDrives => return Err(StreamError::NotPermitted),
            _ => return Err(StreamError::NotDir),
        }
        self.state.table().invalidate(dir);
        Ok(())
    }

    pub async fn rename(
        &self,
        dir: NodeId,
        name: &str,
        new_dir: NodeId,
        new_name: &str,
    ) -> Result<(), StreamError> {
        match (self.local_dir(dir), self.local_dir(new_dir)) {
            (None, Some(super::LocalDir::TrashFiles)) => {
                return self.move_to_trash(dir, name, new_dir, new_name).await;
            }
            (Some(super::LocalDir::TrashFiles), None) => {
                return self.restore_from_trash(dir, name, new_dir, new_name).await;
            }
            (None, None) => {}
            // Within the desktop trash (e.g. a description written under a
            // temporary name, then renamed): local only.
            (Some(_), Some(_)) => return self.rename_local(dir, name, new_dir, new_name),
            _ => return Err(StreamError::NotPermitted),
        }
        let source = self.lookup(dir, name).await?.ok_or(StreamError::NotFound)?;
        let old_parent = self.folder_of(dir)?;
        let new_parent = self.folder_of(new_dir)?;
        let target = self
            .lookup(new_dir, new_name)
            .await?
            .filter(|t| t.attr.id != source.attr.id);
        let content = self
            .state
            .table()
            .content(source.attr.id)
            .ok_or(StreamError::NotFound)?;

        // Values are taken out of the table first: a lock in an `if let` or
        // `match` condition lasts for the whole block, and locking again
        // inside it would deadlock.
        let source_target = match &content {
            Content::Staged(key) => self.staged_target(key),
            _ => None,
        };
        let target_content = target
            .as_ref()
            .and_then(|t| self.state.table().content(t.attr.id));

        // A file never uploaded (typically an editor's temporary file).
        if let Content::Staged(key) = &content
            && let Some(StagedTarget::New { .. }) = source_target
        {
            if target.is_some() {
                self.discard_created(key).await;
            }
            let new_target = match &target {
                None => StagedTarget::New {
                    parent: new_parent.clone(),
                },
                Some(_) => match target_content {
                    // Saving over a file: its new version, keeping history and sharing.
                    Some(Content::File { id, version, .. }) => StagedTarget::Existing {
                        id,
                        base_version: version,
                    },
                    Some(Content::Staged(other)) => {
                        let replaced = self.staged_target(&other);
                        self.discard_created(&other).await;
                        self.drop_staged(&other)?;
                        replaced.unwrap_or(StagedTarget::New {
                            parent: new_parent.clone(),
                        })
                    }
                    _ => return Err(StreamError::NotPermitted),
                },
            };
            let file = {
                let mut table = self.state.table();
                let staging = table.staged.get_mut(key).ok_or(StreamError::NotFound)?;
                staging.file.name = new_name.to_owned();
                staging.file.target = new_target.clone();
                let file = staging.file.clone();
                if let StagedTarget::Existing { id, .. } = &new_target {
                    table.staged_by_drive.insert(id.clone(), key.clone());
                    table
                        .by_key
                        .insert((new_dir, id.to_string()), source.attr.id);
                } else {
                    table
                        .by_key
                        .insert((new_dir, format!("staged:{key}")), source.attr.id);
                }
                table.invalidate(dir);
                table.invalidate(new_dir);
                file
            };
            self.staging.update(&file).map_err(AppError::Storage)?;
            // Renamed after it was closed: no flush will come. A failure is
            // retried later; the content is safe in the staging area.
            if !is_ignored(new_name) {
                let _ = self.upload(key).await;
            }
            return Ok(());
        }

        let (drive_id, kind) = match &content {
            Content::File { id, .. } => (id.clone(), ItemKind::File { size: 0, md5: None }),
            Content::Shortcut { id, .. } => {
                (id.clone(), ItemKind::GoogleDoc { url: String::new() })
            }
            Content::Folder(id) => (id.clone(), ItemKind::Folder),
            Content::Staged(_) => match source_target {
                Some(StagedTarget::Existing { id, .. }) => {
                    (id, ItemKind::File { size: 0, md5: None })
                }
                _ => return Err(StreamError::NotFound),
            },
            Content::Root
            | Content::SharedDrives
            | Content::Local(_)
            | Content::TrashInfo(_)
            | Content::Trashed { .. } => return Err(StreamError::NotPermitted),
        };
        // Replacing: what was there goes to the trash, where it can be restored.
        if let Some(target) = target {
            match target.attr.kind {
                super::NodeKind::File => self.unlink(new_dir, new_name).await?,
                super::NodeKind::Dir if matches!(kind, ItemKind::Folder) => {
                    self.rmdir(new_dir, new_name).await?
                }
                super::NodeKind::Dir => return Err(StreamError::IsDir),
            }
        }
        let name_in_drive = drive_name(new_name, &kind);
        let token = self.tokens.access_token(self.account).await?;
        self.drive
            .move_item(&token, &drive_id, &old_parent, &new_parent, &name_in_drive)
            .await
            .map_err(AppError::Drive)?;
        let staged_file = {
            let mut table = self.state.table();
            table
                .by_key
                .insert((new_dir, drive_id.to_string()), source.attr.id);
            table.invalidate(dir);
            table.invalidate(new_dir);
            match &content {
                Content::Staged(key) => table.staged.get_mut(key).map(|s| {
                    s.file.name = name_in_drive.clone();
                    s.file.clone()
                }),
                _ => None,
            }
        };
        if let Some(file) = staged_file {
            self.staging.update(&file).map_err(AppError::Storage)?;
        }
        Ok(())
    }

    async fn upload(&self, key: &str) -> Result<UploadOutcome, AppError> {
        let result = self.try_upload(key).await;
        if result.is_err() {
            let mut table = self.state.table();
            if let Some(staging) = table.staged.get_mut(key) {
                staging.retry_after = Some(Instant::now() + self.state.config.retry_backoff);
            }
        }
        result
    }

    async fn try_upload(&self, key: &str) -> Result<UploadOutcome, AppError> {
        let Some((file, generation, _claim)) = self.claim_upload(key) else {
            return Ok(UploadOutcome::default());
        };
        if !file.is_uploaded() {
            return Ok(UploadOutcome::default());
        }
        let Sent {
            token,
            item,
            created,
            current,
        } = match self.send(key, &file).await {
            Ok(sent) => sent,
            // Deleted or saved over meanwhile, and its content with it (which
            // is likely why this failed): nothing is left to upload.
            Err(_) if self.staged_file(key).is_none() => return Ok(UploadOutcome::default()),
            Err(e) => return Err(e),
        };
        // What happened to the staged file while it uploaded.
        let Some(now) = self.staged_file(key) else {
            // Deleted: what was just created must not stay. (For an edit of
            // an existing file, deleting already trashed it.)
            if created.is_some() {
                self.drive
                    .trash(&token, &item.id)
                    .await
                    .map_err(AppError::Drive)?;
            } else if let StagedTarget::Existing { id, base_version } = &file.target {
                // Or saved over by a file whose edit began from the same
                // version: it now continues from this upload.
                self.rebase(id, base_version, &item)?;
            }
            return Ok(UploadOutcome::default());
        };
        let item = match (&file.target, &now.target) {
            // Saved over an existing file (see `rename`): the content goes
            // there as its next version, uploaded next; the file just
            // created must not stay.
            (StagedTarget::New { .. }, StagedTarget::Existing { .. }) => {
                self.drive
                    .trash(&token, &item.id)
                    .await
                    .map_err(AppError::Drive)?;
                return Ok(UploadOutcome::default());
            }
            // Renamed or moved: the file just created follows.
            (StagedTarget::New { parent }, StagedTarget::New { parent: to })
                if parent != to || file.name != now.name =>
            {
                match self
                    .drive
                    .move_item(&token, &item.id, parent, to, &now.name)
                    .await
                {
                    Ok(moved) => moved,
                    Err(e) => {
                        // Its content is in Drive under the old name: record
                        // it, so it is not uploaded twice.
                        self.finish_upload(key, generation, &item, None)?;
                        return Err(AppError::Drive(e));
                    }
                }
            }
            _ => item,
        };
        let outcome = UploadOutcome {
            conflict_copy: current.as_ref().and(created.map(|(_, name)| name)),
        };
        self.finish_upload(key, generation, &item, current.as_ref())?;
        Ok(outcome)
    }

    /// Takes a staged file with changes not in Drive for uploading, unless
    /// it is uploading already or another upload updates the same Drive file:
    /// two uploads at once would race, and the older content could land last.
    /// A file passed over stays pending, for `upload_pending` to pick up.
    fn claim_upload(&self, key: &str) -> Option<(StagedFile, u64, UploadClaim<'_>)> {
        let mut table = self.state.table();
        let staging = table.staged.get(key).filter(|s| s.dirty())?;
        let (file, generation) = (staging.file.clone(), staging.generation);
        let drive_id = match &file.target {
            StagedTarget::Existing { id, .. } => Some(id.clone()),
            StagedTarget::New { .. } => None,
        };
        let busy = table.uploading.contains_key(key)
            || (drive_id.is_some() && table.uploading.values().any(|other| *other == drive_id));
        if busy {
            return None;
        }
        table.uploading.insert(key.to_owned(), drive_id);
        let claim = UploadClaim {
            state: self.state,
            key: key.to_owned(),
        };
        Some((file, generation, claim))
    }

    /// Sends a staged file's content to Drive: as a new file, a new version
    /// of the file it edits, or a conflict copy if that file changed in Drive
    /// since editing began.
    async fn send(&self, key: &str, file: &StagedFile) -> Result<Sent, AppError> {
        let len = self.staging.len(key).map_err(AppError::Storage)?;
        let token = self.tokens.access_token(self.account).await?;
        // (parent and name of a new file, or the file to update), and what
        // the original file is now if this became a conflict copy.
        let (created, existing, current) = match &file.target {
            StagedTarget::Existing { id, base_version } => {
                let current = self.drive.item(&token, id).await.map_err(AppError::Drive)?;
                if version_of(&current) == *base_version {
                    (None, Some(id.clone()), None)
                } else {
                    let parent = current
                        .parents
                        .first()
                        .cloned()
                        .ok_or_else(|| AppError::Drive(PortError::new("file has no folder")))?;
                    let name = conflict_copy_name(&current.name, &self.conflict_label);
                    (Some((parent, name)), None, Some(current))
                }
            }
            StagedTarget::New { parent } => (Some((parent.clone(), file.name.clone())), None, None),
        };
        // Set when creating: the id to create it with.
        let mut reserved = None;
        if let Some((parent, name)) = &created {
            match self.reserve(key, file, &token).await? {
                Reserved::New(id) => reserved = Some(id),
                // An earlier try got there, and only its answer was lost.
                Reserved::Arrived(mut item) => {
                    if item.name != *name || !item.parents.contains(parent) {
                        let from = item.parents.first().unwrap_or(parent).clone();
                        item = self
                            .drive
                            .move_item(&token, &item.id, &from, parent, name)
                            .await
                            .map_err(AppError::Drive)?;
                    }
                    if self.staged_md5(key)? != version_of(&item) {
                        item = self
                            .send_to(key, file, &token, UploadTarget::Existing(&item.id), len)
                            .await?;
                    }
                    return Ok(Sent {
                        token,
                        item,
                        created,
                        current,
                    });
                }
            }
        }
        let target = match (&created, &existing) {
            (Some((parent, name)), _) => UploadTarget::New {
                parent,
                name,
                id: reserved.as_ref(),
            },
            (None, Some(id)) => UploadTarget::Existing(id),
            (None, None) => unreachable!("one of them is set"),
        };
        let item = match (self.send_to(key, file, &token, target, len).await, &created) {
            // Google does not document everywhere chosen ids are accepted.
            // Nothing was created: let Drive choose.
            (Err(AppError::Drive(e)), Some((parent, name))) if e.is_refused() => {
                let target = UploadTarget::New {
                    parent,
                    name,
                    id: None,
                };
                self.send_to(key, file, &token, target, len).await?
            }
            (result, _) => result?,
        };
        Ok(Sent {
            token,
            item,
            created,
            current,
        })
    }

    async fn send_to(
        &self,
        key: &str,
        file: &StagedFile,
        token: &AccessToken,
        target: UploadTarget<'_>,
        len: u64,
    ) -> Result<DriveItem, AppError> {
        let mut reader = StagedReader {
            staging: self.staging,
            key: key.to_owned(),
            offset: 0,
        };
        self.drive
            .upload(token, target, len, file.modified, &mut reader)
            .await
            .map_err(AppError::Drive)
    }

    /// The id for the file about to be created in Drive, saved before it is
    /// used. If an earlier try had one already, looks for the file first.
    async fn reserve(
        &self,
        key: &str,
        file: &StagedFile,
        token: &AccessToken,
    ) -> Result<Reserved, AppError> {
        if let Some(id) = &file.reserved {
            match self.drive.find(token, id).await.map_err(AppError::Drive)? {
                Lookup::Found(item) => return Ok(Reserved::Arrived(item)),
                // The same id again: Drive refuses it if that try gets there
                // after all.
                Lookup::Missing => return Ok(Reserved::New(id.clone())),
                // Taken, by a file the user does not want.
                Lookup::Trashed => {}
            }
        }
        let spare = self.state.spare_id();
        let id = match spare {
            Some(id) => id,
            None => {
                let ids = self.drive.new_ids(token).await.map_err(AppError::Drive)?;
                self.state
                    .keep_ids(ids)
                    .ok_or_else(|| AppError::Drive(PortError::new("Drive gave no file ids")))?
            }
        };
        let described = {
            let mut table = self.state.table();
            table.staged.get_mut(key).map(|staging| {
                staging.file.reserved = Some(id.clone());
                staging.file.clone()
            })
        };
        if let Some(described) = described {
            self.staging.update(&described).map_err(AppError::Storage)?;
        }
        Ok(Reserved::New(id))
    }

    /// Before a staged file is dropped, or becomes the content of another
    /// file: an earlier try to create it may have reached Drive without this
    /// computer knowing, and that copy must not stay. Best effort. An upload
    /// in flight is left alone: it sees to this itself when it ends.
    async fn discard_created(&self, key: &str) {
        let reserved = {
            let mut table = self.state.table();
            if table.uploading.contains_key(key) {
                return;
            }
            table
                .staged
                .get_mut(key)
                .and_then(|s| s.file.reserved.take())
        };
        let Some(id) = reserved else { return };
        let Ok(token) = self.tokens.access_token(self.account).await else {
            return;
        };
        if let Ok(Lookup::Found(_)) = self.drive.find(&token, &id).await {
            let _ = self.drive.trash(&token, &id).await;
        }
    }

    /// After an upload of an edit of `id` begun from version `replaced`, a
    /// staged file saved over it (see `rename`) began from that version too.
    /// It now continues from the uploaded one, so this upload is not taken
    /// for a change made in Drive by someone else.
    fn rebase(
        &self,
        id: &DriveItemId,
        replaced: &str,
        uploaded: &DriveItem,
    ) -> Result<(), AppError> {
        let file = {
            let mut table = self.state.table();
            let Some(key) = table.staged_by_drive.get(id).cloned() else {
                return Ok(());
            };
            let Some(staging) = table.staged.get_mut(&key) else {
                return Ok(());
            };
            match &mut staging.file.target {
                StagedTarget::Existing { base_version, .. } if base_version == replaced => {
                    *base_version = version_of(uploaded);
                }
                _ => return Ok(()),
            }
            staging.file.clone()
        };
        self.staging.update(&file).map_err(AppError::Storage)
    }

    /// Records an upload. `current` is the original file when the upload
    /// became a conflict copy.
    fn finish_upload(
        &self,
        key: &str,
        generation: u64,
        item: &DriveItem,
        current: Option<&DriveItem>,
    ) -> Result<(), AppError> {
        let mut table = self.state.table();
        let open = table.is_open(key);
        let node = table.node_of_staged(key);
        let Some(staging) = table.staged.get_mut(key) else {
            return Ok(()); // Deleted meanwhile.
        };
        staging.uploaded = generation;
        staging.retry_after = None;
        let in_use = staging.dirty() || open;
        // A file in use goes on as an edit of what was just uploaded, even
        // if that is a conflict copy; otherwise the original shows again.
        let shown = current.filter(|_| !in_use).unwrap_or(item);
        staging.saved = content_of(shown).map(|content| Node {
            content,
            modified: shown.modified,
        });
        if in_use {
            let previous = std::mem::replace(
                &mut staging.file.target,
                StagedTarget::Existing {
                    id: item.id.clone(),
                    base_version: version_of(item),
                },
            );
            staging.file.reserved = None;
            if current.is_some() {
                staging.file.name = item.name.clone();
            }
            let file = staging.file.clone();
            // Listing the folder must show this staged content, not Drive's.
            if let StagedTarget::Existing { id, .. } = previous {
                table.staged_by_drive.remove(&id);
            }
            table
                .staged_by_drive
                .insert(item.id.clone(), key.to_owned());
            // And under the same node, which the program has open.
            if let Some(node) = node {
                table.link(node, &item.id, current.map(|c| &c.id));
                if current.is_some() {
                    table.shown.remove(&node);
                }
            }
            drop(table);
            return self.staging.update(&file).map_err(AppError::Storage);
        }
        let saved = table.settle(key);
        drop(table);
        if let (Some(saved), None) = (saved, current) {
            self.cache_staged(key, &saved);
        }
        self.staging.remove(key).map_err(AppError::Storage)
    }

    /// Puts uploaded content in the block cache, so reading it back does not
    /// download it again. Best effort.
    fn cache_staged(&self, key: &str, saved: &Content) {
        let Content::File { id, size, version } = saved else {
            return;
        };
        let block_size = self.state.config.block_size;
        for index in 0..size.div_ceil(block_size) {
            let Ok(data) = self
                .staging
                .read_at(key, index * block_size, block_size as usize)
            else {
                return;
            };
            let block = BlockKey {
                file: id.clone(),
                version: version.clone(),
                index,
            };
            if self.cache.put(&block, &data).is_err() {
                return;
            }
        }
    }

    pub(super) async fn trash_item(
        &self,
        id: &DriveItemId,
        parent: &DriveItemId,
    ) -> Result<(), StreamError> {
        let token = self.tokens.access_token(self.account).await?;
        let item = self.drive.item(&token, id).await.map_err(AppError::Drive)?;
        if item.capabilities.trash {
            self.drive
                .trash(&token, id)
                .await
                .map_err(AppError::Drive)?;
        } else if item.capabilities.remove_from_my_drive {
            self.drive
                .remove_from_my_drive(&token, id, parent)
                .await
                .map_err(AppError::Drive)?;
        } else {
            return Err(StreamError::NotPermitted);
        }
        Ok(())
    }

    pub(super) fn drop_staged(&self, key: &str) -> Result<(), StreamError> {
        {
            let mut table = self.state.table();
            if let Some(staging) = table.staged.remove(key)
                && let StagedTarget::Existing { id, .. } = staging.file.target
            {
                table.staged_by_drive.remove(&id);
            }
        }
        self.staging.remove(key).map_err(AppError::Storage)?;
        Ok(())
    }

    fn resize(&self, key: &str, len: u64) -> Result<(), StreamError> {
        self.staging.set_len(key, len).map_err(AppError::Storage)?;
        let mut table = self.state.table();
        if let Some(staging) = table.staged.get_mut(key) {
            staging.len = len;
            staging.generation += 1;
            staging.changed = Instant::now();
            staging.file.modified = SystemTime::now();
        }
        Ok(())
    }

    fn staged_file(&self, key: &str) -> Option<StagedFile> {
        let table = self.state.table();
        table.staged.get(key).map(|s| s.file.clone())
    }

    fn staged_target(&self, key: &str) -> Option<StagedTarget> {
        let table = self.state.table();
        table.staged.get(key).map(|s| s.file.target.clone())
    }

    fn staged_key(&self, node: NodeId) -> Result<String, StreamError> {
        match self.state.table().content(node) {
            Some(Content::Staged(key)) => Ok(key),
            Some(_) => Err(StreamError::NotPermitted),
            None => Err(StreamError::NotFound),
        }
    }

    /// The Drive folder behind a node; only real folders can hold files.
    pub(super) fn folder_of(&self, dir: NodeId) -> Result<DriveItemId, StreamError> {
        match self.state.table().content(dir) {
            Some(Content::Folder(id)) => Ok(id),
            Some(Content::Root | Content::SharedDrives) => Err(StreamError::NotPermitted),
            Some(_) => Err(StreamError::NotDir),
            None => Err(StreamError::NotFound),
        }
    }

    /// Unique across restarts: the mount time plus a counter.
    fn new_key(&self) -> String {
        let mounted = self
            .state
            .mounted_at
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let mut table = self.state.table();
        let n = table.next;
        table.next += 1;
        format!("{mounted:x}-{n}")
    }
}
