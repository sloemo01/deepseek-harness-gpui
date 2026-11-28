# Platform and Packaging Parity Validation Harness

Automated oracle-driven validation harness for the `platform-packaging-parity` Fusion track. Companion to [platform-packaging-parity-audit.md](../fusion/platform-packaging-parity-audit.md).

## What it checks

1. **Oracle integrity (must pass today)**:
   - Desktop app icons, Windows tray ICO, welcome/update renderer assets, and Windows NSIS installer assets exist on disk, pass PNG/ICO header checks, and are tracked in `rust/migration/asset-inventory.json`.
   - `rust/crates/ui-prelude/src/metrics.rs` matches the TypeScript window chrome constants in `apps/desktop/src/main.ts` and `apps/desktop/src/windows-layout.ts`.
   - `apps/desktop/scripts/macos-entitlements.plist`, `apps/desktop/scripts/electron-builder-config.mjs`, `apps/desktop/installer/locales/`, and `apps/desktop/packaging/README.md` preserve the signing, notarization, deep-link (`dsh`), 8-locale, NSIS, and Linux non-release contracts.
   - Host protocol v5, `dsh-app` scheme, quit-inspection (2s), crash-report wait (1s), login-shell timeout (10s), fullscreen exit timeout (5s), and update schedule defaults match the TypeScript oracle.
2. **Rust/GPUI implementation parity probes (tracks open gaps)**:
   - Audits `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/ui-prelude/src/window.rs`, and `rust/crates/ui-prelude/src/assets.rs` for required native shell capabilities (hidden initial window, Welcome window, single-instance lock, `dsh://open` deep link, Windows tray + background notice, cancellable quit confirmation, macOS/Windows native menus, TTF/OTF brand fonts instead of raw `.woff2`, and configurable app ID).

## Running

From the repository root:

```sh
cargo test --manifest-path rust/migration/validation/platform-packaging-harness/Cargo.toml
cargo run --manifest-path rust/migration/validation/platform-packaging-harness/Cargo.toml -- --json
```

Pass `--strict` once all native shell gaps are implemented to enforce zero open parity gaps in CI:

```sh
cargo run --manifest-path rust/migration/validation/platform-packaging-harness/Cargo.toml -- --strict
```

## Whole-app memory RSS gate

`memory-rss-harness` launches the real `dsh-gpui` shell and `dsh` Host in an
isolated desktop profile, waits for Host readiness, samples the complete
process tree with `ps`, enforces the 150 MiB base/light-use whole-app RSS
budget and a bounded quiescent-growth budget, then verifies process-tree
cleanup. Release binaries are required by default because the product budget
is a release-build contract.

Build the product binaries, then run:

```sh
cargo build --manifest-path rust/Cargo.toml --release -p dsh-gpui -p dsh
cargo run --manifest-path rust/migration/validation/memory-rss-harness/Cargo.toml -- --json
```

Useful development overrides:

```sh
# Diagnose with a debug build without treating the result as release evidence.
CARGO_TARGET_DIR=/path/to/target cargo run --manifest-path rust/migration/validation/memory-rss-harness/Cargo.toml -- --allow-debug --measure-only

# Explicit binaries and evidence directory.
cargo run --manifest-path rust/migration/validation/memory-rss-harness/Cargo.toml -- \
  --shell /path/to/dsh-gpui --host /path/to/dsh --instance /tmp/dsh-memory-evidence
```

A failing `backend_ready` check is an integration failure, not memory evidence:
fix the launch owner first, then rerun the gate. Samples print shell,
descendant, and total RSS separately so regressions can be routed to the UI or
Host owner.
