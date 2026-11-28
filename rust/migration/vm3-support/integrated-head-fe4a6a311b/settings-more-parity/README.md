# Settings / More / General parity audit — integrated head `fe4a6a311b`

Audit commit: `fe4a6a311b4462f759e848d44f13435995e67ab2`

## Method

This was a read-only static audit. No production implementation files were edited, no branch was changed, and no `cargo check`, `cargo build`, or `cargo test` was run. Evidence came from direct source inspection of:

- Rust production wiring, centered on `rust/apps/dsh-gpui/src/main.rs`
- Migrated Rust units under `rust/crates/client/*`
- TypeScript oracle registrations and implementations under `packages/client/*`
- Oracle CSS geometry, keyboard shortcut registrations, slot definitions, locale dictionaries, tests, and package documentation
- The checkout's unmodified TS2RUST tools: `rust/tools/ts2rust-extract.mjs` and `rust/tools/ts2rust-skeleton.mjs`

Supporting evidence files:

- `structured-output.json` — machine-readable defects and remediation scopes
- `oracle-inventory.json` — oracle sections, General rows, settings shell surfaces, and More surfaces
- `localization-comparison.json` — exact TypeScript-vs-Rust locale key/value comparison
- `line-evidence.csv` — flattened defect evidence index
- `ts2rust/settings-oracle.ir.json` and `ts2rust/skeleton/` — generated conversion-comparison artifacts
- `compare-locales.mjs` — repeatable artifact-local locale comparator

## Executive result

The integrated Rust GPUI shell is not Settings/More/General feature parity. The most important structural finding is that closer migrated units often exist in `rust/crates/client/*` (`ui-settings-general` u158b, `ui-sidebar` u168b, `ui-entry-customization` u139c, `ui-settings-account` u152b/u152c, and `ui-theme` u138b) but are not production-reachable from `rust/apps/dsh-gpui/src/main.rs`. Production instead wires the older `u158a` shell approximation, custom hard-coded rows, and local click handlers.

Defect counts:

| Severity | Count |
|---|---:|
| Critical | 3 |
| High | 12 |
| Medium | 6 |
| Low | 1 |
| **Total** | **22** |

Critical defects:

1. `SMP-001` — selecting General can panic because production asks for nonexistent locale key `version.label` through panicking `copy()`.
2. `SMP-002` — account More launcher/menu/sign-in/sign-out/real Account settings are absent.
3. `SMP-003` — ordered settings onboarding is never mounted in production.

High-impact gaps include hard-coded/placeholder sections, missing Models and Remote Connection settings, incorrect Plugins navigation, missing theme/font/chat/conversation/shortcut/permission controls, non-persistent toggles, unwired desktop update/channel/release prompts, misleading connection state, obsolete modal chrome, and non-parity sidebar panel More menu.

## Localization comparison

Exact extraction and comparison of dictionaries found:

- `settings`: no missing or extra keys and no value mismatches across zh/en/ja/es/fr/de/ru/pt
- `sidebar`: no missing or extra keys and no value mismatches
- `account` including onboarding copy: no missing or extra keys and no value mismatches
- `theme`: French is missing exactly:
  - `fontSize.code.description`
  - `fontFamily.text.description`
  - `fontFamily.code.description`

This is recorded as `SMP-022`. Localization catalog breadth alone is therefore not the primary parity problem; production key selection, wiring, interpolation, and user-visible surfaces are.

## Highest-priority findings

### `SMP-001`: General page panic path

`rust/apps/dsh-gpui/src/main.rs:3281` passes `version.label` to `settings_shell::copy`. `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:45-47` implements `copy()` with `.expect("owned settings shell copy")`. `version.label` is not in the 65-key catalog at `rust/crates/client/ui-settings-general/src/units/u158a/locales.rs:5-70`. The obsolete fallback renderer also references invalid `developerTools.label` and `desktopChannel.label` keys at `u158a/mod.rs:489,566,587`. The oracle uses `general.currentVersion` in `packages/client/ui-settings-general/src/client/CurrentVersionRow.tsx:10-13`.

### `SMP-002`: account More launcher absent

The oracle registers `AccountMenu` into `settings.launcher` at `packages/client/ui-settings-account/src/client/index.ts:315-317`; its menu and dialogs are implemented at `packages/client/ui-settings-account/src/client/AccountMenu.tsx:59-87`. Production always renders a plain Settings trigger at `rust/apps/dsh-gpui/src/main.rs:2433-2442`, while `Account` is only a static placeholder at lines 3298-3310. The account balance/profile/sign-in/sign-out surface is absent.

### `SMP-003`: onboarding stage absent

The oracle projects and mounts `settings.onboarding` in `packages/client/ui-settings-general/src/client/SettingsRoot.tsx:144-168`, with model onboarding registrations at `packages/client/ui-settings-models/src/client/index.ts:154-166`. Rust contains dormant composition data/state but no production onboarding references in `rust/apps/dsh-gpui`.

### `SMP-004`: hard-coded shell sections

The oracle dynamically projects `settings.section` contributions in `packages/client/ui-settings-general/src/client/index.ts:137-208`. Production hard-codes rows at `rust/apps/dsh-gpui/src/main.rs:2994-3024` and routes every non-General body to a placeholder at lines 3295-3449. This also makes Plugins order wrong (`30` in Rust versus `15` in the oracle) and omits Remote Connection.

### `SMP-008` through `SMP-013`: General rows absent or incorrect

Production General has only language, appearance, developer tools, static permission text, unconditional session-log text/toggle, and version (`rust/apps/dsh-gpui/src/main.rs:3099-3292`). The oracle inventory contains 14 ordered feature rows; see `oracle-inventory.json`. Particularly important differences:

- Language and appearance are cycling buttons in Rust, not menu/choice controls (`main.rs:2971-2991,3144-3178`).
- Font size/family/code/terminal settings are entirely absent despite the oracle `FontSettingsGroup`.
- Transcript view, link opening, Enter behavior, performance/usage, shortcuts, and Action Cards are absent.
- Permission is static text rather than a host-backed selector plus full-access risk confirmation.
- Production developer-tools/session-log click handlers mutate local booleans only and do not persist (`main.rs:3216-3219,3269-3272`).

### `SMP-014` through `SMP-016`: state surfaces are not connected

Desktop update/channel gestures are empty at `rust/apps/dsh-gpui/src/main.rs:948-952`; release prompt actions are also empty. The connection indicator is derived from settings-describe failure rather than the real connection state (`main.rs:739-767,953-956`). Closer u158b controller/source implementations exist but are orphaned.

### `SMP-017` and `SMP-018`: shell interaction gaps

Production imports `u158a` and calls `render_settings_modal` at `rust/apps/dsh-gpui/src/main.rs:43-46,4138-4155`. `u158a` lacks the oracle's modal-layer, focus, aria, responsive/narrow, and independent scrolling behavior. The closer `u158b` renderer is unreferenced. The shortcut handler always opens Settings (`main.rs:961-965`) and never implements the oracle's press-inside-settings close/top-modal behavior (`packages/client/ui-settings-general/src/client/index.ts:214-231`).

### `SMP-020`: sidebar More menu mismatch

The oracle More menu is a portal/menu composition at `packages/client/ui-sidebar/src/client/SidebarRoot.tsx:120-138`; oracle entry content filters to unpinned panels and offers pin/browse/create actions at `packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx:38-69`. Rust renders all panels in a custom inline menu and toggles pin state both ways at `rust/apps/dsh-gpui/src/main.rs:2357-2427`, with no browse/create plugin rows.

## Remediation lanes

The machine-readable scopes are in `structured-output.json`. Recommended lanes:

1. **RSL-01 — Unblock General crash and version row** (`small`): fix invalid keys, correct version metadata/rendering, add static locale-key validation.
2. **RSL-02 — Account More launcher, account settings, and onboarding** (`xlarge`): implement account state/operations, menus/dialogs/notices, links, and ordered onboarding.
3. **RSL-03 — Dynamic settings shell composition and modal chrome** (`large`): replace hard-coded rows/obsolete u158a wiring with section/item composition, ported panel, shortcut semantics, and document action behavior.
4. **RSL-04 — Feature settings sections** (`xlarge`, split by owner): Models, Agent Presets, Plugins navigation, and Remote Connection.
5. **RSL-05 — General preference rows** (`xlarge`, split by owner): locale/theme/font, chat/conversation, shortcuts, toggles, permission, conditional lifetimes, and French copy repair.
6. **RSL-06 — Desktop update, host release, and connection state** (`large`): wire the existing state-machine ports to real native/host state.
7. **RSL-07 — Sidebar panel More menu composition** (`large`): implement slot-driven unpinned/pin/browse/create behavior and correct menu semantics.

## Validation limits

This audit intentionally did not compile or launch the Rust application. Claims about panics are static-control-flow findings from exact source references. Claims about visual pixel parity, actual focus ordering, menu dismissal edge cases, and event delivery require a separate interactive GPUI validation lane after the blocking wiring defects are remediated.
