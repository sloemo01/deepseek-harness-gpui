# fleet44 settings-chat-effects-popovers evidence

- Lane: `settings-chat-effects-popovers`
- Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Evidence generated: `2026-11-29T05:37:34Z`
- Scope: Appearance/permission/settings popovers, copy/order/persistence and chat effects.
- Validation mode: exact-candidate static/oracle comparison plus one serialized runtime launch of the manifest-verified fleet44 binary.

## Verdict

**FAIL — 14 open parity/runtime defects.** Settings copy/order remains clean, and several fleet40 permission popover defects are fixed in source, but the candidate runtime cannot even load the permission catalog (`permissionPresets/catalog` HTTP 404). The primary chat-effects settings still do not affect production transcript rendering, font settings remain ineffective in key Markdown surfaces, link opening is not wired, chat settings publication/mutation semantics differ, and permission popover gaps remain.

## Runtime provenance and observed behavior

- Manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`; candidate and validation head both `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.
- Manifest/binary build time: `2026-11-29T05:19:43.209565+00:00`.
- Verified `/Users/devin/dsh-fleet44-runtime/dsh` sha256 `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` before launch.
- Verified `/Users/devin/dsh-fleet44-runtime/dsh-gpui` sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` before launch.
- Runtime lock: acquired legitimately at `2026-11-29T05:31:32Z`, released at `2026-11-29T05:31:52Z`; no other lane lock was stolen or removed.
- Launch: pid `49373`, launch `2026-11-29T05:31:32Z`, backend Ready `2026-11-29T05:31:33Z`; screenshots `2026-11-29T05:31:43Z` through `05:31:51Z`.
- Runtime screenshot evidence: `runtime/run1-with-project-package/02-permission-menu-open.png` and `06-after-risk-enable.png` visibly show `Unavailable` and `gateway/http: Host endpoint permissionPresets/catalog failed with HTTP 404 Not Found`.
- Because the selector was unavailable, the menu never opened; `02` and `03` are byte-identical. Therefore outside-click/menu/risk runtime behavior is **not** counted as runtime-passed; those passes are static source-only.
- Full machine runtime record: `runtime/runtime-observations.json`, `runtime/run1-with-project-package/actions.jsonl`, `runtime/binary-verification.json`.

## Passes

- Settings copy/order: PASS. Fresh exact-candidate extraction produced zero mechanical copy diffs across all checked locales/namespaces (`copy-diff-summary.json`, `locale-diff.json`, `chat-settings-diff.json`, `theme-diff.json`, `shortcuts-diff.json`, `actioncards-diff.json`, `sessionlog-diff.json`, `permission-diff.json`, `enterbehavior-diff.json`).
- Row order: PASS (`row-order.json`); top rows also visually match the runtime screenshot.
- Permission menu outside-pointer dismissal source parity: PASS statically (`rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:528-530`, oracle `packages/client/ui-primitives/src/Menu.tsx:375-381`), but runtime confirmation was blocked by D14.
- Permission menu glyph/content shape: PASS/changed-fixed statically. Candidate now uses exact oracle SVG path data in `vector.rs` and compact rows in `view.rs:546-580`.
- Settings permission authoritative selected value: PASS/changed-fixed statically (`view.rs:359-369`).
- Risk confirmation visual structure: PASS/changed-fixed statically for the old inline-panel defect (`view.rs:593-799` now has a mask, centered dialog, warning glyph, checkbox, and buttons). Keyboard/modal focus behavior remains D11 and runtime confirmation is blocked by D14.

## Fleet40 overlap classification

- `settings-permission-popovers SPP-D2`: **fixed** — candidate permission menu uses on_mouse_down_out at view.rs:528-530; oracle Menu.tsx:375-381
- `settings-permission-popovers SPP-D3 visual structure`: **fixed partially / behavior residual as F44-SCE-D11** — candidate now has mask/occlusion, centered dialog, warning glyph, buttons at view.rs:593-799
- `settings-permission-popovers SPP-D4`: **fixed** — settings selected value no longer optimistically relabels; view.rs:359-369 matches authoritative oracle behavior
- `settings-permission-popovers SPP-D5`: **fixed** — exact inline vector oracle path data now exists in vector.rs and row content uses glyph/label/check rather than dot+chevron
- `settings-permission-popovers SPP-D7`: **fixed** — session/settings menu rows no longer expose long detail descriptions in the menu row; they use compact label/badge/check structure
- `settings-general-copy all copy/order rows`: **still fixed** — fresh mechanical extraction at exact candidate yielded zero diffs in all namespace/locale diff JSONs and row-order.json

## Open defects

### F44-SCE-D1 — Transcript view setting still has no production transcript effect

- Severity/status: `high` / `open`
- Fleet40 overlap: residual: settings-appearance-effects D1
- Reproduction:
  1. Open Settings > General and set Work details to Verbose or Compact.
  2. Return to a session with process rows and completed turns.
  3. Observe that production transcript grouping/filtering does not change with the setting.
- Oracle refs:
  - `packages/client/ui-chat/src/client/transcript-view.ts:42-45`
  - `packages/client/ui-chat/src/client/presentation-policy.ts:25-53`
  - `packages/client/ui-chat/src/client/apply.ts:190-195`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:7120-7137 (row state only)`
  - `rust/apps/dsh-gpui/src/main.rs:19587-19628 (production filtering derives only latest completed turn/manual toggles)`
- Evidence files: `excerpts/rust-chat-settings-production.txt`, `excerpts/oracle-presentation-policy.txt`
- Notes: The value is read into the settings row and persisted, but no transcriptView input reaches production row derivation.

### F44-SCE-D2 — Collapse timing setting still has no production transcript effect

- Severity/status: `high` / `open`
- Fleet40 overlap: residual: settings-appearance-effects D2
- Reproduction:
  1. Set When to collapse work details to On next input.
  2. Complete one turn and send another prompt.
  3. Observe whether completed work folds immediately; candidate logic has no collapseTiming input.
- Oracle refs:
  - `packages/client/ui-chat/src/client/transcript-view.ts:52-55`
  - `packages/client/ui-chat/src/client/presentation-policy.ts:11-14,56-85`
  - `packages/client/ui-chat/src/client/apply.ts:190-195`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:7125-7137 (row state only)`
  - `rust/apps/dsh-gpui/src/main.rs:19587-19628`
- Evidence files: `excerpts/rust-chat-settings-production.txt`
- Notes: Only latest_completed_turn_start and manual toggles determine open state.

### F44-SCE-D3 — Folded replies setting still has no production transcript effect

- Severity/status: `medium` / `open`
- Fleet40 overlap: residual: settings-appearance-effects D3
- Reproduction:
  1. Set Replies after collapse to Final reply only.
  2. Complete a turn with multiple assistant replies and collapse it.
  3. Candidate row filtering has no foldedReplies input.
- Oracle refs:
  - `packages/client/ui-chat/src/client/transcript-view.ts:62-65`
  - `packages/client/ui-chat/src/client/presentation-policy.ts:13-14,56-85`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:7130-7137 (row state only)`
  - `rust/apps/dsh-gpui/src/main.rs:19587-19628`
- Evidence files: `excerpts/rust-chat-settings-production.txt`
- Notes: Same missing presentation-policy seam as D1/D2.

### F44-SCE-D4 — Content font size still does not resize primary chat user/assistant Markdown rows

- Severity/status: `medium` / `open`
- Fleet40 overlap: residual: settings-appearance-effects D4
- Reproduction:
  1. Set Settings > Appearance > Content font size to minimum and then maximum.
  2. Send/inspect ordinary user and assistant Markdown rows.
  3. Primary rows remain at hardcoded 14px user/assistant body sizes.
- Oracle refs:
  - `packages/client/ui-layout/src/client/theme-presenter.ts:81-96`
  - `packages/client/ui-theme/src/styles/gradient-shadow-text.css:60-67`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:7456-7461 (theme receives sizes)`
  - `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1878-1879`
  - `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1923-1925`
  - `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:864-867`
- Evidence files: `excerpts/rust-transcript-font-links.txt`, `excerpts/rust-primitive-markdown-fonts.txt`
- Notes: Some application chrome may consume theme sizes, but the oracle-relevant transcript typography remains constant.

### F44-SCE-D5 — Code font size and code font family still do not affect primitive Markdown code

- Severity/status: `medium` / `open`
- Fleet40 overlap: residual/changed: settings-appearance-effects D5; production now delegates to primitive renderer, but primitive renderer remains hardcoded
- Reproduction:
  1. Change Settings > Appearance > Code font and Code font size.
  2. Inspect inline and fenced code in assistant output.
  3. Candidate primitive Markdown still renders monospace at fixed 13px/20px (or 12px/18px compact).
- Oracle refs:
  - `packages/client/ui-layout/src/client/theme-presenter.ts:81-96`
  - `packages/client/ui-theme/src/styles/gradient-shadow-text.css:163-174`
- Candidate/evidence refs:
  - `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:416-432`
  - `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:521-523`
  - `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:576-578`
  - `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:875-876`
- Evidence files: `excerpts/rust-primitive-markdown-fonts.txt`
- Notes: The old local u115a renderer duplication is gone, so the mechanism changed, but the user-visible parity defect remains.

### F44-SCE-D6 — Comma-separated font fallback lists are collapsed to the first family

- Severity/status: `low` / `open`
- Fleet40 overlap: residual: settings-appearance-effects D6
- Reproduction:
  1. Enter a fallback list such as "Missing Font, Menlo" as text/code font.
  2. Inspect rendered text/code in a session.
  3. Candidate configured_family takes only split(',').next() and discards every fallback.
- Oracle refs:
  - `packages/client/ui-layout/src/client/theme-presenter.ts:81-96`
  - `packages/client/ui-theme/src/styles/gradient-shadow-text.css:163-174`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:7430-7441`
  - `rust/apps/dsh-gpui/src/main.rs:7446-7457`
- Evidence files: `excerpts/rust-chat-settings-production.txt`
- Notes: CSS family lists in the oracle preserve fallback order; GPUI receives one family only.

### F44-SCE-D7 — Link opening setting still does not control assistant Markdown links; production links have no click handler

- Severity/status: `high` / `open`
- Fleet40 overlap: residual: settings-appearance-effects D7
- Reproduction:
  1. Set Link opening to Sidebar.
  2. Ask for or restore an assistant reply containing an external Markdown link.
  3. Click the link. Production row construction passes None as the link handler, so it cannot route through the setting.
- Oracle refs:
  - `packages/client/ui-chat/src/client/apply.ts:300-305`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:17924-17951 (setting row only)`
  - `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1917-1925`
  - `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:416-432`
- Evidence files: `excerpts/rust-transcript-font-links.txt`
- Notes: The setting label persists, but no production consumer uses linkOpening for Markdown links.

### F44-SCE-D8 — Chat settings rows still do not publish optimistic local values when clicked

- Severity/status: `medium` / `open`
- Fleet40 overlap: residual: settings-appearance-effects D8
- Reproduction:
  1. Click a transcript/link-opening/performance/enter-behavior option while offline, throttled, or watching a fresh session projection immediately.
  2. Candidate click callbacks persist through Host RPC and only cx.notify; they do not locally update the authoritative settings value before readback.
- Oracle refs:
  - `packages/client/ui-chat/src/client/transcript-view.ts:42-65`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:5655-5674`
  - `rust/apps/dsh-gpui/src/main.rs:5680-5694`
  - `rust/apps/dsh-gpui/src/main.rs:17923-17952`
  - `rust/apps/dsh-gpui/src/main.rs:17961-17990`
- Evidence files: `excerpts/rust-chat-settings-production.txt`, `excerpts/oracle-transcript-policy.txt`
- Notes: Permission settings now intentionally avoid optimistic relabeling for authoritative revisioned state; this defect is limited to oracle-optimistic chat settings.

### F44-SCE-D9 — Transcript and Enter-behavior mutations omit expectedRevision fencing

- Severity/status: `medium` / `open`
- Fleet40 overlap: new at candidate scope (not called out in fleet40 artifacts)
- Reproduction:
  1. Cause a settings revision race (for example two rapid transcript preference changes or another settings writer interleaving).
  2. Inspect or instrument settings/mutate payloads.
  3. Transcript and busyEnter paths pass only ns and ops; no expectedRevision is supplied.
- Oracle refs:
  - `packages/client/ui-settings/src/client/config-form.ts:133-134`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:5666-5671`
  - `rust/apps/dsh-gpui/src/main.rs:5686-5691`
  - `rust/apps/dsh-gpui/src/main.rs:3752 (positional projection can carry expectedRevision, but callers omit it)`
- Evidence files: `excerpts/rust-chat-settings-production.txt`
- Notes: Adjacent linkOpening/performanceUsage use persist_setting and therefore do include the current revision; this defect is narrower than all settings writes.

### F44-SCE-D10 — Slash /permission popupSelect command surface is still absent from the GPUI shell

- Severity/status: `high` / `open`
- Fleet40 overlap: residual: settings-permission-popovers SPP-D1
- Reproduction:
  1. Focus the composer in a GPUI session.
  2. Type /permission.
  3. No oracle popupSelect permission command/options are registered in the GPUI app.
- Oracle refs:
  - `packages/client/ui-permission-presets/src/client/index.ts:186-201`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/Cargo.toml (permission crate present but no dsh-client-ui-commands dependency)`
  - `logs/static-grep.txt (no popupSelect/command.decorate matches in dsh-gpui)`
- Evidence files: `logs/static-grep.txt`, `excerpts/oracle-permission.txt`
- Notes: The Settings and composer-slot picker exist, but the oracle command popup integration does not.

### F44-SCE-D11 — Risk confirmation is now modal-like, but it still lacks oracle modal focus semantics

- Severity/status: `medium` / `open`
- Fleet40 overlap: changed/residual: settings-permission-popovers SPP-D3
- Reproduction:
  1. Open the permission picker and choose Full access.
  2. Use keyboard Tab/Shift-Tab after the risk confirmation appears.
  3. Candidate focuses the whole picker shell and has no oracle-equivalent autofocus, focus containment, or focus restoration layer.
- Oracle refs:
  - `packages/client/ui-primitives/src/Modal.tsx:55-95`
  - `packages/client/ui-primitives/src/useModalLayer.ts:62-110`
  - `packages/client/ui-permission-presets/src/client/PermissionSelect.tsx:196-209`
- Candidate/evidence refs:
  - `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:175-179`
  - `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:593-799`
- Evidence files: `excerpts/rust-permission-view.txt`, `excerpts/oracle-menu-modal.txt`
- Notes: The anchored-panel visual defect itself is fixed: there is now a mask, centered dialog, warning glyph, copy, checkbox, and buttons. This is the remaining behavioral gap.

### F44-SCE-D12 — Compact narrow-composer permission mode is still never enabled

- Severity/status: `low` / `open`
- Fleet40 overlap: residual: settings-permission-popovers SPP-D6
- Reproduction:
  1. Narrow the session/composer below the oracle 460px compact threshold.
  2. The oracle hides the preset text label and keeps only the icon.
  3. Candidate constructs every Session permission surface with compact:false.
- Oracle refs:
  - `packages/client/ui-permission-presets/src/client/PermissionSelect.module.css:93-96`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:5731-5735`
  - `rust/apps/dsh-gpui/src/main.rs:6502-6506`
  - `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:396-399`
- Evidence files: `excerpts/rust-permission-main.txt`, `excerpts/oracle-permission-css.txt`
- Notes: No width measurement or adaptive compact assignment was found.

### F44-SCE-D13 — Settings permission errors are still appended below the row instead of replacing the row description in-place

- Severity/status: `low` / `open`
- Fleet40 overlap: residual: settings-permission-popovers SPP-D8
- Reproduction:
  1. Force a permission catalog/load or settings write failure in Settings > General.
  2. Observe error placement.
  3. Candidate renders an extra text block below the permission row rather than replacing the description inside the row.
- Oracle refs:
  - `packages/client/ui-permission-presets/src/client/PermissionRow.tsx:64-72`
- Candidate/evidence refs:
  - `rust/apps/dsh-gpui/src/main.rs:17720-17755`
- Evidence files: `excerpts/rust-permission-main.txt`, `excerpts/oracle-permission-row.txt`
- Notes: This is a layout/copy-placement mismatch, not merely styling.

### F44-SCE-D14 — Runtime permission catalog endpoint is unserved, leaving the Settings permission selector Unavailable

- Severity/status: `critical` / `open`
- Fleet40 overlap: new regression versus fleet40 runtime baseline
- Reproduction:
  1. Launch the verified fleet44 dsh-gpui binary in an isolated HOME/runtime/project.
  2. Open Settings > General.
  3. Observe the Permission selector display Unavailable and the error "gateway/http: Host endpoint permissionPresets/catalog failed with HTTP 404 Not Found".
  4. Attempts to open the permission menu produce no menu, so risk confirmation and persistence cannot be exercised.
- Oracle refs:
  - `packages/bundle/base/cordis.patch.yml:270-282 (desktop/base composition includes @deepseek-ai/dsh-permission-presets)`
  - `packages/api/remotes/src/client/index.ts:28,215 (client remote assembly imports/mounts permissionPresetsRemote)`
  - `packages/client/ui-permission-presets/src/client/PermissionRow.tsx:58-72`
- Candidate/evidence refs:
  - `runtime/run1-with-project-package/02-permission-menu-open.png`
  - `runtime/run1-with-project-package/06-after-risk-enable.png`
  - `runtime/run1-with-project-package/actions.jsonl`
  - `rust/apps/dsh-gpui/src/main.rs:17721-17755 (renders the host error)`
- Evidence files: `runtime/run1-with-project-package/02-permission-menu-open.png`, `runtime/run1-with-project-package/06-after-risk-enable.png`, `runtime/run1-with-project-package/settings-persistence-scan.json`
- Notes: Fleet40 runtime screenshots at the older baseline showed Workspace Write and a working menu in the same kind of isolated launch. At the candidate the selector is unavailable before any click; this blocks runtime validation of the fixed popover behavior. A confirmation run without the extra project package seed was attempted/queued; if its screenshots differ, root runtime/0*.png supersedes run1.

## Commands and artifacts

- Exact commands are recorded in `commands.log`. Runtime command/action timestamps are in `runtime/run1-with-project-package/actions.jsonl` and `runtime/actions.jsonl` (the latter also records the superseded queued verification attempt).
- Source excerpts with exact line numbers are under `excerpts/`; grep proof for absent command integration is `logs/static-grep.txt`.
- Machine-readable matrix: `pass-fail-matrix.json`; defects/reclassification: `defects.json`; runtime observations: `runtime/runtime-observations.json`; final result: `result.json`.
- Temporary extraction `/tmp/dsh44-settings-chat-effects-static` and isolated runtime `/tmp/dsh44-settings-chat-effects-runtime` were removed. No binaries, node_modules, payload caches, target dirs, or large runtime state were copied into the artifact directory.
