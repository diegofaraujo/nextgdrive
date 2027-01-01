use std::error::Error;

use thiserror::Error;

/// Failure of an adapter behind a port. Opaque to the application layer,
/// except for how the service took the request.
#[derive(Debug, Error)]
#[error("{source}")]
pub struct PortError {
    source: Box<dyn Error + Send + Sync>,
    reason: Reason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reason {
    Other,
    Unreachable,
    Refused,
}

impl PortError {
    fn with(reason: Reason, source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self {
            source: source.into(),
            reason,
        }
    }

    pub fn new(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self::with(Reason::Other, source)
    }

    /// The service did not answer: no internet, or the connection dropped.
    pub fn unreachable(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self::with(Reason::Unreachable, source)
    }

    /// The service refused the request as it was made, and did nothing.
    pub fn refused(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self::with(Reason::Refused, source)
    }

    pub fn is_unreachable(&self) -> bool {
        self.reason == Reason::Unreachable
    }

    pub fn is_refused(&self) -> bool {
        self.reason == Reason::Refused
    }
}
