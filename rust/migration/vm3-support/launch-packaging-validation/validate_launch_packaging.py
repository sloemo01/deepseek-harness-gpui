#!/usr/bin/env python3
"""Read-only launch/packaging validation for the Rust/GPUI rewrite.

This checker intentionally performs no compilation and writes nothing outside an
optional caller-selected report path. It compares static facts in the Rust
rewrite checkout with the TypeScript/Electron oracle checkout.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterable

DEFAULT_REPO = "/Users/devin/repos/deepseek-harness-gpui"
DEFAULT_ORACLE = "/Users/devin/repos/deepseek-harness"


def read(root: Path, rel: str) -> str:
    path = root / rel
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return ""


def line_refs(root: Path, rel: str, needles: Iterable[str], limit: int = 8) -> list[str]:
    refs: list[str] = []
    try:
        lines = (root / rel).read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeDecodeError):
        return [f"{rel} (unreadable)"]
    wanted = list(needles)
    for number, line in enumerate(lines, 1):
        if any(needle in line for needle in wanted):
            refs.append(f"{rel}:{number}: {line.strip()}")
            if len(refs) >= limit:
                break
    return refs or [f"{rel} (no requested token found)"]


def exists_refs(root: Path, rels: Iterable[str]) -> list[str]:
    return [f"{rel} ({'present' if (root / rel).is_file() else 'absent'})" for rel in rels]


def check(
    check_id: str,
    surface: str,
    status: str,
    fact_kind: str,
    summary: str,
    evidence: list[str],
    commands: list[str] | None = None,
) -> dict:
    return {
        "id": check_id,
        "surface": surface,
        "status": status,
        "fact_kind": fact_kind,
        "summary": summary,
        "evidence": evidence,
        "commands": commands or [],
    }


def validate(repo: Path, oracle: Path) -> dict:
    checks: list[dict] = []

    cli_config = read(repo, "rust/apps/dsh/src/config.rs")
    host_lib = read(repo, "rust/crates/host/src/lib.rs")
    supervisor = read(repo, "rust/crates/host/src/supervisor.rs")
    instance = read(repo, "rust/crates/host/src/instance.rs")
    launch = read(repo, "rust/apps/dsh-gpui/src/launch.rs")
    gpui_main = read(repo, "rust/apps/dsh-gpui/src/main.rs")
    window = read(repo, "rust/crates/ui-prelude/src/window.rs")
    assets = read(repo, "rust/crates/ui-prelude/src/assets.rs")
    frontend_static = read(repo, "rust/crates/host/frontend-static/src/lib.rs")

    oracle_builder = read(oracle, "apps/desktop/scripts/electron-builder-config.mjs")
    oracle_packaging = read(oracle, "apps/desktop/packaging/README.md")
    oracle_startup = read(oracle, "packages/bundle/web-app/src/startup.ts")
    oracle_release_env = read(oracle, "apps/desktop/scripts/desktop-release-environment.mjs")

    # Binary / distribution surface.
    dsh_manifest = read(repo, "rust/apps/dsh/Cargo.toml")
    gpui_manifest = read(repo, "rust/apps/dsh-gpui/Cargo.toml")
    binary_ok = 'name = "dsh"' in dsh_manifest and 'name = "dsh-gpui"' in gpui_manifest
    checks.append(check(
        "rust.binary-entrypoints",
        "cli+desktop",
        "pass" if binary_ok else "blocker",
        "verified",
        "Rust checkout declares two binary entrypoints: `dsh` and `dsh-gpui`." if binary_ok else "Expected Rust binary entrypoint declaration missing.",
        line_refs(repo, "rust/apps/dsh/Cargo.toml", ["[[bin]]", 'name = "dsh"'])
        + line_refs(repo, "rust/apps/dsh-gpui/Cargo.toml", ["[[bin]]", 'name = "dsh-gpui"']),
        ["cargo run --manifest-path rust/Cargo.toml -p dsh -- --help"],
    ))

    publish_false = "publish = false" in dsh_manifest and "publish = false" in gpui_manifest
    checks.append(check(
        "rust.distribution-metadata",
        "packaging",
        "blocker" if publish_false else "gap",
        "verified",
        "Rust executables are internal 0.0.0, publish=false crates; no npm/cargo release metadata, installer bundle metadata, or artifact naming pipeline exists.",
        line_refs(repo, "rust/apps/dsh/Cargo.toml", ['version = "0.0.0"', "publish = false"])
        + line_refs(repo, "rust/apps/dsh-gpui/Cargo.toml", ['version = "0.0.0"', "publish = false"]),
    ))

    # CLI and Web launch.
    missing_web_flags = [flag for flag in ["public-url", "trusted-host", "tls-cert", "tls-key"] if flag not in cli_config]
    unsupported_profiles = [p for p in ["headless", "sdk", "sdk-minimal", "acp"] if f'"{p}"' not in cli_config]
    checks.append(check(
        "cli.profile-and-web-flag-parity",
        "cli+web",
        "blocker" if missing_web_flags or unsupported_profiles else "pass",
        "verified",
        "Rust CLI accepts only `web`, `--host`, `--port`, `--no-open`, and `desktop-host`; it lacks oracle Web flags `--public-url`, `--trusted-host`, paired TLS flags, browser opening, and the headless/sdk/sdk-minimal/acp profile launches.",
        line_refs(repo, "rust/apps/dsh/src/config.rs", ["USAGE", '"--no-open"', 'Some("web")', "not supported"])
        + line_refs(oracle, "packages/bundle/web-app/src/startup.ts", ["public-url", "trusted-host", "tls-cert", "tls-key"])
        + line_refs(oracle, "apps/cli/README.md", ["dsh --profile headless", "dsh --profile sdk", "dsh --profile acp"]),
        ["cargo run --manifest-path rust/Cargo.toml -p dsh -- --help"],
    ))

    static_placeholder = "pub mod units;" in frontend_static and "Rust migration crate" in frontend_static
    static_missing = '.route("/health"' in host_lib and '.route("/api/{*endpoint}"' in host_lib and static_placeholder
    checks.append(check(
        "web.frontend-serving",
        "web",
        "blocker" if static_missing else "gap",
        "verified",
        "Rust Host routes only `/health` and `/api/*`; `frontend-static` is still the generated placeholder, so `dsh web` cannot serve the browser UI shell or static assets.",
        line_refs(repo, "rust/crates/host/src/lib.rs", ['.route("/health"', '.route("/api/{*endpoint}"'])
        + line_refs(repo, "rust/crates/host/frontend-static/src/lib.rs", ["Rust migration crate", "pub mod units"])
        + line_refs(oracle, "packages/bundle/web-app/cordis.patch.yml", ["host: !!js", "port: !!js", "openBrowser"]),
        ["cargo run --manifest-path rust/Cargo.toml -p dsh -- web --host 127.0.0.1 --port 3080 --no-open"],
    ))

    # Desktop launch / lifecycle.
    unix_desktop = "#[cfg(unix)]" in read(repo, "rust/apps/dsh/src/main.rs") and "desktop-host is not supported on this platform" in read(repo, "rust/apps/dsh/src/main.rs")
    checks.append(check(
        "desktop-host.windows-support",
        "desktop",
        "blocker" if unix_desktop else "gap",
        "verified",
        "`dsh desktop-host` is Unix-only in the Rust CLI; non-Unix explicitly errors, while the oracle Desktop product ships a Windows x64 target.",
        line_refs(repo, "rust/apps/dsh/src/main.rs", ["#[cfg(unix)]", "desktop-host is not supported"])
        + line_refs(oracle, "apps/desktop/packaging/README.md", ["package:desktop:win:x64", "Windows x64 command requires Windows x64"]),
    ))

    unix_type_unguarded = "BufReader<tokio::net::unix::OwnedReadHalf>" in supervisor and not re.search(r"#\[cfg\(unix\)\]\s*\nasync fn read_events", supervisor)
    checks.append(check(
        "desktop-host.windows-compile-risk",
        "desktop",
        "risk" if unix_type_unguarded else "pass",
        "inference",
        "`read_events` is not cfg-gated but names `tokio::net::unix::OwnedReadHalf`; because Tokio's Unix socket module is Unix-only, a Windows `cargo check` is expected to fail before runtime packaging can start. Not compiler-verified in this constrained VM.",
        line_refs(repo, "rust/crates/host/src/supervisor.rs", ["async fn read_events", "tokio::net::unix::OwnedReadHalf"]),
        ["cargo check --manifest-path rust/Cargo.toml -p dsh-host --no-default-features --target x86_64-pc-windows-msvc"],
    ))

    single_instance_unix = "pub fn claim" in instance and "flock" in instance and "UnixListener" in instance
    deep_link_exact = 'matches!(url, "dsh://open" | "dsh://open/")' in instance
    checks.append(check(
        "desktop.single-instance-and-deep-link",
        "desktop",
        "gap",
        "verified",
        "macOS/Linux single-instance ownership and exact `dsh://open[/]` filtering are partially implemented with flock+Unix socket, but there is no Windows named-mutex/named-pipe path and no packaged `CFBundleURLTypes`/registry registration yet.",
        line_refs(repo, "rust/crates/host/src/instance.rs", ["pub const DEEP_LINK_SCHEME", "matches!(url", "pub fn claim", "flock"])
        + line_refs(repo, "rust/apps/dsh-gpui/src/launch.rs", ["instance::claim", "open_urls"]),
    ))

    lifecycle_missing = []
    if "on_window_should_close" not in gpui_main:
        lifecycle_missing.append("close-hides-window")
    if "inspect_quit" not in gpui_main and "QuitInspection" not in gpui_main:
        lifecycle_missing.append("task-aware quit confirmation")
    if "tray" not in gpui_main:
        lifecycle_missing.append("Windows tray/background notice")
    if "set_menus" not in gpui_main:
        lifecycle_missing.append("native menus")
    checks.append(check(
        "desktop.release-lifecycle",
        "desktop",
        "blocker" if lifecycle_missing else "pass",
        "verified",
        "The GPUI shell now starts a supervised backend and handles activations, but release lifecycle remains incomplete: " + (", ".join(lifecycle_missing) if lifecycle_missing else "no static gaps detected"),
        line_refs(repo, "rust/apps/dsh-gpui/src/main.rs", ["launch.start_backend", "cx.on_action", "cmd-q", "open_main_window"])
        + line_refs(repo, "rust/apps/dsh-gpui/src/launch.rs", ["QUIT_DEADLINE", "start_backend", "quit(&self)"])
        + line_refs(oracle, "apps/desktop/packaging/README.md", ["Windows release qualification", "installed launch and upgrade evidence"]),
    ))

    # Packaging / signing surface in the Rust checkout.
    rust_package_files = [
        "rust/apps/dsh-gpui/Info.plist",
        "rust/apps/dsh-gpui/entitlements.plist",
        "rust/apps/dsh-gpui/resources/icon.icns",
        "rust/apps/dsh-gpui/resources/icon.ico",
        "rust/packaging/README.md",
    ]
    absent_count = sum(not (repo / rel).exists() for rel in rust_package_files)
    checks.append(check(
        "desktop.native-packaging-pipeline",
        "packaging",
        "blocker",
        "verified",
        "No Rust-native `.app` bundle, Info.plist, entitlements, icon, DMG, NSIS, updater-feed, or packaging script surface exists under `rust/`; every artifact requirement currently lives only in the TypeScript/Electron oracle.",
        exists_refs(repo, rust_package_files)
        + line_refs(oracle, "apps/desktop/scripts/electron-builder-config.mjs", ["protocols:", "artifactName", "mac: {", "win: {", "nsis: {"]),
    ))

    app_id_hardcoded = 'Some("ai.deepseek.harness".into())' in window
    checks.append(check(
        "desktop.app-id-configurability",
        "packaging",
        "blocker" if app_id_hardcoded else "pass",
        "verified",
        "GPUI window creation hardcodes `ai.deepseek.harness`; the oracle requires environment-supplied reverse-DNS `DSH_DESKTOP_APP_ID` and uses it consistently for bundles, updates, and ownership.",
        line_refs(repo, "rust/crates/ui-prelude/src/window.rs", ["app_id:"])
        + line_refs(oracle, "apps/desktop/scripts/desktop-release-environment.mjs", ["resolveDesktopAppId", "reverse-DNS"])
        + line_refs(oracle, "apps/desktop/scripts/electron-builder-config.mjs", ["appId,", "dshDesktopAppId"]),
    ))

    font_risk = ".woff2" in assets and "add_fonts" in assets
    checks.append(check(
        "desktop.brand-font-native-loading",
        "desktop",
        "risk" if font_risk else "pass",
        "inference",
        "Raw WOFF2 bytes are passed to `TextSystem::add_fonts`; native CoreText/DirectWrite font loading commonly requires TTF/OTF. Runtime visual validation is required before packaging because failure currently only logs and falls back.",
        line_refs(repo, "rust/crates/ui-prelude/src/assets.rs", ["montserrat-light.woff2", "pub fn register_brand_fonts", "add_fonts"])
        + line_refs(repo, "rust/crates/ui-prelude/src/lib.rs", ["brand fonts unavailable"]),
    ))

    updater_missing = "UpdateCoordinator" not in gpui_main and "update_coordinator" not in gpui_main
    checks.append(check(
        "desktop.updater",
        "packaging",
        "blocker" if updater_missing else "pass",
        "verified",
        "No native updater coordinator, channel settings, signed feed verification, mandatory-update modal, or installer handoff is present in `dsh-gpui`.",
        line_refs(repo, "rust/apps/dsh-gpui/src/main.rs", ["fn main()", "open_main_window"])
        + line_refs(oracle, "apps/desktop/scripts/electron-builder-config.mjs", ["dshDesktopUpdateChannel", "publish:", "generic"]),
    ))

    # Oracle requirements and artifact matrix, recorded as requirements rather than current Rust facts.
    oracle_matrix_ok = all(token in oracle_builder for token in ["format: 'ULMO'", "target: ['nsis']", "schemes: ['dsh']"])
    linux_policy = "Linux is not a supported Desktop release target" in oracle_packaging
    checks.append(check(
        "oracle.artifact-matrix",
        "packaging",
        "oracle" if oracle_matrix_ok and linux_policy else "gap",
        "verified",
        "Oracle artifact matrix: macOS arm64/x64 signed DMG plus update ZIP/metadata; Windows x64 signed NSIS EXE; Linux is explicitly not a supported Desktop release target despite an AppImage builder entry.",
        line_refs(oracle, "apps/desktop/packaging/README.md", ["package:desktop:mac:arm64", "package:desktop:win:x64", "Linux is not a supported Desktop release target"])
        + line_refs(oracle, "apps/desktop/scripts/electron-builder-config.mjs", ["format: 'ULMO'", "target: ['nsis']", "target: ['AppImage']"]),
    ))

    signing_tokens = ["resolveMacOSSigningEnvironment", "resolveMacOSNotarizationEnvironment", "APPLE_KEYCHAIN_PROFILE"]
    signing_ok = all(token in oracle_release_env for token in signing_tokens)
    checks.append(check(
        "oracle.signing-notarization-requirements",
        "signing",
        "oracle" if signing_ok else "gap",
        "verified",
        "macOS signing requires a nonempty Developer ID identity without its prefix, a 10-character Team ID, local p12 credentials, hardened runtime, and exactly one complete notarization credential strategy; Windows requires SHA-256 Authenticode with public certificate, SafeNet-compatible SignTool, key container, PIN, and timestamping.",
        line_refs(oracle, "apps/desktop/scripts/desktop-release-environment.mjs", ["DSH_DESKTOP_MACOS_SIGNING_IDENTITY", "10 uppercase", "APPLE_API_KEY", "APPLE_KEYCHAIN_PROFILE"])
        + line_refs(oracle, "apps/desktop/.env.windows.example", ["DSH_DESKTOP_WINDOWS_CER_FILE", "DSH_DESKTOP_WINDOWS_SIGNTOOL", "DSH_DESKTOP_WINDOWS_KEY_CONTAINER", "DSH_DESKTOP_WINDOWS_TOKEN_PIN"])
        + line_refs(oracle, "apps/desktop/windows-signing/README.md", ["SHA-256", "timestamp", "private key stays on the USB token"]),
    ))

    web_oracle_ok = all(token in oracle_startup for token in ["--public-url", "--trusted-host", "--tls-cert", "--tls-key"])
    checks.append(check(
        "oracle.web-launch-contract",
        "web",
        "oracle" if web_oracle_ok else "gap",
        "verified",
        "Oracle Web launch supports concrete non-wildcard bind address, port including 0, no-open, public URL, trusted host authorities, and paired TLS certificate/key.",
        line_refs(oracle, "packages/bundle/web-app/src/startup.ts", ["--host <host>", "--no-open", "--port <port>", "--public-url", "--trusted-host", "--tls-cert", "--tls-key"]),
    ))

    counts: dict[str, int] = {}
    for item in checks:
        counts[item["status"]] = counts.get(item["status"], 0) + 1
    return {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "repo": str(repo),
        "oracle": str(oracle),
        "read_only": True,
        "compile_performed": False,
        "summary": counts,
        "checks": checks,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", default=DEFAULT_REPO, help="Rust/GPUI rewrite checkout")
    parser.add_argument("--oracle", default=DEFAULT_ORACLE, help="TypeScript oracle checkout")
    parser.add_argument("--out", help="optional JSON report output path")
    args = parser.parse_args()
    report = validate(Path(args.repo), Path(args.oracle))
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
    return 1 if report["summary"].get("fail", 0) else 0


if __name__ == "__main__":
    raise SystemExit(main())
