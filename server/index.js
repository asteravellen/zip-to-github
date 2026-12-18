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
const MAX_COMPRESSION_RATIO = 100;
const API = "https://api.github.com";
const uploadAttempts = new Map();

app.disable("x-powered-by");
app.set("trust proxy", 1);

// Allow the UI to call this API even if SnapDeploy serves it from a
// separate frontend origin. No cookies are used; the GitHub token is
// supplied per request in the request body.
app.use((req, res, next) => {
  res.setHeader("Access-Control-Allow-Origin", "*");
  res.setHeader("Access-Control-Allow-Methods", "GET, POST, OPTIONS");
  res.setHeader("Access-Control-Allow-Headers", "Content-Type, Authorization");
  if (req.method === "OPTIONS") return res.sendStatus(204);
  next();
});

app.use(express.json({ limit: "32kb", strict: true }));

const upload = multer({
  storage: multer.memoryStorage(),
  limits: {
    fileSize: MAX_ZIP_BYTES,
    files: 1,
    fields: 5,
    parts: 6,
    fieldSize: 1024,
    fieldNameSize: 100,
    fieldArrayIndexLimit: 10,
    fieldNestingDepth: 1
  },
  fileFilter: (_req, file, callback) => {
    const nameLooksLikeZip = /\.zip$/i.test(file.originalname || "");
    const mimeLooksLikeZip = [
      "application/zip",
      "application/x-zip-compressed",
      "application/octet-stream"
    ].includes(file.mimetype);
    callback(nameLooksLikeZip && mimeLooksLikeZip ? null : new Error("Choose a valid .zip archive."), nameLooksLikeZip && mimeLooksLikeZip);
  }
});

function rateLimitUpload(req, res, next) {
  const now = Date.now();
  const windowMs = 15 * 60 * 1000;
  const maxAttempts = 5;
  for (const [key, value] of uploadAttempts) {
    if (value.resetAt <= now) uploadAttempts.delete(key);
  }
  const key = req.ip || req.socket.remoteAddress || "unknown";
  const current = uploadAttempts.get(key);
  if (!current || current.resetAt <= now) {
    uploadAttempts.set(key, { count: 1, resetAt: now + windowMs });
    return next();
  }
  if (current.count >= maxAttempts) {
    res.set("Retry-After", String(Math.ceil((current.resetAt - now) / 1000)));
    return res.status(429).json({ error: "Too many upload attempts. Try again in 15 minutes." });
  }
  current.count += 1;
  return next();
}

function cleanPath(input) {
  const normalized = String(input).replaceAll("\\", "/");
  if (!normalized || normalized.startsWith("/") || /^[a-zA-Z]:/.test(normalized)) {
    throw new Error("ZIP contains an absolute or empty file path.");
  }
  if (/[\u0000-\u001f\u007f]/.test(normalized)) {
    throw new Error("ZIP contains a file path with control characters.");
  }
  const parts = normalized.split("/");
  if (parts.some((part) => !part || part === "." || part === "..")) {
    throw new Error("ZIP contains an unsafe file path.");
  }
  if (parts.some((part) => part.toLowerCase() === ".git")) {
    throw new Error("ZIP must not contain a .git directory.");
  }
  return parts.join("/");
}

function validateBranch(value, fallback) {
  const branch = String(value || fallback || "main").trim();
  if (
    !branch ||
    branch === "@" ||
    branch.startsWith("-") ||
    branch.startsWith("/") ||
    branch.endsWith("/") ||
    branch.endsWith(".") ||
    branch.includes("..") ||
    branch.includes("@{") ||
    branch.includes("//") ||
    branch.split("").some((char) => " ~^:?*[]".includes(char) || char.charCodeAt(0) === 92) ||
    branch.split("/").some((part) => !part || part.startsWith(".") || part.endsWith(".lock"))
  ) {
    throw new Error("Invalid branch name. Use a valid Git branch name, such as main or feature/my-change.");
  }
  return branch;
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
  let response;
  try {
    response = await fetch(`${API}${endpoint}`, {
      ...options,
      headers: { ...githubHeaders(token), ...(options.headers || {}) },
      signal: AbortSignal.timeout(20000)
    });
  } catch (error) {
    if (error.name === "TimeoutError" || error.name === "AbortError") {
      throw new Error("GitHub API timed out. Check your connection and try again.");
    }
    throw new Error("Could not connect to GitHub. Try again in a moment.");
  }

  const responseText = await response.text();
  let data;
  try { data = responseText ? JSON.parse(responseText) : {}; }
  catch { data = { message: responseText }; }

  if (!response.ok) {
    const error = new Error(data?.message || `GitHub returned HTTP ${response.status}`);
    error.status = response.status;
    throw error;
  }
  return data;
}

function parseRepo(value) {
  const match = String(value || "").trim().match(/^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)$/);
  if (!match || match[1] === "." || match[1] === ".." || match[2] === "." || match[2] === "..") {
    throw new Error("Repository must use the format owner/repository.");
  }
  return { owner: match[1], repo: match[2], full: `${match[1]}/${match[2]}` };
}

function declaredSize(entry) {
  const size = entry?._data?.uncompressedSize;
  const compressed = entry?._data?.compressedSize;
  if (!Number.isSafeInteger(size) || size < 0 || !Number.isSafeInteger(compressed) || compressed < 0) {
    throw new Error("ZIP contains an entry with invalid size metadata.");
  }
  return { size, compressed };
}

async function inspectArchive(buffer, stripRoot = false) {
  if (!Buffer.isBuffer(buffer) || buffer.length < 4 || buffer[0] !== 0x50 || buffer[1] !== 0x4b) {
    throw new Error("The selected file is not a valid ZIP archive.");
  }

  let zip;
  try {
    // Do not run checkCRC32 here: it inflates every entry once before we
    // enforce our own limits, doubling work on untrusted archives.
    zip = await JSZip.loadAsync(buffer, { createFolders: false });
  } catch {
    throw new Error("This ZIP is invalid, damaged, or uses an unsupported compression format.");
  }

  const files = [];
  const seen = new Set();
  let totalDeclaredBytes = 0;

  for (const [rawName, entry] of Object.entries(zip.files)) {
    if (entry.dir) continue;
    const originalName = entry.unsafeOriginalName || rawName;
    const filePath = cleanPath(originalName);
    const { size, compressed } = declaredSize(entry);

    if (seen.has(filePath)) throw new Error(`Duplicate path in ZIP: ${filePath}`);
    seen.add(filePath);

    const unixMode = entry.unixPermissions;
    if (typeof unixMode === "number" && (unixMode & 0o170000) === 0o120000) {
      throw new Error(`Symbolic links are not supported: ${filePath}`);
    }
    if (size > MAX_FILE_BYTES) throw new Error(`${filePath} is larger than the 8 MB per-file limit.`);
    if (size > 0 && (compressed === 0 || size / compressed > MAX_COMPRESSION_RATIO)) {
      throw new Error(`Suspicious compression ratio detected in ${filePath}. This ZIP was rejected for safety.`);
    }

    totalDeclaredBytes += size;
    if (totalDeclaredBytes > MAX_TOTAL_BYTES) {
      throw new Error("The extracted ZIP is larger than the 50 MB total limit.");
    }

    files.push({ path: filePath, entry, declaredSize: size });
    if (files.length > MAX_FILES) throw new Error(`ZIP contains more than ${MAX_FILES} files.`);
  }

  if (!files.length) throw new Error("No files were found inside this ZIP.");

  const prepared = [];
  let actualTotal = 0;
  for (const item of files) {
    let content;
    try {
      content = await item.entry.async("nodebuffer");
    } catch {
      throw new Error(`Could not extract ${item.path}. The ZIP may be damaged or encrypted.`);
    }
    if (content.length !== item.declaredSize || content.length > MAX_FILE_BYTES) {
      throw new Error(`The actual extracted size of ${item.path} does not match the ZIP metadata.`);
    }
    actualTotal += content.length;
    if (actualTotal > MAX_TOTAL_BYTES) throw new Error("The extracted ZIP is larger than the 50 MB total limit.");
    prepared.push({ path: item.path, content });
  }
  if (stripRoot && prepared.length) {
    const firstSegments = prepared.map((file) => file.path.split("/"));
    const root = firstSegments[0][0];
    const canStrip = firstSegments.every((parts) => parts.length > 1 && parts[0] === root);
    if (canStrip) {
      const stripped = prepared.map((file) => ({ ...file, path: file.path.slice(root.length + 1) }));
      const paths = new Set();
      for (const file of stripped) {
        if (!file.path || paths.has(file.path)) {
          throw new Error("Removing the top-level folder creates duplicate or empty file paths.");
        }
        paths.add(file.path);
      }
      return stripped;
    }
  }
  return prepared;
}

app.get(["/api/health", "/healthz"], (_req, res) => {
  res.status(200).json({ ok: true, service: "zip-to-github" });
});

app.post("/api/upload", rateLimitUpload, upload.single("archive"), async (req, res) => {
  try {
    const token = String(req.body?.token || "").trim();
    const repositoryInput = String(req.body?.repository || "").trim();
    const branchInput = String(req.body?.branch || "").trim();
    const message = String(req.body?.message || "Upload ZIP archive").trim().slice(0, 120) || "Upload ZIP archive";
    const stripRoot = req.body?.stripRoot === "true";

    if (!token) return res.status(400).json({ error: "Enter a GitHub token." });
    if (!req.file) return res.status(400).json({ error: "Choose a ZIP file first." });

    const target = parseRepo(repositoryInput);
    const files = await inspectArchive(req.file.buffer, stripRoot);
    const repoInfo = await github(token, `/repos/${target.full}`);
    const defaultBranch = repoInfo.default_branch || "main";
    const branch = validateBranch(branchInput, defaultBranch);
    const isEmptyRepo = Number(repoInfo.size || 0) === 0;

    if (isEmptyRepo && branch !== defaultBranch) {
      throw new Error("For an empty repository, use its default branch first.");
    }

    let ref;
    let currentCommit;
    let baseTree;

    try {
      ref = await github(token, `/repos/${target.full}/git/ref/heads/${encodeURIComponent(branch)}`);
      currentCommit = await github(token, `/repos/${target.full}/git/commits/${ref.object.sha}`);
      baseTree = currentCommit.tree.sha;
    } catch (error) {
      if (error.status !== 404 && error.status !== 409) throw error;
      if (!isEmptyRepo) {
        throw new Error(`Branch "${branch}" does not exist. Create it on GitHub first or choose an existing branch.`);
      }
    }

    let uploaded = 0;
    let firstCommitSha = null;
    let remaining = files;

    // GitHub cannot create the first Git Database commit in an empty repo.
    if (!ref) {
      const first = files[0];
      const created = await github(token, `/repos/${target.full}/contents/${first.path.split("/").map(encodeURIComponent).join("/")}`, {
        method: "PUT",
        body: JSON.stringify({
          message,
          content: first.content.toString("base64")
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
    return res.json({
      ok: true,
      repository: target.full,
      branch,
      uploadedFiles: files.length,
      commit: verification.sha || firstCommitSha,
      commitUrl: verification.html_url || `https://github.com/${target.full}/commit/${firstCommitSha}`,
      note: [
        isEmptyRepo && files.length > 1 ? "Empty repository initialized; all remaining files were committed afterward." : "Files uploaded successfully.",
        stripRoot ? "Top-level folder was removed when the ZIP had one shared wrapper folder." : "ZIP folder paths were preserved."
      ].join(" ")
    });
  } catch (error) {
    const status = error.status && error.status >= 400 && error.status < 500
      ? error.status
      : error.message?.includes("timed out") ? 504 : 500;
    return res.status(status).json({
      error: error.message || "Upload failed. Please try again."
    });
  }
});

app.use((error, _req, res, _next) => {
  if (res.headersSent) return;
  const message = error?.code === "LIMIT_FILE_SIZE"
    ? "ZIP is larger than the 20 MB upload limit."
    : error?.code === "LIMIT_UNEXPECTED_FILE"
      ? "Only one ZIP file can be uploaded at a time."
      : error?.message || "Request failed.";
  return res.status(error?.code === "LIMIT_FILE_SIZE" ? 413 : 400).json({ error: message });
});

app.use(express.static(DIST_DIR, {
  index: false,
  fallthrough: true,
  dotfiles: "deny",
  maxAge: "1h"
}));

app.get("/", (_req, res) => {
  res.sendFile(INDEX_FILE, (error) => {
    if (error && !res.headersSent) {
      res.status(503).type("text/plain").send("Frontend build is missing. Check that npm run build runs before npm start.");
    }
  });
});

app.get("*", (req, res, next) => {
  if (req.method !== "GET" || !req.accepts("html")) return next();
  res.sendFile(INDEX_FILE, (error) => {
    if (error && !res.headersSent) {
      res.status(503).type("text/plain").send("Frontend build is missing. Check that npm run build runs before npm start.");
    }
  });
});

const httpServer = app.listen(PORT, "0.0.0.0", () => {
  console.log(`ZIP to GitHub listening on 0.0.0.0:${PORT}`);
});

function shutdown(signal) {
  console.log(`${signal} received; closing HTTP server...`);
  httpServer.close((error) => {
    if (error) {
      console.error("Error while closing HTTP server:", error);
      process.exitCode = 1;
    }
  });
  setTimeout(() => process.exit(0), 10000).unref();
}

process.once("SIGTERM", () => shutdown("SIGTERM"));
process.once("SIGINT", () => shutdown("SIGINT"));
