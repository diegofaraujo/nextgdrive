//! Listing what should exist locally, according to Drive.
//!
//! Local names are Drive names made valid (`local_name`), numbered where
//! siblings share one. A name already in use locally is kept while it still
//! fits (`assign_names_keeping`), so siblings that join or leave never rename
//! the local copies already there. The names of the last sync come from the
//! sync state: each item's own path, and for the folders above the selected
//! ones (which are not synced themselves), the selected folders' paths.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};

use nextgdrive_domain::local_name::{assign_names_keeping, local_name};
use nextgdrive_domain::{Account, Drive, DriveItem, DriveItemId, DriveKind, ItemKind, Settings};

use super::{SkipReason, SyncReport};
use crate::AppError;
use crate::ports::{AccessToken, DriveService, PortError, SyncedItem};

/// Guards against malformed parent chains in Drive.
const MAX_DEPTH: usize = 256;

/// A Drive item that should exist locally.
#[derive(Debug, Clone)]
pub(super) struct Wanted {
    pub item: DriveItem,
    /// Relative to the account folder.
    pub path: PathBuf,
    /// Selected folder it is synced under.
    pub selection: DriveItemId,
}

/// Local folder of a selected Drive folder.
#[derive(Debug, Clone)]
pub(super) struct Root {
    pub selection: DriveItemId,
    pub path: PathBuf,
}

/// Lists every selected folder recursively. Any API error aborts the sync.
pub(super) async fn list<D: DriveService>(
    drive: &D,
    token: &AccessToken,
    account: &Account,
    settings: &Settings,
    state: &HashMap<DriveItemId, SyncedItem>,
    report: &mut SyncReport,
) -> Result<(BTreeMap<DriveItemId, Wanted>, Vec<Root>), AppError> {
    let drives = drive.drives(token).await.map_err(AppError::Drive)?;
    // Every selected folder is climbed first: the folders above them must get
    // the same names for all of them, and all their recorded paths tell which
    // names to keep.
    let mut climbs = Vec::new();
    for selection in settings.selection(&account.id) {
        let climbed = climb(drive, token, &drives, selection).await;
        climbs.push((selection.clone(), climbed));
    }
    let names = Names {
        state,
        above: names_above(state, settings, &drives, &climbs),
    };
    let mut siblings = HashMap::new();
    let mut wanted = BTreeMap::new();
    let mut roots = Vec::new();
    for (selection, climbed) in climbs {
        if wanted.contains_key(&selection) {
            continue; // Inside another selected folder.
        }
        let climbed = climbed?;
        let path = names
            .root_path(drive, token, settings, &drives, &climbed, &mut siblings)
            .await?;
        let root = climbed.chain[0].clone();
        roots.push(Root {
            selection: selection.clone(),
            path: path.clone(),
        });
        wanted.insert(
            root.id.clone(),
            Wanted {
                item: root,
                path: path.clone(),
                selection: selection.clone(),
            },
        );
        let mut queue = VecDeque::from([(selection.clone(), path)]);
        while let Some((folder, path)) = queue.pop_front() {
            let children = drive
                .children(token, &folder)
                .await
                .map_err(AppError::Drive)?;
            let (local, other): (Vec<_>, Vec<_>) = children.into_iter().partition(has_local_copy);
            for item in other {
                let reason = match item.kind {
                    ItemKind::Shortcut => SkipReason::Shortcut,
                    _ => SkipReason::NotDownloadable,
                };
                report.skipped.push((path.join(&item.name), reason));
            }
            let assigned = names.assign(&folder, &local);
            for item in local {
                if wanted.contains_key(&item.id) {
                    continue; // Seen through another parent or selection.
                }
                let child = path.join(&assigned[&item.id]);
                if item.kind == ItemKind::Folder {
                    queue.push_back((item.id.clone(), child.clone()));
                }
                wanted.insert(
                    item.id.clone(),
                    Wanted {
                        item,
                        path: child,
                        selection: selection.clone(),
                    },
                );
            }
        }
    }
    Ok((wanted, roots))
}

/// A selected folder and the folders above it.
struct Climb {
    /// The selected folder first, its drive's root folder last.
    chain: Vec<DriveItem>,
    /// Index of its drive.
    drive: usize,
}

async fn climb<D: DriveService>(
    drive: &D,
    token: &AccessToken,
    drives: &[Drive],
    id: &DriveItemId,
) -> Result<Climb, AppError> {
    let target = drive.item(token, id).await.map_err(AppError::Drive)?;
    if target.kind != ItemKind::Folder {
        return Err(AppError::NotAFolder(id.clone()));
    }
    let mut chain = vec![target];
    loop {
        let top = chain.last().expect("chain is never empty");
        if let Some(index) = drives.iter().position(|d| d.root == top.id) {
            return Ok(Climb {
                chain,
                drive: index,
            });
        }
        let parent = match top.parents.first() {
            Some(parent) if chain.len() < MAX_DEPTH => parent.clone(),
            // Shared with the user but outside any of their drives.
            _ => {
                return Err(AppError::Drive(PortError::new(format!(
                    "{id} is not inside a drive"
                ))));
            }
        };
        chain.push(drive.item(token, &parent).await.map_err(AppError::Drive)?);
    }
}

/// Names that the selected folders, the folders above them and their shared
/// drives had at the last sync, read from the selected folders' recorded
/// paths. A path that does not line up with the folders above (it moved)
/// tells nothing.
fn names_above(
    state: &HashMap<DriveItemId, SyncedItem>,
    settings: &Settings,
    drives: &[Drive],
    climbs: &[(DriveItemId, Result<Climb, AppError>)],
) -> HashMap<DriveItemId, String> {
    let mut names = HashMap::new();
    for (selection, climbed) in climbs {
        let (Some(synced), Ok(climb)) = (state.get(selection), climbed) else {
            continue;
        };
        let parts: Vec<&str> = synced
            .path
            .components()
            .filter_map(|c| match c {
                Component::Normal(part) => part.to_str(),
                _ => None,
            })
            .collect();
        let drive = &drives[climb.drive];
        let (top, shared) = match drive.kind {
            DriveKind::MyDrive => (&settings.my_drive_folder, false),
            DriveKind::Shared { .. } => (&settings.shared_drives_folder, true),
        };
        let below = climb.chain.len() - 1;
        if parts.len() != 1 + usize::from(shared) + below || parts[0] != top.as_str() {
            continue;
        }
        if shared {
            names
                .entry(drive.root.clone())
                .or_insert_with(|| parts[1].to_owned());
        }
        for (item, part) in climb.chain[..below].iter().zip(parts.iter().rev()) {
            names
                .entry(item.id.clone())
                .or_insert_with(|| (*part).to_owned());
        }
    }
    names
}

/// Assigns local names, keeping those of the last sync.
struct Names<'a> {
    state: &'a HashMap<DriveItemId, SyncedItem>,
    /// See [`names_above`].
    above: HashMap<DriveItemId, String>,
}

impl Names<'_> {
    /// The name an item had at the last sync in the same Drive folder.
    fn previous(&self, id: &DriveItemId, folder: &DriveItemId) -> Option<String> {
        let own = match (self.state.get(id), self.state.get(folder)) {
            (Some(item), Some(parent)) if item.path.parent() == Some(parent.path.as_path()) => {
                file_name(&item.path)
            }
            _ => None,
        };
        own.or_else(|| self.above.get(id).cloned())
    }

    /// Names for the items of one Drive folder.
    fn assign(&self, folder: &DriveItemId, items: &[DriveItem]) -> BTreeMap<DriveItemId, String> {
        assign_names_keeping(
            items
                .iter()
                .map(|item| (&item.id, local_name(&item.name, &item.kind))),
            |id| self.previous(id, folder),
        )
    }

    /// A selected folder's path relative to the account folder: the drive's
    /// folder, then each folder's local name down to it. Names given to the
    /// children of a Drive folder are kept in `siblings`, so every selection
    /// under it agrees.
    async fn root_path<D: DriveService>(
        &self,
        drive: &D,
        token: &AccessToken,
        settings: &Settings,
        drives: &[Drive],
        climb: &Climb,
        siblings: &mut HashMap<DriveItemId, BTreeMap<DriveItemId, String>>,
    ) -> Result<PathBuf, AppError> {
        let mut path = self.drive_folder(settings, drives, &drives[climb.drive]);
        for pair in climb.chain.windows(2).rev() {
            let (child, parent) = (&pair[0], &pair[1]);
            if !siblings.contains_key(&parent.id) {
                let children = drive
                    .children(token, &parent.id)
                    .await
                    .map_err(AppError::Drive)?;
                let local: Vec<DriveItem> = children.into_iter().filter(has_local_copy).collect();
                siblings.insert(parent.id.clone(), self.assign(&parent.id, &local));
            }
            let name = siblings[&parent.id]
                .get(&child.id)
                .cloned()
                .unwrap_or_else(|| local_name(&child.name, &child.kind));
            path.push(name);
        }
        Ok(path)
    }

    /// Local folder of a drive, relative to the account folder.
    fn drive_folder(&self, settings: &Settings, drives: &[Drive], drive: &Drive) -> PathBuf {
        match &drive.kind {
            DriveKind::MyDrive => PathBuf::from(&settings.my_drive_folder),
            DriveKind::Shared { .. } => {
                let shared = drives.iter().filter_map(|d| match &d.kind {
                    DriveKind::Shared { name } => {
                        Some((&d.root, local_name(name, &ItemKind::Folder)))
                    }
                    DriveKind::MyDrive => None,
                });
                let names = assign_names_keeping(shared, |root| self.above.get(root).cloned());
                PathBuf::from(&settings.shared_drives_folder).join(&names[&drive.root])
            }
        }
    }
}

fn file_name(path: &Path) -> Option<String> {
    path.file_name()?.to_str().map(str::to_owned)
}

pub(super) fn has_local_copy(item: &DriveItem) -> bool {
    matches!(
        item.kind,
        ItemKind::Folder | ItemKind::File { .. } | ItemKind::GoogleDoc { .. }
    )
}
