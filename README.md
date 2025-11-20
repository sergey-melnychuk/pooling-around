# Pooling Around

A production-ready generic async resource pool for Rust with automatic resource management, configurable limits, lifecycle management, resource validation, and comprehensive observability. Useful for pooling database connections, network sockets, and other expensive-to-create resources.

**Version**: 0.1.0 - Production Ready ✅

## Features

- 🚀 **Async/Await Support**: Built on Tokio for high-performance async operations
- 🔄 **Automatic Resource Management**: Resources are automatically returned to the pool when guards are dropped
- ⚙️ **Configurable Limits**: Set minimum and maximum pool sizes with validation
- ⏱️ **Lifecycle Management**: Automatic cleanup of expired and idle resources
- ⏰ **Timeout Support**: Configurable timeouts for resource acquisition and pool shutdown
- 📊 **Statistics**: Monitor pool usage with built-in statistics
- 🔒 **Thread-Safe**: Fully thread-safe and can be shared across tasks
- 🎯 **Type-Safe**: Leverages Rust's type system for safety
- ✅ **Resource Validation**: Optional trait-based resource validation support
- 🔁 **Retry Logic**: Configurable retry attempts for resource creation failures
- 📈 **Observability**: Optional tracing support for monitoring and debugging
- 🛡️ **Production Ready**: Proper error handling, graceful shutdown, and comprehensive testing

## Installation

Add this to your `Cargo.toml`:

```toml
[dependencies]
pooling-around = "0.1.0"
tokio = { version = "1", features = ["full"] }

# Optional: Enable observability features
pooling-around = { version = "0.1.0", features = ["observability"] }
```

## Quick Start

```rust
use pooling_around::{PoolBuilder, PoolError};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    // Create a pool with a factory function
    let pool = PoolBuilder::new(|| async {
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
```

**See `examples/basic.rs` for the full runnable example.**

## Configuration

The pool can be configured with the following options:

- `max_size`: Maximum number of resources in the pool (default: 10)
- `min_size`: Minimum number of resources to maintain (default: 1)
- `acquire_timeout`: Maximum time to wait for a resource (default: 30s)
- `max_idle_time`: Maximum idle time before a resource is evicted (default: 5min)
- `max_lifetime`: Maximum lifetime of a resource (default: 1hour)
- `creation_retries`: Number of retry attempts for resource creation (default: 0)
- `retry_delay`: Delay between retry attempts (default: 100ms)
- `close_timeout`: Timeout for pool close operation (default: 30s)

All configurations are validated when building the pool. Invalid configurations will return a `PoolError::InvalidConfiguration` error.

## Advanced Examples

### TCP Socket Connection Pooling

Pool TCP connections for efficient network communication with automatic reconnection and health checks:

```rust
use pooling_around::{PoolBuilder, PoolError};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

// Wrapper around TcpStream with connection validation
struct PooledTcpStream {
    stream: TcpStream,
    #[allow(dead_code)]
    _addr: String,
}

impl PooledTcpStream {
    async fn send_request(&mut self, request: &str) -> Result<String, PoolError> {
        // Send request
        self.stream
            .write_all(request.as_bytes())
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Write failed: {}", e)))?;

        // Read response
        let mut buffer = vec![0u8; 4096];
        let n = self
            .stream
            .read(&mut buffer)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Read failed: {}", e)))?;

        Ok(String::from_utf8_lossy(&buffer[..n]).to_string())
    }

    // Health check to validate connection is still alive
    async fn is_healthy(&mut self) -> bool {
        // Try to peek at the socket to see if it's still connected
        let mut buf = [0u8; 1];
        match self.stream.peek(&mut buf).await {
            Ok(_) => true,
            Err(_) => false,
        }
    }
}

async fn create_tcp_connection(addr: &str) -> Result<PooledTcpStream, PoolError> {
    // Create connection with timeout
    let stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(addr))
        .await
        .map_err(|_| PoolError::CreationFailed("Connection timeout".to_string()))?
        .map_err(|e| PoolError::CreationFailed(format!("Connection failed: {}", e)))?;

    // Set socket options for better performance
    stream
        .set_nodelay(true)
        .map_err(|e| PoolError::CreationFailed(format!("Set nodelay failed: {}", e)))?;

    Ok(PooledTcpStream {
        stream,
        _addr: addr.to_string(),
    })
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    // Server address - passed as command-line argument
    let server_addr = std::env::args().nth(1).expect("ADDRESS argument required");
    
    // Verify server is reachable before proceeding
    // (verification code omitted for brevity - see example)
    
    // Create pool using a closure that captures the server address
    let pool = PoolBuilder::new({
        let addr = server_addr.clone();
        move || {
            let addr = addr.clone();
            async move { create_tcp_connection(&addr).await }
        }
    })
    .max_size(20)
    .min_size(5)
    .max_idle_time(Duration::from_secs(60))
    .max_lifetime(Duration::from_secs(3600))
    .acquire_timeout(Duration::from_secs(10))
    .build()?;

    // Process requests concurrently
    let mut handles = vec![];

    for i in 0..10 {
        let pool = pool.clone();
        let handle = tokio::spawn(async move {
            let mut conn = match pool.acquire().await {
                Ok(conn) => conn,
                Err(e) => {
                    eprintln!("Failed to acquire connection for request {}: {}", i, e);
                    return Err::<(usize, String), PoolError>(e);
                }
            };

            // Validate connection health before use
            if !conn.is_healthy().await {
                // Connection is dead, drop it and get a new one
                drop(conn);
                conn = pool.acquire().await?;
            }

            let request = format!("GET /api/data/{} HTTP/1.1\r\n\r\n", i);
            match conn.send_request(&request).await {
                Ok(response) => Ok::<_, PoolError>((i, response)),
                Err(e) => {
                    eprintln!("Request {} failed: {}", i, e);
                    Err(e)
                }
            }
        });
        handles.push(handle);
    }

    // Collect results
    let mut success_count = 0;
    for handle in handles {
        match handle.await {
            Ok(Ok((id, response))) => {
                println!("Request {} completed: {} bytes", id, response.len());
                success_count += 1;
            }
            Ok(Err(e)) => eprintln!("Request failed: {}", e),
            Err(e) => eprintln!("Task panicked: {}", e),
        }
    }

    // Monitor pool health
    let stats = pool.stats().await;
    println!(
        "\nPool stats: {} available, {} in use, {} total",
        stats.available, stats.in_use, stats.total
    );
    println!("Successfully completed {} requests", success_count);

    Ok(())
}
```

**Run with:** `cargo run --example socket <ADDRESS>`

**See `examples/socket.rs` for the full runnable example.**

### Database Connection Pooling with SQLx

Pool individual PostgreSQL connections (not connection pools) for fine-grained control:

```rust
use pooling_around::{PoolBuilder, PoolError};
use sqlx::Connection;
use std::time::Duration;

// Wrapper around a single database connection
struct DbConnection {
    connection: sqlx::PgConnection,
}

impl DbConnection {
    async fn query_user(&mut self, user_id: i64) -> Result<Option<String>, PoolError> {
        let result: Option<(String,)> = sqlx::query_as("SELECT name FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&mut self.connection)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Query failed: {}", e)))?;

        Ok(result.map(|r| r.0))
    }

    // Health check - verify connection is still valid
    async fn is_healthy(&mut self) -> bool {
        sqlx::query("SELECT 1")
            .execute(&mut self.connection)
            .await
            .is_ok()
    }
}

async fn create_db_connection(database_url: &str) -> Result<DbConnection, PoolError> {
    // Create a single connection, not a pool
    let mut connection = sqlx::PgConnection::connect(database_url)
        .await
        .map_err(|e| PoolError::CreationFailed(format!("Database connection failed: {}", e)))?;

    // Verify connection works
    sqlx::query("SELECT 1")
        .execute(&mut connection)
        .await
        .map_err(|e| PoolError::CreationFailed(format!("Connection validation failed: {}", e)))?;

    Ok(DbConnection { connection })
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    // Database URL - passed as command-line argument
    let database_url = std::env::args().nth(1).expect("DATABASE_URL argument required");
    
    // Verify server is reachable before proceeding
    // (verification code omitted for brevity - see example)
    
    // Pool individual connections using a closure that captures the database_url
    let pool = PoolBuilder::new({
        let url = database_url.clone();
        move || {
            let url = url.clone();
            async move { create_db_connection(&url).await }
        }
    })
    .max_size(15)
    .min_size(3)
    .max_idle_time(Duration::from_secs(300))
    .max_lifetime(Duration::from_secs(1800))
    .acquire_timeout(Duration::from_secs(30))
    .build()?;

    // Execute multiple queries sequentially (to avoid Sync issues with sqlx futures)
    let mut found = 0;
    for user_id in 1..=10 {
        let mut conn = pool.acquire().await?;

        // Health check before use
        if !conn.is_healthy().await {
            drop(conn);
            continue;
        }

        match conn.query_user(user_id).await {
            Ok(Some(name)) => {
                println!("User {}: {}", user_id, name);
                found += 1;
            }
            Ok(None) => {
                println!("User {} not found", user_id);
            }
            Err(e) => eprintln!("Query failed for user {}: {}", user_id, e),
        }
    }

    println!("\nFound {} users", found);
    
    // Check pool statistics
    let stats = pool.stats().await;
    println!("Pool: {} available, {} in use", stats.available, stats.in_use);

    Ok(())
}
```

**Run with:** `cargo run --example db <DATABASE_URL>`

**See `examples/db.rs` for the full runnable example.**

### HTTP Connection Pooling

Pool raw TCP connections for HTTP/1.1 with manual protocol handling:

```rust
use pooling_around::{PoolBuilder, PoolError};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

// Wrapper around TCP connection for HTTP
struct HttpConnection {
    stream: TcpStream,
    host: String,
}

impl HttpConnection {
    async fn send_http_request(&mut self, method: &str, path: &str) -> Result<String, PoolError> {
        // Build HTTP/1.1 request
        let request = format!(
            "{} {} HTTP/1.1\r\n\
             Host: {}\r\n\
             Connection: keep-alive\r\n\
             \r\n",
            method, path, self.host
        );

        // Send request
        self.stream
            .write_all(request.as_bytes())
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Write failed: {}", e)))?;

        // Read response
        let mut buffer = vec![0u8; 8192];
        let n = self
            .stream
            .read(&mut buffer)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Read failed: {}", e)))?;

        Ok(String::from_utf8_lossy(&buffer[..n]).to_string())
    }

    // Health check - verify connection is still alive
    async fn is_healthy(&mut self) -> bool {
        let mut buf = [0u8; 1];
        self.stream.peek(&mut buf).await.is_ok()
    }
}

async fn create_http_connection(host: &str, port: u16) -> Result<HttpConnection, PoolError> {
    // Create TCP connection
    let stream = tokio::time::timeout(
        Duration::from_secs(5),
        TcpStream::connect(format!("{}:{}", host, port)),
    )
    .await
    .map_err(|_| PoolError::CreationFailed("Connection timeout".to_string()))?
    .map_err(|e| PoolError::CreationFailed(format!("Connection failed: {}", e)))?;

    // Set socket options
    stream
        .set_nodelay(true)
        .map_err(|e| PoolError::CreationFailed(format!("Set nodelay failed: {}", e)))?;

    Ok(HttpConnection {
        stream,
        host: host.to_string(),
    })
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    // Server configuration - passed as command-line argument
    let addr = std::env::args().nth(1).expect("HOST argument required");
    let (host, port) = parse_host_port(&addr); // Parsing code omitted for brevity
    
    // Pool actual TCP connections for HTTP using a closure that captures host and port
    let pool = PoolBuilder::new({
        let host = host.clone();
        let port = port;
        move || {
            let host = host.clone();
            let port = port;
            async move { create_http_connection(&host, port).await }
        }
    })
    .max_size(10)
    .min_size(2)
    .max_idle_time(Duration::from_secs(120))
    .max_lifetime(Duration::from_secs(3600))
    .acquire_timeout(Duration::from_secs(15))
    .build()?;

    // Make multiple HTTP requests concurrently
    let paths = vec!["/", "/about", "/contact", "/products"];
    let mut handles = vec![];

    for path in paths {
        let pool = pool.clone();
        let path = path.to_string();
        let handle = tokio::spawn(async move {
            let mut conn = pool.acquire().await?;

            // Health check
            if !conn.is_healthy().await {
                drop(conn);
                conn = pool.acquire().await?;
            }

            let response = conn.send_http_request("GET", &path).await?;
            Ok::<_, PoolError>((path, response))
        });
        handles.push(handle);
    }

    // Process responses
    let mut success_count = 0;
    for handle in handles {
        match handle.await {
            Ok(Ok((path, response))) => {
                // Extract status line from response
                let status_line = response.lines().next().unwrap_or("Unknown");
                println!("{}: {} ({} bytes)", path, status_line, response.len());
                success_count += 1;
            }
            Ok(Err(e)) => eprintln!("Request failed: {}", e),
            Err(e) => eprintln!("Task panicked: {}", e),
        }
    }

    let stats = pool.stats().await;
    println!(
        "\nPool stats: {} available, {} in use, {} total",
        stats.available, stats.in_use, stats.total
    );
    println!("Successfully completed {} requests", success_count);

    Ok(())
}
```

**Run with:** `cargo run --example http <HOST[:PORT]>`

**See `examples/http.rs` for the full runnable example.**

### Redis Connection Pooling

Pool individual Redis connections (not connection managers) for direct control:

```rust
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

    // Health check
    async fn ping(&mut self) -> Result<bool, PoolError> {
        let result: String = redis::cmd("PING")
            .query_async(&mut self.connection)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Redis PING failed: {}", e)))?;
        Ok(result == "PONG")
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

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    // Redis URL - passed as command-line argument
    let redis_url = std::env::args().nth(1).expect("REDIS_URL argument required");
    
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

    // Perform cache operations sequentially (to avoid Sync issues with redis futures)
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
    
    let stats = pool.stats().await;
    println!("Pool: {} available, {} in use", stats.available, stats.in_use);

    Ok(())
}
```

**Run with:** `cargo run --example redis <REDIS_URL>`

**See `examples/redis.rs` for the full runnable example.**

### Custom Resource Pooling with Health Checks

Pool expensive resources with validation and health monitoring:

```rust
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
```

**Run with:** `cargo run --example custom`

**See `examples/custom.rs` for the full runnable example.**

## API Reference

### PoolBuilder

The `PoolBuilder` provides a fluent API for configuring and creating a pool:

```rust
let pool = PoolBuilder::new(factory_function)
    .max_size(10)
    .min_size(2)
    .acquire_timeout(Duration::from_secs(30))
    .max_idle_time(Duration::from_secs(300))
    .max_lifetime(Duration::from_secs(3600))
    .creation_retries(3)
    .retry_delay(Duration::from_millis(100))
    .close_timeout(Duration::from_secs(30))
    .build()?;
```

### Pool

The main pool type with the following methods:

- `acquire() -> Result<PooledGuard<T, E>, PoolError>`: Acquire a resource from the pool
- `stats() -> PoolStats`: Get current pool statistics
- `close() -> Result<(), PoolError>`: Close the pool and wait for all resources to be released (with timeout)
- `is_closed() -> bool`: Check if the pool is closed
- `clone()`: Clone the pool (shares the same underlying pool)

### PooledGuard

A RAII guard that holds a resource and automatically returns it to the pool when dropped:

- `get() -> &T`: Get a reference to the resource
- `get_mut() -> &mut T`: Get a mutable reference to the resource
- `into_inner() -> T`: Extract the resource (prevents return to pool)
- Implements `Deref` and `DerefMut` for convenient access

### PoolStats

Statistics about the current pool state:

```rust
pub struct PoolStats {
    pub available: usize,  // Resources available in pool
    pub in_use: usize,     // Resources currently in use
    pub total: usize,      // Total resources (available + in_use)
    pub max_size: usize,   // Maximum pool size
}
```

### PoolError

Error types that can occur:

- `PoolFull`: Pool is full and cannot create new resources
- `CreationFailed(String)`: Failed to create a new resource
- `Timeout(String)`: Timeout waiting for a resource
- `InvalidResource`: Resource is invalid
- `InvalidConfiguration(String)`: Invalid pool configuration
- `PoolClosed`: Pool is closed and cannot accept new operations
- `CloseTimeout`: Pool close operation timed out

## Production Features

✅ **This library is production-ready (v0.1.0) and suitable for production use.**

### Production-Ready Features

1. **Configuration Validation**: All pool configurations are validated at build time to prevent runtime errors.

2. **Graceful Shutdown**: The `close()` method properly shuts down the pool with timeout support, ensuring all resources are released cleanly.

3. **Retry Logic**: Configurable retry attempts for resource creation failures, reducing transient error impact.

4. **Observability**: Optional tracing support via the `observability` feature flag for monitoring and debugging.

5. **Resource Validation**: Optional `ResourceValidator` trait for implementing custom resource health checks.

6. **Proper Error Handling**: Comprehensive error types with clear error messages for better debugging.

7. **Thread-Safe**: Fully tested thread-safe implementation suitable for high-concurrency scenarios.

8. **Background Task Management**: Background tasks are properly tracked and can be cleanly shut down.

### Recommendations for Production Use

- **Enable observability**: Use the `observability` feature for tracing support in production
- **Configure retries**: Set appropriate `creation_retries` for resources that may fail transiently
- **Monitor pool statistics**: Regularly check `pool.stats()` to detect issues
- **Implement health checks**: Use the `ResourceValidator` trait or check resources before use
- **Set appropriate timeouts**: Configure `acquire_timeout` and `close_timeout` based on your needs
- **Test thoroughly**: Test under your expected load and failure scenarios

### When to Use This Library

✅ **Good for:**
- Production systems requiring resource pooling
- Database connection pooling
- Network connection pooling
- Any expensive-to-create resource that can be reused
- High-throughput async applications

❌ **Consider alternatives if:**
- You need domain-specific features (e.g., SQLx pools for PostgreSQL)
- You require synchronous (blocking) resource pools
- Your resources don't benefit from pooling

## Best Practices

1. **Set appropriate pool sizes**: Balance between resource usage and availability
   - `min_size`: Keep warm resources ready for immediate use
   - `max_size`: Prevent resource exhaustion

2. **Configure timeouts**: Always set reasonable `acquire_timeout` values to prevent indefinite blocking

3. **Monitor pool statistics**: Regularly check `pool.stats()` to understand usage patterns

4. **Handle errors gracefully**: Resource creation can fail, always handle `PoolError` appropriately

5. **Use guards properly**: Let guards drop naturally to ensure resources are returned to the pool

6. **Clean up on shutdown**: Call `pool.close()?` when shutting down to gracefully release all resources

7. **Implement health checks**: Always validate resources before use, especially for network connections

8. **Handle invalid resources**: When a resource becomes invalid, drop it and acquire a new one

## License

MIT

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.

