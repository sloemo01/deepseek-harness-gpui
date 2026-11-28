# Launch and packaging validation

Lane: `launch-packaging-validation` for the native Rust/GPUI rewrite. This directory is validation/support output only; it does not implement production code.

Inputs inspected read-only:

- Rewrite checkout: `/Users/devin/repos/deepseek-harness-gpui`
- TypeScript/Electron oracle: `/Users/devin/repos/deepseek-harness`
- Ownership snapshot: `../ownership/dsh-ownership-report.md` (all implementation scopes are owned; support work must stay outside them)

No broad build, workspace check, packaging run, git mutation, or production-file edit was performed. The only executed validation was a read-only Python static scan, syntax-checked with `python3 -m py_compile` as permitted.

## Artifacts

- `validate_launch_packaging.py` — self-contained read-only static validator. Run with `--repo` and `--oracle`; emits machine-readable JSON.
- `validation-report.json` — report generated on this VM against the two input checkouts.
- `smoke-test-matrix.json` — exact smoke-test matrix with static, focused compile, runtime, manual GUI, artifact, and oracle-baseline rows.

## Bottom line

The Rust/GPUI rewrite is **not launch- or package-releasable** for CLI, Web, or Desktop. The scan generated 8 verified blockers, 1 verified gap, 2 inferred risks, 3 oracle requirement rows, and 1 pass. The only positive binary-surface fact is that `rust/apps/dsh/Cargo.toml` and `rust/apps/dsh-gpui/Cargo.toml` declare `dsh` and `dsh-gpui` binary entrypoints.

### Verified current facts

1. **CLI surface is far below oracle parity.** Rust `dsh` accepts only `web`, `--host`, `--port`, `--no-open`, `--help`, and `desktop-host` (`rust/apps/dsh/src/config.rs:4-73`). The oracle CLI supports arbitrary profiles plus `acp`, `headless`, `sdk`, `sdk-minimal`, `web`, `plugin`, profile initialization, app-argument forwarding, plugin compatibility checks, and packaged docs/runtime payload rules (`apps/cli/README.md:5-20`, `apps/cli/README.md:56-68`).
2. **Oracle Web flags are missing.** Oracle Web supports `--public-url`, repeatable `--trusted-host`, paired `--tls-cert`/`--tls-key`, concrete non-wildcard bind validation, `--port 0`, and browser opening (`packages/bundle/web-app/src/startup.ts:59-81`, validation at `:91-123`). The Rust parser has only host/port/no-open and explicitly says no browser is launched (`rust/apps/dsh/src/config.rs:15-17`).
3. **Rust Web cannot serve the browser UI.** The Rust Host router has only `/health` and `/api/{*endpoint}` (`rust/crates/host/src/lib.rs:95-104`), while `rust/crates/host/frontend-static/src/lib.rs:1-7` is still the generated `pub mod units;` compatibility placeholder.
4. **Desktop supervision exists only in part and only on Unix.** `rust/apps/dsh/tests/desktop_host.rs:23-47` describes a real supervised-Host smoke test: readiness, unauthenticated 401, cookie admission, quit inspection, graceful stop. The implementation uses Unix fd/socket inheritance (`rust/crates/host/src/control.rs:432-477`). On non-Unix, `dsh desktop-host` errors explicitly (`rust/apps/dsh/src/main.rs:21-27`).
5. **Single-instance/deep-link logic is partial.** Unix flock + Unix socket ownership and exact `dsh://open` / `dsh://open/` filtering exist (`rust/crates/host/src/instance.rs:24-28`, `:105-165`), and the GPUI shell routes activations (`rust/apps/dsh-gpui/src/launch.rs:41-99`). There is no Windows named-mutex/named-pipe equivalent and no packaged OS registration.
6. **Release lifecycle is incomplete.** `dsh-gpui` starts a backend and handles reopen/open-url activation (`rust/apps/dsh-gpui/src/main.rs:849-915`), but static inspection found no `on_window_should_close`, close-hide behavior, task-aware quit confirmation, Windows tray/background notice, native menus, Welcome window, or updater coordinator.
7. **There is no Rust packaging pipeline.** No `Info.plist`, entitlements file, `.icns`, `.ico`, DMG builder, NSIS installer, update-feed writer, artifact naming pipeline, or packaging documentation exists under `rust/`. Rust app crates are `version = "0.0.0"` and `publish = false` (`rust/apps/dsh/Cargo.toml`, `rust/apps/dsh-gpui/Cargo.toml`).
8. **The application ID is hardcoded.** `rust/crates/ui-prelude/src/window.rs:31` uses `ai.deepseek.harness`; the oracle requires validated environment-supplied reverse-DNS `DSH_DESKTOP_APP_ID` (`apps/desktop/scripts/desktop-release-environment.mjs:63-69`) and embeds it in package metadata (`apps/desktop/scripts/electron-builder-config.mjs:54`, `:110-118`).
9. **Updater packaging is absent.** No static evidence of a native update coordinator, channel override, signed feed verification, mandatory update modal, or installer handoff exists in `rust/apps/dsh-gpui/src/main.rs`. Oracle metadata and publish feed are in `apps/desktop/scripts/electron-builder-config.mjs:112-118`, `:273-275`.

### Inferences requiring focused verification

- **Windows compile risk:** `rust/crates/host/src/supervisor.rs:557` names `tokio::net::unix::OwnedReadHalf` in an un-gated `read_events` function. Tokio's Unix socket module is Unix-only, so the focused command in the matrix (`cargo check ... --target x86_64-pc-windows-msvc`) is expected to expose a compile failure. This was not compiler-verified here.
- **Brand font risk:** raw `.woff2` bytes are passed to `TextSystem::add_fonts` (`rust/crates/ui-prelude/src/assets.rs:13-27`, `:218-225`), while failure is only logged with fallback (`rust/crates/ui-prelude/src/lib.rs:47-50`). Native visual/font validation is required before release; do not treat silent fallback as parity.
- The existing `rust/migration/validation/platform-packaging-harness` is useful but its parity probes inspect only `rust/apps/dsh-gpui/src/main.rs` for `single_instance` and `dsh://open` (`.../src/lib.rs:527-566`). Since current logic moved into `launch.rs` and `crates/host/src/instance.rs`, those probes can under-report implemented partial behavior and should be recalibrated by their owner before using `--strict` as a gate.

## Signing and notarization requirements inherited from the oracle

These are requirements, not current Rust capabilities.

### macOS

Oracle artifact matrix and validation requirements:

- Targets: macOS arm64 and x64; arm64 requires Apple Silicon, x64 requires Intel macOS or Apple Silicon with Rosetta (`apps/desktop/packaging/README.md:92-102`).
- Artifacts: signed DMG (`ULMO` LZMA), signed update ZIP for signed builds, update metadata/blockmap; unsigned local builds produce only unsigned DMGs (`apps/desktop/scripts/electron-builder-config.mjs:166-189`, `apps/desktop/packaging/README.md:168-179`).
- Bundle metadata: reverse-DNS app ID, product name, developer-tools category, 8 localizations, `dsh` URL scheme, microphone usage string (`apps/desktop/scripts/electron-builder-config.mjs:110-123`, `:166-183`).
- Signing identity: nonempty `DSH_DESKTOP_MACOS_SIGNING_IDENTITY` without the `Developer ID Application:` prefix; `DSH_DESKTOP_MACOS_TEAM_ID` exactly 10 uppercase letters/digits (`apps/desktop/scripts/desktop-release-environment.mjs:76-85`).
- Certificate input: local `CSC_LINK` p12 containing the Developer ID Application certificate/private key, plus explicit `CSC_KEY_PASSWORD` (`apps/desktop/.env.macos.example:33-40`).
- Notarization: exactly one complete strategy — Apple API key triple, Apple ID + app-specific password + team ID, or keychain profile (`apps/desktop/scripts/desktop-release-environment.mjs:88-120`; template at `apps/desktop/.env.macos.example:42-50`).
- Hardened runtime and entitlements are enabled in the oracle (`apps/desktop/scripts/electron-builder-config.mjs:174-182`). Current oracle entitlements are JIT, unsigned executable memory, disabled library validation, and audio input (`apps/desktop/scripts/macos-entitlements.plist:5-12`). For the native rewrite, carry only entitlements required by actual shipped runtimes/features; do not blindly inherit Electron/V8 entitlements.
- Release packaging signs embedded Mach-O files inside-out, verifies deep/strict signatures and Team ID, notarizes/staples the App for ZIP and notarizes/staples the DMG, then verifies Gatekeeper acceptance (`apps/desktop/packaging/README.md:181-195`).
- `--skip-notarization` is internal-debug only: artifacts are named `-unnotarized`, may be blocked by Gatekeeper, are not distribution-qualified, and write no release completion record (`apps/desktop/packaging/README.md:140`).

### Windows

- Release target is Windows x64 NSIS only; Linux is explicitly not a supported Desktop release target (`apps/desktop/packaging/README.md:92-100`).
- NSIS oracle settings: non-one-click, per-user, no elevation, fixed install directory, differential package, custom installer UI, 8 locales (`apps/desktop/scripts/electron-builder-config.mjs:247-272`).
- Signing inputs: `DSH_DESKTOP_WINDOWS_CER_FILE`, SafeNet-compatible `DSH_DESKTOP_WINDOWS_SIGNTOOL`, key container, token PIN (`apps/desktop/.env.windows.example:23-26`). The private key remains on the USB token; SHA-256 Authenticode plus a SHA-256 RFC3161 timestamp are required (`apps/desktop/windows-signing/README.md:84-102`).
- Hardware signing has a supervised failure interlock and explicitly forbids probing PIN retry counts or automatic retries (`apps/desktop/windows-signing/README.md:108-118`).
- Installer qualification includes replacement/rollback and locked-file smoke through `apps/desktop/scripts/smoke-windows.ps1` (`apps/desktop/packaging/README.md:258-267`).

## Cross-platform risks

1. **Windows is currently blocked architecturally**, not merely untested: fd 3 Unix socket inheritance cannot implement the oracle Host control channel on Windows, and the CLI errors on non-Unix. The replacement must use a Windows appropriate inherited pipe/named pipe plus Job Object containment while preserving protocol v5 semantics.
2. **Deep links are packaging-dependent.** Source-level `open_urls` handling is insufficient until macOS `CFBundleURLTypes` and Windows registry/installer registration exist and cold/warm launch argv forwarding is tested.
3. **macOS x64 is a separate artifact and runtime architecture.** The oracle explicitly separates arm64/x64 workflows and requires Rosetta for x64 on Apple Silicon (`apps/desktop/packaging/README.md:128-140`). A single “macOS” smoke is insufficient.
4. **Unsigned artifacts are not release candidates.** macOS unnotarized/unsigned copies can trigger Gatekeeper; unsigned Windows artifacts omit updater configuration and cannot be release-uploaded (`apps/desktop/packaging/README.md:162-179`).
5. **Linux must not be claimed as a Desktop release target** even if GPUI runs there in development; oracle policy says Linux is unsupported (`apps/desktop/packaging/README.md:100`).
6. **Artifact verification must include installer behavior, not just binary startup.** Oracle packaging already treats payload smoke, Host smoke, ASAR/unpacked integrity, installer replacement/rollback, update feed, and installed-upgrade evidence as release requirements (`apps/desktop/packaging/README.md:249-303`).

## Smoke-test usage

Start with the static scan, then escalate only in an appropriate build environment:

```sh
python3 rust/migration/vm3-support/launch-packaging-validation/validate_launch_packaging.py \
  --repo /path/to/deepseek-harness-gpui \
  --oracle /path/to/deepseek-harness
```

The exact full matrix is machine-readable in `smoke-test-matrix.json`. Highest-value rows:

1. `cargo test --manifest-path rust/Cargo.toml -p dsh config::tests`
2. `cargo test --manifest-path rust/Cargo.toml -p dsh --test desktop_host` on macOS/Linux
3. `cargo check --manifest-path rust/Cargo.toml -p dsh-host --no-default-features --target x86_64-pc-windows-msvc` after adding the Windows target
4. `cargo run --manifest-path rust/Cargo.toml -p dsh -- web --host 127.0.0.1 --port 3080 --no-open` plus `/health` and `/` probes
5. Manual `dsh-gpui` launch/quit/single-instance/deep-link checks only after a native bundle exists
6. Oracle baseline packaging commands documented in the matrix, used as acceptance references rather than evidence for the Rust rewrite

## Immediate blockers to close before release validation can mean anything

1. Implement the real CLI profile launcher/packaging contract or explicitly scope the Rust CLI down and rename it; today it is not a replacement for `@deepseek-ai/dsh`.
2. Implement static frontend serving and the complete Web launch flag/security contract.
3. Implement Windows desktop-host control transport and prove cross-target compilation.
4. Complete close/quit/session-end/tray/menu/welcome/update lifecycle behavior.
5. Create a native packaging pipeline producing `.app`/DMG and Windows NSIS artifacts with correct app ID, icons, metadata, deep-link registration, updater feed, signatures, notarization/stapling, and artifact verification.
6. Replace the hardcoded app ID and resolve native font loading before visual acceptance.
