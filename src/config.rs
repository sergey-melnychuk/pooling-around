use crate::error::PoolError;
use std::time::Duration;

/// Configuration for the resource pool
#[derive(Debug, Clone)]
pub struct PoolConfig {
    /// Maximum number of resources in the pool
    pub max_size: usize,
    /// Minimum number of resources to maintain
    pub min_size: usize,
    /// Maximum time to wait for a resource
    pub acquire_timeout: Duration,
    /// Maximum idle time before a resource is evicted
    pub max_idle_time: Duration,
    /// Maximum lifetime of a resource
    pub max_lifetime: Duration,
    /// Number of retry attempts for resource creation
    pub creation_retries: u32,
    /// Delay between retry attempts
    pub retry_delay: Duration,
    /// Timeout for pool close operation
    pub close_timeout: Duration,
}

impl Default for PoolConfig {
    fn default() -> Self {
        Self {
            max_size: 10,
            min_size: 1,
            acquire_timeout: Duration::from_secs(30),
            max_idle_time: Duration::from_secs(300),
            max_lifetime: Duration::from_secs(3600),
            creation_retries: 0,
            retry_delay: Duration::from_millis(100),
            close_timeout: Duration::from_secs(30),
        }
    }
}

impl PoolConfig {
    /// Validate the configuration
    pub fn validate(&self) -> Result<(), PoolError> {
        if self.max_size == 0 {
            return Err(PoolError::InvalidConfiguration(
                "max_size must be greater than 0".to_string(),
            ));
        }

        if self.min_size > self.max_size {
            return Err(PoolError::InvalidConfiguration(
                "min_size cannot be greater than max_size".to_string(),
            ));
        }

        if self.acquire_timeout.is_zero() {
            return Err(PoolError::InvalidConfiguration(
                "acquire_timeout must be greater than 0".to_string(),
            ));
        }

        if self.max_lifetime.is_zero() {
            return Err(PoolError::InvalidConfiguration(
                "max_lifetime must be greater than 0".to_string(),
            ));
        }

        Ok(())
    }
}

/// Pool statistics
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolStats {
    /// Number of resources available in the pool
    pub available: usize,
    /// Number of resources currently in use
    pub in_use: usize,
    /// Total number of resources (available + in_use)
    pub total: usize,
    /// Maximum pool size
    pub max_size: usize,
}
