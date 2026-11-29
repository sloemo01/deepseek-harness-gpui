# right-sidebar-panels-residual — fleet54 central 4e9cc501

- Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Binary built at: `2026-11-29T11:33:17.537254+00:00`
- Binary verified at: `2026-11-29T11:50:47Z`
- Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/right-sidebar-panels-residual`

## Runtime

Serialized exact-binary GUI runtime completed. See `runtime-summary.json`, `logs/runtime-actions.jsonl`, and screenshots. Key times:

- launched_at: `2026-11-29T11:53:39Z`
- backend_ready_at: `2026-11-29T11:53:54Z`
- finished_at: `2026-11-29T11:54:35Z`
- lock_released_at: `2026-11-29T11:54:35Z`

## Mechanical revalidation against fleet53

The lane did not blindly copy fleet53 conclusions. Exact `git show` blocks for the Browser fallback through the full guide (including shell chooser, cards, More menu, spacer), open-dock/open-browser control flow, keybindings, right-width calculation, integrated terminal rendering, browser frame/controller/view, terminal controller client/model, terminal missing-state view, and layout solver were hash-compared. All are byte-identical to fleet53 central `6839679c8d6163bd9a392e397c242a1b385b661f`; see `logs/fleet53-to-4e9c-relevant-block-compare.json`. Post-fleet53 Browser rows in `rust/crates/client/web/src/browser_app.rs` belong to the separate Rust web shell and do not wire the GPUI shell.

## Defect matrix

### RSP54-001 — Browser remains inaccessible from the integrated right-sidebar guide and shortcuts

- Classification: **residual**
- Severity: **critical**
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19-25; packages/client/ui-sidebar-browser/src/client/index.ts:47-63
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16436-16526; rust/apps/dsh-gpui/src/main.rs:16527-16649; rust/apps/dsh-gpui/src/main.rs:21222; rust/apps/dsh-gpui/src/main.rs:16590
- Evidence: screenshots/01a-start-guide-right576.png; screenshots/01b-guide-cards-zoom.png; excerpts/main-guide.txt; excerpts/main-keys-layout.txt; excerpts/ui-shortcuts-browser-order.txt
- Notes: Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding. The only open_browser_page caller is the dead More-menu action branch. browser.new appears in ui-shortcuts only as ordering metadata, not as a registered GPUI command. The separate Rust web shell gained a Browser row post-fleet53, but that does not alter the GPUI shell.

### RSP54-002 — Rust Browser has no real native web-content carrier or load-completion path

- Classification: **residual**
- Severity: **critical**
- Oracle refs: packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129; packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89; packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86
- Candidate refs: rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69; rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123; rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:214-222; rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:43-67; rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:280-303
- Evidence: excerpts/browser-frame.txt; excerpts/browser-controller.txt; excerpts/browser-view.txt; logs/static-mechanical-checks.log
- Notes: Exact-candidate git grep found no production consumer of pending_requests or handle_loaded/handle_load_failed outside this in-memory browser unit/tests.

### RSP54-003 — More tools menu has no tool entries or pin customization rows

- Classification: **residual**
- Severity: **major**
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-170; packages/client/ui-sidebar-right/src/client/tabs/guide/guide-pins.ts:6
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16527-16649; rust/apps/dsh-gpui/src/main.rs:16579
- Evidence: screenshots/02-more-tools-menu.png; screenshots/02a-more-menu-right576.png; excerpts/main-guide.txt
- Notes: The candidate contains dead terminal/browser menu action branches, but no entry can generate those actions because the array length is zero.

### RSP54-004 — Missing terminal recovery state is implemented but not integrated

- Classification: **residual**
- Severity: **major**
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45
- Candidate refs: rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327; rust/apps/dsh-gpui/src/main.rs:16042-16056; rust/apps/dsh-gpui/src/main.rs:16216
- Evidence: excerpts/terminal-view.txt; excerpts/main-terminal-render.txt; logs/static-mechanical-checks.log
- Notes: Mechanical exact-candidate grep found no TerminalBodyView reference in integrated main.rs.

### RSP54-005 — Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable

- Classification: **residual**
- Severity: **major**
- Oracle refs: none
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16203-16216; rust/apps/dsh-gpui/src/main.rs:16218-16649
- Evidence: excerpts/main-guide.txt
- Notes: The browser branch has a narrow tab.unavailable fallback only when browser view construction fails; it is not a generic unknown-kind fallback.

### RSP54-006 — Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip

- Classification: **residual**
- Severity: **major**
- Oracle refs: packages/client/ui-sidebar-files/src/client/index.ts:130-139; packages/client/ui-sidebar-browser/src/client/index.ts:47-63
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16419-16427; rust/apps/dsh-gpui/src/main.rs:21222-21223; rust/apps/dsh-gpui/src/main.rs:21279-21280
- Evidence: screenshots/01a-start-guide-right576.png; screenshots/08-cmd-t-effect.png; screenshots/08a-cmd-t-readonly-right576.png; excerpts/main-keys-layout.txt; excerpts/gpui-secondary-modifier.txt
- Notes: GPUI secondary means Cmd on macOS. This combines an incorrect visible label, a mismatched actual Files binding, and a Browser shortcut conflict.

### RSP54-007 — Guide vertical overflow does not implement safe centering

- Classification: **residual**
- Severity: **medium**
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-19
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16218-16229
- Evidence: excerpts/main-guide.txt; excerpts/gpui-taffy-unsafe-center.txt
- Notes: This is now mechanically stronger than fleet53: GPUI justify_center maps to taffy JustifyContent::Center, and taffy 0.9.0 explicitly sets is_safe=false with TODO safe alignment.

### RSP54-008 — Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes

- Classification: **residual**
- Severity: **medium**
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13940-13973; rust/apps/dsh-gpui/src/main.rs:13975-13980
- Evidence: excerpts/main-browser-actions.txt
- Notes: The same early return also treats any same-kind tab in secondary/floating panes as globally unique, which is occurrence semantics rather than oracle pane semantics.

### RSP54-009 — Fresh terminal startup remains unstable: blank initial terminal screens and missing echoed input history

- Classification: **residual (changed scope: read-only banner not reproduced)**
- Severity: **major**
- Oracle refs: packages/api/terminal-controller/src/client/model.ts:124-152; packages/api/terminal-controller/src/terminal.ts:85-121
- Candidate refs: rust/crates/api/terminal-controller/src/units/u004c/client.rs:118-161; rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-200; rust/crates/api/terminal-controller/src/units/u004c/model.rs:303-335; rust/apps/dsh-gpui/src/main.rs:integrated_terminal_render_through_before_files byte-identical to fleet53
- Evidence: screenshots/06a-terminal-blank-right576.png; screenshots/07a-shell-echo-right576.png; screenshots/08a-cmd-t-readonly-right576.png; logs/runtime-actions.jsonl; excerpts/terminal-client.txt; excerpts/terminal-model.txt
- Notes: Exact-candidate runtime confirms the blank/missing-input portion. The fleet53 read-only ownership banner did not reproduce within the one-second Cmd-T capture, so that portion is changed/not proven rather than copied forward. The GPUI terminal render block and terminal-controller client/model files are byte-identical to fleet53.

### RSP54-010 — Browser cannot support multiple simultaneous pages despite oracle multiple=true

- Classification: **residual**
- Severity: **medium**
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13940-13973; rust/apps/dsh-gpui/src/main.rs:13979-13980
- Evidence: excerpts/main-browser-actions.txt
- Notes: This was latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract.

## Artifact discipline

No product source was edited; no commits/pushes/PRs; no cargo build/test/dependency install; runtime state was isolated under `/tmp` and removed whenever the runtime completed. Artifacts are screenshots, logs, JSON, and small exact-source excerpts only.
