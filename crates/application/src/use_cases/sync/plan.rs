//! Deciding what to do: a pure function of what Drive has, what exists
//! locally, and what was true at the last sync (the "base").
//!
//! For each item, both sides are compared against the base:
//!
//! | local \ Drive     | unchanged      | changed / moved     | gone          |
//! |-------------------|----------------|---------------------|---------------|
//! | unchanged         | —              | download / move     | remove local  |
//! | changed           | upload         | conflict copy       | upload as new |
//! | deleted           | trash in Drive | download (Drive wins) | forget      |
//! | moved (by inode)  | move in Drive  | follow Drive        | upload as new |
//!
//! Untracked local items become uploads; untracked Drive items, downloads.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use nextgdrive_domain::{DriveItem, DriveItemId, ItemKind};

use super::ConflictReason;
use super::remote::{Root, Wanted};
use crate::ports::{LocalMetadata, SyncedItem, SyncedKind};
use crate::use_cases::local_copies::unchanged;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Op {
    /// Stop tracking (deselected, or gone on both sides).
    Forget(DriveItemId),
    /// Gone from Drive: remove the local copy if it is unchanged.
    RemoveLocal {
        id: DriveItemId,
        path: PathBuf,
    },
    /// Deleted locally: move to the Drive trash (or out of My Drive).
    Trash(DriveItemId),
    /// Moved in Drive: move the local copy.
    MoveLocal {
        id: DriveItemId,
        from: PathBuf,
        to: PathBuf,
    },
    /// Moved locally: move it in Drive to `to`.
    MoveRemote {
        id: DriveItemId,
        to: PathBuf,
    },
    MakeLocalDir(DriveItemId),
    MakeRemoteDir {
        path: PathBuf,
        selection: DriveItemId,
    },
    Download(DriveItemId),
    /// An untracked local file is where a Drive file goes: take it over if
    /// identical, otherwise keep it as a conflict copy.
    DownloadOrAdopt(DriveItemId),
    UploadUpdate {
        id: DriveItemId,
        path: PathBuf,
    },
    UploadNew {
        path: PathBuf,
        selection: DriveItemId,
    },
    /// Changed on both sides: keep the local version as a copy, then download.
    ConflictCopy {
        id: DriveItemId,
        path: PathBuf,
    },
    /// Nothing changed but the recorded path or selection.
    Record(DriveItemId),
    /// Leave it alone and report it.
    Keep {
        path: PathBuf,
        reason: ConflictReason,
    },
}

pub(super) struct Plan {
    pub ops: Vec<Op>,
    /// Drive's view after the planned moves, by item.
    pub remote: BTreeMap<DriveItemId, Wanted>,
    /// Files (Google Docs included) that would go to the trash.
    pub deletions: usize,
    /// Files tracked before this sync, to judge whether deletions are massive.
    pub tracked_files: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MissingFiles {
    /// Local deletions go to the Drive trash.
    Trash,
    /// Local deletions are undone by downloading again.
    Restore,
}

pub(super) fn plan(
    mut remote: BTreeMap<DriveItemId, Wanted>,
    roots: &[Root],
    mut local: BTreeMap<PathBuf, LocalMetadata>,
    state: &HashMap<DriveItemId, SyncedItem>,
    is_selected: &dyn Fn(&DriveItemId) -> bool,
    missing: MissingFiles,
) -> Plan {
    let mut planner = Planner::default();
    let mut base: BTreeMap<DriveItemId, SyncedItem> = BTreeMap::new();
    for item in state.values() {
        if is_selected(&item.selection) {
            base.insert(item.id.clone(), item.clone());
        } else {
            planner.delete.push(Op::Forget(item.id.clone()));
        }
    }
    let tracked_files = base
        .values()
        .filter(|b| b.kind != SyncedKind::Folder)
        .count();

    follow_folder_moves(&mut planner, &mut base, &mut remote, &mut local);

    // Local paths no tracked or Drive item accounts for: moved or new items.
    let known: HashSet<PathBuf> = base
        .values()
        .map(|b| b.path.clone())
        .chain(remote.values().map(|w| w.path.clone()))
        .collect();
    let by_inode: HashMap<u64, PathBuf> = local
        .iter()
        .filter(|(path, meta)| !meta.is_dir && !known.contains(*path))
        .map(|(path, meta)| (meta.inode, path.clone()))
        .collect();

    let handled = trash_deleted_folders(&mut planner, &base, &remote, &local, missing);
    for b in base.values().filter(|b| !handled.contains(&b.id)) {
        let r = remote.get(&b.id);
        if b.kind == SyncedKind::Folder {
            planner.tracked_folder(b, r, local.get(&b.path));
        } else {
            let moved_to = by_inode
                .get(&b.local_inode)
                .filter(|path| local.get(*path).is_some_and(|m| unchanged(b, m)));
            planner.tracked_file(b, r, local.get(&b.path), moved_to, missing);
        }
    }

    for (id, w) in remote.iter().filter(|(id, _)| !base.contains_key(*id)) {
        planner.new_remote(id, w, local.get(&w.path));
    }

    let mut new_local: Vec<(&PathBuf, &LocalMetadata)> = local
        .iter()
        .filter(|(path, _)| !known.contains(*path) && !planner.claimed.contains(*path))
        .collect();
    new_local.sort_by_key(|(path, _)| path.components().count());
    for (path, meta) in new_local {
        let Some(root) = root_of(roots, path) else {
            continue;
        };
        let selection = root.selection.clone();
        let path = path.clone();
        if meta.is_dir {
            planner.dirs.push(Op::MakeRemoteDir { path, selection });
        } else {
            planner.files.push(Op::UploadNew { path, selection });
        }
    }

    let moves = {
        let occupied: HashSet<&Path> = local
            .keys()
            .map(PathBuf::as_path)
            .chain(remote.values().map(|w| w.path.as_path()))
            .collect();
        order_local_moves(std::mem::take(&mut planner.moves), &|path| {
            occupied.contains(path)
        })
    };
    planner.files.splice(0..0, moves);

    planner.finish(remote, tracked_files)
}

/// Local file moves in an order where none waits on a path another move has
/// yet to leave. Files that trade places (a cycle) cannot be ordered: one of
/// them steps aside under a temporary name first.
fn order_local_moves(mut pending: Vec<LocalMove>, occupied: &dyn Fn(&Path) -> bool) -> Vec<Op> {
    let mut ops = Vec::with_capacity(pending.len());
    let mut asides: HashSet<PathBuf> = HashSet::new();
    while !pending.is_empty() {
        let sources: HashSet<PathBuf> = pending.iter().map(|m| m.from.clone()).collect();
        let (ready, blocked): (Vec<_>, Vec<_>) =
            pending.into_iter().partition(|m| !sources.contains(&m.to));
        pending = blocked;
        if !ready.is_empty() {
            ops.extend(ready.into_iter().map(|m| Op::MoveLocal {
                id: m.id,
                from: m.from,
                to: m.to,
            }));
            continue;
        }
        // Each remaining move waits on another one's source, so following
        // what they wait on from any of them ends up going round a cycle.
        let on_cycle = {
            let by_source: HashMap<&Path, usize> = pending
                .iter()
                .enumerate()
                .map(|(i, m)| (m.from.as_path(), i))
                .collect();
            let mut seen = HashSet::new();
            let mut i = 0;
            while seen.insert(i) {
                i = by_source[pending[i].to.as_path()];
            }
            i
        };
        let m = &mut pending[on_cycle];
        let aside = aside_path(&m.from, &m.id, &|path| {
            occupied(path) || asides.contains(path)
        });
        asides.insert(aside.clone());
        ops.push(Op::MoveLocal {
            id: m.id.clone(),
            from: std::mem::replace(&mut m.from, aside.clone()),
            to: aside,
        });
    }
    ops
}

const ASIDE_PREFIX: &str = ".nextgdrive-move-";

/// Temporary place next to `from` for an item that must make way before it
/// can take its own new place. Not an ignored name: if the sync stops in
/// between, the next one finds the item there and moves it on.
fn aside_path(from: &Path, id: &DriveItemId, occupied: &dyn Fn(&Path) -> bool) -> PathBuf {
    let name = format!("{ASIDE_PREFIX}{id}");
    let mut candidate = from.with_file_name(&name);
    let mut n = 2;
    while occupied(&candidate) {
        candidate = from.with_file_name(format!("{name}-{n}"));
        n += 1;
    }
    candidate
}

/// Whether a path is a temporary place from [`aside_path`].
pub(super) fn is_aside(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(ASIDE_PREFIX))
}

#[derive(Default)]
struct Planner {
    /// Phases, run in this order.
    delete: Vec<Op>,
    dirs: Vec<Op>,
    files: Vec<Op>,
    /// Folders removed after their content is gone, deepest first.
    cleanup: Vec<(PathBuf, Op)>,
    /// Local file moves; they open the files phase, in the order
    /// `order_local_moves` gives them.
    moves: Vec<LocalMove>,
    /// Local paths already accounted for.
    claimed: HashSet<PathBuf>,
    /// Local copies gone before anything is downloaded (removed in the delete
    /// phase, or moved by the local moves that open the files phase): a new
    /// Drive item with the same name may take their place in the same sync.
    freed: HashSet<PathBuf>,
    deletions: usize,
}

struct LocalMove {
    id: DriveItemId,
    from: PathBuf,
    to: PathBuf,
}

impl Planner {
    fn tracked_folder(
        &mut self,
        b: &SyncedItem,
        r: Option<&Wanted>,
        local: Option<&LocalMetadata>,
    ) {
        match (local, r) {
            (Some(meta), Some(w)) if meta.is_dir => {
                self.claimed.insert(b.path.clone());
                if w.path != b.path {
                    // Drive moved it but the local move was not possible.
                    self.keep(&b.path, ConflictReason::TypeClash);
                } else if w.selection != b.selection || b.local_inode == 0 {
                    self.files.push(Op::Record(b.id.clone()));
                }
            }
            (Some(meta), None) if meta.is_dir => {
                self.claimed.insert(b.path.clone());
                self.cleanup.push((
                    b.path.clone(),
                    Op::RemoveLocal {
                        id: b.id.clone(),
                        path: b.path.clone(),
                    },
                ));
            }
            (Some(_), _) => self.keep(&b.path, ConflictReason::TypeClash),
            (None, None) => self.delete.push(Op::Forget(b.id.clone())),
            // Deleted locally but not trashed (see `trash_deleted_folders`): recreate.
            (None, Some(_)) => self.dirs.push(Op::MakeLocalDir(b.id.clone())),
        }
    }

    fn tracked_file(
        &mut self,
        b: &SyncedItem,
        r: Option<&Wanted>,
        local: Option<&LocalMetadata>,
        moved_to: Option<&PathBuf>,
        missing: MissingFiles,
    ) {
        let doc = b.kind == SyncedKind::GoogleDoc;
        let id = || b.id.clone();
        match local {
            Some(meta) if meta.is_dir => self.keep(&b.path, ConflictReason::TypeClash),
            Some(meta) => {
                self.claimed.insert(b.path.clone());
                let changed_locally = !unchanged(b, meta);
                let Some(w) = r else {
                    if changed_locally && !doc {
                        // Edited here, deleted in Drive: the edit wins.
                        self.files.push(Op::UploadNew {
                            path: b.path.clone(),
                            selection: b.selection.clone(),
                        });
                        self.delete.push(Op::Forget(id()));
                    } else {
                        self.delete.push(Op::RemoveLocal {
                            id: id(),
                            path: b.path.clone(),
                        });
                        self.free(&b.path);
                    }
                    return;
                };
                let moved = w.path != b.path;
                let changed_remotely = remote_changed(b, &w.item);
                if moved {
                    self.claimed.insert(w.path.clone());
                }
                if doc {
                    // Shortcuts are generated: Drive always wins, and a moved
                    // or renamed one is written afresh.
                    if moved && !changed_locally {
                        self.delete.push(Op::RemoveLocal {
                            id: id(),
                            path: b.path.clone(),
                        });
                        self.free(&b.path);
                    }
                    if moved || changed_remotely || changed_locally {
                        self.files.push(Op::Download(id()));
                    }
                } else if changed_locally && changed_remotely {
                    self.files.push(Op::ConflictCopy {
                        id: id(),
                        path: b.path.clone(),
                    });
                } else {
                    if moved {
                        self.moves.push(LocalMove {
                            id: id(),
                            from: b.path.clone(),
                            to: w.path.clone(),
                        });
                        self.free(&b.path);
                    }
                    if changed_remotely {
                        self.files.push(Op::Download(id()));
                    } else if changed_locally && w.item.capabilities.edit {
                        self.files.push(Op::UploadUpdate {
                            id: id(),
                            path: w.path.clone(),
                        });
                    } else if changed_locally {
                        self.keep(&w.path, ConflictReason::ReadOnly);
                    } else if !moved && (w.selection != b.selection || b.local_inode == 0) {
                        // Also fills in inodes unknown to older versions.
                        self.files.push(Op::Record(id()));
                    }
                }
            }
            None => match (moved_to, r) {
                (Some(to), None) => {
                    self.claimed.insert(to.clone());
                    self.files.push(Op::UploadNew {
                        path: to.clone(),
                        selection: b.selection.clone(),
                    });
                    self.delete.push(Op::Forget(id()));
                }
                (Some(to), Some(w)) if w.path == b.path && !remote_changed(b, &w.item) => {
                    self.claimed.insert(to.clone());
                    self.files.push(Op::MoveRemote {
                        id: id(),
                        to: to.clone(),
                    });
                }
                // Moved on both sides, or moved here and changed in Drive: follow Drive.
                (Some(to), Some(w)) => {
                    self.claimed.insert(to.clone());
                    self.claimed.insert(w.path.clone());
                    self.moves.push(LocalMove {
                        id: id(),
                        from: to.clone(),
                        to: w.path.clone(),
                    });
                    if remote_changed(b, &w.item) {
                        self.files.push(Op::Download(id()));
                    }
                }
                (None, None) => self.delete.push(Op::Forget(id())),
                // Changed or moved in Drive since: someone still wants it.
                (None, Some(w))
                    if missing == MissingFiles::Restore
                        || w.path != b.path
                        || remote_changed(b, &w.item) =>
                {
                    self.claimed.insert(w.path.clone());
                    self.files.push(Op::Download(id()));
                }
                (None, Some(_)) => {
                    self.deletions += 1;
                    self.delete.push(Op::Trash(id()));
                }
            },
        }
    }

    /// The local copy at `path` leaves before any download: it is removed in
    /// the delete phase, or moved by the local moves that open the files phase.
    fn free(&mut self, path: &Path) {
        self.claimed.remove(path);
        self.freed.insert(path.to_owned());
    }

    fn new_remote(&mut self, id: &DriveItemId, w: &Wanted, local: Option<&LocalMetadata>) {
        let local = if self.freed.contains(&w.path) {
            None
        } else {
            local
        };
        let taken = self.claimed.contains(&w.path);
        self.claimed.insert(w.path.clone());
        let folder = w.item.kind == ItemKind::Folder;
        match local {
            _ if taken => self.keep(&w.path, ConflictReason::TypeClash),
            None if folder => self.dirs.push(Op::MakeLocalDir(id.clone())),
            None => self.files.push(Op::Download(id.clone())),
            Some(meta) if meta.is_dir && folder => self.files.push(Op::Record(id.clone())),
            Some(meta) if !meta.is_dir && !folder => {
                self.files.push(Op::DownloadOrAdopt(id.clone()))
            }
            Some(_) => self.keep(&w.path, ConflictReason::TypeClash),
        }
    }

    fn keep(&mut self, path: &Path, reason: ConflictReason) {
        self.claimed.insert(path.to_owned());
        self.files.push(Op::Keep {
            path: path.to_owned(),
            reason,
        });
    }

    fn finish(mut self, remote: BTreeMap<DriveItemId, Wanted>, tracked_files: usize) -> Plan {
        // Parents before children; moves were already planned in that order.
        self.dirs.sort_by_key(|op| match op {
            Op::MakeRemoteDir { path, .. } => path.components().count(),
            Op::MakeLocalDir(id) => remote.get(id).map_or(0, |w| w.path.components().count()),
            _ => 0,
        });
        self.cleanup
            .sort_by_key(|(path, _)| std::cmp::Reverse(path.components().count()));
        let ops = self
            .delete
            .into_iter()
            .chain(self.dirs)
            .chain(self.files)
            .chain(self.cleanup.into_iter().map(|(_, op)| op))
            .collect();
        Plan {
            ops,
            remote,
            deletions: self.deletions,
            tracked_files,
        }
    }
}

/// Folder moves are resolved first, shallowest first, and every path below a
/// moved folder is rewritten, so the items inside do not look moved one by one.
///
/// A move in Drive waits while a folder above it has a move pending, or while
/// its destination is a folder that is itself about to move away. Folders
/// that trade places (a cycle) cannot wait on each other: one of them steps
/// aside under a temporary name first.
fn follow_folder_moves(
    planner: &mut Planner,
    base: &mut BTreeMap<DriveItemId, SyncedItem>,
    remote: &mut BTreeMap<DriveItemId, Wanted>,
    local: &mut BTreeMap<PathBuf, LocalMetadata>,
) {
    let mut pending: Vec<DriveItemId> = base
        .values()
        .filter(|b| b.kind == SyncedKind::Folder)
        .map(|b| b.id.clone())
        .collect();
    while !pending.is_empty() {
        pending.sort_by_key(|id| base[id].path.components().count());
        // Not decided yet in this round or an earlier one.
        let mut open: HashSet<DriveItemId> = pending.iter().cloned().collect();
        // A waiting move, and the folder whose place it waits for.
        let mut waits_on: HashMap<DriveItemId, DriveItemId> = HashMap::new();
        let mut waiting = Vec::new();
        let mut progress = false;
        for id in std::mem::take(&mut pending) {
            let (b_path, inode) = (base[&id].path.clone(), base[&id].local_inode);
            let Some(w_path) = remote.get(&id).map(|w| w.path.clone()) else {
                open.remove(&id);
                continue;
            };
            let here = local.get(&b_path).is_some_and(|m| m.is_dir);
            if w_path != b_path && here {
                // Moved in Drive.
                let above_moves = open.iter().any(|other| {
                    other != &id
                        && b_path.starts_with(&base[other].path)
                        && moves_in_drive(other, base, remote, local)
                });
                if above_moves {
                    waiting.push(id);
                } else if !local.contains_key(&w_path) {
                    move_folder(planner, base, local, &id, &b_path, &w_path);
                    open.remove(&id);
                    progress = true;
                } else if let Some(leaving) = base
                    .values()
                    .find(|o| {
                        o.path == w_path
                            && o.kind == SyncedKind::Folder
                            && open.contains(&o.id)
                            && moves_in_drive(&o.id, base, remote, local)
                    })
                    .map(|o| o.id.clone())
                {
                    waits_on.insert(id.clone(), leaving);
                    waiting.push(id);
                } else {
                    // Something stays there: reported as a clash.
                    open.remove(&id);
                }
                continue;
            }
            open.remove(&id);
            if w_path == b_path && !here {
                // Moved locally?
                let known: HashSet<&PathBuf> = remote.values().map(|w| &w.path).collect();
                let found = local
                    .iter()
                    .find(|(path, meta)| {
                        meta.is_dir && meta.inode == inode && !known.contains(path)
                    })
                    .map(|(path, _)| path.clone());
                if let Some(to) = found {
                    planner.dirs.push(Op::MoveRemote {
                        id: id.clone(),
                        to: to.clone(),
                    });
                    for w in remote.values_mut() {
                        w.path = replace_prefix(&w.path, &b_path, &to);
                    }
                    for b in base.values_mut() {
                        b.path = replace_prefix(&b.path, &b_path, &to);
                    }
                }
            }
        }
        pending = waiting;
        if pending.is_empty() || progress {
            continue;
        }
        // Nothing could move: folders trading places, unless what they wait
        // for will not leave after all.
        let Some(id) = on_cycle(&pending, &waits_on) else {
            break;
        };
        let from = base[&id].path.clone();
        let aside = aside_path(&from, &id, &|path| {
            local.contains_key(path) || remote.values().any(|w| w.path == path)
        });
        move_folder(planner, base, local, &id, &from, &aside);
    }
}

/// Whether a tracked folder that is here moved in Drive.
fn moves_in_drive(
    id: &DriveItemId,
    base: &BTreeMap<DriveItemId, SyncedItem>,
    remote: &BTreeMap<DriveItemId, Wanted>,
    local: &BTreeMap<PathBuf, LocalMetadata>,
) -> bool {
    let path = &base[id].path;
    remote.get(id).is_some_and(|w| &w.path != path) && local.get(path).is_some_and(|m| m.is_dir)
}

/// Plans a local folder move and rewrites every path below it.
fn move_folder(
    planner: &mut Planner,
    base: &mut BTreeMap<DriveItemId, SyncedItem>,
    local: &mut BTreeMap<PathBuf, LocalMetadata>,
    id: &DriveItemId,
    from: &Path,
    to: &Path,
) {
    planner.dirs.push(Op::MoveLocal {
        id: id.clone(),
        from: from.to_owned(),
        to: to.to_owned(),
    });
    rename_prefix(local, from, to);
    for b in base.values_mut() {
        b.path = replace_prefix(&b.path, from, to);
    }
}

/// A waiting folder move that is part of a cycle of moves waiting on each
/// other, if there is one.
fn on_cycle(
    waiting: &[DriveItemId],
    waits_on: &HashMap<DriveItemId, DriveItemId>,
) -> Option<DriveItemId> {
    waiting.iter().find_map(|start| {
        let mut seen = HashSet::from([start]);
        let mut current = start;
        while let Some(next) = waits_on.get(current) {
            if !seen.insert(next) {
                return Some(next.clone());
            }
            current = next;
        }
        None
    })
}

/// A folder deleted locally goes to the trash as one item, but only if all
/// of it is gone and nothing in it changed in Drive meanwhile (that change
/// would be lost). Returns the items handled here.
fn trash_deleted_folders(
    planner: &mut Planner,
    base: &BTreeMap<DriveItemId, SyncedItem>,
    remote: &BTreeMap<DriveItemId, Wanted>,
    local: &BTreeMap<PathBuf, LocalMetadata>,
    missing: MissingFiles,
) -> HashSet<DriveItemId> {
    let mut handled = HashSet::new();
    if missing == MissingFiles::Restore {
        return handled;
    }
    let mut folders: Vec<&SyncedItem> = base
        .values()
        .filter(|b| b.kind == SyncedKind::Folder && !local.contains_key(&b.path))
        .filter(|b| remote.get(&b.id).is_some_and(|w| w.path == b.path))
        .collect();
    folders.sort_by_key(|b| b.path.components().count());
    for folder in folders {
        if handled.contains(&folder.id) {
            continue; // Inside a folder already trashed.
        }
        let inside = |path: &Path| path != folder.path && path.starts_with(&folder.path);
        let tracked: Vec<&SyncedItem> = base.values().filter(|b| inside(&b.path)).collect();
        let untouched = tracked.iter().all(|b| {
            !local.contains_key(&b.path)
                && remote
                    .get(&b.id)
                    .is_none_or(|w| w.path == b.path && !remote_changed(b, &w.item))
        });
        let added_in_drive = remote
            .iter()
            .any(|(id, w)| inside(&w.path) && !base.contains_key(id));
        if !untouched || added_in_drive {
            continue;
        }
        planner.deletions += tracked
            .iter()
            .filter(|b| b.kind != SyncedKind::Folder)
            .count();
        planner.delete.push(Op::Trash(folder.id.clone()));
        handled.insert(folder.id.clone());
        for b in tracked {
            handled.insert(b.id.clone());
            planner.delete.push(Op::Forget(b.id.clone()));
        }
    }
    handled
}

pub(super) fn remote_changed(synced: &SyncedItem, item: &DriveItem) -> bool {
    match &item.kind {
        ItemKind::File { md5: Some(md5), .. } => synced.remote_md5.as_ref() != Some(md5),
        _ => synced.remote_modified != item.modified,
    }
}

fn root_of<'r>(roots: &'r [Root], path: &Path) -> Option<&'r Root> {
    roots
        .iter()
        .filter(|root| path.starts_with(&root.path))
        .max_by_key(|root| root.path.components().count())
}

pub(super) fn replace_prefix(path: &Path, from: &Path, to: &Path) -> PathBuf {
    match path.strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.to_owned(),
        Ok(rest) => to.join(rest),
        Err(_) => path.to_owned(),
    }
}

fn rename_prefix(local: &mut BTreeMap<PathBuf, LocalMetadata>, from: &Path, to: &Path) {
    let moved: Vec<PathBuf> = local
        .keys()
        .filter(|p| p.starts_with(from))
        .cloned()
        .collect();
    for path in moved {
        if let Some(meta) = local.remove(&path) {
            local.insert(replace_prefix(&path, from, to), meta);
        }
    }
}
