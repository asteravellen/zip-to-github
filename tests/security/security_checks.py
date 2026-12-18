#!/usr/bin/env python3
"""Static security verification aligned with SECURITY.md."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
checks = [
    ("Android disables cleartext traffic", ROOT / "apps/client/android/app/AndroidManifest.xml", 'android:usesCleartextTraffic="false"'),
    ("Android disables auto backup", ROOT / "apps/client/android/app/AndroidManifest.xml", 'android:allowBackup="false"'),
    ("SSRF blocks link-local metadata", ROOT / "crates/security/src/lib.rs", "is_link_local()"),
    ("Path traversal blocks parent components", ROOT / "crates/security/src/lib.rs", "Component::Normal"),
    ("Secrets redacted in Debug/Display", ROOT / "crates/security/src/lib.rs", "[REDACTED]"),
    ("Constant-time comparison implemented", ROOT / "crates/security/src/lib.rs", "pub fn constant_time_eq"),
    ("Tool execution enforces PolicyEngine", ROOT / "crates/tool-executor/src/lib.rs", "evaluate_tool_execution"),
    ("Tool execution writes audit logs", ROOT / "crates/tool-executor/src/lib.rs", "write_audit"),
    ("Kubernetes runs non-root", ROOT / "infrastructure/kubernetes/api-deployment.yaml", "runAsNonRoot: true"),
    ("Backend verifies Bearer access tokens", ROOT / "backend/api/src/main.rs", "verify_access_token"),
    ("Backend uses explicit CORS origin allowlist", ROOT / "backend/api/src/main.rs", "allow_origin(origins)"),
]

failures = []
for name, path, token in checks:
    if not path.is_file() or token not in path.read_text(encoding="utf-8"):
        failures.append(f"FAILED: {name} ({path.relative_to(ROOT)})")


# Negative regression checks
api_src = (ROOT / "backend/api/src/main.rs").read_text(encoding="utf-8")
if "CorsLayer::permissive" in api_src:
    failures.append("FAILED: CorsLayer::permissive must not be used in backend/api")
if '"api_user"' in api_src:
    failures.append("FAILED: hardcoded api_user identity found in backend/api")

if failures:
    print("\n".join(failures))
    sys.exit(1)

print(f"OK: All {len(checks)} static security checks passed.")
