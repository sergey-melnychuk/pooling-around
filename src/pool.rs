use crate::{config::PoolConfig, error::PoolError, guard::PooledGuard};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, watch, Mutex, Notify, Semaphore};
use tokio::task::JoinHandle;
use tokio::time::timeout;

#[cfg(feature = "observability")]
use tracing::{debug, error, info, instrument, trace, warn};

/// Internal state of a pooled resource
struct PooledResource<T> {
    resource: T,
    created_at: Instant,
    last_used_at: Instant,
}

impl<T> PooledResource<T> {
    fn new(resource: T) -> Self {
        let now = Instant::now();
        Self {
            resource,
            created_at: now,
            last_used_at: now,
        }
    }

    fn touch(&mut self) {
        self.last_used_at = Instant::now();
    }

    fn is_idle(&self, max_idle: Duration) -> bool {
        self.last_used_at.elapsed() > max_idle
    }

    fn is_expired(&self, max_lifetime: Duration) -> bool {
        self.created_at.elapsed() > max_lifetime
    }
}

/// A generic async resource pool
pub struct Pool<T, E> {
    config: PoolConfig,
    factory: Arc<dyn Fn() -> E + Send + Sync>,
    available: Arc<Mutex<VecDeque<PooledResource<T>>>>,
    pub(crate) in_use: Arc<Mutex<usize>>,
    semaphore: Arc<Semaphore>,
    release_tx: mpsc::UnboundedSender<T>,
    shutdown_tx: watch::Sender<bool>,
    closed: Arc<AtomicBool>,
    all_released: Arc<Notify>,
    _background_task: Arc<JoinHandle<()>>,
    _phantom: std::marker::PhantomData<E>,
}

impl<T, E> Pool<T, E>
where
    T: Send + Sync + 'static,
    E: std::future::Future<Output = Result<T, PoolError>> + Send + 'static,
{
    /// Create a new resource pool with a factory function
    #[cfg_attr(feature = "observability", instrument(skip_all))]
    pub fn new<F>(factory: F, config: PoolConfig) -> Self
    where
        F: Fn() -> E + Send + Sync + 'static,
    {
        #[cfg(feature = "observability")]
        info!(
            "Creating new pool with max_size={}, min_size={}",
            config.max_size, config.min_size
        );

        let semaphore = Arc::new(Semaphore::new(config.max_size));
        let (release_tx, mut release_rx) = mpsc::unbounded_channel();
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let available = Arc::new(Mutex::new(VecDeque::new()));
        let in_use = Arc::new(Mutex::new(0));
        let closed = Arc::new(AtomicBool::new(false));
        let all_released = Arc::new(Notify::new());

        // Spawn background task to handle resource releases
        let available_clone = Arc::clone(&available);
        let in_use_clone = Arc::clone(&in_use);
        let config_clone = config.clone();
        let all_released_clone = Arc::clone(&all_released);

        let background_task = tokio::spawn(async move {
            #[cfg(feature = "observability")]
            trace!("Background task started");

            loop {
                tokio::select! {
                    resource = release_rx.recv() => {
                        match resource {
                            Some(resource) => {
                                Self::release_resource_internal(
                                    resource,
                                    &available_clone,
                                    &in_use_clone,
                                    &config_clone,
                                    &all_released_clone,
                                )
                                .await;
                            }
                            None => {
                                #[cfg(feature = "observability")]
                                trace!("Release channel closed, exiting background task");
                                break;
                            }
                        }
                    }
                    _ = shutdown_rx.changed() => {
                        // Check if shutdown was signaled
                        if *shutdown_rx.borrow() {
                            #[cfg(feature = "observability")]
                            trace!("Shutdown signal received, processing remaining resources");
                            // Shutdown signal received, exit after processing remaining resources
                            // Process any remaining resources in the channel
                            while let Ok(resource) = release_rx.try_recv() {
                                Self::release_resource_internal(
                                    resource,
                                    &available_clone,
                                    &in_use_clone,
                                    &config_clone,
                                    &all_released_clone,
                                )
                                .await;
                            }
                            break;
                        }
                    }
                }
            }

            #[cfg(feature = "observability")]
            trace!("Background task exited");
        });

        Self {
            config,
            factory: Arc::new(factory),
            available,
            in_use,
            semaphore,
            release_tx,
            shutdown_tx,
            closed,
            all_released,
            _background_task: Arc::new(background_task),
            _phantom: std::marker::PhantomData,
        }
    }

    /// Acquire a resource from the pool
    #[cfg_attr(feature = "observability", instrument(skip_all))]
    pub async fn acquire(&self) -> Result<PooledGuard<T, E>, PoolError> {
        // Check if pool is closed
        if self.closed.load(Ordering::Acquire) {
            #[cfg(feature = "observability")]
            warn!("Attempted to acquire from closed pool");
            return Err(PoolError::PoolClosed);
        }

        #[cfg(feature = "observability")]
        trace!("Attempting to acquire resource");

        // Wait for permit (with timeout)
        let permit = timeout(
            self.config.acquire_timeout,
            self.semaphore.clone().acquire_owned(),
        )
        .await
        .map_err(|_| {
            #[cfg(feature = "observability")]
            warn!("Acquire timeout after {:?}", self.config.acquire_timeout);
            PoolError::Timeout("Acquire timeout".to_string())
        })?
        .map_err(|_| PoolError::PoolFull)?;

        // Try to get an available resource
        {
            let mut available = self.available.lock().await;
            self.cleanup_expired(&mut available).await;

            // Try to get an existing resource
            while let Some(mut pooled) = available.pop_front() {
                // Check if resource is still valid
                if pooled.is_expired(self.config.max_lifetime) {
                    #[cfg(feature = "observability")]
                    trace!("Skipping expired resource");
                    continue; // Skip expired resources
                }

                pooled.touch();
                let resource = pooled.resource;
                drop(available); // Release lock before acquiring in_use

                // Note: Resource validation should be implemented by the user
                // either in the factory function or by checking resources before use.
                // See the ResourceValidator trait for optional validation support.

                *self.in_use.lock().await += 1;
                #[cfg(feature = "observability")]
                trace!("Reusing existing resource");
                return Ok(PooledGuard::new(resource, self.clone(), permit));
            }
        }

        // No available resource, create a new one with retry logic
        #[cfg(feature = "observability")]
        trace!("Creating new resource");
        let resource = self.create_resource_with_retry().await?;

        *self.in_use.lock().await += 1;
        #[cfg(feature = "observability")]
        trace!("Resource acquired successfully");

        Ok(PooledGuard::new(resource, self.clone(), permit))
    }

    /// Create a resource with retry logic
    #[cfg_attr(feature = "observability", instrument(skip_all))]
    async fn create_resource_with_retry(&self) -> Result<T, PoolError> {
        let mut last_error = None;

        for attempt in 0..=self.config.creation_retries {
            match (self.factory)().await {
                Ok(resource) => {
                    #[cfg(feature = "observability")]
                    if attempt > 0 {
                        info!("Resource created successfully after {} retries", attempt);
                    }
                    return Ok(resource);
                }
                Err(e) => {
                    #[cfg(feature = "observability")]
                    warn!(
                        "Resource creation failed (attempt {}/{}): {}",
                        attempt + 1,
                        self.config.creation_retries + 1,
                        e
                    );
                    last_error = Some(e);

                    // Wait before retrying (except on last attempt)
                    if attempt < self.config.creation_retries {
                        tokio::time::sleep(self.config.retry_delay).await;
                    }
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            PoolError::CreationFailed("Resource creation failed after retries".to_string())
        }))
    }

    /// Release a resource back to the pool (internal method)
    #[cfg_attr(feature = "observability", instrument(skip_all))]
    pub(crate) fn release_resource(&self, resource: T) -> Result<(), mpsc::error::SendError<T>> {
        if self.closed.load(Ordering::Acquire) {
            #[cfg(feature = "observability")]
            trace!("Pool is closed, dropping resource");
            // Pool is closed, just drop the resource
            drop(resource);
            // Still need to decrement in_use
            let in_use = self.in_use.clone();
            let all_released = self.all_released.clone();
            tokio::spawn(async move {
                let mut guard = in_use.lock().await;
                *guard = guard.saturating_sub(1);
                if *guard == 0 {
                    all_released.notify_one();
                }
            });
            return Ok(());
        }

        self.release_tx.send(resource).inspect_err(|_e| {
            #[cfg(feature = "observability")]
            error!("Failed to send resource to release channel, decrementing in_use counter");
            // If the channel is closed (background task died), we still need to decrement in_use
            // This is a fallback to prevent counter leaks
            let in_use = self.in_use.clone();
            let all_released = self.all_released.clone();
            tokio::spawn(async move {
                let mut guard = in_use.lock().await;
                *guard = guard.saturating_sub(1);
                if *guard == 0 {
                    all_released.notify_one();
                }
            });
        })
    }

    /// Internal method to release a resource
    async fn release_resource_internal(
        resource: T,
        available: &Arc<Mutex<VecDeque<PooledResource<T>>>>,
        in_use: &Arc<Mutex<usize>>,
        config: &PoolConfig,
        all_released: &Arc<Notify>,
    ) {
        let mut available_guard = available.lock().await;
        let mut in_use_guard = in_use.lock().await;

        *in_use_guard = in_use_guard.saturating_sub(1);

        // Only add back if pool isn't full
        if available_guard.len() + *in_use_guard < config.max_size {
            available_guard.push_back(PooledResource::new(resource));
            #[cfg(feature = "observability")]
            trace!(
                "Resource returned to pool (available: {}, in_use: {})",
                available_guard.len(),
                *in_use_guard
            );
        } else {
            #[cfg(feature = "observability")]
            trace!("Pool is full, dropping resource");
            // Otherwise, resource is dropped (pool is full)
        }

        // Notify if all resources are released
        if *in_use_guard == 0 {
            all_released.notify_one();
        }
    }

    /// Clean up expired and idle resources
    async fn cleanup_expired(&self, available: &mut VecDeque<PooledResource<T>>) {
        let initial_len = available.len();

        // Remove expired resources first
        available.retain(|pooled| !pooled.is_expired(self.config.max_lifetime));

        let expired_count = initial_len - available.len();
        if expired_count > 0 {
            #[cfg(feature = "observability")]
            debug!("Removed {} expired resources", expired_count);
        }

        // Then remove idle resources, but keep at least min_size
        let in_use = *self.in_use.lock().await;
        let total = available.len() + in_use;

        if total > self.config.min_size {
            let max_to_remove = total - self.config.min_size;
            let mut removed = 0;
            let before_idle = available.len();

            available.retain(|pooled| {
                if removed < max_to_remove && pooled.is_idle(self.config.max_idle_time) {
                    removed += 1;
                    false
                } else {
                    true
                }
            });

            let idle_count = before_idle - available.len();
            if idle_count > 0 {
                #[cfg(feature = "observability")]
                debug!("Removed {} idle resources", idle_count);
            }
        }
    }

    /// Get current pool statistics
    #[cfg_attr(feature = "observability", instrument(skip_all))]
    pub async fn stats(&self) -> crate::config::PoolStats {
        let available = self.available.lock().await;
        let in_use = self.in_use.lock().await;

        crate::config::PoolStats {
            available: available.len(),
            in_use: *in_use,
            total: available.len() + *in_use,
            max_size: self.config.max_size,
        }
    }

    /// Check if the pool is closed
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Close the pool and wait for all resources to be released
    ///
    /// This will:
    /// 1. Mark the pool as closed
    /// 2. Signal the background task to shut down
    /// 3. Wait for all resources to be released (with timeout)
    /// 4. Clear available resources
    #[cfg_attr(feature = "observability", instrument(skip_all))]
    pub async fn close(&self) -> Result<(), PoolError> {
        #[cfg(feature = "observability")]
        info!("Closing pool");

        // Mark pool as closed
        self.closed.store(true, Ordering::Release);

        // Signal shutdown to background task
        let _ = self.shutdown_tx.send(true);

        // Close the release channel to prevent new releases
        drop(self.release_tx.clone());

        // Wait for all resources to be released with timeout
        let in_use_initial = *self.in_use.lock().await;
        if in_use_initial > 0 {
            #[cfg(feature = "observability")]
            info!("Waiting for {} resources to be released", in_use_initial);

            // Use Notify for efficient waiting
            let all_released = self.all_released.clone();
            let in_use = self.in_use.clone();

            let wait_result = timeout(self.config.close_timeout, async {
                loop {
                    let current_in_use = *in_use.lock().await;
                    if current_in_use == 0 {
                        break;
                    }
                    all_released.notified().await;
                }
            })
            .await;

            match wait_result {
                Ok(_) => {
                    #[cfg(feature = "observability")]
                    info!("All resources released successfully");
                }
                Err(_) => {
                    #[cfg(feature = "observability")]
                    warn!(
                        "Close timeout after {:?}, some resources may still be in use",
                        self.config.close_timeout
                    );
                    return Err(PoolError::CloseTimeout);
                }
            }
        }

        // Clear available resources
        let mut available = self.available.lock().await;
        #[cfg(feature = "observability")]
        let cleared_count = available.len();
        available.clear();

        #[cfg(feature = "observability")]
        info!(
            "Pool closed (cleared {} available resources)",
            cleared_count
        );

        Ok(())
    }
}

impl<T, E> Clone for Pool<T, E> {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            factory: Arc::clone(&self.factory),
            available: Arc::clone(&self.available),
            in_use: Arc::clone(&self.in_use),
            semaphore: Arc::clone(&self.semaphore),
            release_tx: self.release_tx.clone(),
            shutdown_tx: self.shutdown_tx.clone(),
            closed: Arc::clone(&self.closed),
            all_released: Arc::clone(&self.all_released),
            _background_task: Arc::clone(&self._background_task),
            _phantom: std::marker::PhantomData,
        }
    }
}

/// Builder for creating a resource pool with a fluent API
pub struct PoolBuilder<T, E> {
    factory: Option<Box<dyn Fn() -> E + Send + Sync>>,
    config: PoolConfig,
    _phantom: std::marker::PhantomData<T>,
}

impl<T, E> PoolBuilder<T, E>
where
    T: Send + Sync + 'static,
    E: std::future::Future<Output = Result<T, PoolError>> + Send + 'static,
{
    pub fn new<F>(factory: F) -> Self
    where
        F: Fn() -> E + Send + Sync + 'static,
    {
        Self {
            factory: Some(Box::new(factory)),
            config: PoolConfig::default(),
            _phantom: std::marker::PhantomData,
        }
    }

    pub fn max_size(mut self, size: usize) -> Self {
        self.config.max_size = size;
        self
    }

    pub fn min_size(mut self, size: usize) -> Self {
        self.config.min_size = size;
        self
    }

    pub fn acquire_timeout(mut self, timeout: Duration) -> Self {
        self.config.acquire_timeout = timeout;
        self
    }

    pub fn max_idle_time(mut self, time: Duration) -> Self {
        self.config.max_idle_time = time;
        self
    }

    pub fn max_lifetime(mut self, lifetime: Duration) -> Self {
        self.config.max_lifetime = lifetime;
        self
    }

    /// Set the number of retry attempts for resource creation
    pub fn creation_retries(mut self, retries: u32) -> Self {
        self.config.creation_retries = retries;
        self
    }

    /// Set the delay between retry attempts
    pub fn retry_delay(mut self, delay: Duration) -> Self {
        self.config.retry_delay = delay;
        self
    }

    /// Set the timeout for the close operation
    pub fn close_timeout(mut self, timeout: Duration) -> Self {
        self.config.close_timeout = timeout;
        self
    }

    /// Build the pool with validation
    pub fn build(self) -> Result<Pool<T, E>, PoolError> {
        // Validate configuration
        self.config.validate()?;

        let factory = self.factory.expect("Factory must be set");
        Ok(Pool::new(factory, self.config))
    }
}
