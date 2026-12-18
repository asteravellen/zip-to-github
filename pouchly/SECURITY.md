# Security Policy

## Reporting a Vulnerability
Do not open public issues for security vulnerabilities. Report suspected issues privately to the project maintainers with reproduction steps and affected module names.

## Core Security Controls
- Secrets are loaded from environment variables or OS/encrypted secret storage and redacted in logs (`SecretString`).
- All uploaded files pass MIME, extension, size, and path-traversal validation before storage.
- Outbound HTTP requests (custom AI providers, MCP HTTP transports) pass SSRF validation against loopback/metadata ranges unless explicitly allow-listed for local development.
- AI tool execution is default-deny: every call requires policy evaluation, explicit approval when elevated, sandbox confinement, and immutable audit logging.
- Sessions use rotating refresh tokens and constant-time HMAC signature verification.
