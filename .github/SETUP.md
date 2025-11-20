# GitHub Actions Setup Guide

This guide explains how to configure the CI/CD pipeline for pooling-around.

## Quick Start

The CI/CD pipeline works out of the box with minimal configuration. Most workflows will run automatically on your fork or when you push to your repository.

## Required Configuration

### For Public Repositories

✅ **No additional setup required!** All workflows will run automatically.

### For Private Repositories

You may need to enable GitHub Actions:
1. Go to **Settings** → **Actions** → **General**
2. Enable "Allow all actions and reusable workflows"

## Optional Secrets

Some features require GitHub secrets to be configured:

### 1. Code Coverage (Optional)

To enable code coverage reporting to Codecov:

1. Sign up at [codecov.io](https://codecov.io) (free for open source)
2. Link your repository
3. Get your upload token
4. Add it to GitHub:
   - Go to **Settings** → **Secrets and variables** → **Actions**
   - Click **New repository secret**
   - Name: `CODECOV_TOKEN`
   - Value: Your Codecov token

**Without this secret**: Coverage workflow runs but doesn't upload results (harmless warning).

### 2. Publishing to crates.io (Required for releases)

To enable automated publishing to crates.io:

1. Create an account at [crates.io](https://crates.io)
2. Generate an API token at https://crates.io/settings/tokens
3. Add it to GitHub:
   - Go to **Settings** → **Secrets and variables** → **Actions**
   - Click **New repository secret**
   - Name: `CARGO_REGISTRY_TOKEN`
   - Value: Your crates.io API token

**Without this secret**: Release workflow will fail at the publish step.

## Workflow Permissions

The security audit workflow requires specific permissions. These are automatically configured in the workflow file:

```yaml
permissions:
  contents: read
  issues: write
  checks: write
```

If you see permission errors, ensure your repository settings allow workflows to create checks:
- Go to **Settings** → **Actions** → **General**
- Under "Workflow permissions", select "Read and write permissions"

## Disabling Optional Workflows

### Disable Code Coverage

If you don't want code coverage:
1. Delete or comment out the `coverage` job in `.github/workflows/ci.yml`
2. Or add this condition: `if: false` under the job name

### Disable Benchmarks

If you don't want weekly benchmark runs:
1. Remove the `schedule` trigger from `.github/workflows/benchmark.yml`
2. Benchmarks will still run on pushes to main

### Disable Security Audits

If you don't want automated security audits:
1. Delete or comment out the `security` job in `.github/workflows/ci.yml`
2. You can still run `cargo audit` locally

## Common Issues

### "cargo-audit found 1 vulnerability"

This is informational. The workflow will:
- Install the latest cargo-audit
- Scan dependencies
- Report any known vulnerabilities
- Create an issue if configured

To fix vulnerabilities:
```bash
cargo update
cargo audit
```

### "CODECOV_TOKEN not found"

This is expected if you haven't configured Codecov. The workflow will:
- Generate coverage data
- Attempt to upload (fails gracefully)
- Continue without breaking the build

To disable the warning: Configure the token or remove the codecov upload step.

### "gh-pages branch not found" (Benchmarks)

This has been fixed in the latest workflow. Benchmark results are now:
- Saved as workflow artifacts
- Available for 30 days
- Downloadable from the Actions tab

No setup required.

## Testing Locally

Before pushing, you can test locally:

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

# Security audit (requires cargo-audit)
cargo install cargo-audit
cargo audit
```

## Monitoring CI/CD

### View Workflow Runs
1. Go to the **Actions** tab in your repository
2. Select a workflow from the left sidebar
3. Click on a run to see details

### Download Artifacts
1. Go to **Actions** → Select a workflow run
2. Scroll to "Artifacts" section at the bottom
3. Click to download (benchmark results, etc.)

### CI Status Badge

Add to your README.md:

```markdown
[![CI](https://github.com/USERNAME/REPO/workflows/CI/badge.svg)](https://github.com/USERNAME/REPO/actions)
```

## Customization

### Change Rust Versions Tested

Edit `.github/workflows/ci.yml`:

```yaml
matrix:
  rust:
    - stable
    - beta
    - nightly
    - 1.75.0  # Add specific versions
```

### Change MSRV

Update both:
1. `Cargo.toml`: `rust-version = "1.75.0"`
2. `.github/workflows/ci.yml`: `toolchain: 1.75.0`

### Change Benchmark Schedule

Edit `.github/workflows/benchmark.yml`:

```yaml
schedule:
  - cron: '0 0 * * 1'  # Weekly on Monday
  # - cron: '0 0 * * *'  # Daily
  # - cron: '0 0 1 * *'  # Monthly
```

## Security Best Practices

1. **Never commit secrets** to the repository
2. **Use repository secrets** for sensitive data
3. **Review Dependabot PRs** regularly
4. **Keep actions up to date** (Dependabot handles this)
5. **Monitor security audit results**

## Support

If you encounter issues:
1. Check [CI_README.md](.github/CI_README.md) for troubleshooting
2. Review workflow logs in the Actions tab
3. Ensure all secrets are correctly configured
4. Verify repository permissions are set correctly

## What Gets Tested

Every push triggers:
- ✅ Tests on stable, beta, and nightly Rust
- ✅ Formatting checks
- ✅ Clippy linting
- ✅ Feature combination tests
- ✅ Security vulnerability scanning
- ✅ Documentation build
- ✅ MSRV compatibility check
- ✅ Code coverage generation (optional upload)

Weekly:
- ✅ Benchmark runs

On version tags:
- ✅ GitHub release creation
- ✅ crates.io publication

## Lean CI Philosophy

This CI/CD setup follows a "lean" approach:
- **Fast**: Uses caching aggressively (~5-8 min with cache)
- **Minimal**: No unnecessary tools or steps
- **Reliable**: Well-tested actions from trusted sources
- **Flexible**: Easy to customize or disable features
- **Free**: Works on GitHub's free tier for open source

## Next Steps

1. Push your code to GitHub
2. Check the Actions tab to verify workflows run
3. (Optional) Configure Codecov token for coverage reporting
4. (Optional) Configure crates.io token when ready to publish
5. Add CI badge to README.md

That's it! Your CI/CD pipeline is ready. 🚀