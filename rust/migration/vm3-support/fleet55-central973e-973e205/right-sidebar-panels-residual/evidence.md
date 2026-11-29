# right-sidebar-panels-residual — fleet55 central 973e2052

- Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Binary built at: `2026-11-29T12:16:25.255056+00:00`
- Binary verified at: `2026-11-29T12:29:20Z`
- Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/right-sidebar-panels-residual`

## Runtime

Own serialized exact-binary GUI runtime completed. See `runtime-summary.json`, `logs/runtime-actions.jsonl`, and screenshots. Key times:

- launched_at: `2026-11-29T12:30:16Z`
- backend_ready_at: `2026-11-29T12:30:47Z`
- finished_at: `2026-11-29T12:31:32Z`
- lock_released_at: `2026-11-29T12:31:32Z`

## Mechanical revalidation against fleet54 and post-fleet54 scope check

The lane did not blindly copy fleet54 conclusions. Exact `git show` blocks for open-dock/open-browser control flow, the browser fallback through the complete guide, integrated terminal rendering, shell key bindings, and the application key array are byte-identical to fleet54; browser/terminal/layout/shortcut support blobs are also byte-identical. See `logs/fleet54-to-973e-relevant-block-compare.json`. The post-fleet54 changes to `rust/crates/client/web` browser landing/settings/shortcut/plugins surfaces were inspected separately: the GPUI shell has zero `browser_app` references and imports `dsh-client-web` only for `activate_static_settings_manifest`; the separate web-shell Browser guide row is byte-identical to fleet54 and does not wire the integrated GPUI shell. The native shortcut registry registers fixed commands plus `settings.open`, not `browser.new`.

## Defect matrix

### RSP55-001 — Browser remains inaccessible from the integrated right-sidebar guide and shortcuts

- Classification: **residual**
- Severity: **critical**
- Fleet54 overlap: `RSP54-001`
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19-25; packages/client/ui-sidebar-browser/src/client/index.ts:47-63
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16382-16476; rust/apps/dsh-gpui/src/main.rs:16478-16599; rust/apps/dsh-gpui/src/main.rs:21177; rust/apps/dsh-gpui/src/main.rs:16541; rust/apps/dsh-gpui/src/shortcuts.rs:239-326
- Evidence: screenshots/01a-start-guide-right576.png; screenshots/01b-guide-cards-zoom.png; screenshots/crosslane-11a-start-guide-right576.png; excerpts/main-guide.txt; excerpts/main-keys-layout.txt; excerpts/gpui-shortcut-registry.txt; excerpts/ui-shortcuts-browser-order.txt; static-analysis.json
- Reproduction: Launch the exact candidate with a session workspace.; Open the right-sidebar Start guide with Cmd-J.; Observe only Workspace files, New terminal, and More tools; no Browser card exists.; Inspect or exercise the shortcut surface: there is no browser.new command registration in the native GPUI shell, while secondary-t is NewTerminal.
- Notes: Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding and no Browser guide row. The only open_browser_page caller is the dead More-menu action branch. browser.new appears in ui-shortcuts only as ordering metadata; the native shortcut registry registers fixed commands and settings.open only. Post-fleet54 browser landing/settings/shortcut/plugins surfaces are in the separate web shell/static settings composition: GPUI references browser_app zero times and imports dsh-client-web only for activate_static_settings_manifest. The separate web-shell Browser row is byte-identical to fleet54 and still does not reach rust/apps/dsh-gpui.

### RSP55-002 — Rust Browser has no real native web-content carrier or load-completion path

- Classification: **residual**
- Severity: **critical**
- Fleet54 overlap: `RSP54-002`
- Oracle refs: packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129; packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89; packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86
- Candidate refs: rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69; rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123; rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:214-222; rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:43-67; rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:280-303
- Evidence: excerpts/browser-frame.txt; excerpts/browser-controller.txt; excerpts/browser-view.txt; logs/static-mechanical-checks.log
- Reproduction: Inspect exact candidate source or expose a Browser tab through any future access path.; Load any URL.; MemoryBrowserFrame only stores pending_requests; no production carrier consumes them or reports load completion.; The viewport remains either loading text or an empty string rather than web content.
- Notes: Exact-candidate git grep found no production consumer of pending_requests or handle_loaded/handle_load_failed outside this in-memory browser unit/tests. The browser frame/controller/view blobs are byte-identical to fleet54.

### RSP55-003 — More tools menu has no tool entries or pin customization rows

- Classification: **residual**
- Severity: **major**
- Fleet54 overlap: `RSP54-003`
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-170; packages/client/ui-sidebar-right/src/client/tabs/guide/guide-pins.ts:6
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16478-16599; rust/apps/dsh-gpui/src/main.rs:16530
- Evidence: screenshots/02-more-tools-menu.png; screenshots/02a-more-menu-right576.png; excerpts/main-guide.txt; logs/static-mechanical-checks.log
- Reproduction: Open the Start guide.; Click More tools.; The oracle expects registered tool entries and pin controls; the integrated candidate constructs menu_entries as a zero-length array before adding only the fixed browse/create rows.; Inspect exact source: terminal/browser menu action branches exist but no entry can generate those actions because the array length is zero.
- Notes: The candidate still contains dead terminal/browser menu action branches, but no entry can generate those actions because the array length is zero. Oracle Plugins-bundle/browser plugin eligibility does not feed this hardcoded integrated menu.

### RSP55-004 — Missing terminal recovery state is implemented but not integrated

- Classification: **residual**
- Severity: **major**
- Fleet54 overlap: `RSP54-004`
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45
- Candidate refs: rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327; rust/apps/dsh-gpui/src/main.rs:15996-16006; rust/apps/dsh-gpui/src/main.rs:16167
- Evidence: excerpts/terminal-view.txt; excerpts/main-terminal-render.txt; logs/static-mechanical-checks.log
- Reproduction: Open or restore a terminal identity that no longer exists.; The integrated path never constructs TerminalBodyView.; Instead of centered missing-terminal artwork, alert copy, and a New terminal action, it falls through to generic bottom failed/error text or the guide when no active terminal view exists.
- Notes: Mechanical exact-candidate grep found no TerminalBodyView reference in integrated main.rs; the support view and integrated render block are byte-identical to fleet54.

### RSP55-005 — Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable

- Classification: **residual**
- Severity: **major**
- Fleet54 overlap: `RSP54-005`
- Oracle refs: none
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16154-16167; rust/apps/dsh-gpui/src/main.rs:16167-16602
- Evidence: excerpts/main-guide.txt
- Reproduction: Create or restore a right-sidebar tab whose kind is not files, terminal, text, browser, or guide.; Render the right sidebar.; The final else branch renders the Start guide for that unknown kind rather than tab.unavailable.
- Notes: The text and browser branches have narrow tab.unavailable fallbacks only for missing resource/key cases; there is still no generic unknown-kind fallback.

### RSP55-006 — Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip

- Classification: **residual**
- Severity: **major**
- Fleet54 overlap: `RSP54-006`
- Oracle refs: packages/client/ui-sidebar-files/src/client/index.ts:130-139; packages/client/ui-sidebar-browser/src/client/index.ts:47-63
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16376-16380; rust/apps/dsh-gpui/src/main.rs:21177-21178; rust/apps/dsh-gpui/src/main.rs:21234-21235; rust/apps/dsh-gpui/src/shortcuts.rs:239-326
- Evidence: screenshots/01a-start-guide-right576.png; screenshots/08-cmd-t-effect.png; screenshots/08a-cmd-t-readonly-right576.png; excerpts/main-keys-layout.txt; excerpts/gpui-secondary-modifier.txt; excerpts/gpui-shortcut-registry.txt
- Reproduction: Open Start guide; Workspace files shows option+command+P.; Inspect integrated bindings: files are command+shift+F, while oracle desktop files are command+P.; Inspect/press Cmd-T: secondary means Cmd on macOS and secondary-t is bound to NewTerminal rather than Browser.
- Notes: GPUI secondary means Cmd on macOS. This combines an incorrect visible label, a mismatched actual Files binding, and a Browser shortcut conflict. The post-fleet54 dedicated browser shortcut dialog is part of the separate web shell and does not register browser.new in the native GPUI shortcut registry.

### RSP55-007 — Guide vertical overflow does not implement safe centering

- Classification: **residual**
- Severity: **medium**
- Fleet54 overlap: `RSP54-007`
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-19
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16170-16181
- Evidence: excerpts/main-guide.txt; excerpts/gpui-taffy-unsafe-center.txt
- Reproduction: Populate enough guide entries or shrink the right-sidebar height so the guide overflows.; Scroll to the top.; Plain centering can keep leading content clipped/unreachable; the oracle uses justify-content: safe center so overflow starts at the top.
- Notes: GPUI justify_center maps to taffy JustifyContent::Center, and locked taffy 0.9.0 explicitly sets is_safe=false with TODO safe alignment. The relevant guide block is byte-identical to fleet54.

### RSP55-008 — Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes

- Classification: **residual**
- Severity: **medium**
- Fleet54 overlap: `RSP54-008`
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13891-13928; rust/apps/dsh-gpui/src/main.rs:13930-13932
- Evidence: excerpts/main-browser-actions.txt
- Reproduction: Open Files in one right-sidebar pane and leave/restore a Start guide in another pane.; Use the guide Workspace files card.; open_dock_page finds the existing files kind, selects it, expands/unhides the sidebar, and returns before the guide-close block.
- Notes: The same early return also treats any same-kind tab in secondary/floating panes as globally unique, which is occurrence semantics rather than oracle pane semantics. The block is byte-identical to fleet54.

### RSP55-009 — Fresh terminal startup remains unstable: blank initial terminal screens and missing echoed input history

- Classification: **residual (changed scope: read-only banner reproduced again)**
- Severity: **major**
- Fleet54 overlap: `RSP54-009`
- Oracle refs: packages/api/terminal-controller/src/client/model.ts:124-152; packages/api/terminal-controller/src/terminal.ts:85-121
- Candidate refs: rust/crates/api/terminal-controller/src/units/u004c/client.rs:118-161; rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-200; rust/crates/api/terminal-controller/src/units/u004c/model.rs:303-335; rust/apps/dsh-gpui/src/main.rs:15770-16007
- Evidence: screenshots/06a-terminal-blank-right576.png; screenshots/07a-shell-echo-right576.png; screenshots/08a-cmd-t-readonly-right576.png; runtime-observations.json; runtime-crosslane-terminal-summary.json; logs/runtime-actions.jsonl; logs/fleet54-to-973e-relevant-block-compare.json; excerpts/terminal-client.txt; excerpts/terminal-model.txt; excerpts/main-terminal-render.txt
- Reproduction: Open a terminal through the shell chooser, then press Ctrl-backquote to create another terminal.; Wait five seconds and inspect whether the fresh terminal surface paints its prompt.; Focus/type a marker echo and compare the visible typed command/initial prompt history with backend output.; Press Cmd-T and inspect whether the new surface is a Browser or another bash terminal/read-only attachment.
- Notes: Exact-candidate own GUI runtime confirms the defect. Five seconds after Ctrl-backquote creates the second bash tab, 06a is entirely blank. After typing, 07a shows RSP55_SHELL_OK and a bash-5.3 prompt but omits the typed echo command line/initial prompt history. Cmd-T creates a third bash tab rather than Browser; unlike fleet54, the read-only ownership banner with Take control reproduced in 08a. The third surface does paint a prompt, so the blank symptom is specific to the fresh second-tab startup path rather than every terminal creation path. The integrated terminal render block and terminal-controller client/model blobs remain byte-identical to fleet54, while current fleet55 backend evidence shows the host itself can acknowledge input and emit marker output. This lane's own exact-binary GUI runtime completed; see its screenshots/action log for the visual shell-prompt result.

### RSP55-010 — Browser cannot support multiple simultaneous pages despite oracle multiple=true

- Classification: **residual**
- Severity: **medium**
- Fleet54 overlap: `RSP54-010`
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13891-13928; rust/apps/dsh-gpui/src/main.rs:13930-13932
- Evidence: excerpts/main-browser-actions.txt
- Reproduction: Create one Browser page.; Invoke Browser creation again.; open_browser_page delegates to open_dock_page, which searches every primary/secondary/floating pane for tab.id == browser and returns that existing tab instead of constructing another BrowserController.
- Notes: This remains latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract.

## Artifact discipline

No product source was edited; no commits/pushes/PRs; no cargo build/test/dependency install; runtime state was isolated under `/tmp` and removed whenever own runtime completed. Artifacts are screenshots, logs, JSON, small driver scripts, and small exact-source excerpts only. Crosslane artifacts are small screenshots/summaries with explicit current-candidate provenance.
