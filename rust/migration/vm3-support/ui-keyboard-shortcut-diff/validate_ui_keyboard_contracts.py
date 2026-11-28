#!/usr/bin/env python3
"""Static validation harness for the ui-keyboard-shortcut-diff lane.

This script is intentionally source-scanning only. It does not build or run either
repository. `--write` emits the machine-readable validation matrix; `--validate`
checks that the cited source contracts and target placeholders/observations still
exist at the recorded paths.
"""
from __future__ import annotations

import argparse
import csv
import json
from pathlib import Path

ORACLE = Path("/Users/devin/repos/deepseek-harness")
TARGET = Path("/Users/devin/repos/deepseek-harness-gpui")
OUT = Path(__file__).resolve().parent

def ev(path: str, lines: str, note: str) -> dict[str, str]:
    return {"path": path, "lines": lines, "note": note}

MATRIX: list[dict[str, object]] = [
  {
    "id": "shortcut-dispatch-regions-modal-repeat",
    "category": "shortcut-dispatch",
    "oracle_contract": "Application shortcuts resolve physical KeyboardEvent.code plus exact modifiers. Input already defaultPrevented or composing passes. Region is terminal/editable/page from the event target; only the top aria-modal dialog or menu popup supplies modal scope. Non-desktop-priority commands must include the active region; modal mismatch consumes and reports blocked:modal; conflicting bindings consume and report blocked:conflict; handled commands do not run on key repeat.",
    "oracle_evidence": [
      ev("packages/client/shortcuts/src/client/registry.ts", "154-178", "ShortcutRegistry.dispatch"),
      ev("packages/client/shortcuts/src/client/dom.ts", "71-100", "DOM region/modal/composition adaptation")
    ],
    "target_observation": "No implementation found: rust/crates/client/shortcuts/src/units/u144a/mod.rs is a placeholder, and rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs is a placeholder. The prototype shell registers six global key bindings directly instead of a configurable registry.",
    "target_evidence": [
      ev("rust/crates/client/shortcuts/src/units/u144a/mod.rs", "1-3", "placeholder"),
      ev("rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs", "1-3", "placeholder"),
      ev("rust/apps/dsh-gpui/src/main.rs", "873-880", "direct KeyBinding::new registrations")
    ],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": [
      "Dispatch the same physical key in page, editable, terminal, modal-allowed, modal-denied, composing, defaultPrevented, conflicting, and repeat states.",
      "Assert consumption, blocked reason, command target identity, and repeat suppression match the oracle matrix."
    ]
  },
  {
    "id": "shortcut-defaults-core-shell",
    "category": "shortcut-defaults",
    "oracle_contract": "Core defaults: New Session desktop Primary+N / web Primary+Alt+N; Search Sessions desktop Primary+K / web Primary+Alt+K; Add Workspace desktop Primary+O / web Primary+Alt+O; Rename Primary+Alt+G; Fork desktop Primary+Alt+F / web Primary+Shift+F; Archive desktop Primary+Shift+A / web Primary+Alt+A; Toggle read/unread Primary+Shift+U on macOS/Windows desktop+web only; left sidebar desktop Primary+B / web Primary+Alt+B.",
    "oracle_evidence": [
      ev("packages/client/ui-workspace/src/client/shortcuts.ts", "74-146", "workspace command registrations"),
      ev("packages/client/ui-layout/src/client/index.ts", "354-367", "sidebar.left.toggle registration")
    ],
    "target_observation": "The prototype shell binds exact strings secondary-b and secondary-n only; no search/add/rename/fork/archive/read commands were found in Rust client units. The semantics of GPUI's secondary modifier are not established by this repository scan.",
    "target_evidence": [ev("rust/apps/dsh-gpui/src/main.rs", "873-880", "prototype key bindings")],
    "parity_status": "partial-mismatch",
    "factuality": "verified-source-fact",
    "validation_steps": [
      "For every command ID, compare effective binding by runtime+platform profile, not only keycap text.",
      "Exercise blocked states: no current session, blank session, archived session, active panel, busy directory picker, and missing permission."
    ]
  },
  {
    "id": "shortcut-defaults-dock-pages",
    "category": "shortcut-defaults",
    "oracle_contract": "Dock/page defaults: right sidebar desktop Primary+Alt+B / web Primary+Shift+B; split pane Primary+Backslash; focused fullscreen Primary+Alt+Enter; close page desktop Primary+W and web Primary+Alt+W on macOS/Windows; refresh page desktop Primary+R and web Primary+Alt+R on Windows only. Workspace files desktop Primary+P / web Primary+Alt+P; browser desktop Primary+T / web Primary+Alt+T; terminal Ctrl+Backquote desktop and macOS/Windows web; open local desktop Primary+Alt+O / web Primary+Shift+O. Linux Web defaults are absent for these feature commands except where explicitly registered.",
    "oracle_evidence": [
      ev("packages/client/ui-sidebar-right/src/client/shortcuts.ts", "421-491", "right sidebar/page commands"),
      ev("packages/client/ui-sidebar-files/src/client/index.ts", "131-143", "workspace.files"),
      ev("packages/client/ui-sidebar-browser/src/client/index.ts", "47-59", "browser.new"),
      ev("packages/client/ui-sidebar-terminal/src/client/index.ts", "55-65", "terminal.new"),
      ev("packages/client/ui-open-in-app/src/client/index.ts", "86-96", "workspace.openLocal")
    ],
    "target_observation": "No Rust implementations or registrations for these command IDs were found. The relevant implementation unit directories remain placeholders or absent behavior.",
    "target_evidence": [ev("rust/crates/client/ui-workspace/src/units/u163a/mod.rs", "1-3", "placeholder")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": [
      "Use a dock with normal/floating/fullscreen pages and stale iframe focus; assert focused target resolution and blocked reasons.",
      "Repeat on macOS, Windows, Linux, Web and Desktop profiles because default coverage differs."
    ]
  },
  {
    "id": "shortcut-defaults-settings-reference",
    "category": "shortcut-defaults",
    "oracle_contract": "Open Settings desktop Primary+Comma / web Primary+Alt+Comma; Open keyboard shortcut reference Primary+Slash on desktop and all Web platforms. Settings shortcut toggles closed when invoked inside settings; shortcut reference is allowed in settings and shortcuts modal scopes.",
    "oracle_evidence": [
      ev("packages/client/ui-settings-general/src/client/index.ts", "214-229", "settings.open registration"),
      ev("packages/client/ui-shortcuts/src/client/index.ts", "47-60", "shortcuts.open registration")
    ],
    "target_observation": "No settings.open or shortcuts.open registration found in Rust; ui-shortcuts is a placeholder.",
    "target_evidence": [ev("rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs", "1-3", "placeholder")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Open settings, invoke the settings chord, and assert toggle rather than duplicate modal; repeat inside other modal scopes."]
  },
  {
    "id": "shortcut-defaults-font-size",
    "category": "shortcut-defaults-fixed",
    "oracle_contract": "Desktop-only fixed font-size commands reserve Primary+Equal and Primary+Shift+Equal for increase and Primary+Minus for decrease. Fixed input is ignored while composing, defaultPrevented, repeated, or in terminal region; matching input is consumed before adjusting font size.",
    "oracle_evidence": [ev("packages/client/ui-theme/src/client/index.ts", "560-586", "fixed font-size registration/input")],
    "target_observation": "No fixed-input observer or font-size shortcut implementation found in Rust.",
    "target_evidence": [ev("rust/crates/client/shortcuts/src/units/u144a/mod.rs", "1-3", "shortcut substrate placeholder")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Increase/decrease font size in page and editable regions; verify no action in terminal, repeat, composition, or already-consumed input."]
  },
  {
    "id": "shortcut-customization-recording",
    "category": "shortcut-customization",
    "oracle_contract": "Shortcut recording captures physical codes on keydown/keyup while native recording mode is active. Escape closes the editor when appropriate; composition and AltGraph do not record; desktop macOS/Windows supports two distinct simultaneous nonmodifier keys, rejects more than two, clears on focus loss, and suppresses repeats. Windows presentation inserts plus separators; two-key chords omit aria-keyshortcuts.",
    "oracle_evidence": [
      ev("packages/client/ui-shortcuts/src/client/Editor.tsx", "79-153", "recording lifecycle"),
      ev("packages/client/shortcuts/src/binding.ts", "599-645", "normalization and presentation")
    ],
    "target_observation": "No shortcut editor/reference implementation exists; u142c is a placeholder.",
    "target_evidence": [ev("rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs", "1-3", "placeholder")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Record one-key and two-key chords, modifier-only presses, dead keys, IME composition, repeat, blur/focus loss, stale revisions, conflicts, unsupported keys, reset, clear, retry and save ordering."]
  },
  {
    "id": "composer-enter-submit",
    "category": "composer-enter",
    "oracle_contract": "Plain Enter submits when permitted; exact Ctrl+Enter or Cmd+Enter submits with accelerated/complement delivery; Shift+Enter is a line break; IME candidate Enter neither submits nor inserts through the composer handler; held Enter does not machine-gun sends; Alt, Ctrl+Cmd together, or Shift plus Ctrl/Cmd pass away from submit handling. Open menu Enter arbitration runs before submit.",
    "oracle_evidence": [ev("packages/client/ui-conversation/src/client/input/editor/keymap.ts", "318-340", "KEY_ENTER_COMMAND ordering")],
    "target_observation": "Rust ui-prelude implements a formal EnterGesture resolver with pass/newline/consume/submit outcomes and ComposerInput emits Submit{modified}. This is partial parity, but the standalone dsh-gpui shell does not use ComposerInput; it handles Enter directly in HarnessShell::composer_key and always sends on unmodified Enter without the oracle's busy/overlay/history/menu arbitration.",
    "target_evidence": [
      ev("rust/crates/ui-prelude/src/composer.rs", "297-334", "EnterGesture resolver"),
      ev("rust/crates/ui-prelude/src/composer_view.rs", "86-116", "ComposerInput enter handling"),
      ev("rust/apps/dsh-gpui/src/main.rs", "114-133", "prototype direct composer key handling")
    ],
    "parity_status": "partial-mismatch",
    "factuality": "verified-source-fact",
    "validation_steps": [
      "Matrix Enter x none/shift/control/command/alt/control+command/shift+primary x idle/busy/menu-open/IME/repeat.",
      "Validate actual shell path, not only the reusable ComposerInput component."
    ]
  },
  {
    "id": "composer-menu-highlight",
    "category": "composer-command-menu",
    "oracle_contract": "Slash/reference menu keeps keyboard focus in the composer (combobox pattern). Up/Down move one shared highlight cyclically across ready items in source-group order; pointer hover parks the same highlight; active option scrolls into view with block:nearest. Empty ready groups auto-close; stale-while-revalidate keeps prior rows visible but fences picks while pending.",
    "oracle_evidence": [
      ev("packages/client/ui-input-trigger/src/core/menu.ts", "52-154", "menu reducer movement/highlight lifecycle"),
      ev("packages/client/ui-input-trigger/src/client/MenuView.tsx", "71-78", "active descendant scrolling"),
      ev("packages/client/ui-input-trigger/src/client/MenuView.tsx", "129-177", "listbox/option/mousedown contract")
    ],
    "target_observation": "No Rust ui-input-trigger implementation exists; u141b is a placeholder. ui-prelude ComposerInput only exposes set_enter_arbitration as a hook and has no menu model.",
    "target_evidence": [
      ev("rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs", "1-3", "placeholder"),
      ev("rust/crates/ui-prelude/src/composer_view.rs", "72-75", "enter arbitration hook only")
    ],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Populate multiple source groups, including empty/pending/failed groups; verify first highlight, wrapping, hover/keyboard last-input-wins, scrollIntoView, stale refinement, auto-close, and aria-activedescendant."]
  },
  {
    "id": "composer-menu-enter-tab-escape",
    "category": "composer-command-menu",
    "oracle_contract": "With menu open: Enter picks highlighted ready row and falls through to submit if no highlight; Tab settles a highlighted completion or drills a folder row, and passes to focus traversal without a highlight; Shift+Tab and Escape dismiss without settling and remember the exact trigger+query+span so caret restoration does not reopen it. IME composition makes arbitration pass.",
    "oracle_evidence": [
      ev("packages/client/ui-input-trigger/src/client/controller.ts", "255-312", "InputTriggerController.arbitrate"),
      ev("packages/client/ui-conversation/src/client/input/editor/keymap.ts", "290-308", "Tab/Escape composer commands")
    ],
    "target_observation": "Missing with ui-input-trigger. Rust ComposerInput has no Tab/Escape arbitration path and its key handler ignores composing non-Enter input rather than implementing menu dismissal semantics.",
    "target_evidence": [ev("rust/crates/ui-prelude/src/composer_view.rs", "116-217", "key_down non-Enter path")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["For each of Enter/Tab/Shift+Tab/Escape test no highlight, highlighted leaf, highlighted drill row, pending refinement, IME composition, dismissal identity, and focus retention."]
  },
  {
    "id": "composer-history-arrows",
    "category": "composer-history",
    "oracle_contract": "Unmodified Up/Down first offer menu arbitration. If the menu passes, prompt recall applies only with collapsed caret at draft end and no Shift/Alt/Ctrl/Meta; Up recalls older and Down newer. Otherwise arrows retain ordinary caret behavior.",
    "oracle_evidence": [ev("packages/client/ui-conversation/src/client/input/editor/keymap.ts", "251-261", "history arrow gate")],
    "target_observation": "Rust ComposerInput uses plain Up/Down for vertical caret movement and has no prompt-history recall hook. The prototype shell does not implement arrow handling at all in composer_key.",
    "target_evidence": [
      ev("rust/crates/ui-prelude/src/composer_view.rs", "141-156", "vertical caret movement"),
      ev("rust/apps/dsh-gpui/src/main.rs", "119-130", "prototype composer key match")
    ],
    "parity_status": "missing-mismatch",
    "factuality": "verified-source-fact",
    "validation_steps": ["At draft end with empty/nonempty draft and loaded history, assert older/newer recall; with caret mid-draft and modifiers assert normal editing; with menu open assert menu wins."]
  },
  {
    "id": "composer-home-end-visual-line",
    "category": "composer-navigation",
    "oracle_contract": "On Apple platforms unmodified Home/End move/extend to the visual line boundary using Selection.modify, preventing transcript scrolling; End immediately before a quote follows the end of the quote hard line. IME, Ctrl, Cmd, or Alt bypass this special handling. Other platforms rely on native behavior.",
    "oracle_evidence": [ev("packages/client/ui-conversation/src/client/input/editor/keymap.ts", "187-210", "moveToLineBoundary")],
    "target_observation": "Rust ComposerInput implements Home/End as logical newline-delimited LineStart/LineEnd and Cmd/Home/End as document boundaries, not visual wrapped-line boundaries. Quote-specific behavior is absent.",
    "target_evidence": [ev("rust/crates/ui-prelude/src/composer_view.rs", "161-170", "home/end motions")],
    "parity_status": "partial-mismatch",
    "factuality": "verified-source-fact",
    "validation_steps": ["Use soft-wrapped multi-line draft with quotes; compare Home/End and Shift+Home/End caret positions and transcript scroll position on macOS."]
  },
  {
    "id": "composer-clipboard-paste",
    "category": "composer-input",
    "oracle_contract": "Paste command extracts files/directories from clipboardData before text; file-only paste is consumed through file intake; text paste is sanitized/inserted through pasteText. Composition must not adjudicate Space or submit Enter.",
    "oracle_evidence": [ev("packages/client/ui-conversation/src/client/input/editor/keymap.ts", "342-358", "PASTE_COMMAND")],
    "target_observation": "Rust ComposerInput handles Ctrl/Cmd+V by reading plain clipboard text only; no file/directory intake was found in ui-prelude composer. The prototype shell has no paste branch.",
    "target_evidence": [ev("rust/crates/ui-prelude/src/composer_view.rs", "203-208", "plain text paste")],
    "parity_status": "partial-mismatch",
    "factuality": "verified-source-fact",
    "validation_steps": ["Paste plain text, file-only clipboard, mixed files+text, directory entries, and IME-adjacent paste; compare upload intake and insertion ordering."]
  },
  {
    "id": "composer-stop-double-escape",
    "category": "escape-stop",
    "oracle_contract": "Two independent, nonrepeated, unmodified Escape presses within the configured interval stop the same running focused conversation occurrence/region/session/turn/binding generation. First press is consumed but does not stop. Overlay/modal, terminal, iframe, approval key, composition, defaultPrevented, target/generation/turn/pending-interaction changes, focus or pointer interaction reset or invalidate the sequence. Queue is preserved by using the same scoped cancellation as the stop button.",
    "oracle_evidence": [
      ev("packages/client/ui-conversation/src/client/stop-shortcut.ts", "28-62", "fixed Escape routing and eligibility"),
      ev("packages/client/ui-conversation/src/client/stop-sequence.ts", "29-53", "two-press sequence and deadline")
    ],
    "target_observation": "No Rust implementation of StopSequence or observeFixedInput was found. Escape in prototype shell is globally bound to CloseDrawer.",
    "target_evidence": [
      ev("rust/crates/client/ui-conversation/src/units/u117a/mod.rs", "1-3", "placeholder"),
      ev("rust/apps/dsh-gpui/src/main.rs", "878", "escape bound to CloseDrawer")
    ],
    "parity_status": "missing-conflict",
    "factuality": "verified-source-fact",
    "validation_steps": ["Run a turn; press Escape once and twice inside/outside interval; repeat across overlays, terminal, iframe, approval, target changes, duplicate prompts, and multiple sessions; assert first press never stops and second exact target stops."]
  },
  {
    "id": "shared-menu-keyboard",
    "category": "menus",
    "oracle_contract": "Shared menus intercept keys only when focus is on the trigger/search/list. Enter in search activates first enabled menuitem. Escape closes after child submenu return and restores focus when menu owned it. ArrowRight opens submenu, ArrowLeft returns. Tab settles focused row like Enter; Shift+Tab closes like Escape; Tab from anchor/search enters first row; arrows and Home/End walk enabled buttons cyclically and remember walk position. Selection returns focus to invoking control when closing rows unmount.",
    "oracle_evidence": [
      ev("packages/client/ui-primitives/src/Menu.tsx", "105-114", "documented menu key contract"),
      ev("packages/client/ui-primitives/src/Menu.tsx", "405-501", "implemented key handling"),
      ev("packages/client/ui-primitives/src/Menu.tsx", "283-292", "post-selection focus return")
    ],
    "target_observation": "No shared Menu primitive implementation was found in Rust ui-prelude or client crates. NavigationList has row arrow handling but is not the shared anchored/context menu contract.",
    "target_evidence": [ev("rust/crates/ui-prelude/src/navigation.rs", "372-407", "navigation-only key handling")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Exercise data rows/component rows/disabled rows/submenus/search/footer rows/portal/context menus with Enter, Tab, Shift+Tab, Escape, arrows, Home/End and pointer dismissal; verify focus return every time."]
  },
  {
    "id": "modal-focus-trap-escape-restore",
    "category": "focus-modal",
    "oracle_contract": "Only the top registered modal layer owns Escape and Tab. Initial focus is data-modal-autofocus, otherwise first enabled button/input/textarea/select/link/tabindex=0, otherwise dialog. Escape without modifiers closes top layer once (not repeat). Tab cycles within visible enabled controls and wraps at edges; portaled menus containing focus own traversal first. On close focus returns to the invoking/previous control or next modal, without a focus ring, if connected and not inert/hidden/behind another modal.",
    "oracle_evidence": [
      ev("packages/client/ui-primitives/src/useModalLayer.ts", "20-34", "modal stack and selectors"),
      ev("packages/client/ui-primitives/src/useModalLayer.ts", "37-95", "focus trap, Escape, restore"),
      ev("packages/client/ui-primitives/src/Modal.tsx", "66-91", "dialog role/aria-modal/mask click")
    ],
    "target_observation": "No shared modal layer/focus-trap implementation found. Some individual settings dialogs handle Escape locally, but there is no oracle-equivalent modal stack or focus restoration. GPUI does not publish original ARIA roles according to one target README note.",
    "target_evidence": [
      ev("rust/crates/client/ui-settings-models/src/units/u155b/onboarding.rs", "146-218", "local dialog layer Escape handling"),
      ev("rust/crates/client/ui-settings-models/src/units/u155c/README.md", "10", "GPUI accessibility-role limitation note")
    ],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Nest modal+menu+modal; test initial focus selector, Tab/Shift+Tab wrap, Escape repeat/modifier/composition, close ordering, inert/hidden invoking control, and focus-ring modality."]
  },
  {
    "id": "input-modality-focus-rings",
    "category": "focus-accessibility",
    "oracle_contract": "Pointer input publishes pointer modality; keyboard modality is published by Tab/Home/End/PageUp/PageDown/arrow keys or a relevant key followed by focus moving to another control. Automatic programmatic focus uses data-dsh-automatic-focus and suppresses ring until blur or unmodified navigation key. Focus rings remain visible for keyboard traversal and quiet for pointer/programmatic focus.",
    "oracle_evidence": [
      ev("packages/client/ui-primitives/src/input-modality.ts", "16-76", "input modality publication"),
      ev("packages/client/ui-primitives/src/focus.ts", "20-43", "focusWithoutRing")
    ],
    "target_observation": "Rust ui-prelude implements global InputModality Pointer/Keyboard and FocusRing/FocusRingInset. Prototype capture_key_down marks every keydown as Keyboard and any mouse down as Pointer, which is broader than oracle navigation-only semantics.",
    "target_evidence": [
      ev("rust/crates/ui-prelude/src/components.rs", "13-71", "InputModality and FocusRing"),
      ev("rust/apps/dsh-gpui/src/main.rs", "729-738", "prototype modality listeners")
    ],
    "parity_status": "partial-mismatch",
    "factuality": "verified-source-fact",
    "validation_steps": ["Compare focus visibility after click, programmatic focus, typing, Tab, arrows, Home/End/PageUp/PageDown, blur/refocus same control and focus transfer."]
  },
  {
    "id": "shell-focus-order",
    "category": "focus-order",
    "oracle_contract": "Oracle uses DOM focus order plus explicit local behavior rather than a single shell-owned numbered order. Session rows are tabIndex=0 and open on unmodified Enter/Space. Expanded sidebar search input is tabIndex=0; collapsed/unmounted search control is tabIndex=-1. Shortcut dialog search uses data-modal-autofocus. Focus restoration is owned by modal/menu layers.",
    "oracle_evidence": [
      ev("packages/client/ui-workspace/src/client/rows/Rows.tsx", "568-588", "session row tabIndex and Enter/Space"),
      ev("packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx", "1271-1278", "search input tabIndex/Escape"),
      ev("packages/client/ui-shortcuts/src/client/Reference.tsx", "174-177", "shortcut search data-modal-autofocus")
    ],
    "target_observation": "Prototype shell imposes numbered tab indexes: sidebar toggle=1, new session=2, composer=3, and initially focuses composer. NavigationList rows are tab stops without tab indexes. This does not yet cover the oracle shell surface.",
    "target_evidence": [
      ev("rust/apps/dsh-gpui/src/main.rs", "62-70", "numbered focus handles and initial composer focus"),
      ev("rust/crates/ui-prelude/src/navigation.rs", "229-247", "row focus handles")
    ],
    "parity_status": "partial-unproven",
    "factuality": "verified-source-fact",
    "validation_steps": ["Record actual Tab/Shift+Tab order across expanded/collapsed/drawer/modal/menu states and compare against oracle DOM order at the same composition and width."]
  },
  {
    "id": "workspace-tree-keyboard",
    "category": "workspace-navigation",
    "oracle_contract": "Session row activation is unmodified Enter or Space only when the row itself is the event target; modified keys and descendant controls do not activate the row. Sidebar search Escape first clears query/collapse behavior owned by WorkspaceBrowser. Broader arrow-key tree behavior is not centralized in the cited row implementation.",
    "oracle_evidence": [
      ev("packages/client/ui-workspace/src/client/rows/Rows.tsx", "493-500", "documented activation contract"),
      ev("packages/client/ui-workspace/src/client/rows/Rows.tsx", "583-588", "implemented Enter/Space guard"),
      ev("packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx", "1271-1278", "search Escape")
    ],
    "target_observation": "Rust NavigationList implements a fuller explicit model: WorkspacePicker Up/Down wrap; tree Up/Down clamp; Home/End edges; Enter/Space activate; Escape dismisses picker; Left collapses/moves to parent; Right expands/enters first child. It suppresses held activation repeats and ignores modified keys. These exact behaviors need oracle validation because they are not all evidenced in the cited TypeScript row contract.",
    "target_evidence": [ev("rust/crates/ui-prelude/src/navigation.rs", "250-276", "on_key repeat/modifier handling"), ev("rust/crates/ui-prelude/src/navigation.rs", "372-407", "keyboard_command")],
    "parity_status": "target-behavior-needs-oracle-review",
    "factuality": "verified-source-fact; oracle-completeness-limited",
    "validation_steps": ["Build a pairwise matrix for tree rows, workspace groups, picker rows, edges, expanded/collapsed states, held keys, modified keys, Enter/Space, Left/Right, Home/End, Escape."]
  },
  {
    "id": "transcript-scroll-keyboard-ownership",
    "category": "scroll",
    "oracle_contract": "Transcript reading intents include wheel, touchstart, pointerdown, keydown and beforematch. Keyboard reading ownership is limited to ArrowUp, ArrowDown, PageUp, PageDown, Home, End, and Space. Events originating in the composer seat are ignored. Reader input interrupts pending follow animation, releases paging preservation, and scroll ownership is sampled before follow state changes.",
    "oracle_evidence": [ev("packages/client/ui-chat/src/client/chat/use-chat-viewport.ts", "73-75", "intent key set"), ev("packages/client/ui-chat/src/client/chat/use-chat-viewport.ts", "1100-1111", "onIntent composer/key filter")],
    "target_observation": "No Rust ui-chat implementation exists; u115a is a placeholder. ui-prelude has generic scroll areas but no transcript reading/follow policy.",
    "target_evidence": [ev("rust/crates/client/ui-chat/src/units/u115a/mod.rs", "1-3", "placeholder"), ev("rust/crates/ui-prelude/src/components.rs", "122-189", "generic scroll area only")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["While following bottom, inject each scroll key inside/outside composer; assert interruption, follow release, memory persistence, active turn, and no effect for other keys or composer-origin keys."]
  },
  {
    "id": "transcript-follow-restore-threshold",
    "category": "scroll",
    "oracle_contract": "Chat follows tail while reader remains at bottom. FOLLOW_THRESHOLD is 24 px and scroll sampling interval is 500 ms. Opening restores semantic scroll memory or follows bottom when none. Own input follows tail; resize/history prepend preserves position; manual movement away from floor saves semantic position; arriving within 1 px of floor immediate refollows.",
    "oracle_evidence": [
      ev("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", "289-290", "threshold and sample interval constants"),
      ev("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", "402-415", "restore"),
      ev("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", "441-471", "scroll/follow-end handling"),
      ev("packages/client/ui-chat/src/client/chat/use-chat-scroll.ts", "70-108", "own input/content follow policy")
    ],
    "target_observation": "Prototype shell calls transcript_scroll.scroll_to_bottom only after sending; no semantic restore, resize compensation, history prepend compensation, active turn, or reader sampling exists.",
    "target_evidence": [ev("rust/apps/dsh-gpui/src/main.rs", "100-112", "send scroll_to_bottom")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Test initial open, saved positions, streaming growth, own input, steering, history prepend, resize, process inner scroll, wheel/touch/keyboard ownership, 1px floor arrival, 24/25px near-bottom boundary, and 500ms sample behavior."]
  },
  {
    "id": "command-menu-scroll-height-accessibility",
    "category": "scroll-accessibility",
    "oracle_contract": "Composer command menu is bottom-anchored, capped at 400 px and further clamped below an 84 px top margin. Scrolling viewport owns role=listbox and aria-activedescendant; rows are role=option buttons using mousedown so composer focus is retained. Breadcrumb header is outside listbox; loading uses role=status. Overflow hint is data-overflow-below.",
    "oracle_evidence": [ev("packages/client/ui-input-trigger/src/client/MenuView.tsx", "27-40", "height constants/ids"), ev("packages/client/ui-input-trigger/src/client/MenuView.tsx", "93-149", "surface/listbox/crumb roles"), ev("packages/client/ui-input-trigger/src/client/MenuView.tsx", "161-177", "option mousedown/aria-selected")],
    "target_observation": "No target implementation.",
    "target_evidence": [ev("rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs", "1-3", "placeholder")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["At multiple viewport heights and composer sizes assert max height, overflow hint, keyboard scroll-into-view, focus never leaves composer, and accessible roles/names."]
  },
  {
    "id": "shortcut-reference-search-behavior",
    "category": "shortcut-reference",
    "oracle_contract": "Shortcut reference opens as a modal with search initially focused. Search matches labels, aliases, joined keycap forms, ARIA forms, and Cmd substitution; fixed rows are included and response.stop sorts after other fixed input actions. Core actions sort in a fixed product order before ID ordering. Reset-all is a nested confirmation modal whose Cancel button is autofocused. Search itself has no custom Enter selection behavior in the reference list; editing is row-button driven.",
    "oracle_evidence": [ev("packages/client/ui-shortcuts/src/client/Reference.tsx", "132-155", "focus/open modal"), ev("packages/client/ui-shortcuts/src/client/Reference.tsx", "136-148", "search index and ordering"), ev("packages/client/ui-shortcuts/src/client/Reference.tsx", "215-220", "reset confirmation")],
    "target_observation": "No target implementation.",
    "target_evidence": [ev("rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs", "1-3", "placeholder")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Search by localized label, alias, keycap with/without separators, ARIA Control/Meta spelling and Cmd substitution; inspect grouping/order, empty status, nested modal focus and close behavior."]
  },
  {
    "id": "shortcut-accessibility-exposure",
    "category": "accessibility",
    "oracle_contract": "Effective shortcut labels are reflected in menu rows, tooltips, and shortcut reference. aria-keyshortcuts is present only for single-nonmodifier-key bindings and omitted for two-key chords. macOS keycaps use symbols control ⌃ alt ⌥ shift ⇧ meta ⌘; Windows uses Ctrl/Alt/Shift/Meta separated by plus signs. Physical key names are code-based, not localized character production.",
    "oracle_evidence": [ev("packages/client/shortcuts/src/binding.ts", "585-645", "key names and presentBinding"), ev("packages/client/ui-settings-general/tests/settings-root.client.spec.tsx", "545-550", "aria-keyshortcuts/tooltip expectation")],
    "target_observation": "No configurable shortcut catalog or aria-keyshortcuts equivalent found. GPUI accessibility role/metadata parity is not established in target notes.",
    "target_evidence": [ev("rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs", "1-3", "placeholder"), ev("rust/crates/client/ui-settings-models/src/units/u155c/README.md", "10", "accessibility limitation note")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Inspect effective binding after overrides on both platforms; compare visible keycaps, tooltips, menu labels, reference rows and assistive-technology shortcut exposure."]
  },
  {
    "id": "desktop-native-priority-and-frames",
    "category": "desktop-native",
    "oracle_contract": "Windows/macOS Desktop bindings take priority over local regions and modal controls. Native menu invocation uses live focus/modal context. Webview/iframe input is accepted only when the focused frame element is connected and its verified frame name matches; terminal Ctrl+W/R remain local on nonpriority paths. Recording mode suppresses native accelerators.",
    "oracle_evidence": [ev("packages/client/shortcuts/src/client/native.ts", "527-556", "native menu/main-frame/webview/iframe routing"), ev("packages/client/shortcuts/src/client/registry.ts", "161-164", "desktop priority and terminal Ctrl+W/R exception"), ev("apps/desktop/src/keyboard.ts", "18-57", "desktop shortcut installation/menu close context")],
    "target_observation": "No Rust desktop native shortcut bridge, menu accelerators, iframe/webview routing, recording suppression, or configurable revision checks found. Prototype cmd-q and global bindings are hardcoded.",
    "target_evidence": [ev("rust/apps/dsh-gpui/src/main.rs", "873-915", "hardcoded startup bindings/actions")],
    "parity_status": "missing",
    "factuality": "verified-source-fact",
    "validation_steps": ["Use desktop native menus, main frame, same/cross-origin iframe and webview focus, terminal Ctrl+W/R, stale frame names, shortcut recording, and revoked focus; compare exact command targeting."]
  }
]

STATIC_CHECKS = [
  {"id": "oracle-registry-dispatch", "root": "oracle", "path": "packages/client/shortcuts/src/client/registry.ts", "needle": "if (!gesture.repeat) resolution.run()"},
  {"id": "oracle-composer-enter", "root": "oracle", "path": "packages/client/ui-conversation/src/client/input/editor/keymap.ts", "needle": "handlers.submit(event?.ctrlKey === true || event?.metaKey === true)"},
  {"id": "oracle-menu-arbitrate", "root": "oracle", "path": "packages/client/ui-input-trigger/src/client/controller.ts", "needle": "case 'tabBack'"},
  {"id": "oracle-modal-trap", "root": "oracle", "path": "packages/client/ui-primitives/src/useModalLayer.ts", "needle": "const focusable = 'button:not(:disabled), input:not(:disabled), textarea:not(:disabled), select:not(:disabled), a[href], [tabindex=\"0\"]'"},
  {"id": "oracle-stop-sequence", "root": "oracle", "path": "packages/client/ui-conversation/src/client/stop-sequence.ts", "needle": "first.target.region === target.region"},
  {"id": "oracle-scroll-keys", "root": "oracle", "path": "packages/client/ui-chat/src/client/chat/use-chat-viewport.ts", "needle": "const SCROLL_KEYS = new Set(['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '])"},
  {"id": "target-shortcuts-placeholder", "root": "target", "path": "rust/crates/client/shortcuts/src/units/u144a/mod.rs", "needle": "Replace this placeholder"},
  {"id": "target-ui-shortcuts-placeholder", "root": "target", "path": "rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs", "needle": "Replace this placeholder"},
  {"id": "target-input-trigger-placeholder", "root": "target", "path": "rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs", "needle": "Replace this placeholder"},
  {"id": "target-conversation-placeholder", "root": "target", "path": "rust/crates/client/ui-conversation/src/units/u117a/mod.rs", "needle": "Replace this placeholder"},
  {"id": "target-chat-placeholder", "root": "target", "path": "rust/crates/client/ui-chat/src/units/u115a/mod.rs", "needle": "Replace this placeholder"},
  {"id": "target-shell-hardcoded-keys", "root": "target", "path": "rust/apps/dsh-gpui/src/main.rs", "needle": "KeyBinding::new(\"secondary-b\", ToggleSidebar, None)"},
  {"id": "target-composer-enter", "root": "target", "path": "rust/crates/ui-prelude/src/composer.rs", "needle": "EnterAction::Submit"},
  {"id": "target-navigation-keys", "root": "target", "path": "rust/crates/ui-prelude/src/navigation.rs", "needle": "\"enter\" | \"space\" => Some(Emit(row.activation()))"},
]

def root(name: str) -> Path:
    return ORACLE if name == "oracle" else TARGET

def write_matrix() -> None:
    payload = {
        "lane": "ui-keyboard-shortcut-diff",
        "generated_by": "validate_ui_keyboard_contracts.py --write",
        "scope_note": "No literal product surface named command palette was found in the oracle scan. This matrix treats the composer slash/reference command menu and the searchable shortcut reference as the command-menu/palette-equivalent interaction contracts, and labels that scope decision explicitly.",
        "oracle_root": str(ORACLE),
        "target_root": str(TARGET),
        "rows": MATRIX,
    }
    (OUT / "ui-keyboard-validation-matrix.json").write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n")
    with (OUT / "ui-keyboard-validation-matrix.csv").open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=["id", "category", "parity_status", "factuality", "oracle_contract", "target_observation", "oracle_evidence", "target_evidence", "validation_steps"])
        writer.writeheader()
        for row in MATRIX:
            writer.writerow({
                "id": row["id"],
                "category": row["category"],
                "parity_status": row["parity_status"],
                "factuality": row["factuality"],
                "oracle_contract": row["oracle_contract"],
                "target_observation": row["target_observation"],
                "oracle_evidence": " | ".join(f"{e['path']}:{e['lines']}" for e in row["oracle_evidence"]),
                "target_evidence": " | ".join(f"{e['path']}:{e['lines']}" for e in row["target_evidence"]),
                "validation_steps": " | ".join(row["validation_steps"]),
            })

def validate() -> int:
    failures = []
    for check in STATIC_CHECKS:
        path = root(check["root"]) / check["path"]
        try:
            text = path.read_text()
        except OSError as exc:
            failures.append({"id": check["id"], "error": f"read failed: {exc}"})
            continue
        if check["needle"] not in text:
            failures.append({"id": check["id"], "error": f"needle missing in {check['path']}", "needle": check["needle"]})
    report = {
        "lane": "ui-keyboard-shortcut-diff",
        "kind": "static-source-validation",
        "checks": len(STATIC_CHECKS),
        "failures": failures,
        "status": "pass" if not failures else "fail",
        "note": "Pass means cited static contracts still exist. It is not behavioral parity evidence and no compilation was attempted.",
    }
    (OUT / "ui-keyboard-static-validation-report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if not failures else 1

def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true", help="write JSON/CSV validation matrix")
    parser.add_argument("--validate", action="store_true", help="run static source validation")
    args = parser.parse_args()
    if not args.write and not args.validate:
        parser.error("pass --write and/or --validate")
    if args.write:
        write_matrix()
    if args.validate:
        return validate()
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
