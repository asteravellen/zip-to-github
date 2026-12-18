# ZIP to GitHub

A mobile-friendly web app for uploading a ZIP archive into a GitHub repository while preserving its folder structure.

## Stack

- React + TypeScript + Vite
- Node.js + Express
- JSZip for archive inspection
- GitHub REST Git Database API for batched commits (with a bootstrap commit for empty repositories)

## Requirements

- Node.js 20+
- A GitHub fine-grained personal access token with **Contents: Read and write** permission for the destination repository.

## Run locally

```bash
npm install
npm run dev
```

Open http://localhost:5173. The Vite development server proxies `/api` requests to the backend on port 3001.

## Production

```bash
npm install
npm run build
npm start
```

The Express server serves the built frontend and the API from the same origin. Set `PORT` if the hosting platform provides one.

## Upload limits

The initial version limits each ZIP to 20 MB, 200 files, 50 MB total extracted content, and 8 MB per individual file. These are conservative application limits, not GitHub-wide limits. GitHub also has its own API and Git object limits.

## Security

- The GitHub token is submitted only with the upload request and is not stored in a database or browser storage.
- Do not share your token or commit it to this repository.
- Use a fine-grained token scoped only to the destination repository.
- ZIP paths are normalized and traversal entries are rejected.
- The app never deletes existing repository files; it adds or replaces only paths present in the uploaded archive.

## Notes

The uploader preserves the ZIP's internal paths. If the archive contains one top-level wrapper folder, that folder is preserved too; the preview lets you inspect paths before committing.
