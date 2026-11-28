#!/usr/bin/env python3
"""Read-only heuristic scan of the Rust/GPUI checkout for auth/admission parity seams.

This is not a compiler, test runner, or proof of behavior. It answers only whether
small, stable markers of the TypeScript oracle contract are visible in Rust source.
Write no files outside this lane's output directory when used as documented.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Iterable

CHECKS = [
    {
        "id": "desktop-private-credential",
        "surface": "desktop",
        "required": True,
        "needles": ["dsh-desktop-session", "DesktopSecret", "constant_time_eq"],
        "paths": ["rust/crates/host/src/authentication.rs"],
    },
    {
        "id": "peer-principal-fixed-host-side",
        "surface": "core",
        "required": True,
        "needles": ["pub enum Principal", "Owner", "pub struct PeerScope", "fixed by in-process Host code"],
        "paths": ["rust/crates/api/gateway/src/admission.rs"],
    },
    {
        "id": "nonowner-access-decision",
        "surface": "core",
        "required": True,
        "needles": ["pub trait RemoteAccessPolicy", "resource-invalid", "remote-access/denied", "is_owner"],
        "paths": ["rust/crates/api/gateway/src/admission.rs", "rust/crates/api/gateway/src/gateway.rs"],
    },
    {
        "id": "token-v1-browser-cookie",
        "surface": "web",
        "required": True,
        "needles": ["dsh-auth-", "token", "SameSite=Strict"],
        "paths": ["rust/crates/host/authentication-token", "rust/apps"],
    },
    {
        "id": "api-connect-v2-independent-peer",
        "surface": "api/http",
        "required": True,
        "needles": ["\"/connect\"", "interactions", "409", "conflict"],
        "paths": ["rust/crates/host/authentication-token", "rust/crates/host/src", "rust/apps"],
    },
    {
        "id": "remote-cookie-provider",
        "surface": "remote",
        "required": True,
        "needles": ["dsh-remote-", "client-remote-connection", "SameSite=Strict"],
        "paths": ["rust/crates", "rust/apps"],
    },
    {
        "id": "qr-one-use-login",
        "surface": "remote",
        "required": True,
        "needles": ["login=qr", "sha256", "invalid-or-expired"],
        "paths": ["rust/crates", "rust/apps"],
    },
    {
        "id": "owner-approved-pairing",
        "surface": "remote",
        "required": True,
        "needles": ["/pairing/request", "/pairing/status", "/pairing/cancel", "slow-down"],
        "paths": ["rust/crates", "rust/apps"],
    },
    {
        "id": "browser-source-trust-fence",
        "surface": "web/core",
        "required": True,
        "needles": ["sec-fetch-site", "trustedHosts", "cross-site", "Host/Origin"],
        "paths": ["rust/crates", "rust/apps"],
    },
    {
        "id": "ordered-authentication-providers",
        "surface": "web/core",
        "required": True,
        "needles": ["first live Peer", "503", "401", "provider"],
        "paths": ["rust/crates/host/authentication-token", "rust/crates/client/connection", "rust/crates/host/src"],
    },
    {
        "id": "liveshare-share-viewer-policy",
        "surface": "remote/experimental-liveshare",
        "required": False,
        "needles": ["share-viewer", "fork-not-permitted", "source-write-unavailable"],
        "paths": ["rust/crates"],
    },
    {
        "id": "sdk-stdio-readiness-gate",
        "surface": "api/sdk-stdio",
        "required": False,
        "needles": ["initialize", "SDK server is not initialized", "shutdown"],
        "paths": ["rust/crates/sdk/server", "rust/apps"],
    },
    {
        "id": "acp-authenticate-immediate-success",
        "surface": "api/acp-stdio",
        "required": False,
        "needles": ["authMethods", "authenticate", "deepseek-harness-acp"],
        "paths": ["rust/crates/acp/acp", "rust/apps"],
    },
]


def files_under(root: Path, rel: str) -> Iterable[Path]:
    path = root / rel
    if path.is_file():
        yield path
    elif path.is_dir():
        yield from (p for p in path.rglob("*.rs") if p.is_file())


def scan(target: Path) -> dict:
    results = []
    for check in CHECKS:
        locations = []
        haystacks = []
        for rel in check["paths"]:
            for path in files_under(target, rel):
                try:
                    text = path.read_text(encoding="utf-8")
                except UnicodeDecodeError:
                    continue
                haystacks.append((path, text))
        missing = []
        for needle in check["needles"]:
            hits = []
            for path, text in haystacks:
                start = 0
                while True:
                    at = text.find(needle, start)
                    if at < 0:
                        break
                    line = text.count("\n", 0, at) + 1
                    hits.append({"path": str(path.relative_to(target)), "line": line, "needle": needle})
                    start = at + len(needle)
                    break
            if hits:
                locations.extend(hits)
            else:
                missing.append(needle)
        state = "present" if not missing else "missing" if not locations else "partial"
        results.append({
            "id": check["id"],
            "surface": check["surface"],
            "required": check["required"],
            "state": state,
            "missingMarkers": missing,
            "hits": locations[:12],
        })
    required_bad = [r["id"] for r in results if r["required"] and r["state"] != "present"]
    return {
        "schemaVersion": 1,
        "targetRoot": str(target),
        "heuristic": True,
        "summary": {
            "checks": len(results),
            "present": sum(r["state"] == "present" for r in results),
            "partial": sum(r["state"] == "partial" for r in results),
            "missing": sum(r["state"] == "missing" for r in results),
            "requiredNotPresent": required_bad,
        },
        "results": results,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("target", nargs="?", default="/Users/devin/repos/deepseek-harness-gpui")
    parser.add_argument("--output")
    args = parser.parse_args()
    report = scan(Path(args.target).resolve())
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        print(text, end="")
    # Missing optional surfaces are not failures. Missing/partial required seams are.
    return 1 if report["summary"]["requiredNotPresent"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
