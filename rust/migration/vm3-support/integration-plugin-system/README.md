# Plugin-system integration readiness

Lane: `integration-plugin-system`. This directory contains validation/support output only; no production implementation scope was edited.

## Bottom line

Plugin-system integration is **not ready for a blind domain merge**. The visible `devin/lane-plugin-apps-shell` branch contains substantial boot/profile/bundle work, but 24 of its files are in implementation scopes reassigned to support lanes whose branches are mostly not visible in this checkout. The first integration task is ownership reconciliation, not deletion or wholesale merging.

The only concrete missing module-export defect found in visible branches is outside the plugin lane but blocks a plugin dependency chain: `devin/lane-api-model` adds seven `rust/crates/llm/llm/src/units/u085a/*.rs` files while leaving `u085a/mod.rs` as a placeholder. `devin/support-llm-typert` implements the same unit differently and is the ownership-map support owner, so the LLM conflict must be resolved before plugin package inventory and full plugin-manager integration.

No Cargo workspace compilation was run. All compile statements here are static merge/module/manifest findings, not typecheck results.

## Verified facts

### Ownership and branch visibility

- The migration plan defines plugin system as “Cordis, boot, bundles, presets, extension composition” at `/Users/devin/repos/deepseek-harness-gpui/rust/migration/PLAN.md:16`; domain integration and compile fixing are separate stages at lines 9 and 11.
- The ownership report forbids new implementation agents because all implementation scopes are owned and explicitly allows integration/compile-fix support at `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ownership/dsh-ownership-report.md:4-5`.
- `plugin-apps-shell` is a running fusion lane with visible overlap risk at `ownership/dsh-ownership-report.md:13`.
- The overlap policy is explicit: preserve and reconcile original broad-lane work rather than deleting it (`ownership/dsh-ownership-report.json:27031`).
- The authoritative support assignments put boot/plugin-manager/plugin-market/cordis-host-runner under `vm2-boot-plugin-system` (`ownership/shared-support-assignments.json:1234-1242`), vendor plugin crates under `support-plugin-vendor` (`lines 4040-4053`), apps/bundles/presets under `support-app-profiles` (`lines 4190-4208`), client modules under `vm1-ui-connection-theme` (`lines 2210-2217`), and `ui-plugin-manager` u151a under `vm1-ui-schedule-plugin-manager` (`lines 2429-2435`).
- In this checkout, the only visible `origin/devin/support-*` refs are `support-experimental-forge-ui` and `support-llm-typert`. The other support lanes exist only as ownership metadata here; their implementation content was not inspectable.

### Visible branch inventory

Columns: all changed Rust-tree files / files classified as plugin-system-relevant / changed crate manifests / whether `rust/Cargo.lock` changed / added `.rs` files missing a parent `mod` declaration.

| Branch | Head | Rust files | Plugin files | Manifests | Lock | Missing mods |
|---|---:|---:|---:|---:|---|---:|
| `devin/lane-api-model` | `6a3eb7fa` | 47 | 5 | 11 | yes | 7 |
| `devin/lane-core-runtime` | `f3a28d24` | 74 | 1 | 3 | no | 0 |
| `devin/lane-experimental-a` | `d83e2ba7` | 37 | 2 | 12 | yes | 0 |
| `devin/lane-experimental-b` | `26cbb366` | 29 | 2 | 6 | yes | 0 |
| `devin/lane-plugin-apps-shell` | `90d254a5` | 57 | 51 | 16 | no | 0 |
| `devin/lane-ui-conversation-tools` | `911ba90c` | 120 | 1 | 27 | no | 0 |
| `devin/lane-ui-foundation` | `2ad91680` | 74 | 3 | 0 | no | 0 |
| `devin/lane-ui-settings-workspace` | `e0b41936` | 43 | 3 | 0 | no | 0 |
| `devin/support-experimental-forge-ui` | `4b3d8209` | 23 | 2 | 1 | yes | 0 |
| `devin/support-llm-typert` | `23016aad` | 36 | 4 | 13 | yes | 0 |

`rust/migration/lanes.json` is byte-identical in all ten visible branches (432884 bytes, sha256 prefix `bd590657543c1077`), so it is a duplicate add rather than a semantic conflict.

### Plugin-lane overlap requiring reconciliation

The ownership report records 24 visible `lane-plugin-apps-shell` files inside reassigned support scopes. They are enumerated exactly in `plugin-integration-checklist.json` under `verified_facts.plugin_lane_reassigned_overlap_files`. Owners are:

- `support-app-profiles`: CLI, desktop-host, bundles, presets.
- `vm2-desktop-shell`: desktop shell files.
- `vm2-boot-plugin-system`: app-boot files.
- `support-plugin-vendor`: vendor include/loader files.

This overlap is verified metadata. Whether the implementations differ is unknown here because most support refs are absent.

### Missing module exports and content conflict

Verified exact defect:

- `origin/devin/lane-api-model:rust/crates/llm/llm/src/units/u085a/mod.rs:1-3` is still the placeholder.
- That branch adds but does not declare: `assembler.rs`, `call_config.rs`, `content.rs`, `error.rs`, `message.rs`, `retry.rs`, and `types.rs` in the same directory. They are unreachable module files in that branch.
- `origin/devin/support-llm-typert:rust/crates/llm/llm/src/units/u085a/mod.rs:3-19` declares and re-exports a different module set (`assembler`, `assistant_stream`, `content`, `error`, `message`, `retry_policy`, `runtime`, `types`).
- The overlapping files `assembler.rs`, `content.rs`, `error.rs`, `message.rs`, and `types.rs` have different content hashes between those branches. `shared-support-assignments.json:2-12` assigns `rust/crates/llm/llm/src/units/u085a` to `support-llm-typert`.

Inference, not a decision: `support-llm-typert` is the natural canonical input because it is the assigned support owner, but the lane-api-only `call_config.rs` and `retry.rs` must be inspected for unique behavior before any deletion, consistent with the preserve-and-reconcile rule.

### Manifest and lockfile findings

- `origin/devin/lane-plugin-apps-shell:rust/crates/boot/config-editor/Cargo.toml:14` adds `yaml-edit = { version = "0.3.6", default-features = false }`.
- `rust/Cargo.lock` on `main` has no `name = "yaml-edit"` package entry, and `lane-plugin-apps-shell` does not touch `rust/Cargo.lock`. This is a locked/offline resolution blocker until the lock is regenerated.
- Five visible branches independently modify `rust/Cargo.lock`: `lane-api-model`, `lane-experimental-a`, `lane-experimental-b`, `support-experimental-forge-ui`, and `support-llm-typert`. Serialize lock regeneration after manifest merging; do not treat five independent lockfile edits as authoritative merge input.
- Plugin-lane manifest edits are currently exclusive among visible branches, but that does **not** include invisible support branches.

### Static scan results for plugin-system units

The final analyzer reports, for branch-touched plugin-system unit files:

- zero missing file-backed `mod` declarations in `lane-plugin-apps-shell`;
- zero missing internal `dsh-*` dependency declarations in scanned files;
- zero missing `include_str!` targets in scanned files;
- one lockfile consistency issue: `yaml-edit` above.

These are text-level facts. They do not prove type correctness.

### Behavior placeholders that compile but do not implement the plugin system

The following are still placeholders in `main`/the visible plugin branch:

- `rust/crates/boot/plugin-manager/src/units/u094a/mod.rs:1-3`
- `rust/crates/boot/plugin-market/src/units/u099b/mod.rs:1-3`
- `rust/crates/extensions/cordis-client-runner/src/units/u092/mod.rs:1-3`
- `rust/crates/extensions/cordis-host-runner/src/units/u095a/mod.rs:1-3`
- `rust/crates/util/official-bundles/src/units/u072b/mod.rs:1-3`
- `rust/crates/util/plugin-detail/src/units/u072b/mod.rs:1-3`
- `rust/crates/util/plugin-market-index/src/units/u075b/mod.rs:1-3`

These are behavior/integration blockers, not immediate compile errors, because empty placeholder modules compile.

## Recommended integration order

The machine-readable version with evidence and per-step state is `plugin-integration-checklist.json`.

0. **Freeze ownership inputs.** Pair each of the 24 overlap files with its current support-owner implementation. Preserve/reconcile; do not delete broad-lane work unseen.
1. **Validate canonical `dsh-cordis` substrate.** `rust/crates/cordis/src/lib.rs:1` says it is based on `vendor/cordis/src/fiber.ts`; `Plugin` is at lines 194-203 and `Runtime` mount/rollback/shutdown at lines 220-257.
2. **Vendor loader/include layer.** Reconcile visible u101b/u102a implementations with `support-plugin-vendor`. TypeScript dependency direction is Cordis → loader → include: `vendor/loader/package.json:33`, `vendor/include/package.json:33-34`.
3. **Boot primitives.** Integrate cmdline, config editor, then HMR. Resolve the `yaml-edit` lock issue before locked builds.
4. **Bundles, presets, profile composition, app boot.** App boot imports bundle units at `origin/devin/lane-plugin-apps-shell:rust/crates/boot/app-boot/src/units/u093a/profile.rs:20-25`, composes templates at lines 27-35, and registers preset factories at `u093a/presets.rs:43-56`.
5. **Plugin manager/market/inventory/runners/plugin metadata.** This is currently blocked by placeholders and invisible support outputs.
6. **Resolve LLM u085a conflict** before plugin package inventory and plugin-manager dependency integration.
7. **Application shells and client plugin UI.** The TypeScript CLI depends on Cordis, app boot, bundles, runners, and plugin manager (`apps/cli/package.json:31-40`, `48`, `53`, `105`). UI inputs include `client/modules`, `ui-plugin-manager`, and `ui-plugin-market`; baseline units u153a/u153b/u153c/u159a are already listed complete in `ownership/dsh-ownership-report.md:19-20`.
8. **Crate-root API cleanup, then lock regeneration and focused checks.** Crate roots currently expose compatibility `units` layouts; see `rust/crates/boot/app-boot/src/lib.rs:3-9`, `rust/crates/vendor/loader/src/lib.rs:3-9`, and `rust/crates/client/ui-plugin-manager/src/lib.rs:3-9`. Replace deep `units::u*` consumer imports with intentional public APIs only after unit merges settle.

## Artifacts

- `plugin-branch-inventory.json` — generated machine-readable branch inventory, overlap map, placeholder map, module/dependency/include scans.
- `plugin-integration-checklist.json` — ordered integration checklist with blockers, verified facts, and explicit inferences.
- `analyze_plugin_integration.py` — read-only validator/generator. Run:
  `python3 analyze_plugin_integration.py --output plugin-branch-inventory.json`
- `structured-output.json` — the structured lane result supplied to the orchestrator.

## Validation performed and gaps

- `python3 -m py_compile analyze_plugin_integration.py` passes.
- Git inspection was read-only (`branch`, `diff`, `show`, `ls-tree`, `for-each-ref`); no git mutation and no production files were edited.
- No broad build, `cargo check --workspace`, or Rust crate typecheck was run. Type/API mismatches inside function bodies remain unknown.
- A tiny standalone `rustc` probe outside the workspace confirmed that a test module importing `use super::*` can use a parent module's dependency alias; therefore direct `use tokio::...` lines in test modules were not falsely classified as missing-dependency blockers.
