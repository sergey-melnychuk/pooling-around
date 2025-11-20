use thiserror::Error;

/// Error types for the resource pool
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PoolError {
    #[error("Pool is full, cannot create new resource")]
    PoolFull,
    #[error("Failed to create resource: {0}")]
    CreationFailed(String),
    #[error("Timeout waiting for resource: {0}")]
    Timeout(String),
    #[error("Resource is invalid")]
    InvalidResource,
    #[error("Invalid configuration: {0}")]
    InvalidConfiguration(String),
    #[error("Pool is closed")]
    PoolClosed,
    #[error("Close operation timed out")]
    CloseTimeout,
}
