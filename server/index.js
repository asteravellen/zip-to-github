import express from "express";
import multer from "multer";
import JSZip from "jszip";
import path from "node:path";
import { fileURLToPath } from "node:url";

const app = express();
const PORT = Number(process.env.PORT || 3000);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");
const DIST_DIR = path.join(ROOT, "dist");
const INDEX_FILE = path.join(DIST_DIR, "index.html");
const MAX_ZIP_BYTES = 20 * 1024 * 1024;
const MAX_TOTAL_BYTES = 50 * 1024 * 1024;
const MAX_FILE_BYTES = 8 * 1024 * 1024;
const MAX_FILES = 200;
const API = "https://api.github.com";

app.disable("x-powered-by");
app.set("trust proxy", 1);
app.use(express.json({ limit: "32kb" }));

const upload = multer({
  storage: multer.memoryStorage(),
  limits: { fileSize: MAX_ZIP_BYTES, files: 1 }
});

function cleanPath(input) {
  const normalized = input.replaceAll("\\", "/");
  if (!normalized || normalized.startsWith("/") || /^[a-zA-Z]:/.test(normalized)) {
    throw new Error("ZIP contains an absolute or empty file path.");
  }
  const parts = normalized.split("/").filter(Boolean);
  if (parts.some((part) => part === "." || part === ".." || part.includes("\0"))) {
    throw new Error("ZIP contains an unsafe path.");
  }
  if (parts[0]?.toLowerCase() === ".git") {
    throw new Error("ZIP must not contain a .git directory.");
  }
  return parts.join("/");
}

function githubHeaders(token) {
  return {
    Accept: "application/vnd.github+json",
    Authorization: `Bearer ${token}`,
    "X-GitHub-Api-Version": "2022-11-28",
    "Content-Type": "application/json"
  };
}

async function github(token, endpoint, options = {}) {
  const response = await fetch(`${API}${endpoint}`, {
    ...options,
    headers: { ...githubHeaders(token), ...(options.headers || {}) }
  });
  const text = await response.text();
  let data;
  try { data = text ? JSON.parse(text) : {}; } catch { data = { message: text }; }
  if (!response.ok) {
    const message = data?.message || `GitHub returned HTTP ${response.status}`;
    const error = new Error(message);
    error.status = response.status;
    throw error;
  }
  return data;
}

function parseRepo(value) {
  const match = String(value || "").trim().match(/^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)$/);
  if (!match) throw new Error("Repository must use the format owner/repository.");
  return { owner: match[1], repo: match[2], full: `${match[1]}/${match[2]}` };
}

async function inspectArchive(buffer) {
  let zip;
  try {
    zip = await JSZip.loadAsync(buffer, { checkCRC32: true, createFolders: false });
  } catch {
    throw new Error("This ZIP is invalid, damaged, or uses an unsupported compression format.");
  }

  const files = [];
  const seen = new Set();
  let totalBytes = 0;

  for (const [rawName, entry] of Object.entries(zip.files)) {
    if (entry.dir) continue;
    const filePath = cleanPath(rawName);
    if (!filePath) continue;
    if (seen.has(filePath)) throw new Error(`Duplicate path in ZIP: ${filePath}`);
    seen.add(filePath);

    const unixMode = entry.unixPermissions;
    if (typeof unixMode === "number" && (unixMode & 0o170000) === 0o120000) {
      throw new Error(`Symbolic links are not supported: ${filePath}`);
    }
    files.push({ path: filePath, entry });
    if (files.length > MAX_FILES) throw new Error(`ZIP contains more than ${MAX_FILES} files.`);
  }

  if (!files.length) throw new Error("No files were found inside this ZIP.");

  const prepared = [];
  for (const item of files) {
    const content = await item.entry.async("nodebuffer");
    if (content.length > MAX_FILE_BYTES) {
      throw new Error(`${item.path} is larger than the 8 MB per-file limit.`);
    }
    totalBytes += content.length;
    if (totalBytes > MAX_TOTAL_BYTES) {
      throw new Error("The extracted ZIP is larger than the 50 MB total limit.");
    }
    prepared.push({ path: item.path, content });
  }

  return prepared;
}

app.get(["/api/health", "/healthz"], (_req, res) => res.status(200).json({ ok: true, service: "zip-to-github" }));

app.post("/api/upload", upload.single("archive"), async (req, res) => {
  try {
    const token = String(req.body.token || "").trim();
    const repositoryInput = String(req.body.repository || "").trim();
    const branchInput = String(req.body.branch || "").trim();
    const message = String(req.body.message || "Upload ZIP archive").trim().slice(0, 120);

    if (!token) return res.status(400).json({ error: "Enter a GitHub token." });
    if (!req.file) return res.status(400).json({ error: "Choose a ZIP file first." });

    const target = parseRepo(repositoryInput);
    const files = await inspectArchive(req.file.buffer);
    const repoInfo = await github(token, `/repos/${target.full}`);
    const branch = branchInput || repoInfo.default_branch || "main";
    const isEmptyRepo = Number(repoInfo.size || 0) === 0;
    if (isEmptyRepo && branch !== (repoInfo.default_branch || "main")) throw new Error("For an empty repository, use its default branch.");
    if (!/^[A-Za-z0-9._-]+$/.test(branch)) throw new Error("For now, branch names may contain letters, numbers, dots, underscores, and hyphens only.");

    let ref = null;
    let currentCommit = null;
    let baseTree = null;
    try {
      ref = await github(token, `/repos/${target.full}/git/ref/heads/${encodeURIComponent(branch)}`);
      currentCommit = await github(token, `/repos/${target.full}/git/commits/${ref.object.sha}`);
      baseTree = currentCommit.tree.sha;
    } catch (error) {
      if (error.status !== 404 && error.status !== 409) throw error;
    }

    let uploaded = 0;
    let firstCommitSha = null;
    let remaining = files;

    // GitHub's Git Database API cannot initialize an empty repository. Create
    // the first uploaded file through Contents API, then use one tree commit.
    if (!ref) {
      const first = files[0];
      const created = await github(token, `/repos/${target.full}/contents/${first.path.split("/").map(encodeURIComponent).join("/")}`, {
        method: "PUT",
        body: JSON.stringify({
          message,
          content: first.content.toString("base64"),
          ...(isEmptyRepo ? {} : { branch })
        })
      });
      firstCommitSha = created.commit.sha;
      uploaded = 1;
      remaining = files.slice(1);
      if (remaining.length) {
        ref = await github(token, `/repos/${target.full}/git/ref/heads/${encodeURIComponent(branch)}`);
        currentCommit = await github(token, `/repos/${target.full}/git/commits/${ref.object.sha}`);
        baseTree = currentCommit.tree.sha;
      }
    }

    if (remaining.length) {
      const entries = [];
      const concurrency = 3;
      for (let i = 0; i < remaining.length; i += concurrency) {
        const batch = remaining.slice(i, i + concurrency);
        const blobs = await Promise.all(batch.map(async (file) => {
          const blob = await github(token, `/repos/${target.full}/git/blobs`, {
            method: "POST",
            body: JSON.stringify({ content: file.content.toString("base64"), encoding: "base64" })
          });
          return { path: file.path, mode: "100644", type: "blob", sha: blob.sha };
        }));
        entries.push(...blobs);
        uploaded += batch.length;
      }

      const tree = await github(token, `/repos/${target.full}/git/trees`, {
        method: "POST",
        body: JSON.stringify({ ...(baseTree ? { base_tree: baseTree } : {}), tree: entries })
      });
      const commit = await github(token, `/repos/${target.full}/git/commits`, {
        method: "POST",
        body: JSON.stringify({
          message,
          tree: tree.sha,
          parents: currentCommit ? [currentCommit.sha] : []
        })
      });

      if (ref) {
        await github(token, `/repos/${target.full}/git/refs/heads/${encodeURIComponent(branch)}`, {
          method: "PATCH",
          body: JSON.stringify({ sha: commit.sha, force: false })
        });
      } else {
        await github(token, `/repos/${target.full}/git/refs`, {
          method: "POST",
          body: JSON.stringify({ ref: `refs/heads/${branch}`, sha: commit.sha })
        });
      }
      firstCommitSha = commit.sha;
    }

    const verification = await github(token, `/repos/${target.full}/commits/${encodeURIComponent(branch)}`);
    res.json({
      ok: true,
      repository: target.full,
      branch,
      uploadedFiles: files.length,
      commit: verification.sha,
      commitUrl: verification.html_url,
      note: files.length > 1 && !currentCommit
        ? "Empty repository initialized; the first file and remaining files were committed in two steps."
        : "Files uploaded in one commit."
    });
  } catch (error) {
    const status = error.status && error.status >= 400 && error.status < 500 ? error.status : 500;
    res.status(status).json({ error: error.message || "Upload failed. Please try again." });
  }
});

app.use((error, _req, res, _next) => {
  const message = error?.code === "LIMIT_FILE_SIZE" ? "ZIP is larger than the 20 MB upload limit." : (error?.message || "Request failed.");
  res.status(400).json({ error: message });
});

app.use(express.static(DIST_DIR, { index: false, fallthrough: true, maxAge: "1h" }));

// Serve the Vite entry explicitly so the homepage does not depend on static
// middleware index-file defaults or the platform working directory.
app.get("/", (_req, res) => {
  res.sendFile(INDEX_FILE, (error) => {
    if (error && !res.headersSent) {
      res.status(503).type("text/plain").send("Frontend build is missing. Check that `npm run build` runs before `npm start`.");
    }
  });
});

app.get("*", (req, res, next) => {
  if (req.method !== "GET" || !req.accepts("html")) return next();
  res.sendFile(INDEX_FILE, (error) => {
    if (error && !res.headersSent) {
      res.status(503).type("text/plain").send("Frontend build is missing. Check that `npm run build` runs before `npm start`.");
    }
  });
});

const httpServer = app.listen(PORT, "0.0.0.0", () => {
  console.log(`ZIP to GitHub listening on 0.0.0.0:${PORT}`);
  console.log(`Serving frontend from ${DIST_DIR}`);
});

function shutdown(signal) {
  console.log(`${signal} received; closing HTTP server...`);
  httpServer.close((error) => {
    if (error) {
      console.error("Error while closing HTTP server:", error);
      process.exitCode = 1;
    }
  });
}

process.once("SIGTERM", () => shutdown("SIGTERM"));
process.once("SIGINT", () => shutdown("SIGINT"));