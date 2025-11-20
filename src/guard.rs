use crate::pool::Pool;
use std::ops::{Deref, DerefMut};
use tokio::sync::OwnedSemaphorePermit;

/// A guard that holds a resource and returns it to the pool when dropped
pub struct PooledGuard<T, E>
where
    T: Send + Sync + 'static,
    E: std::future::Future<Output = Result<T, crate::PoolError>> + Send + 'static,
{
    resource: Option<T>,
    pool: Pool<T, E>,
    _permit: OwnedSemaphorePermit,
}

impl<T, E> PooledGuard<T, E>
where
    T: Send + Sync + 'static,
    E: std::future::Future<Output = Result<T, crate::PoolError>> + Send + 'static,
{
    pub(crate) fn new(resource: T, pool: Pool<T, E>, permit: OwnedSemaphorePermit) -> Self {
        Self {
            resource: Some(resource),
            pool,
            _permit: permit,
        }
    }

    /// Get a reference to the resource
    pub fn get(&self) -> &T {
        self.resource.as_ref().unwrap()
    }

    /// Get a mutable reference to the resource
    pub fn get_mut(&mut self) -> &mut T {
        self.resource.as_mut().unwrap()
    }

    /// Extract the resource (prevents it from being returned to the pool)
    /// Note: The permit is automatically released when the guard is dropped,
    /// but the in_use counter needs to be decremented manually.
    ///
    /// This method spawns a blocking task to decrement the counter, which works
    /// both inside and outside a tokio runtime context.
    pub fn into_inner(mut self) -> T {
        // Take the resource before dropping self
        let resource = self.resource.take().unwrap();
        // Manually decrement in_use counter since we're not returning the resource
        let pool = self.pool.clone();
        let in_use = pool.in_use.clone();

        // Use spawn_blocking to handle the async operation in a blocking context
        // This works both inside and outside a tokio runtime
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            // We're in a runtime, use spawn_blocking to avoid blocking the runtime
            let (tx, rx) = std::sync::mpsc::channel();
            handle.spawn(async move {
                let mut guard = in_use.lock().await;
                *guard = guard.saturating_sub(1);
                let _ = tx.send(());
            });
            // Wait with timeout to prevent deadlock
            let _ = rx.recv_timeout(std::time::Duration::from_secs(1));
        } else {
            // No runtime available, create a temporary runtime
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let mut guard = in_use.lock().await;
                *guard = guard.saturating_sub(1);
            });
        }
        resource
    }
}

impl<T, E> Drop for PooledGuard<T, E>
where
    T: Send + Sync + 'static,
    E: std::future::Future<Output = Result<T, crate::PoolError>> + Send + 'static,
{
    fn drop(&mut self) {
        if let Some(resource) = self.resource.take() {
            // Use a channel-based approach to avoid async drop issues
            let _ = self.pool.release_resource(resource);
        }
    }
}

impl<T, E> Deref for PooledGuard<T, E>
where
    T: Send + Sync + 'static,
    E: std::future::Future<Output = Result<T, crate::PoolError>> + Send + 'static,
{
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.get()
    }
}

impl<T, E> DerefMut for PooledGuard<T, E>
where
    T: Send + Sync + 'static,
    E: std::future::Future<Output = Result<T, crate::PoolError>> + Send + 'static,
{
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.get_mut()
    }
}
