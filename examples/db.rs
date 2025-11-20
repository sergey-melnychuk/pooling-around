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

    #[allow(dead_code)]
    async fn create_user(&mut self, name: &str) -> Result<i64, PoolError> {
        let id: (i64,) = sqlx::query_as("INSERT INTO users (name) VALUES ($1) RETURNING id")
            .bind(name)
            .fetch_one(&mut self.connection)
            .await
            .map_err(|e| PoolError::CreationFailed(format!("Insert failed: {}", e)))?;

        Ok(id.0)
    }

    // Health check - verify connection is still valid
    async fn is_healthy(&mut self) -> bool {
        sqlx::query("SELECT 1")
            .execute(&mut self.connection)
            .await
            .is_ok()
    }
}

fn validate_database_url(url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err("Database URL cannot be empty".to_string());
    }

    if !url.starts_with("postgres://") && !url.starts_with("postgresql://") {
        return Err("Database URL must start with 'postgres://' or 'postgresql://'".to_string());
    }

    Ok(())
}

async fn verify_database_connection(database_url: &str) -> Result<(), String> {
    println!("Verifying database connection...");

    match sqlx::PgConnection::connect(database_url).await {
        Ok(mut conn) => {
            // Try to execute a simple query to verify the connection works
            match sqlx::query("SELECT 1").execute(&mut conn).await {
                Ok(_) => {
                    println!("✓ Database connection verified successfully");
                    Ok(())
                }
                Err(e) => Err(format!("Database connection verification failed: {}", e)),
            }
        }
        Err(e) => Err(format!(
            "Failed to connect to database: {}. Make sure PostgreSQL is running and the URL is correct.",
            e
        )),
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

fn print_usage() {
    eprintln!("Usage: cargo run --example db <DATABASE_URL>");
    eprintln!("\nExample:");
    eprintln!("  cargo run --example db postgres://user:pass@localhost/dbname");
    eprintln!("\nNote:");
    eprintln!("  - Requires a PostgreSQL database");
    eprintln!(
        "  - Create a users table: CREATE TABLE users (id SERIAL PRIMARY KEY, name VARCHAR(255))"
    );
}

#[tokio::main]
async fn main() -> Result<(), PoolError> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        eprintln!("Error: DATABASE_URL argument is required\n");
        print_usage();
        std::process::exit(1);
    }

    let database_url = &args[1];

    // Validate URL format
    if let Err(e) = validate_database_url(database_url) {
        eprintln!("Error: Invalid database URL: {}\n", e);
        print_usage();
        std::process::exit(1);
    }

    println!("Database Connection Pooling Example");
    println!("Connecting to: {}", database_url);
    println!();

    // Verify server is reachable before proceeding
    if let Err(e) = verify_database_connection(database_url).await {
        eprintln!("Error: {}\n", e);
        print_usage();
        std::process::exit(1);
    }

    println!();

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

    // Try to create the pool and test a connection
    match pool.acquire().await {
        Ok(mut conn) => {
            println!("Successfully connected to database!");

            // Health check
            if conn.is_healthy().await {
                println!("Connection health check passed");
            } else {
                println!("Connection health check failed");
            }

            // Execute multiple queries sequentially (to avoid Sync issues with sqlx futures)
            // In production, you would use a connection pool that handles this properly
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
        }
        Err(e) => {
            eprintln!("Failed to connect to database: {}", e);
            eprintln!("\nTo use this example:");
            eprintln!("1. Install PostgreSQL and create a database");
            eprintln!("2. Run: cargo run --example db <DATABASE_URL>");
            eprintln!(
                "3. Create a users table: CREATE TABLE users (id SERIAL PRIMARY KEY, name VARCHAR(255))"
            );
            return Err(e);
        }
    }

    // Check pool statistics
    let stats = pool.stats().await;
    println!(
        "Pool: {} available, {} in use",
        stats.available, stats.in_use
    );

    Ok(())
}
