# Pouchly Multi-Platform Build & Test Guides

## Prerequisites
- **Rust**: 1.80+ (`rustup default 1.80.0`)
- **Node.js**: 18.18+ (20 LTS recommended) & **pnpm** 9.12+
- **Python**: 3.11+ (for architecture, SQLite, and security verification scripts)
- **PostgreSQL**: 16 (optional for local dev; SQLite works out of the box)

## 1. Windows (Desktop + Backend)
1. Install Visual Studio Build Tools with **Desktop development with C++** and Rust (`msvc` toolchain).
2. Run verification scripts:
   ```powershell
   python tools\scripts\verify_architecture.py
   python tools\database\verify_sqlite.py
   python tests\integration\sqlite_e2e.py
   python tests\security\security_checks.py
   node tests\contract\verify_contracts.mjs
   ```
3. Build & test Rust backend and Slint desktop client:
   ```powershell
   cargo test --workspace
   cargo build --release -p pouchly-api -p pouchly-worker -p pouchly-client
   ```

## 2. Linux (Desktop + Backend)
1. Install system deps (Ubuntu/Debian):
   ```bash
   sudo apt-get update && sudo apt-get install -y build-essential pkg-config libssl-dev libfontconfig1-dev libxkbcommon-dev libwayland-dev
   ```
2. Build & test:
   ```bash
   cargo test --workspace
   cargo build --release -p pouchly-api -p pouchly-worker -p pouchly-client
   ```

## 3. macOS (Desktop + Backend)
1. Install Xcode Command Line Tools (`xcode-select --install`) and Rust 1.80+.
2. Build & test:
   ```bash
   cargo test --workspace
   cargo build --release -p pouchly-api -p pouchly-worker -p pouchly-client
   ```

## 4. Android (Slint / NativeActivity)
1. Install Android SDK, NDK, and Rust Android targets:
   ```bash
   rustup target add aarch64-linux-android armv7-linux-androideabi
   cargo install cargo-apk
   ```
2. Build debug/release APK from `apps/client`:
   ```bash
   cd apps/client
   cargo apk build --release
   ```
   Manifest is configured at `apps/client/android/app/AndroidManifest.xml` with `usesCleartextTraffic="false"` and `allowBackup="false"`.

## 5. Web (Next.js App Router)
```bash
pnpm install
pnpm typecheck
pnpm lint
pnpm build
# Local dev server (requires backend API on http://localhost:8080/api/v1)
pnpm --filter @pouchly/web dev
```

## 6. Docker Compose (Backend API + Worker + PostgreSQL)
```bash
cd infrastructure/compose
POUCHLY_DB_PASSWORD=your_strong_password docker compose up --build
```
