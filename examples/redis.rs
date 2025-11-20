use pooling_around::{PoolBuilder, PoolError};
use std::time::Duration;

// Wrapper around a single Redis connection
// Using MultiplexedConnection for thread-safe concurrent access
struct RedisConnection {
    connection: redis::aio::MultiplexedConnection,
}

impl RedisConnection {
    async fn get(&mut self, key: &str) -> Result<Option<String>, PoolError> {
        let result: Option<String> = redis::cmd("GET")
            .arg(key)
            .query_async(&mut self.connection)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Redis GET failed: {}", e)))?;
        Ok(result)
    }

    async fn set(&mut self, key: &str, value: &str, ttl: Option<u64>) -> Result<(), PoolError> {
        let mut cmd = redis::cmd("SET");
        cmd.arg(key).arg(value);
        if let Some(ttl) = ttl {
            cmd.arg("EX").arg(ttl);
        }
        cmd.query_async::<()>(&mut self.connection)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Redis SET failed: {}", e)))?;
        Ok(())
    }

    #[allow(dead_code)]
    async fn exists(&mut self, key: &str) -> Result<bool, PoolError> {
        let result: i32 = redis::cmd("EXISTS")
            .arg(key)
            .query_async(&mut self.connection)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Redis EXISTS failed: {}", e)))?;
        Ok(result == 1)
    }

    // Health check
    async fn ping(&mut self) -> Result<bool, PoolError> {
        let result: String = redis::cmd("PING")
            .query_async(&mut self.connection)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Redis PING failed: {}", e)))?;
        Ok(result == "PONG")
    }
}

fn validate_redis_url(url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err("Redis URL cannot be empty".to_string());
    }

    if !url.starts_with("redis://") && !url.starts_with("rediss://") {
        return Err("Redis URL must start with 'redis://' or 'rediss://'".to_string());
    }

    Ok(())
}

async fn verify_redis_connection(redis_url: &str) -> Result<(), String> {
    println!("Verifying Redis connection...");

    let client = match redis::Client::open(redis_url) {
        Ok(client) => client,
        Err(e) => return Err(format!("Failed to create Redis client: {}", e)),
    };

    match client.get_multiplexed_async_connection().await {
        Ok(mut conn) => {
            // Try to ping the server
            match redis::cmd("PING").query_async::<String>(&mut conn).await {
                Ok(result) if result == "PONG" => {
                    println!("✓ Redis connection verified successfully");
                    Ok(())
                }
                Ok(_) => Err("Redis ping returned unexpected response".to_string()),
                Err(e) => Err(format!(
                    "Redis connection verification failed: {}. Make sure Redis is running and the URL is correct.",
                    e
                )),
            }
        }
        Err(e) => Err(format!(
            "Failed to connect to Redis: {}. Make sure Redis is running and the URL is correct.",
            e
        )),
    }
}

async fn create_redis_connection(redis_url: &str) -> Result<RedisConnection, PoolError> {
    let client = redis::Client::open(redis_url)
        .map_err(|e| PoolError::CreationFailed(format!("Redis client creation failed: {}", e)))?;

    // Create a multiplexed connection for concurrent access
    let connection = client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| PoolError::CreationFailed(format!("Redis connection failed: {}", e)))?;

    // Verify connection works
    let mut conn = connection.clone();
    redis::cmd("PING")
        .query_async::<String>(&mut conn)
        .await
        .map_err(|e| PoolError::CreationFailed(format!("Redis ping failed: {}", e)))?;

    Ok(RedisConnection { connection })
}

fn print_usage() {
    eprintln!("Usage: cargo run --example redis <REDIS_URL>");
    eprintln!("\nExample:");
    eprintln!("  cargo run --example redis redis://127.0.0.1/");
    eprintln!("\nNote:");
    eprintln!("  - Requires a Redis server");
    eprintln!("  - Start Redis: docker run -d -p 6379:6379 redis");
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        eprintln!("Error: REDIS_URL argument is required\n");
        print_usage();
        std::process::exit(1);
    }

    let redis_url = &args[1];

    // Validate URL format
    if let Err(e) = validate_redis_url(redis_url) {
        eprintln!("Error: Invalid Redis URL: {}\n", e);
        print_usage();
        std::process::exit(1);
    }

    println!("Redis Connection Pooling Example");
    println!("Connecting to: {}", redis_url);
    println!();

    // Verify server is reachable before proceeding
    if let Err(e) = verify_redis_connection(redis_url).await {
        eprintln!("Error: {}\n", e);
        print_usage();
        std::process::exit(1);
    }

    println!();

    // Pool individual Redis connections using a closure that captures the redis_url
    let pool = PoolBuilder::new({
        let url = redis_url.clone();
        move || {
            let url = url.clone();
            async move { create_redis_connection(&url).await }
        }
    })
    .max_size(20)
    .min_size(5)
    .max_idle_time(Duration::from_secs(180))
    .max_lifetime(Duration::from_secs(3600))
    .acquire_timeout(Duration::from_secs(10))
    .build()?;

    // Try to connect
    match pool.acquire().await {
        Ok(mut conn) => {
            // Health check
            match conn.ping().await {
                Ok(true) => println!("Successfully connected to Redis!"),
                Ok(false) => {
                    eprintln!("Redis ping failed");
                    return Err(PoolError::InvalidResource);
                }
                Err(e) => {
                    eprintln!("Redis health check failed: {}", e);
                    return Err(e);
                }
            }

            // Perform cache operations sequentially (to avoid Sync issues with redis futures)
            // In production, you would use a connection pool that handles this properly

            // Set multiple values
            let mut set_count = 0;
            for i in 0..20 {
                let mut conn = pool.acquire().await?;

                // Health check
                match conn.ping().await {
                    Ok(true) => {}
                    Ok(false) | Err(_) => {
                        eprintln!("Connection health check failed for set operation {}", i);
                        continue;
                    }
                }

                let key = format!("user:{}", i);
                let value = format!("User {}", i);
                match conn.set(&key, &value, Some(3600)).await {
                    Ok(_) => {
                        println!("Cached: {} = {}", key, value);
                        set_count += 1;
                    }
                    Err(e) => eprintln!("Failed to set {}: {}", key, e),
                }
            }
            println!("\nSet {} values in cache", set_count);

            // Read values back
            let mut found = 0;
            for i in 0..20 {
                let mut conn = pool.acquire().await?;
                let key = format!("user:{}", i);
                match conn.get_mut().get(&key).await {
                    Ok(Some(value)) => {
                        println!("Retrieved: {} = {}", key, value);
                        found += 1;
                    }
                    Ok(None) => {
                        println!("Key {} not found", key);
                    }
                    Err(e) => eprintln!("Failed to get {}: {}", key, e),
                }
            }

            println!("\nRetrieved {} values from cache", found);
        }
        Err(e) => {
            eprintln!("Failed to connect to Redis: {}", e);
            eprintln!("\nTo use this example:");
            eprintln!("1. Install and start Redis server (e.g., docker run -d -p 6379:6379 redis)");
            eprintln!("2. Run: cargo run --example redis <REDIS_URL>");
            return Err(e);
        }
    }

    let stats = pool.stats().await;
    println!(
        "Pool: {} available, {} in use",
        stats.available, stats.in_use
    );

    Ok(())
}
