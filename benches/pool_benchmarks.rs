use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use pooling_around::{PoolBuilder, PoolError};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;

// Simple resource creation
async fn simple_factory() -> Result<u64, PoolError> {
    Ok(42)
}

// Expensive resource creation (simulates connection setup)
async fn expensive_factory() -> Result<Vec<u8>, PoolError> {
    tokio::time::sleep(Duration::from_micros(100)).await;
    Ok(vec![0u8; 1024])
}

// Counter-based factory for testing reuse
fn counter_factory(
) -> impl Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<u64, PoolError>> + Send>>
       + Clone {
    let counter = Arc::new(AtomicU64::new(0));
    move || {
        let c = counter.clone();
        Box::pin(async move { Ok(c.fetch_add(1, Ordering::Relaxed)) })
    }
}

fn bench_acquire_release_simple(c: &mut Criterion) {
    let mut group = c.benchmark_group("acquire_release_simple");

    for pool_size in [1, 5, 10, 50].iter() {
        group.throughput(Throughput::Elements(1));
        group.bench_with_input(
            BenchmarkId::from_parameter(pool_size),
            pool_size,
            |b, &size| {
                let rt = Runtime::new().unwrap();
                let pool = rt.block_on(async {
                    PoolBuilder::new(simple_factory)
                        .max_size(size)
                        .min_size(1)
                        .build()
                        .unwrap()
                });

                b.to_async(&rt).iter(|| async {
                    let guard = pool.acquire().await.unwrap();
                    black_box(*guard);
                });
            },
        );
    }
    group.finish();
}

fn bench_acquire_release_expensive(c: &mut Criterion) {
    let mut group = c.benchmark_group("acquire_release_expensive");

    for pool_size in [1, 5, 10, 50].iter() {
        group.throughput(Throughput::Elements(1));
        group.bench_with_input(
            BenchmarkId::from_parameter(pool_size),
            pool_size,
            |b, &size| {
                let rt = Runtime::new().unwrap();
                let pool = rt.block_on(async {
                    PoolBuilder::new(expensive_factory)
                        .max_size(size)
                        .min_size(1)
                        .build()
                        .unwrap()
                });

                // Warm up the pool
                rt.block_on(async {
                    let _guard = pool.acquire().await.unwrap();
                });

                b.to_async(&rt).iter(|| async {
                    let guard = pool.acquire().await.unwrap();
                    black_box(guard.len());
                });
            },
        );
    }
    group.finish();
}

fn bench_concurrent_access(c: &mut Criterion) {
    let mut group = c.benchmark_group("concurrent_access");

    for num_tasks in [10, 50, 100].iter() {
        group.throughput(Throughput::Elements(*num_tasks as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(num_tasks),
            num_tasks,
            |b, &tasks| {
                let rt = Runtime::new().unwrap();
                let pool = rt.block_on(async {
                    PoolBuilder::new(simple_factory)
                        .max_size(20)
                        .min_size(5)
                        .build()
                        .unwrap()
                });

                b.to_async(&rt).iter(|| async {
                    let mut handles = vec![];
                    for _ in 0..tasks {
                        let pool = pool.clone();
                        let handle = tokio::spawn(async move {
                            let guard = pool.acquire().await.unwrap();
                            black_box(*guard);
                        });
                        handles.push(handle);
                    }

                    for handle in handles {
                        handle.await.unwrap();
                    }
                });
            },
        );
    }
    group.finish();
}

fn bench_resource_reuse(c: &mut Criterion) {
    let mut group = c.benchmark_group("resource_reuse");
    group.throughput(Throughput::Elements(100));

    group.bench_function("sequential_reuse", |b| {
        let rt = Runtime::new().unwrap();
        let pool = rt.block_on(async {
            PoolBuilder::new(counter_factory())
                .max_size(2)
                .min_size(1)
                .build()
                .unwrap()
        });

        b.to_async(&rt).iter(|| async {
            for _ in 0..100 {
                let guard = pool.acquire().await.unwrap();
                black_box(*guard);
            }
        });
    });

    group.finish();
}

fn bench_pool_stats(c: &mut Criterion) {
    let mut group = c.benchmark_group("pool_stats");

    let rt = Runtime::new().unwrap();
    let pool = rt.block_on(async {
        PoolBuilder::new(simple_factory)
            .max_size(10)
            .build()
            .unwrap()
    });

    group.bench_function("stats", |b| {
        b.to_async(&rt).iter(|| async {
            let stats = pool.stats().await;
            black_box(stats);
        });
    });

    group.finish();
}

fn bench_high_contention(c: &mut Criterion) {
    let mut group = c.benchmark_group("high_contention");
    group.sample_size(20); // Reduce sample size for longer benchmarks

    for pool_size in [1, 5, 10].iter() {
        group.throughput(Throughput::Elements(1000));
        group.bench_with_input(
            BenchmarkId::from_parameter(pool_size),
            pool_size,
            |b, &size| {
                let rt = Runtime::new().unwrap();
                let pool = rt.block_on(async {
                    PoolBuilder::new(simple_factory)
                        .max_size(size)
                        .min_size(1)
                        .acquire_timeout(Duration::from_secs(10))
                        .build()
                        .unwrap()
                });

                b.to_async(&rt).iter(|| async {
                    let mut handles = vec![];
                    // Create many tasks competing for few resources
                    for _ in 0..1000 {
                        let pool = pool.clone();
                        let handle = tokio::spawn(async move {
                            if let Ok(guard) = pool.acquire().await {
                                black_box(*guard);
                            }
                        });
                        handles.push(handle);
                    }

                    for handle in handles {
                        let _ = handle.await;
                    }
                });
            },
        );
    }
    group.finish();
}

fn bench_with_work_simulation(c: &mut Criterion) {
    let mut group = c.benchmark_group("with_work_simulation");
    group.throughput(Throughput::Elements(50));

    for work_us in [10, 100, 1000].iter() {
        group.bench_with_input(BenchmarkId::from_parameter(work_us), work_us, |b, &work| {
            let rt = Runtime::new().unwrap();
            let pool = rt.block_on(async {
                PoolBuilder::new(simple_factory)
                    .max_size(10)
                    .min_size(2)
                    .build()
                    .unwrap()
            });

            b.to_async(&rt).iter(|| async {
                let mut handles = vec![];
                for _ in 0..50 {
                    let pool = pool.clone();
                    let handle = tokio::spawn(async move {
                        let guard = pool.acquire().await.unwrap();
                        // Simulate work
                        tokio::time::sleep(Duration::from_micros(work)).await;
                        black_box(*guard);
                    });
                    handles.push(handle);
                }

                for handle in handles {
                    handle.await.unwrap();
                }
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_acquire_release_simple,
    bench_acquire_release_expensive,
    bench_concurrent_access,
    bench_resource_reuse,
    bench_pool_stats,
    bench_high_contention,
    bench_with_work_simulation,
);
criterion_main!(benches);
