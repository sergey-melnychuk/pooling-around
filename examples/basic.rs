use pooling_around::{PoolBuilder, PoolError};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    println!("Basic Pool Usage Example");
    println!("This demonstrates the simplest use case of the pooling library.\n");

    // Create a pool with a factory function
    let pool = PoolBuilder::new(|| async {
        // Your resource creation logic here
        // In this example, we're just creating a simple number
        Ok(42u32)
    })
    .max_size(10)
    .min_size(2)
    .acquire_timeout(Duration::from_secs(30))
    .build()?;

    // Acquire a resource
    let guard = pool.acquire().await?;

    // Use the resource (automatically returned when guard is dropped)
    println!("Resource value: {}", *guard);

    // You can also get mutable access
    {
        let mut guard = pool.acquire().await?;
        *guard = 100;
        println!("Modified resource value: {}", *guard);
    } // guard is dropped here, resource is returned to pool

    // Acquire multiple resources concurrently
    let mut handles = vec![];
    for i in 0..5 {
        let pool = pool.clone();
        let handle = tokio::spawn(async move {
            let guard = pool.acquire().await?;
            Ok::<_, PoolError>((i, *guard))
        });
        handles.push(handle);
    }

    for handle in handles {
        match handle.await {
            Ok(Ok((id, value))) => println!("Task {} got resource: {}", id, value),
            Ok(Err(e)) => eprintln!("Error: {}", e),
            Err(e) => eprintln!("Task panicked: {}", e),
        }
    }

    // Check pool statistics
    let stats = pool.stats().await;
    println!("\nPool stats: {:?}", stats);
    println!("  Available: {}", stats.available);
    println!("  In use: {}", stats.in_use);
    println!("  Total: {}", stats.total);
    println!("  Max size: {}", stats.max_size);

    Ok(())
}
