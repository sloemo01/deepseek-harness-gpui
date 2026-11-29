# Static exact-candidate evidence: runtime-smoke-version-preview

Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (`gpui-rust-rewrite` direct central snapshot). Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Binary freshness

`/Users/devin/dsh-fleet54-runtime/build-manifest.json` names the exact candidate and `built_at` `2026-11-29T11:33:17.537254+00:00`. Pre-launch hashes/sizes matched the manifest for both binaries; see `binary-verification.txt` and `build-manifest-copy.json`.

## Mechanical source comparison

Exact-candidate `git show` was used for Rust source. The oracle was read at the pinned TypeScript checkout. Machine output is in `static-analysis.json`; line excerpts are in `rust-refs.txt`, `oracle-refs.txt`, and `excerpts/`.

### Preview copy/content

PASS statically: all oracle literals are exact-present in Rust:

- `welcomeTitle` = `Preview Notice`
- full two-paragraph `welcomeBody`, including the exact `\n\n` split
- `welcomeContinue` = `Continue`
- `welcomeError` = `The acknowledgement could not be saved. Please try again.`

Refs: oracle `packages/client/ui-settings-models/src/client/locales.ts:168-171`; Rust `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325`.

### Preview modal atomicity / keyboard isolation / inert underlay

The Rust unit contract requires the shell to "keep the underlay inert while it is visible" and to supply system reduced motion (`u155c/README.md:10`). `WelcomeNotice::is_visible()` exists specifically for that shell contract (`welcome_view.rs:95-101`). Exact candidate `rust/apps/dsh-gpui/src/main.rs` still has zero uses of `is_visible()` (`static-analysis.json`); `shortcut_modal` only accounts for account overlay/settings (`main.rs:9389-9394`), and the welcome overlay is appended as a child (`main.rs:20957-20966`). The modal view itself contains `occlude()`, key handling, stop-propagation, and scrollable 600px layout (`welcome_view.rs:241-330`), but the shell inert/focus integration remains absent statically.

### Reduced motion

Oracle CSS disables modal animation under `prefers-reduced-motion: reduce` (`packages/client/ui-primitives/src/Modal.module.css:55-57`). Exact candidate still hardcodes `reduce_motion: false` at `rust/apps/dsh-gpui/src/main.rs:8705`; the conditional animation branch in `welcome_view.rs:300-314` therefore always animates in this shell.

### CLI `--version`

Static parser/printer path remains aligned with the oracle:

- oracle version `0.2.3-alpha.2`, `.version(version, '-V, --version', ...)`, runtime read through `getDshRuntimeVersion()`.
- Rust parser arm `rust/apps/dsh/src/config.rs:272` recognizes launcher-position `-V`/`--version` when no inline task is present.
- Rust binary prints `dsh_runtime_version()` at `rust/apps/dsh/src/main.rs:49`.
- CLI-specific files are byte-identical to fleet53 central6839 (`static-continuity.json`).

Runtime byte-exact probes are recorded in `runtime-summary.json` and `logs/dsh-version*`.

## Continuity from fleet53 central6839

`welcome_view.rs`, `copy.rs`, `dsh/src/config.rs`, and `dsh/src/main.rs` are byte-identical to the immediate prior candidate. `dsh-gpui/src/main.rs` changed, but a mechanical diff filtered for `welcome|onboarding|shortcut_modal|reduce_motion|inert|focus` produced no lines (`main-diff-welcome-keyboard.txt`). Therefore fleet53 conclusions cannot simply be copied as runtime proof, but there is no static evidence that the three prior modal defects were fixed at central4e9c.
