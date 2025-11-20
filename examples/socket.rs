use pooling_around::{PoolBuilder, PoolError};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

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
        self.stream.peek(&mut buf).await.is_ok()
    }
}

fn validate_address(addr: &str) -> Result<(), String> {
    if addr.is_empty() {
        return Err("Address cannot be empty".to_string());
    }

    // Check if it's in format host:port
    if !addr.contains(':') {
        return Err("Address must be in format 'host:port' (e.g., '127.0.0.1:8080')".to_string());
    }

    let parts: Vec<&str> = addr.split(':').collect();
    if parts.len() != 2 {
        return Err("Address must be in format 'host:port' (e.g., '127.0.0.1:8080')".to_string());
    }

    // Validate port is a number
    if parts[1].parse::<u16>().is_err() {
        return Err("Port must be a valid number (0-65535)".to_string());
    }

    Ok(())
}

async fn verify_tcp_connection(addr: &str) -> Result<(), String> {
    println!("Verifying TCP connection...");

    match tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(addr)).await {
        Ok(Ok(_)) => {
            println!("✓ TCP connection verified successfully");
            Ok(())
        }
        Ok(Err(e)) => Err(format!(
            "Failed to connect to {}: {}. Make sure a server is listening on this address.",
            addr, e
        )),
        Err(_) => Err(format!(
            "Connection timeout to {}. Make sure a server is listening on this address.",
            addr
        )),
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

fn print_usage() {
    eprintln!("Usage: cargo run --example tcp <ADDRESS>");
    eprintln!("\nExample:");
    eprintln!("  cargo run --example socket 127.0.0.1:8080");
    eprintln!("\nNote:");
    eprintln!("  - Address must be in format 'host:port'");
    eprintln!("  - A server must be listening on the specified address");
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        eprintln!("Error: ADDRESS argument is required\n");
        print_usage();
        std::process::exit(1);
    }

    let server_addr = &args[1];

    // Validate address format
    if let Err(e) = validate_address(server_addr) {
        eprintln!("Error: Invalid address: {}\n", e);
        print_usage();
        std::process::exit(1);
    }

    println!("TCP Socket Pooling Example");
    println!("Connecting to: {}", server_addr);
    println!();

    // Verify server is reachable before proceeding
    if let Err(e) = verify_tcp_connection(server_addr).await {
        eprintln!("Error: {}\n", e);
        print_usage();
        std::process::exit(1);
    }

    println!();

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
