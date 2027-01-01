use std::time::SystemTime;

use nextgdrive_domain::DriveItemId;
use nextgdrive_domain::local_name::is_ignored;

use super::PortError;

/// Where a staged file's content goes once uploaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StagedTarget {
    /// A new version of this Drive file, which was at `base_version` (its MD5)
    /// when editing began.
    Existing {
        id: DriveItemId,
        base_version: String,
    },
    /// A new file in this Drive folder.
    New { parent: DriveItemId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFile {
    /// Unique, and stable across restarts.
    pub key: String,
    /// Name in Drive.
    pub name: String,
    pub target: StagedTarget,
    pub modified: SystemTime,
    /// The id the file this creates in Drive has, or will have: chosen and
    /// saved before uploading, so that if Drive's answer is lost the next try
    /// finds the file already there instead of creating another.
    pub reserved: Option<DriveItemId>,
}

impl StagedFile {
    /// Whether it is ever uploaded: editors' temporary files and the like
    /// only live here.
    pub fn is_uploaded(&self) -> bool {
        !is_ignored(&self.name)
    }
}

/// Local content of streamed files being written, kept until it is safely
/// in Drive. Survives restarts, so nothing written is lost if uploading fails.
pub trait StagingArea: Sync {
    /// Starts an empty staged file.
    fn create(&self, file: &StagedFile) -> Result<(), PortError>;

    /// Starts an empty content that is not a staged file yet: `list` leaves
    /// it out until `update` describes it. For content copied here before it
    /// is edited, which must never be uploaded if only part of it arrived.
    fn begin(&self, key: &str) -> Result<(), PortError>;

    /// Saves the details (name, target) of a staged file.
    fn update(&self, file: &StagedFile) -> Result<(), PortError>;

    /// Everything staged, e.g. left from before a restart.
    fn list(&self) -> Result<Vec<StagedFile>, PortError>;

    fn len(&self, key: &str) -> Result<u64, PortError>;

    fn read_at(&self, key: &str, offset: u64, size: usize) -> Result<Vec<u8>, PortError>;

    fn write_at(&self, key: &str, offset: u64, data: &[u8]) -> Result<(), PortError>;

    fn set_len(&self, key: &str, len: u64) -> Result<(), PortError>;

    fn remove(&self, key: &str) -> Result<(), PortError>;
}
