# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2025-01-20

### Added
- Initial release of pooling-around
- Generic async resource pool for Rust
- Automatic resource management with RAII guards
- Configurable pool limits (min/max size)
- Resource lifecycle management (idle timeout, max lifetime)
- Timeout support for resource acquisition
- Pool statistics for monitoring
- Thread-safe implementation using Arc and Mutex
- Optional resource validation trait
- Retry logic for resource creation failures
- Optional observability feature with tracing support
- Graceful shutdown with configurable timeout
- Comprehensive test suite (18 tests)
- Performance benchmarks using criterion
- 6 practical examples:
  - Basic usage
  - TCP socket pooling
  - HTTP connection pooling
  - Database connection pooling (SQLx)
  - Redis connection pooling
  - Custom resource pooling with health checks
- Complete CI/CD pipeline for GitHub Actions
- Security audit workflow
- Code coverage reporting
- Benchmark tracking
- Dependabot configuration

### Fixed
- Observability feature now compiles correctly with `skip_all` instrumentation
- Edition updated from "2024" to "2021" in Cargo.toml
- All clippy warnings resolved in examples and benchmarks

### Documentation
- Comprehensive README with feature descriptions
- API documentation for all public items
- Usage examples for common scenarios
- Best practices guide
- Security policy (SECURITY.md)
- MIT License file

[0.1.0]: https://github.com/sergey-melnychuk/pooling-around/releases/tag/v0.1.0
