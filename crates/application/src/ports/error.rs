use std::error::Error;

use thiserror::Error;

/// Failure of an adapter behind a port. Opaque to the application layer,
/// except for whether the service could be reached at all.
#[derive(Debug, Error)]
#[error("{source}")]
pub struct PortError {
    source: Box<dyn Error + Send + Sync>,
    unreachable: bool,
}

impl PortError {
    pub fn new(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self {
            source: source.into(),
            unreachable: false,
        }
    }

    /// The service did not answer: no internet, or the connection dropped.
    pub fn unreachable(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self {
            source: source.into(),
            unreachable: true,
        }
    }

    pub fn is_unreachable(&self) -> bool {
        self.unreachable
    }
}
