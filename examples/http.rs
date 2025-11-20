use pooling_around::{PoolBuilder, PoolError};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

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

fn parse_host_port(addr: &str) -> Result<(String, u16), String> {
    if addr.is_empty() {
        return Err("Address cannot be empty".to_string());
    }

    // Check if it's in format host:port
    if addr.contains(':') {
        let parts: Vec<&str> = addr.split(':').collect();
        if parts.len() != 2 {
            return Err(
                "Address must be in format 'host:port' (e.g., 'example.com:80')".to_string(),
            );
        }

        let port = parts[1]
            .parse::<u16>()
            .map_err(|_| "Port must be a valid number (0-65535)".to_string())?;

        Ok((parts[0].to_string(), port))
    } else {
        // Default to port 80 if no port specified
        Ok((addr.to_string(), 80))
    }
}

async fn verify_http_connection(host: &str, port: u16) -> Result<(), String> {
    println!("Verifying HTTP connection...");

    let addr = format!("{}:{}", host, port);
    match tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&addr)).await {
        Ok(Ok(_)) => {
            println!("✓ HTTP connection verified successfully");
            Ok(())
        }
        Ok(Err(e)) => Err(format!(
            "Failed to connect to {}:{}: {}. Make sure a server is listening on this address.",
            host, port, e
        )),
        Err(_) => Err(format!(
            "Connection timeout to {}:{}. Make sure a server is listening on this address.",
            host, port
        )),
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

fn print_usage() {
    eprintln!("Usage: cargo run --example http <HOST[:PORT]>");
    eprintln!("\nExample:");
    eprintln!("  cargo run --example http example.com:80");
    eprintln!("  cargo run --example http example.com  # defaults to port 80");
    eprintln!("\nNote:");
    eprintln!("  - If port is not specified, defaults to 80");
    eprintln!("  - A server must be listening on the specified address");
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        eprintln!("Error: HOST argument is required\n");
        print_usage();
        std::process::exit(1);
    }

    let addr = &args[1];

    // Parse host and port
    let (host, port) = match parse_host_port(addr) {
        Ok(result) => result,
        Err(e) => {
            eprintln!("Error: Invalid address: {}\n", e);
            print_usage();
            std::process::exit(1);
        }
    };

    println!("HTTP Connection Pooling Example");
    println!("Connecting to: {}:{}", host, port);
    println!();

    // Verify server is reachable before proceeding
    if let Err(e) = verify_http_connection(&host, port).await {
        eprintln!("Error: {}\n", e);
        print_usage();
        std::process::exit(1);
    }

    println!();

    // Pool actual TCP connections for HTTP using a closure that captures host and port
    let pool = PoolBuilder::new({
        let host = host.clone();
        move || {
            let host = host.clone();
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
