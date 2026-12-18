# Deployment

This app is a single Node.js web service. Express serves the built React frontend and upload API from the same origin.

## Build and start

- Runtime: Node.js 22 (Node.js 20+ is supported)
- Install: `npm install`
- Check: `npm run check`
- Build: `npm run build`
- Start: `npm start`
- Health check: `/api/health`

The server binds to `0.0.0.0` and uses the hosting provider's `PORT` environment variable.

## EthioDeploy

Connect the GitHub repository `asteravellen/zip-to-github` as a Node.js web service.

- Install command: `npm install`
- Build command: `npm run check && npm run build`
- Start command: `npm start`
- Health check path: `/api/health`

The repository includes both a Dockerfile and Nixpacks configuration. If the platform lets you choose a builder, use one builder consistently; do not configure conflicting custom start commands. The service itself listens on the assigned `PORT`.

After deployment, test `/api/health`. It should return:

```json
{"ok":true,"service":"zip-to-github"}
```

No GitHub token is required as a deployment environment variable. Each user supplies their own fine-grained token when uploading. The app does not persist it.

## Limits and protections

- ZIP archive: 20 MB maximum
- Files: 200 maximum
- Total extracted content: 50 MB maximum
- Individual file: 8 MB maximum
- Compression ratio: 100:1 maximum
- Upload rate: 5 attempts per IP per 15 minutes
- Upload request timeout: 3 minutes

GitHub API permissions, rate limits, repository rules, and platform ingress limits still apply. A DNS resolution error for the generated hostname must be fixed by the hosting platform/domain assignment; changing application source code cannot create a DNS record.
