# Security Policy

## Supported Versions

We release patches for security vulnerabilities in the following versions:

| Version | Supported          |
| ------- | ------------------ |
| 0.1.x   | :white_check_mark: |

## Reporting a Vulnerability

If you discover a security vulnerability in pooling-around, please report it by:

1. **DO NOT** open a public GitHub issue
2. Email the maintainer at the repository owner's GitHub email
3. Include detailed information about the vulnerability:
   - Description of the issue
   - Steps to reproduce
   - Potential impact
   - Suggested fix (if any)

## Response Timeline

- We will acknowledge your report within 48 hours
- We will provide a more detailed response within 7 days
- We will work on a fix and coordinate disclosure with you

## Security Best Practices

When using pooling-around:

1. **Resource Validation**: Always implement health checks for pooled resources
2. **Timeouts**: Configure appropriate timeouts to prevent resource exhaustion
3. **Pool Limits**: Set reasonable min/max pool sizes based on your workload
4. **Error Handling**: Properly handle all `PoolError` variants
5. **Graceful Shutdown**: Always call `pool.close()` when shutting down
6. **Observability**: Enable the `observability` feature in production for monitoring

## Known Security Considerations

- The pool does not encrypt resources in memory
- Resource factory functions should validate inputs and handle errors securely
- The pool is designed for trusted internal use, not for untrusted external resources
- Background tasks use unbounded channels - ensure resources are released promptly
