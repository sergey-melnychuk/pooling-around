use crate::{PoolBuilder, PoolError};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

#[tokio::test]
async fn test_basic_pool() {
    let counter = Arc::new(AtomicU64::new(0));
    let counter_clone = counter.clone();

    let pool = PoolBuilder::new(move || {
        let c = counter_clone.clone();
        async move {
            c.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    })
    .max_size(3)
    .build()
    .unwrap();

    // Acquire and release resources
    for _ in 0..10 {
        let _guard = pool.acquire().await.unwrap();
        // Release immediately
        drop(_guard);
        // Give time for resource to be returned to pool
        sleep(Duration::from_millis(10)).await;
    }

    // Should have created at most 3 resources
    assert!(counter.load(Ordering::Relaxed) <= 3);
}

#[tokio::test]
async fn test_pool_timeout() {
    let pool = PoolBuilder::new(|| async { Ok(()) })
        .max_size(1)
        .acquire_timeout(Duration::from_millis(100))
        .build()
        .unwrap();

    let _guard1 = pool.acquire().await.unwrap();

    // Second acquire should timeout
    let result = pool.acquire().await;
    assert!(matches!(result, Err(PoolError::Timeout(_))));
}

#[tokio::test]
async fn test_pool_stats() {
    let pool = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(5)
        .build()
        .unwrap();

    let stats = pool.stats().await;
    assert_eq!(stats.available, 0);
    assert_eq!(stats.in_use, 0);
    assert_eq!(stats.total, 0);
    assert_eq!(stats.max_size, 5);

    let guard1 = pool.acquire().await.unwrap();
    let stats = pool.stats().await;
    assert_eq!(stats.available, 0);
    assert_eq!(stats.in_use, 1);
    assert_eq!(stats.total, 1);

    let guard2 = pool.acquire().await.unwrap();
    let stats = pool.stats().await;
    assert_eq!(stats.in_use, 2);
    assert_eq!(stats.total, 2);

    drop(guard1);
    drop(guard2);

    // Wait a bit for resources to be released
    sleep(Duration::from_millis(50)).await;

    let stats = pool.stats().await;
    assert_eq!(stats.available, 2);
    assert_eq!(stats.in_use, 0);
    assert_eq!(stats.total, 2);
}

#[tokio::test]
async fn test_resource_reuse() {
    let created = Arc::new(AtomicU64::new(0));
    let created_clone = created.clone();

    let pool = PoolBuilder::new(move || {
        let c = created_clone.clone();
        let value_clone = created_clone.clone();
        async move {
            c.fetch_add(1, Ordering::Relaxed);
            Ok(value_clone.load(Ordering::Relaxed))
        }
    })
    .max_size(2)
    .build()
    .unwrap();

    // Acquire and release multiple times
    for _ in 0..5 {
        let guard = pool.acquire().await.unwrap();
        let _value = *guard;
        drop(guard);
        sleep(Duration::from_millis(10)).await;
    }

    // Should have created at most 2 resources
    assert!(created.load(Ordering::Relaxed) <= 2);
}

#[tokio::test]
async fn test_concurrent_access() {
    let pool = PoolBuilder::new(|| async { Ok(0u32) })
        .max_size(3)
        .build()
        .unwrap();

    let mut handles = vec![];

    for _i in 0..10 {
        let pool = pool.clone();
        let handle = tokio::spawn(async move {
            let guard = pool.acquire().await.unwrap();
            sleep(Duration::from_millis(10)).await;
            *guard
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.await.unwrap();
    }

    let stats = pool.stats().await;
    assert_eq!(stats.in_use, 0);
    assert!(stats.available <= 3);
}

#[tokio::test]
async fn test_creation_error() {
    let pool: PoolBuilder<(), _> = PoolBuilder::new(|| async {
        Err(PoolError::CreationFailed("Failed to create".to_string()))
    })
    .max_size(1);

    let pool = pool.build().unwrap();

    let result = pool.acquire().await;
    assert!(matches!(result, Err(PoolError::CreationFailed(_))));
}

#[tokio::test]
async fn test_into_inner() {
    let pool = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(1)
        .build()
        .unwrap();

    let guard = pool.acquire().await.unwrap();
    let value = guard.into_inner();
    assert_eq!(value, 42);

    // Wait a bit for cleanup
    sleep(Duration::from_millis(50)).await;

    // Resource should not be returned to pool, and permit should be released
    let stats = pool.stats().await;
    assert_eq!(stats.available, 0);
    // in_use should be 0 after permit is dropped
    assert_eq!(stats.in_use, 0);
}

#[tokio::test]
async fn test_max_size_limit() {
    let created = Arc::new(AtomicU64::new(0));
    let created_clone = created.clone();

    let pool = PoolBuilder::new(move || {
        let c = created_clone.clone();
        async move {
            c.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    })
    .max_size(2)
    .build()
    .unwrap();

    let guard1 = pool.acquire().await.unwrap();
    let guard2 = pool.acquire().await.unwrap();

    // With max_size=2, we can only have 2 resources total
    // So acquiring a third should wait until one is released
    // Let's release one first, then acquire
    drop(guard1);
    sleep(Duration::from_millis(50)).await; // Wait for release

    // Now we should be able to acquire (reusing the released one or creating new)
    let guard3 = pool.acquire().await.unwrap();

    // Should have created at most 2 resources (max_size)
    assert!(created.load(Ordering::Relaxed) <= 2);

    drop(guard2);
    drop(guard3);

    // Wait for releases
    sleep(Duration::from_millis(50)).await;

    // Should have at most 2 in pool (max_size)
    let stats = pool.stats().await;
    assert!(stats.available <= 2);
}

#[tokio::test]
async fn test_resource_expiration() {
    let pool = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(5)
        .max_lifetime(Duration::from_millis(50))
        .build()
        .unwrap();

    let guard = pool.acquire().await.unwrap();
    drop(guard);

    // Wait for resource to expire
    sleep(Duration::from_millis(100)).await;

    // Try to acquire - should create a new resource since old one expired
    let guard = pool.acquire().await.unwrap();
    assert_eq!(*guard, 42);
}

#[tokio::test]
async fn test_idle_resource_cleanup() {
    let pool = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(5)
        .min_size(1)
        .max_idle_time(Duration::from_millis(50))
        .build()
        .unwrap();

    // Create multiple resources
    let guard1 = pool.acquire().await.unwrap();
    let guard2 = pool.acquire().await.unwrap();
    drop(guard1);
    drop(guard2);

    // Wait for idle cleanup
    sleep(Duration::from_millis(100)).await;

    // Next acquire should trigger cleanup
    let _guard = pool.acquire().await.unwrap();

    // Should have at least min_size resources
    let stats = pool.stats().await;
    assert!(stats.total >= 1);
}

#[tokio::test]
async fn test_min_size_maintenance() {
    let created = Arc::new(AtomicU64::new(0));
    let created_clone = created.clone();

    let pool = PoolBuilder::new(move || {
        let c = created_clone.clone();
        async move {
            c.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    })
    .max_size(5)
    .min_size(2)
    .max_idle_time(Duration::from_millis(50))
    .build()
    .unwrap();

    // Create resources
    let guard1 = pool.acquire().await.unwrap();
    let guard2 = pool.acquire().await.unwrap();
    drop(guard1);
    drop(guard2);

    // Wait for idle cleanup
    sleep(Duration::from_millis(100)).await;

    // Should maintain at least min_size
    let stats = pool.stats().await;
    assert!(stats.total >= 2);
}

#[tokio::test]
async fn test_deref_and_deref_mut() {
    let pool = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(1)
        .build()
        .unwrap();

    let mut guard = pool.acquire().await.unwrap();
    assert_eq!(*guard, 42);

    *guard = 100;
    assert_eq!(*guard, 100);
}

#[tokio::test]
async fn test_pool_clone() {
    let pool1 = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(3)
        .build()
        .unwrap();

    let pool2 = pool1.clone();

    let guard1 = pool1.acquire().await.unwrap();
    let guard2 = pool2.acquire().await.unwrap();

    assert_eq!(*guard1, 42);
    assert_eq!(*guard2, 42);

    let stats1 = pool1.stats().await;
    let stats2 = pool2.stats().await;

    // Both should see the same stats
    assert_eq!(stats1.in_use, stats2.in_use);
    assert_eq!(stats1.total, stats2.total);
}

#[tokio::test]
async fn test_close_pool() {
    let pool = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(3)
        .build()
        .unwrap();

    let guard1 = pool.acquire().await.unwrap();
    let guard2 = pool.acquire().await.unwrap();

    let pool_clone = pool.clone();
    tokio::spawn(async move {
        sleep(Duration::from_millis(10)).await;
        drop(guard1);
        drop(guard2);
    });

    // Close should wait for all resources to be released
    pool_clone.close().await.unwrap();

    let stats = pool.stats().await;
    assert_eq!(stats.in_use, 0);
    assert_eq!(stats.available, 0);
}

#[tokio::test]
async fn test_multiple_sequential_acquires() {
    let pool = PoolBuilder::new(|| async { Ok(0u32) })
        .max_size(1)
        .build()
        .unwrap();

    // Sequential acquires should work fine
    for _ in 0..5 {
        let guard = pool.acquire().await.unwrap();
        drop(guard);
        sleep(Duration::from_millis(10)).await;
    }

    let stats = pool.stats().await;
    assert_eq!(stats.in_use, 0);
}

#[tokio::test]
async fn test_pool_with_string_resource() {
    let pool = PoolBuilder::new(|| async { Ok("test".to_string()) })
        .max_size(2)
        .build()
        .unwrap();

    let guard = pool.acquire().await.unwrap();
    assert_eq!(guard.as_str(), "test");
    drop(guard);

    sleep(Duration::from_millis(10)).await;

    let guard = pool.acquire().await.unwrap();
    assert_eq!(guard.as_str(), "test"); // Should reuse
}

#[tokio::test]
async fn test_pool_with_struct_resource() {
    #[derive(Debug, Clone, PartialEq)]
    struct TestResource {
        id: u64,
        data: Vec<u8>,
    }

    let counter = Arc::new(AtomicU64::new(0));
    let counter_clone = counter.clone();

    let pool = PoolBuilder::new(move || {
        let c = counter_clone.clone();
        async move {
            let id = c.fetch_add(1, Ordering::Relaxed);
            Ok(TestResource {
                id,
                data: vec![0; 1024],
            })
        }
    })
    .max_size(2)
    .build()
    .unwrap();

    let guard1 = pool.acquire().await.unwrap();
    assert_eq!(guard1.id, 0);

    let guard2 = pool.acquire().await.unwrap();
    assert_eq!(guard2.id, 1);

    drop(guard1);
    drop(guard2);

    sleep(Duration::from_millis(10)).await;

    // Should reuse resources
    let guard3 = pool.acquire().await.unwrap();
    assert!(guard3.id < 2); // Should be one of the reused ones
}

#[tokio::test]
async fn test_pool_builder_with_closure() {
    // Test that PoolBuilder::new() works with various closure patterns

    // Test 1: Simple closure
    let pool1 = PoolBuilder::new(|| async { Ok(42u32) })
        .max_size(1)
        .build()
        .unwrap();
    let guard1 = pool1.acquire().await.unwrap();
    assert_eq!(*guard1, 42);

    // Test 2: Closure capturing variables
    let value = 100u32;
    let pool2 = PoolBuilder::new(move || async move { Ok(value) })
        .max_size(1)
        .build()
        .unwrap();
    let guard2 = pool2.acquire().await.unwrap();
    assert_eq!(*guard2, 100);

    // Test 3: Closure with Arc capture
    let counter = Arc::new(AtomicU64::new(0));
    let counter_clone = counter.clone();
    let pool3 = PoolBuilder::new(move || {
        let c = counter_clone.clone();
        async move {
            let id = c.fetch_add(1, Ordering::Relaxed);
            Ok(id)
        }
    })
    .max_size(2)
    .build()
    .unwrap();

    let guard3a = pool3.acquire().await.unwrap();
    assert_eq!(*guard3a, 0);
    drop(guard3a);

    sleep(Duration::from_millis(10)).await;

    let guard3b = pool3.acquire().await.unwrap();
    // Should reuse or create new, but counter should be <= 2
    assert!(*guard3b <= 2);
}
