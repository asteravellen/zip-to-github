# Deployment

This app is a single Node.js web service: the Express server hosts the built React app and the upload API on the same origin.

## Build and start

- Runtime: Node.js 20 or newer
- Install command: `npm install`
- Build command: `npm run build`
- Start command: `npm start`
- Health check: `/api/health`

The server listens on `0.0.0.0` and uses the hosting provider's `PORT` environment variable automatically.

## EthioDeploy or another Node.js host

1. Create a new Node.js web service.
2. Connect the GitHub repository `asteravellen/zip-to-github`.
3. Set the install command to `npm install`.
4. Set the build command to `npm run build`.
5. Set the start command to `npm start`.
6. Deploy and open the generated public URL.
7. Visit `/api/health` and confirm it returns `{"ok":true,"service":"zip-to-github"}`.

No GitHub token or other secret is required as a deployment environment variable. Each user enters their own fine-grained token at upload time; the server uses it only for that request and does not persist it.

## Important limits

The current server is intentionally conservative for small/free hosting plans:

- ZIP archive: 20 MB maximum
- Files: 200 maximum
- Total extracted content: 50 MB maximum
- Individual file: 8 MB maximum

These application limits can be adjusted after testing the actual hosting memory and request-time limits. GitHub API rate limits and repository policies still apply.
