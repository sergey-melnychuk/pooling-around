# CI/CD Pipeline Documentation

This project uses GitHub Actions for continuous integration and deployment.

## Workflows

### 1. CI Workflow (`.github/workflows/ci.yml`)

Runs on every push to `main` and on all pull requests.

**Jobs:**

- **test**: Runs tests on stable, beta, and nightly Rust
  - Full test suite with all features
  - Doc tests
  - Caches cargo dependencies for faster builds

- **lint**: Code quality checks
  - `rustfmt` formatting check
  - `clippy` linting with warnings as errors
  - Runs on stable Rust only

- **features**: Tests different feature combinations
  - Default features
  - No default features
  - Observability feature
  - All features

- **security**: Security audit using `cargo-audit`
  - Checks for known vulnerabilities in dependencies
  - Automated with rustsec/audit-check action

- **coverage**: Code coverage reporting
  - Uses `cargo-llvm-cov` for coverage generation
  - Uploads to Codecov (requires `CODECOV_TOKEN` secret)
  - Non-blocking (doesn't fail CI on error)

- **docs**: Documentation check
  - Verifies documentation builds without warnings
  - Uses `RUSTDOCFLAGS: -D warnings`

- **msrv**: Checks Minimum Supported Rust Version
  - Tests on Rust 1.76.0 (required for `inspect_err`)
  - Ensures compatibility with declared MSRV
  - Defined in Cargo.toml as `rust-version`

### 2. Release Workflow (`.github/workflows/release.yml`)

Triggers on version tags (e.g., `v0.1.0`).

**Jobs:**

- **create-release**: Creates GitHub release
- **publish-crate**: Publishes to crates.io
  - Requires `CARGO_REGISTRY_TOKEN` secret
  - Runs full test suite before publishing

### 3. Benchmark Workflow (`.github/workflows/benchmark.yml`)

Runs on:
- Push to `main`
- Weekly schedule (Monday 00:00 UTC)

**Features:**
- Runs criterion benchmarks
- Uploads benchmark results as artifacts
- Results retained for 30 days
- Can be downloaded from Actions tab

## Required Secrets

To fully utilize all workflows, configure these GitHub secrets:

1. **CODECOV_TOKEN** (optional)
   - For code coverage reporting
   - Get from https://codecov.io

2. **CARGO_REGISTRY_TOKEN** (required for releases)
   - For publishing to crates.io
   - Get from https://crates.io/settings/tokens

## Dependabot

Configured in `.github/dependabot.yml`:
- Weekly updates for Cargo dependencies
- Weekly updates for GitHub Actions
- Auto-labels PRs with "dependencies" and "ci"

## Cache Strategy

All workflows use GitHub Actions cache to speed up builds:
- Cargo registry cache
- Cargo git cache
- Build target cache
- Separate cache keys per job to avoid conflicts

## Local Testing

Before pushing, run these commands locally:

```bash
# Run all tests
cargo test --all-features

# Check formatting
cargo fmt --all -- --check

# Run clippy
cargo clippy --all-targets --all-features -- -D warnings

# Build documentation
cargo doc --no-deps --all-features

# Run benchmarks
cargo bench --bench pool_benchmarks

# Check security
cargo audit
```

## CI/CD Best Practices

This pipeline follows these best practices:

1. **Fast Feedback**: Lint and format checks run first
2. **Matrix Testing**: Tests on multiple Rust versions
3. **Caching**: Aggressive caching to reduce build times
4. **Security**: Automated vulnerability scanning
5. **Documentation**: Ensures docs always build
6. **Feature Testing**: Tests all feature combinations
7. **Performance**: Tracks benchmarks over time
8. **Fail-Fast**: Most jobs fail fast to save CI time
9. **Coverage**: Tracks code coverage trends
10. **Dependencies**: Automated dependency updates

## Estimated CI Times

- **PR CI**: ~5-8 minutes (with cache)
- **Release**: ~3-5 minutes
- **Benchmarks**: ~10-15 minutes

## Troubleshooting

### Cache Issues
If builds are slow or failing due to cache corruption:
```bash
# Delete cache from GitHub Settings > Actions > Caches
# Or wait for automatic cache expiration (7 days)
```

### Benchmark Failures
Benchmarks can be flaky on shared runners. The workflow:
- Uses a longer sample size
- Allows 200% regression threshold
- Doesn't fail CI on alerts

### Coverage Upload Failures
Coverage upload is non-blocking. If it fails:
- Check CODECOV_TOKEN is set
- Verify codecov.io is accessible
- Review codecov action logs
