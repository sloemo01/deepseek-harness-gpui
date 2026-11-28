# V13 native system-prompt/composer exact evidence

## Implemented oracle mapping: system-prompt disclosure

Oracle inputs:

- `packages/client/ui-chat/src/client/chat/SystemPromptRow.tsx`: collapsed local state, `DisclosureRow`, browse leading icon, row click expansion, mount-on-open opaque body, exact initial/update localized titles.
- `packages/client/ui-primitives/src/DisclosureRow.tsx`: whole-row `role=button`, keyboard Enter/Space toggle, `aria-expanded`, leading idle/hover glyph swap, body mounted only while open.
- `packages/client/ui-chat/src/client/chat/ContextInjectionRow.module.css`: open bottom padding 4px, body width/indent 22px, top margin 4px, max height 141px, code-surface background, 11/16 code font, padding 10/16/12/12.
- `packages/client/ui-chat/tests/system-prompt-row.client.spec.tsx`: initially collapsed with no body, click opens raw content, click collapses, update uses `System prompt update`.
- `packages/client/ui-conversation/tests/system-prompt.client.spec.ts`: replacement/anchoring state machine.

Native implementation:

- `rust/crates/client/ui-chat/src/units/u126a/system_prompt.rs` now renders the oracle disclosure rather than the simplified static borderless/body approximation. It uses the localized exact titles, browse/chevron affordance, whole-row click target, focus ring, Enter/Space toggle, mount-on-open body, 22px indent, 141px cap, scrollport, code-family 11/16 text, and open-state 4px bottom padding.
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` now preserves `system-prompt` as a typed row carrying the complete raw multiline prompt and exact update bit instead of flattening the prompt into a static localized Notice. Budget enforcement and resident-byte accounting include the typed payload, so bounded transcript memory remains in force.
- `rust/apps/dsh-gpui/src/main.rs` carries shell-scoped disclosure state keyed by session and transcript-row occurrence across virtualized list unmount/remount. Toggle callbacks update shell state and notify the shell. State is bounded to 128 open-row entries.

`system-prompt-oracle-comparison.txt` contains side-by-side oracle and native source excerpts with line numbers.

## Validation evidence

Commands run with the required shared cache settings where cargo compilation was involved:

```text
CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 cargo check -p dsh-client-ui-chat
CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 cargo check -p dsh-gpui
CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 cargo test -p dsh-client-ui-chat system_prompt --lib
cargo fmt --all --check
```

The system-prompt focused tests pass: typed durable projection, typed native projection, and exact oracle geometry constants.

## Composer scope status

No production composer behavior was changed in this checkpoint. The repository already contains substantial exact-model Rust machinery in `ui-conversation` (`u119b`, `u119c`, `u121a`, `u121b`, `u125a`) and `ui-input-trigger`, but the GPUI shell still renders a manual composer in `rust/apps/dsh-gpui/src/main.rs`. Live slash/typeahead rendering/adjudication, attachment upload admission, composer-block overlays, and full queue-dock integration remain unresolved and are explicitly not claimed here.

## Sidebar bottom-left account launcher correction

Additional user-reported oracle defect: the visible bottom-left sidebar launcher must be the account launcher (`More` while signed out), not a direct `Settings` row. Oracle evidence: `ui-settings-account/src/client/index.ts` registers `AccountMenu` into `settings.launcher`; `AccountMenu.tsx` renders signed-out `IconEllipsisOutlineMedium` plus localized `more`, with Settings/Contact/Sign-in rows inside the menu. The native Rust account launcher already implemented that row/menu, but the shell also mounted the fallback settings trigger beside it. The shell now mounts only the account launcher in the sidebar foot in both wide and rail modes; Settings remains reachable through the account menu and the existing settings shortcut.
