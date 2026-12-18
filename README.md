# ZIP to GitHub

A mobile-friendly web app that uploads a ZIP archive into a GitHub repository while preserving its folder structure.

## Stack

- React + TypeScript + Vite
- Node.js + Express
- JSZip for ZIP inspection
- GitHub REST Git Database API for batched commits

## Requirements

- Node.js 20+
- A GitHub fine-grained personal access token with **Contents: Read and write** permission for the destination repository.

## Run locally

```bash
npm install
npm run dev
```

Open http://localhost:5173. Vite proxies API requests to the Express server on port 3000.

## Production

```bash
npm install
npm run check
npm run build
npm start
```

The Express server serves the built frontend and API from the same origin. It listens on `0.0.0.0` and uses the hosting platform's `PORT` environment variable.

## Upload limits

- ZIP archive: 20 MB
- Files per archive: 200
- Total extracted content: 50 MB
- Individual file: 8 MB
- Compression ratio: 100:1 maximum
- Upload attempts: 5 per IP per 15 minutes

## Security

- The GitHub token is sent only with the upload request and is not stored in a database, browser storage, or logs.
- Use a fine-grained token scoped only to the destination repository, with Contents read/write permission.
- ZIP paths, absolute paths, traversal paths, control characters, duplicate paths, and symbolic links are rejected.
- Declared uncompressed sizes and compression ratios are checked before extraction; actual extracted sizes are checked again.
- Upload size, field count, file count, and request rate are limited.
- Existing repository files are not deleted. Files with matching paths are replaced; other files remain unchanged.

## Notes

The uploader preserves paths inside the ZIP by default. You can optionally remove one shared top-level wrapper folder so the project contents land directly in the repository root. The preview lists the resulting paths before upload. Upload progress is shown while the archive is sent; GitHub commit processing may continue after the transfer reaches 100%.
