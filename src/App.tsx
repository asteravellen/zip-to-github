import { ChangeEvent, FormEvent, useMemo, useState } from "react";
import JSZip from "jszip";

type PreviewFile = { path: string; size: number };

const MAX_ZIP_BYTES = 20 * 1024 * 1024;
const MAX_TOTAL_BYTES = 50 * 1024 * 1024;
const MAX_FILE_BYTES = 8 * 1024 * 1024;
const MAX_FILES = 200;
const MAX_COMPRESSION_RATIO = 100;
const API_BASE = (import.meta.env.VITE_API_URL || window.location.origin).replace(/\/$/, "");

function getUploadPaths(files: PreviewFile[], stripRoot: boolean) {
  if (!stripRoot || !files.length) return files;
  const parts = files.map((file) => file.path.split("/"));
  const root = parts[0][0];
  if (!parts.every((item) => item.length > 1 && item[0] === root)) return files;
  return files.map((file) => ({ ...file, path: file.path.slice(root.length + 1) }));
}

function uploadArchive(body: FormData, onProgress: (percent: number) => void) {
  return new Promise<any>((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.open("POST", `${API_BASE}/api/upload`);
    request.timeout = 180000;
    request.upload.onprogress = (event) => {
      if (event.lengthComputable) onProgress(Math.min(99, Math.round((event.loaded / event.total) * 100)));
    };
    request.onload = () => {
      let data: any = {};
      try { data = request.responseText ? JSON.parse(request.responseText) : {}; } catch { /* handled below */ }
      if (request.status >= 200 && request.status < 300) resolve(data);
      else reject(new Error(data.error || `Upload gagal (HTTP ${request.status}).`));
    };
    request.onerror = () => reject(new Error("Tidak bisa terhubung ke server upload. Periksa koneksi atau status server, lalu coba lagi."));
    request.ontimeout = () => reject(new Error("Upload melewati batas waktu 3 menit. Periksa repository sebelum mencoba lagi."));
    request.onabort = () => reject(new Error("Upload dibatalkan."));
    request.send(body);
  });
}

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function validateArchivePath(value: string) {
  const normalized = value.replaceAll("\\", "/");
  const parts = normalized.split("/");
  if (
    !normalized ||
    normalized.startsWith("/") ||
    /^[a-zA-Z]:/.test(normalized) ||
    /[\u0000-\u001f\u007f]/.test(normalized) ||
    parts.some((part) => !part || part === "." || part === ".." || part.toLowerCase() === ".git")
  ) {
    throw new Error("ZIP contains an unsafe file path.");
  }
  return parts.join("/");
}

export default function App() {
  const [archive, setArchive] = useState<File | null>(null);
  const [files, setFiles] = useState<PreviewFile[]>([]);
  const [repository, setRepository] = useState("");
  const [branch, setBranch] = useState("");
  const [message, setMessage] = useState("Upload arsip ZIP");
  const [token, setToken] = useState("");
  const [showToken, setShowToken] = useState(false);
  const [stripRoot, setStripRoot] = useState(false);
  const [uploadPercent, setUploadPercent] = useState(0);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState("");
  const [error, setError] = useState("");
  const [result, setResult] = useState<{ repository: string; branch: string; uploadedFiles: number; commitUrl: string; note: string } | null>(null);

  const totalSize = useMemo(() => files.reduce((sum, file) => sum + file.size, 0), [files]);
  const previewFiles = useMemo(() => getUploadPaths(files, stripRoot), [files, stripRoot]);
  const rootWasStripped = previewFiles !== files;

  async function chooseArchive(event: ChangeEvent<HTMLInputElement>) {
    const selected = event.target.files?.[0] || null;
    setError("");
    setResult(null);
    setFiles([]);
    setArchive(selected);
    if (!selected) return;

    if (!selected.name.toLowerCase().endsWith(".zip")) {
      setError("Pilih file dengan format .zip.");
      setArchive(null);
      event.target.value = "";
      return;
    }
    if (selected.size > MAX_ZIP_BYTES) {
      setError("Ukuran ZIP maksimal 20 MB.");
      setArchive(null);
      event.target.value = "";
      return;
    }

    try {
      const header = new Uint8Array(await selected.slice(0, 4).arrayBuffer());
      if (header[0] !== 0x50 || header[1] !== 0x4b) {
        throw new Error("File ini bukan arsip ZIP yang valid.");
      }

      const zip = await JSZip.loadAsync(selected, { createFolders: false });
      const entries: PreviewFile[] = [];
      const seen = new Set<string>();
      let total = 0;

      for (const [rawPath, entry] of Object.entries(zip.files)) {
        if (entry.dir) continue;
        const path = validateArchivePath(entry.unsafeOriginalName || rawPath);
        const metadata = (entry as unknown as { _data?: { uncompressedSize?: number; compressedSize?: number } })._data;
        const size = metadata?.uncompressedSize;
        const compressed = metadata?.compressedSize;

        if (!Number.isSafeInteger(size) || (size as number) < 0 || !Number.isSafeInteger(compressed) || (compressed as number) < 0) {
          throw new Error("ZIP memiliki metadata ukuran file yang tidak valid.");
        }
        if (seen.has(path)) throw new Error(`Path duplikat di ZIP: ${path}`);
        seen.add(path);

        const unixMode = entry.unixPermissions;
        if (typeof unixMode === "number" && (unixMode & 0o170000) === 0o120000) {
          throw new Error(`Symbolic link tidak didukung: ${path}`);
        }
        if ((size as number) > MAX_FILE_BYTES) throw new Error(`${path} melebihi batas 8 MB per file.`);
        if ((size as number) > 0 && (!(compressed as number) || (size as number) / (compressed as number) > MAX_COMPRESSION_RATIO)) {
          throw new Error(`Rasio kompresi mencurigakan di ${path}. ZIP ditolak demi keamanan.`);
        }

        total += size as number;
        if (total > MAX_TOTAL_BYTES) throw new Error("Total hasil ekstrak ZIP maksimal 50 MB.");
        entries.push({ path, size: size as number });
        if (entries.length > MAX_FILES) throw new Error("Maksimal 200 file per ZIP.");
      }

      if (!entries.length) throw new Error("ZIP ini tidak berisi file.");
      setFiles(entries);
    } catch (e) {
      setError(e instanceof Error ? e.message : "ZIP tidak dapat dibaca.");
      setArchive(null);
      event.target.value = "";
    }
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError("");
    setResult(null);
    if (!archive || !files.length) return setError("Pilih ZIP yang valid terlebih dahulu.");
    if (!repository.trim()) return setError("Masukkan repository tujuan, contoh: username/nama-repo.");
    if (!token.trim()) return setError("Masukkan GitHub token.");

    setBusy(true);
    setProgress("Membaca arsip dan mengirim file ke GitHub…");
    try {
      const body = new FormData();
      body.append("archive", archive);
      body.append("repository", repository.trim());
      body.append("branch", branch.trim());
      body.append("message", message.trim() || "Upload ZIP archive");
      body.append("token", token.trim());

      const response = await fetch(`${API_BASE}/api/upload`, { method: "POST", body });
      const data = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(data.error || `Upload gagal (HTTP ${response.status}).`);
      setResult(data);
      setProgress("");
      setToken("");
      setShowToken(false);
    } catch (e) {
      const message = e instanceof Error ? e.message : "Upload gagal. Coba lagi.";
      setError(
        message === "Failed to fetch" || message === "Load failed"
          ? "Tidak bisa terhubung ke server upload. Buka alamat server /api/health, tunggu sampai server aktif, lalu coba lagi. Jika frontend dan backend berbeda, atur VITE_API_URL ke alamat backend SnapDeploy."
          : message
      );
      setProgress("");
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="page-shell">
      <header className="topbar">
        <a className="brand" href="/" aria-label="ZIP to GitHub home">
          <span className="brand-mark">Z<span>↗</span></span>
          <span>zip<span className="brand-muted">to</span>github</span>
        </a>
        <a className="github-link" href="https://github.com/asteravellen/zip-to-github" target="_blank" rel="noreferrer">
          <span aria-hidden="true">⌘</span> Source
        </a>
      </header>

      <section className="hero">
        <div className="eyebrow"><span className="pulse" /> ZIP UPLOADER · GITHUB</div>
        <h1>Upload project.<br /><span>Ke GitHub.</span></h1>
        <p className="hero-copy">Pilih ZIP, pertahankan struktur folder, lalu kirim seluruh project ke repository GitHub.</p>
      </section>

      <form className="workspace" onSubmit={submit}>
        <section className="panel upload-panel">
          <div className="section-heading">
            <div><span className="step">01</span><h2>Pilih file ZIP</h2></div>
            <span className="limit">MAX 20 MB</span>
          </div>
          <label className={`dropzone ${archive ? "has-file" : ""}`}>
            <input type="file" accept=".zip,application/zip" onChange={chooseArchive} disabled={busy} />
            <span className="upload-icon">{archive ? "✓" : "↑"}</span>
            <strong>{archive ? archive.name : "Ketuk untuk memilih file ZIP"}</strong>
            <span>{archive ? `${formatBytes(archive.size)} · Siap diunggah` : "Pilih dari penyimpanan perangkat kamu"}</span>
            <span className="browse-button">{archive ? "Pilih ZIP lain" : "Pilih file"}</span>
          </label>

          {files.length > 0 && (
            <div className="preview">
              <div className="preview-head">
                <div><strong>Isi arsip</strong><span>{files.length} file · {formatBytes(totalSize)} extracted</span></div>
                <span className="ready-pill"><i /> READY</span>
              </div>
              <div className="file-list">
                {previewFiles.slice(0, 8).map((file) => (
                  <div className="file-row" key={file.path}>
                    <span className="file-symbol">▤</span>
                    <span className="file-path">{file.path}</span>
                    <span className="file-size">{formatBytes(file.size)}</span>
                  </div>
                ))}
                {files.length > 8 && <div className="more-files">+ {files.length - 8} more files</div>}
              </div>
              <p className="preserve-note"><span>↳</span> {stripRoot && rootWasStripped ? "Folder pembungkus teratas dilepas; isi ZIP akan masuk langsung ke root repo." : "Struktur folder ZIP akan tetap dipertahankan."}</p>
            </div>
          )}
        </section>

        <section className="panel destination-panel">
          <div className="section-heading">
            <div><span className="step">02</span><h2>Tujuan repository</h2></div>
            <span className="private-note">TOKEN HANYA SEMENTARA</span>
          </div>
          <label className="field-label" htmlFor="repository">Repository tujuan</label>
          <div className="input-wrap repo-input"><span className="input-prefix">github.com /</span><input id="repository" value={repository} onChange={(e) => setRepository(e.target.value)} placeholder="username/nama-repo" autoCapitalize="none" autoCorrect="off" disabled={busy} /></div>
          <div className="field-grid">
            <label><span className="field-label">Branch <em>opsional</em></span><input value={branch} onChange={(e) => setBranch(e.target.value)} placeholder="main atau feature/fitur-baru" autoCapitalize="none" disabled={busy} /></label>
            <label><span className="field-label">Pesan commit</span><input value={message} onChange={(e) => setMessage(e.target.value)} maxLength={120} disabled={busy} /></label>
          </div>
          <label className="field-label token-label" htmlFor="token">GitHub access token</label>
          <div className="input-wrap token-wrap">
            <span className="token-symbol">●</span>
            <input id="token" type={showToken ? "text" : "password"} value={token} onChange={(e) => setToken(e.target.value)} placeholder="github_pat_••••••••••••••••" autoComplete="off" autoCapitalize="none" disabled={busy} />
            <button type="button" className="reveal" onClick={() => setShowToken(!showToken)} disabled={busy}>{showToken ? "Hide" : "Show"}</button>
          </div>
          <p className="helper">Gunakan token fine-grained dengan <b>Contents: Read and write</b> untuk repository tujuan.</p>\n          <label className="option-row"><input type="checkbox" checked={stripRoot} onChange={(e) => setStripRoot(e.target.checked)} disabled={busy || !files.length} /><span><strong>Lepas folder pembungkus teratas</strong><small>Jika semua file berada di satu folder utama, upload isinya langsung ke root repository.</small></span></label>\n          <p className="overwrite-note">File dengan path yang sama di repository akan diperbarui. File lain yang sudah ada tidak dihapus.</p>
          <a className="token-help" href="https://github.com/settings/personal-access-tokens/new" target="_blank" rel="noreferrer">Buat token fine-grained <span>↗</span></a>
        </section>

        {error && <div className="alert error-alert" role="alert"><span>!</span><p>{error}</p></div>}
        {result && <div className="alert success-alert" role="status"><span>✓</span><div><strong>Upload berhasil!</strong><p>{result.uploadedFiles} files sent to {result.repository} · branch {result.branch}</p><small>{result.note}</small><a href={result.commitUrl} target="_blank" rel="noreferrer">Lihat commit ↗</a></div></div>}
        {busy && <div className="progress-line" role="status"><span className="spinner" /><span>{uploadPercent >= 99 ? "File terkirim; GitHub sedang membuat commit…" : `Mengirim arsip… ${uploadPercent}%`}<span className="progress-track"><i style={{ width: `${uploadPercent}%` }} /></span></span></div>}

        <button className="submit-button" type="submit" disabled={busy || !archive || !files.length}>
          {busy ? "Sedang mengunggah…" : <>Upload ke GitHub <span>↗</span></>}
        </button>
        <p className="security-foot"><span>♢</span> Token hanya digunakan saat request dan tidak disimpan oleh aplikasi.</p>
      </form>

      <footer className="footer">
        <span>Made for moving projects, not headaches.</span>
        <span>ZIP TO GITHUB <i>·</i> OPEN SOURCE</span>
      </footer>
    </main>
  );
}
