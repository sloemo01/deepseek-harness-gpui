# UI keyboard / focus / shortcut parity contracts

Lane: `ui-keyboard-shortcut-diff`

This directory is support output only. It does not implement migration units, and it does not modify the TypeScript oracle or the Rust target. Sources were inspected read-only:

- Oracle: `/Users/devin/repos/deepseek-harness`
- Target: `/Users/devin/repos/deepseek-harness-gpui`

## Artifacts

- `shortcut-defaults.json` — normalized machine-readable oracle shortcut defaults by command, runtime, and platform profile.
- `ui-keyboard-validation-matrix.json` — detailed validation matrix with oracle contracts, target observations, source citations, parity status, and behavioral validation steps.
- `ui-keyboard-validation-matrix.csv` — spreadsheet form of the same matrix.
- `validate_ui_keyboard_contracts.py` — self-contained source-scanning harness. `--write` regenerates the matrix; `--validate` checks that cited contract/placeholders still exist.
- `ui-keyboard-static-validation-report.json` — result of the static source scan run during this lane.

Run locally without writing anything:

```sh
python3 validate_ui_keyboard_contracts.py --validate
```

The harness is static validation only. It is not behavioral parity evidence and intentionally performs no compilation.

## Scope note

No literal product surface named “command palette” was found in the scanned oracle. The matrix therefore treats two searchable command surfaces as the palette-equivalent contracts and says so explicitly:

1. composer slash/reference trigger menu (`packages/client/ui-input-trigger`),
2. searchable shortcut reference (`packages/client/ui-shortcuts`).

This is a scoping decision, not a claim that the oracle names either surface a command palette.

## Verified oracle invariants

### Shortcut registry and platform routing

`packages/client/shortcuts/src/client/registry.ts:154-178` is the central dispatch contract. Input already `defaultPrevented` or composing passes. Desktop macOS/Windows has priority routing; otherwise a command must include the active region. Terminal-local Ctrl+W/Ctrl+R is preserved on nonpriority paths. A modal mismatch consumes input and returns `blocked:modal`; a conflicting binding consumes and returns `blocked:conflict`; repeats do not execute commands. `packages/client/shortcuts/src/client/dom.ts:71-100` derives region from `.xterm`, editable elements, or page and modal scope from the top `[aria-modal="true"]` / `[data-menu-popup]` layer.

`packages/client/shortcuts/src/client/native.ts:527-556` and `apps/desktop/src/keyboard.ts:18-57` establish the desktop bridge: native menu input carries live modal/focus context, webview/iframe routing requires a connected element with a verified frame name, and shortcut recording suppresses native accelerators.

Exact defaults are normalized in `shortcut-defaults.json`. Important asymmetric examples:

- New session/search/add workspace: desktop `Primary+N/K/O`; Web macOS/Windows `Primary+Alt+N/K/O`; no Web Linux default.
- Fork: desktop `Primary+Alt+F`; Web `Primary+Shift+F`.
- Archive: desktop `Primary+Shift+A`; Web `Primary+Alt+A`.
- Right sidebar: desktop `Primary+Alt+B`; Web `Primary+Shift+B`.
- Refresh page: desktop `Primary+R`; only Web Windows `Primary+Alt+R` — no Web macOS/Linux refresh default.
- Shortcut reference: `Primary+Slash` on desktop and all Web profiles.
- Font size fixed inputs exist only on desktop: `Primary+Equal`, `Primary+Shift+Equal`, `Primary+Minus`.

`Primary` is Meta on macOS and Control on Windows/Linux. Bindings are physical `KeyboardEvent.code`-based, not character-output based.

### Composer Enter, IME, history, navigation, paste

`packages/client/ui-conversation/src/client/input/editor/keymap.ts:318-340` orders Enter handling: menu arbitration first; Alt, Ctrl+Cmd together, or Shift plus Ctrl/Cmd pass; plain Shift+Enter is a line break; IME candidate Enter neither submits nor inserts through the composer handler; repeat never sends; valid plain Enter submits; exact Ctrl/Cmd Enter submits modified.

`keymap.ts:251-261` gives unmodified Up/Down to the menu first, then prompt recall only with collapsed caret at draft end. `keymap.ts:187-210` gives Apple Home/End visual wrapped-line behavior and quote-edge correction. `keymap.ts:342-358` requires clipboard file/directory extraction before text paste.

### Composer trigger / completion menu

`packages/client/ui-input-trigger/src/core/menu.ts:52-154` owns cyclic highlight positions across ready source groups. `packages/client/ui-input-trigger/src/client/controller.ts:255-312` is the Enter/Tab/Shift+Tab/Escape arbitration contract. `packages/client/ui-input-trigger/src/client/MenuView.tsx:71-177` establishes the accessibility contract: focus remains in the composer, rows use mousedown, the listbox uses `aria-activedescendant`, rows use `role="option"`/`aria-selected`, and keyboard movement scrolls the active row into view with `block:'nearest'`.

### Menus, modal focus, and input modality

`packages/client/ui-primitives/src/Menu.tsx:105-114` documents the shared menu key contract; implementation is at `Menu.tsx:405-501`, with focus return at `Menu.tsx:283-292`. Enter in search activates first enabled menuitem; Tab settles rows or enters menu traversal depending focus; Shift+Tab closes like Escape; arrows/Home/End walk enabled rows cyclically.

`packages/client/ui-primitives/src/useModalLayer.ts:20-95` is the modal stack contract. Only the top modal handles Escape/Tab. Initial focus selects `[data-modal-autofocus]`, then the first enabled control, then the dialog. Escape without modifiers closes once, not on repeat. Tab/Shift+Tab wrap through visible enabled controls. Close restores focus to the invoking or prior control when safe.

`packages/client/ui-primitives/src/input-modality.ts:16-76` and `focus.ts:20-43` define keyboard-vs-pointer focus-ring behavior and `focusWithoutRing` programmatic-focus semantics.

### Workspace activation, stop gesture, and transcript scrolling

`packages/client/ui-workspace/src/client/rows/Rows.tsx:583-588` activates a session row only when the row itself receives unmodified Enter or Space. Descendant controls and modified keys do not activate it.

`packages/client/ui-conversation/src/client/stop-shortcut.ts:28-62` and `stop-sequence.ts:29-53` define double-Escape stop: two independent, unmodified, nonrepeat, noncomposing Escape presses inside the interval must target the same focused session/turn/binding generation/region. The first press never stops.

`packages/client/ui-chat/src/client/chat/use-chat-viewport.ts:73-75,1100-1111` limits keyboard reading ownership to ArrowUp/ArrowDown/PageUp/PageDown/Home/End/Space and ignores composer-origin key events. `use-chat-reading.ts:289-290` records 24 px follow threshold and 500 ms sampling; `use-chat-reading.ts:402-471` and `use-chat-scroll.ts:70-108` define restore, resize/history compensation, own-input follow, and floor refollow behavior.

## Verified target observations and gaps

The target is not merely unvalidated: several core implementation units remain explicit placeholders. Static evidence is encoded in the matrix and currently passes because these placeholders still exist:

- `rust/crates/client/shortcuts/src/units/u144a/mod.rs:1-3` — shortcut registry substrate placeholder.
- `rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:1-3` — shortcut editor/reference placeholder.
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:1-3` — composer trigger menu placeholder.
- `rust/crates/client/ui-conversation/src/units/u117a/mod.rs:1-3` — conversation/stop/composer integration placeholder.
- `rust/crates/client/ui-chat/src/units/u115a/mod.rs:1-3` — transcript placeholder.

The standalone shell is a prototype, not the oracle shortcut system. `rust/apps/dsh-gpui/src/main.rs:873-880` directly binds only `secondary-b`, `secondary-n`, `tab`, `shift-tab`, `escape`, and `cmd-q`. This lane did not establish the exact GPUI meaning of the string `secondary`; do not silently equate it with oracle `Primary` without checking GPUI keymap semantics.

`rust/crates/ui-prelude/src/composer.rs:297-334` has a real `EnterGesture` resolver and `composer_view.rs:86-116` emits submit events. This is partial composer parity. However:

- the standalone shell handles Enter directly at `main.rs:114-133` rather than using `ComposerInput`;
- there is no menu arbitration integration because the trigger menu is missing;
- plain Home/End in `composer_view.rs:161-170` use logical line/document boundaries, while the Apple oracle requires visual wrapped-line behavior;
- paste at `composer_view.rs:203-208` is plain clipboard text only, with no oracle file/directory intake;
- Up/Down at `composer_view.rs:141-156` are caret motions only, with no prompt-history recall.

`rust/crates/ui-prelude/src/navigation.rs:250-276,372-407` implements row keyboard behavior (clamped/wrapped arrows, Home/End, Enter/Space, Escape, Left/Right and repeat suppression). Because the cited TypeScript session-row contract only verifies activation and does not centralize all tree arrows, this target behavior is marked “needs oracle review,” not automatically a regression.

`rust/crates/ui-prelude/src/components.rs:13-71` implements input modality and focus rings, but prototype listeners in `main.rs:729-738` mark every keydown as keyboard modality; the oracle publishes keyboard modality only for navigation keys or relevant-key-plus-focus-transfer. No shared modal trap/restore implementation equivalent to `useModalLayer` was found.

## Highest-priority validation gates

1. Build and verify the configurable shortcut registry before validating individual commands; otherwise every downstream keybinding test is testing prototype shell wiring rather than product behavior.
2. Validate Enter/Tab/Escape/arrow behavior only after trigger-menu arbitration and IME composition guards exist.
3. Prevent prototype global Escape/CloseDrawer behavior from consuming the double-Escape stop contract or modal-owned Escape behavior.
4. Treat focus restoration, input modality, and ARIA exposure as first-class gates rather than visual details.
5. Use physical-code/platform-profile matrices; text-level “Cmd/Ctrl” comparison is insufficient because macOS/Windows/Linux/Desktop/Web defaults differ asymmetrically.

## Verification performed in this lane

- `python3 -m py_compile validate_ui_keyboard_contracts.py` — passed.
- `python3 validate_ui_keyboard_contracts.py --write --validate` — passed, 14 static checks, 0 failures.
- No TypeScript or Rust compilation was run.
