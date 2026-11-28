# SMP-010 shortcuts editor parity lane

Lane branch: `vm3rem2/shortcuts-editor-parity`  
Lane worktree: `/Users/devin/dsh2-lane-shortcuts-editor-parity`  
Central baseline: `7e08ea26f5`  
Commit: `5868dfbf9bedafbd40499b712b61f0733d61aa61`

## Scope and method

Verified the TypeScript oracle in `/Users/devin/repos/deepseek-harness/packages/client/ui-shortcuts` against the Rust implementation in the clean central baseline and lane worktree. The old parity register is partly stale: the baseline now contains substantial shortcut implementations in:

- `rust/crates/client/ui-core/src/shortcuts/binding.rs` — normalization, validation, conflict overlap, presentation.
- `rust/crates/client/ui-core/src/shortcuts/configuration.rs` — profile-effective shortcut calculation.
- `rust/crates/client/shortcuts/src/units/u144a/registry.rs` — command/fixed-command registration and dispatch.
- `rust/crates/client/shortcuts/src/units/u144a/persistence.rs` — revision-checked, serialized, single-writer persistence.
- `rust/crates/client/ui-shortcuts/src/units/u142c/*` — native GPUI shortcut reference/editor.
- `rust/apps/dsh-gpui/src/shortcuts.rs` — a substantial native integration helper module.

## Confirmed defect fixed

### Failed or stale editor writes lose the captured binding and omit retry

Oracle evidence:

- `/Users/devin/repos/deepseek-harness/packages/client/ui-shortcuts/src/client/Editor.tsx:37` keeps `retry` state.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-shortcuts/src/client/Editor.tsx:56-58` stores the failed set-binding when a write is not saved.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-shortcuts/src/client/Editor.tsx:69` stores the captured binding when the editor revision is stale.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-shortcuts/src/client/Editor.tsx:178-179` renders `retry-save` and recaptures the preserved binding.

Before the fix, Rust `Edit` in `rust/crates/client/ui-shortcuts/src/units/u142c/view.rs` had no retry state. Failed asynchronous writes and stale review therefore discarded the captured chord, forcing the user to perform physical capture again despite localized `retry-save` copy already existing.

Production fix committed in `/Users/devin/dsh2-lane-shortcuts-editor-parity/rust/crates/client/ui-shortcuts/src/units/u142c/view.rs`:

- line 66: added `retry: Option<Chord>` to `Edit`.
- lines 339-345: failed non-saved `Write::Set` results preserve the attempted binding as retry state; non-set writes do not retry.
- lines 515-518: stale review preserves the captured binding as retry state.
- lines 489, 672, 819: starting a new submit/capture or recorder preview clears stale retry state.
- lines 890-900: renders localized `retry-save` only while the editor revision is current, disabling it while busy/not-ready, and resubmits the preserved chord.

This is intentionally a narrow editor-state parity fix; it does not alter validation, conflict, persistence, or copy semantics.

## Other oracle verification findings

### Localized copy

A focused string comparison found all 56 English shortcut copy keys in `rust/crates/client/ui-shortcuts/src/units/u142c/copy.rs` exactly match oracle English copy, including `conflict`, `stale`, `write-failed`, `not-ready`, `retry-save`, reset-all confirmation, browser help, validation messages, sections, search, empty/unbound, and view/open/settings labels. No English-copy defect confirmed.

### Platform modifier mapping

`rust/crates/client/ui-shortcuts/src/units/u142c/capture.rs` maps GPUI `Modifiers.platform` to shortcut `Meta`. GPUI defines `platform` as Command on macOS, Windows key on Windows, and Super on Linux (`gpui-0.2.2/src/platform/keystroke.rs`). This mapping is correct. The capture adapter's logical-key fallback remains approximate because GPUI logical keys do not expose complete physical-key metadata; that limitation is already documented in the unit README and was not treated as a new defect without stronger runtime evidence.

### Configuration and persistence seams

Static inspection did not confirm defects in `binding.rs`, `configuration.rs`, `registry.rs`, or `persistence.rs`: conflict overlap, explicit-modified displacement of unmodified defaults, UUID revisions, write ordering, revision publication, and read failure states are broadly aligned with the oracle. No production edits were made there.

## Residual centrally owned integration seam

High-confidence static integration gap: `/Users/devin/dsh-main-7e08/rust/apps/dsh-gpui/src/shortcuts.rs` is a substantial integration module with `ShortcutSystem`, registry/persistence creation, snapshot projection, validation, save-result conversion, storage, and UI projection, but `/Users/devin/dsh-main-7e08/rust/apps/dsh-gpui/src/main.rs` does not declare `mod shortcuts;` and does not own a `ShortcutSystem`. `main.rs` still registers direct fixed keybindings around lines 6020-6029 (`secondary-b`, `secondary-n`, `tab`, `shift-tab`, `escape`, `secondary-j`, `secondary-t`, `secondary-shift-f`, `secondary-comma`, `cmd-q`) and the General Settings body has no Keyboard shortcuts row.

This is a real GPUI surface-integration absence, but the correct fix requires shell-owned composition: app state ownership, modal/region context, host-event dispatch, settings row wiring, replacement/removal of direct keybindings, and startup/shutdown persistence lifecycle. That seam is centrally owned by the shell/projection lanes, so this lane did not invent a parallel partial architecture. The exact residual seam is: instantiate `create_registry`/`create_persistence` from `shortcuts.rs` inside the GPUI shell, subscribe/apply shortcut config snapshots, wire the settings row to `ui_shortcuts::settings_row`/`ReferenceView`, and route configurable dispatch through the registry instead of hardcoded `KeyBinding::new` registrations where the oracle expects configurability.

Additional lower-confidence interaction gaps (blank-content click closing the editor and nuanced focus/Escape behavior) need runtime GPUI evidence because GPUI hit-testing/focus dispatch differs materially from DOM pointer capture. They were not changed audit-only.

## Validation

Commands run from `/Users/devin/dsh2-lane-shortcuts-editor-parity/rust` with `CARGO_TARGET_DIR=/tmp/dsh2-shortcuts-editor-parity-target`:

1. `rustfmt --edition 2024 ../rust/crates/client/ui-shortcuts/src/units/u142c/view.rs` — passed (run by absolute path from repo context).
2. `git diff --check` — passed before commit.
3. `cargo check -p dsh-client-ui-shortcuts` — passed:
   `Finished dev profile [unoptimized + debuginfo] target(s) in 1m 50s`.
   Only upstream future-incompatibility warnings for `block v0.1.6` and `proc-macro-error2 v2.0.1` were emitted.
4. `cargo test -p dsh-client-ui-shortcuts --lib` — attempted twice, but the shared VM filled during dependency compilation/linking before crate tests could run (`No space left on device`, linker/archive write failures in dependencies such as `tokio`, `ring`, `naga`, `hyper`). This is an environment/resource failure, not a test failure. `cargo check` subsequently completed successfully after space became available.

The required target directory was removed after validation: `/tmp/dsh2-shortcuts-editor-parity-target` no longer exists.

## Repository mutation summary

Only production edit:

- `/Users/devin/dsh2-lane-shortcuts-editor-parity/rust/crates/client/ui-shortcuts/src/units/u142c/view.rs`

Committed locally as:

- `5868dfbf9bedafbd40499b712b61f0733d61aa61` `Fix shortcut editor retry parity`

No push, no PR, no central-worktree edit, no oracle edit, no first-wave branch merge/copy/rebase.
