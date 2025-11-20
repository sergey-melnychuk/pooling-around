//! # Pooling Around
//!
//! A production-ready generic async resource pool for Rust with automatic resource management,
//! configurable limits, lifecycle management, and optional resource validation.
//!
//! ## Features
//!
//! - 🚀 **Async/Await Support**: Built on Tokio for high-performance async operations
//! - 🔄 **Automatic Resource Management**: Resources are automatically returned to the pool when guards are dropped
//! - ⚙️ **Configurable Limits**: Set minimum and maximum pool sizes
//! - ⏱️ **Lifecycle Management**: Automatic cleanup of expired and idle resources
//! - ⏰ **Timeout Support**: Configurable timeouts for resource acquisition
//! - 📊 **Statistics**: Monitor pool usage with built-in statistics
//! - 🔒 **Thread-Safe**: Fully thread-safe and can be shared across tasks
//! - 🎯 **Type-Safe**: Leverages Rust's type system for safety
//! - ✅ **Resource Validation**: Optional trait-based resource validation
//! - 🔁 **Retry Logic**: Configurable retry attempts for resource creation
//! - 📈 **Observability**: Optional tracing support for monitoring

mod config;
mod error;
mod guard;
mod pool;
mod validation;

pub use config::{PoolConfig, PoolStats};
pub use error::PoolError;
pub use guard::PooledGuard;
pub use pool::{Pool, PoolBuilder};
pub use validation::{async_trait, ResourceValidator};

#[cfg(test)]
mod tests;
