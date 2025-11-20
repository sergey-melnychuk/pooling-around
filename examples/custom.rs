use pooling_around::{PoolBuilder, PoolError};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

// Expensive resource that requires initialization
struct ExpensiveResource {
    id: u64,
    created_at: Instant,
    #[allow(dead_code)]
    _buffer: Vec<u8>, // Simulated buffer to show resource has memory overhead
    // Simulate some state that might become invalid
    is_valid: bool,
}

impl ExpensiveResource {
    fn process(&mut self, input: &str) -> Result<String, PoolError> {
        if !self.is_valid {
            return Err(PoolError::InvalidResource);
        }

        // Simulate processing
        let result = format!(
            "Processed '{}' with resource {} (age: {}s)",
            input,
            self.id,
            self.created_at.elapsed().as_secs()
        );
        Ok(result)
    }

    // Health check - verify resource is still usable
    fn is_healthy(&self) -> bool {
        self.is_valid && self.created_at.elapsed() < Duration::from_secs(3600)
    }

    // Simulate resource becoming invalid (e.g., connection dropped, file closed)
    fn invalidate(&mut self) {
        self.is_valid = false;
    }
}

static RESOURCE_COUNTER: AtomicU64 = AtomicU64::new(0);

async fn create_expensive_resource() -> Result<ExpensiveResource, PoolError> {
    // Simulate expensive initialization (e.g., loading model, opening file, etc.)
    tokio::time::sleep(Duration::from_millis(100)).await;

    let id = RESOURCE_COUNTER.fetch_add(1, Ordering::Relaxed);

    // Simulate occasional creation failures
    if id % 10 == 0 {
        return Err(PoolError::CreationFailed(
            "Simulated creation failure".to_string(),
        ));
    }

    Ok(ExpensiveResource {
        id,
        created_at: Instant::now(),
        _buffer: vec![0; 1024 * 1024], // 1MB buffer
        is_valid: true,
    })
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    println!("Custom Resource Pooling Example");
    println!("This example demonstrates pooling expensive resources with health checks.\n");

    let pool = PoolBuilder::new(create_expensive_resource)
        .max_size(5)
        .min_size(1)
        .max_idle_time(Duration::from_secs(300))
        .max_lifetime(Duration::from_secs(3600))
        .acquire_timeout(Duration::from_secs(30))
        .build()?;

    // Process items with retry logic for invalid resources
    let items = vec!["item1", "item2", "item3", "item4", "item5", "item6"];
    let mut handles = vec![];

    for item in items {
        let pool = pool.clone();
        let item = item.to_string();
        let handle = tokio::spawn(async move {
            // Retry logic for invalid resources
            let mut retries = 3;
            loop {
                let mut resource = pool.acquire().await?;

                // Health check before use
                if !resource.is_healthy() {
                    resource.invalidate();
                    drop(resource); // Return invalid resource to pool (will be cleaned up)

                    retries -= 1;
                    if retries == 0 {
                        return Err(PoolError::InvalidResource);
                    }
                    continue;
                }

                // Use the resource
                match resource.process(&item) {
                    Ok(result) => return Ok(result),
                    Err(PoolError::InvalidResource) => {
                        resource.invalidate();
                        drop(resource);
                        retries -= 1;
                        if retries == 0 {
                            return Err(PoolError::InvalidResource);
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
        });
        handles.push(handle);
    }

    // Collect results
    let mut success = 0;
    for handle in handles {
        match handle.await {
            Ok(Ok(result)) => {
                println!("{}", result);
                success += 1;
            }
            Ok(Err(e)) => eprintln!("Processing failed: {}", e),
            Err(e) => eprintln!("Task panicked: {}", e),
        }
    }

    println!("\nSuccessfully processed {} items", success);

    // Monitor pool
    let stats = pool.stats().await;
    println!(
        "Pool stats: {} available, {} in use, {} total (max: {})",
        stats.available, stats.in_use, stats.total, stats.max_size
    );

    Ok(())
}
