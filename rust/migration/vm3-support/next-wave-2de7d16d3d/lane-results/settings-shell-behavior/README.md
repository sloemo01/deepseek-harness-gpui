# Settings shell behavior lane

## Result

`vm3rem/settings-shell-behavior` contains local commit `ccdb250f1b91b095468d3a89006297b04bd43ad7` (`Fix settings shell parity defects`). The branch is based on post-merge `origin/gpui-rust-rewrite` `3e49246a50e10651a1e3444c3a977719dcd70068`; it has not been pushed and no PR was opened.

This was a verify-and-fix pass, not an audit-only pass. I re-verified the old SMP register against the TypeScript oracle and both Rust baselines, then fixed isolated high-confidence defects in section ordering, command semantics, modal chrome, shortcut presentation, and the document action. Larger residual defects that require a real connection-state seam or dynamic feature-factory architecture are documented below rather than duplicated here.

## Baselines and reproduction evidence

- Original central baseline: `/Users/devin/dsh-main-2de7` at `2de7d16d3d` (read-only).
- Post-merge baseline: `/Users/devin/dsh-main-3e492` at `3e49246a50` (read-only).
- Oracle: `/Users/devin/repos/deepseek-harness` (read-only).
- Lane worktree: `/Users/devin/dsh-lane-settings-shell-behavior` on `vm3rem/settings-shell-behavior`.
- `oracle-current-evidence.txt` captures the original baseline and oracle line evidence.
- `oracle-section-orders.txt` captures oracle feature-section orders.
- `postmerge-baseline-evidence.txt` captures the post-merge baseline evidence. `git diff --name-only 2de7d16d3d..3e49246a50 -- rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-settings-general rust/crates/client/web/src/units/u143c/composition.rs` produced no output, so the vm4 merge did not remove any of the confirmed settings-shell defects in the touched files.

## Verification matrix

### SMP-004 — dynamic section composition

Confirmed, partially fixed.

Oracle evidence:

- The oracle projects every `settings.section` ledger entry, resolves labels, and sorts by order in `packages/client/ui-settings-general/src/client/index.ts:163-177`.
- Plugins registers at order 15 in `packages/client/ui-plugin-manager/src/client/index.ts:177-180`; account/general/models/agent-presets are -10/0/10/20 as captured in `oracle-section-orders.txt`.

Rust baseline evidence:

- The current Rust shell no longer has the oldest five-row literal: it reads `SETTINGS_SECTIONS_SLOT` in `rust/apps/dsh-gpui/src/main.rs:4487-4524`.
- However the static native manifest put plugins at order 30 in `/Users/devin/dsh-main-3e492/rust/crates/client/web/src/units/u143c/composition.rs:526`, so Plugins sorted after Agent presets rather than before it.
- Composition contributions remain metadata-only (`SettingsSectionContribution` has `id`, `order`, and `panel_slot` at baseline `composition.rs:482-490`), while feature bodies are still selected by a hard-coded native match in `main.rs:5134-5158`; unknown contribution labels are skipped by `_ => continue` in `main.rs:4500-4521`.

Fix made:

- `rust/crates/client/web/src/units/u143c/composition.rs:515-527` now uses oracle order: account -10, general 0, models 10, plugins 15, agent-presets 20.
- `composition.rs:775-789` adds `static_settings_manifest_uses_oracle_section_order` to pin the order.

Residual SMP-004 scope not claimed fixed: factory/component composition, custom icons, dynamic arbitrary section bodies, and full feature-owned section rendering.

### SMP-016 — connection state

Confirmed, not fixed in this lane.

Oracle evidence:

- The oracle reads `connection.state` (`index.ts:161`) and calls `connection.reconnect()` (`index.ts:157`).
- `SettingsRoot.tsx:171-222` derives disconnected/connecting/recovered from that state, enforces an 800 ms minimum connecting pill, and keeps recovery visible for 2 seconds.

Rust baseline evidence:

- `/Users/devin/dsh-main-3e492/rust/apps/dsh-gpui/src/main.rs:1354` clears the indicator merely when `settings/describe` succeeds, and `main.rs:1363` marks disconnected when that one RPC fails.
- `main.rs:1924-1925` implements Reconnect as another settings-describe request, not as a connection reconnect.
- A timing-capable `ConnectionIndicatorRuntime` exists in `rust/crates/client/ui-settings-general/src/units/u158b/shell_runtime.rs`, but no production use appears in `main.rs` (`grep` evidence in `oracle-current-evidence.txt`).

This was not patched because fabricating connection state from settings RPC results would preserve the wrong semantic seam. It needs the real native connection/backend state owner; after the vm4 merge I did not duplicate backend/composer-owned work.

### SMP-017 — modal chrome

Confirmed, partially fixed.

Oracle evidence:

- `SettingsRoot.tsx:75-100` uses dialog semantics, modal autofocus markers, focus scroll-into-view, slot-supplied header/close/icon content, and independent nav/options scrolling.
- `SettingsRoot.module.css:138-180` specifies the desktop nav layout: 54 px title/header row, 4 px nav gaps, 40 px rows, 12/16 px horizontal padding, 22 px line height, primary text, and the sidebar-active fill.
- `SettingsRoot.module.css:267-341` specifies the narrow full-viewport horizontal-strip layout, but explicitly excludes macOS native titlebars and Windows custom captions; Linux/browser use it.

Rust baseline evidence:

- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:262` used 36 px nav rows, line 264 used the wrong radius, lines 267-275 used secondary inactive text plus an active weight/fill mismatch, line 342 added a rail border absent from the oracle, and lines 349/378 used 56 px title/header rows.

Fixes made in `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs`:

- Nav rows now use the oracle desktop metrics and active fill at lines 279-305.
- Title/header rows now use 54 px and oracle padding/weight at lines 381-430.
- The non-oracle rail border was removed at lines 381-407.
- Close uses primary foreground and exposes the localized Close label as a tooltip at lines 361-379.

Residual SMP-017 scope not claimed fixed: initial focus/focus containment/scroll-into-view, native accessibility equivalent to `role=dialog`/`aria-modal`, slot-supplied custom header/close/icon content, and the conditional narrow strip. I did not implement a simplistic narrow adaptation because the oracle CSS does not apply that layout to macOS or custom-caption Windows desktop shells; platform-correct behavior needs a deliberate GPUI focus/layout pass.

### SMP-018 — `settings.open` command semantics and shortcut metadata

Confirmed, fixed for the isolated high-confidence behavior.

Oracle evidence:

- `packages/client/ui-settings-general/src/client/index.ts:214-229` registers `settings.open` with platform defaults, aliases/regions/modal metadata, and closes the top modal when the shortcut is pressed inside Settings.
- `SettingsRoot.tsx:523-535` passes effective shortcut keys/aria into the launcher tooltip.

Rust baseline evidence:

- `/Users/devin/dsh-main-3e492/rust/apps/dsh-gpui/src/main.rs:1932-1936` always opened Settings; pressing the same command while already open could not close it.
- The Rust trigger had no shortcut tooltip.

Fixes made:

- `rust/apps/dsh-gpui/src/main.rs:1932-1941` now treats the command as modal-aware toggle semantics: when Settings is open it unmounts the agent-preset section and closes; otherwise it opens and refreshes settings.
- `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:162-178` adds a trigger tooltip with the platform-correct comma chord (`⌘,` on macOS, `Ctrl+,` elsewhere) and suppresses it while Settings is open, matching the oracle's disabled-open-tooltip behavior.

Residual SMP-018 scope not claimed fixed: a full shortcut catalog with aliases, editable bindings, region resolution, and multiple modal identities.

### SMP-019 — open-configuration-document action

Confirmed, fixed for the concrete user-visible mismatch.

Oracle evidence:

- `SettingsDocumentAction.tsx:36-49` shows localized `openDocument.error` with `role=alert` and disables the button while opening.
- `index.ts:135-143` creates the action only for loopback Host metadata.

Rust baseline evidence:

- The baseline modal rendered only the button when ready and never displayed `SettingsDocumentState.error` (`/Users/devin/dsh-main-3e492/rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:297-317`).
- The state machine already collapsed concurrent opens and stored failures, so this was an isolated presentation defect.

Fixes made:

- `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:316-359` now renders the localized truncated error beside the action and renders the action non-interactive with reduced opacity while `doc.opening` is true.

Loopback note: the GPUI desktop `HostBridge` is the embedded local Host path; no separate remote-host GPUI path was found in this lane's inspection, so the oracle loopback conditional does not create a separate concrete production mismatch here.

## Files changed in commit `ccdb250f`

1. `rust/apps/dsh-gpui/src/main.rs` — modal-aware open/close command behavior.
2. `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs` — oracle nav/header chrome, trigger shortcut tooltip, close label tooltip, document error/disabled presentation.
3. `rust/crates/client/web/src/units/u143c/composition.rs` — oracle plugins order and a regression test.

`fix.patch` is the pre-commit patch; the committed diff is the same three-file change (114 insertions, 45 deletions).

## Validation

Passed:

- `git diff --check` in the lane worktree: exit 0.
- `cargo fmt --all -- --check` from `/Users/devin/dsh-lane-settings-shell-behavior/rust`: exit 0, no output (`cargo-fmt.log`).
- `CARGO_TARGET_DIR=/Users/devin/dsh-lane-terminal-controller-rendering/rust/target cargo test -p dsh-client-ui-settings-general --lib`: pass, 29 passed / 0 failed (`cargo-test-settings-general.log`). This compiles the edited settings shell crate. Warnings in the log are pre-existing warnings in dependency crates such as `ui-primitives`; the edited crate produced no warning in the captured output.
- Static validation script: all seven focused checks passed (`static-validation.log`).
- Standalone rustc tuple-pattern metadata check for the new composition test's destructuring: exit 0 (`tuple-pattern-check.log`).
- Post-commit `git merge-base HEAD origin/gpui-rust-rewrite` is `3e49246a50e10651a1e3444c3a977719dcd70068`, confirming the branch is based on the post-merge baseline.
- Lane-local `rust/target` is absent at completion, as required.

Limited/aborted:

- `CARGO_TARGET_DIR=/Users/devin/dsh-lane-terminal-controller-rendering/rust/target cargo test -p dsh-client-web --lib units::u143c::composition::tests::static_settings_manifest_uses_oracle_section_order` could not reach test execution. The first run was manually aborted after dependency compilation because the shared VM approached zero free space; the retry reached `dsh-client-web` lib-test compilation but failed on a pre-existing baseline error: `rust/crates/client/web/src/webclient/app.rs` defines `mod tests` twice at lines 161 and 233 (`E0428`). The same duplicate exists in `/Users/devin/dsh-main-3e492`, so it is not introduced by this lane. See `cargo-test-client-web-partial-aborted.log` and `cargo-test-client-web-final.log`.
- `cargo check -p dsh-gpui` was not completed as a lane-owned validation because even package-scoped GPUI graph compilation was multi-GB on the shared VM and other lanes were already compiling in the shared target. A brief `cargo check -p dsh-client-web` attempt was also intentionally killed during dependency compilation to preserve disk. The `main.rs` edit uses only existing typed methods/fields and was covered by `cargo fmt` plus static inspection; it was not independently typechecked.

## Operational notes

- I briefly started a cargo test in the read-only original baseline before remembering that builds write `rust/target`; I stopped it and removed only that generated target directory. No baseline source file was edited.
- Disk pressure was significant and other lanes shared `/Users/devin/dsh-lane-terminal-controller-rendering/rust/target`. I did not delete that shared target or any other lane's files.
- No branch in an existing shared worktree was switched. No production files in the oracle, central baselines, vm4 checkout, or output support checkout were edited.

## Post-rebase validation `2e24373669`

Post-rebase onto 2e24373669: `cargo test -p dsh-client-ui-settings-general --lib` passed 29/29 tests; rebase clean and no overlap with vm4 wave-3 changed files.
