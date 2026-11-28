# Settings section-body exact parity evidence

Lane: `vm5-visual5/V5-settings-sections-exact`
Base: validated visual integration `ac284e436625400ce8b23bb55aabce2c98c4cc41`
Oracle: TypeScript/React sources under `/Users/devin/repos/deepseek-harness/packages` (read-only contract); extracts copied into `evidence/oracle-extracts/`.

## Method

1. Read the oracle row/control implementations and their CSS modules:
   - `client/locale/src/client/LanguageRow.tsx` + `LanguageRow.module.css` (select popover)
   - `client/ui-settings-general/src/client/DesktopChannelRow.tsx` + `.module.css` (select popover)
   - `client/ui-theme/src/client/FontSizeRow.tsx` + `.module.css` (font stepper)
   - `client/ui-theme/src/client/FontFamilyRow.tsx` + `.module.css` and `client/ui-primitives/src/Input.module.css` (font editors)
   - `client/ui-theme/src/client/AppearanceRow.tsx` + `.module.css` (appearance cubes)
   - `client/ui-primitives/src/Menu.module.css` + `MenuSurface.module.css` (shared popover contract)
2. Compared every geometry/token/copy/interaction value mechanically against the
   active Rust renderers:
   - `rust/crates/client/locale/src/units/u145a/language_row.rs`
   - `rust/crates/client/ui-theme/src/units/u138b/rows.rs` and `input.rs`
   - `rust/crates/client/ui-settings-general/src/units/u158b/views.rs` (`render_desktop_channel_row`)
3. Reproduced each mismatch as a concrete value pair (oracle vs Rust before),
   then fixed the Rust side. No oracle file was modified; no simplified
   replacement UI was introduced.

## Mismatch reproduction and resolution

### Language row select popover (`language_row.rs`)

| Oracle measurement/behavior | Rust before | Rust after | Status |
|---|---|---|---|
| selector pill `border-radius: var(--dsw-radius-md)` = 12px | `rounded(px(8.0))` | `rounded(radius::MD)` (12) | fixed |
| selector chevron inherits `color: label-primary` (no override in oracle) | `alias_label_secondary` | `alias_label_primary` | fixed |
| menu surface `border-radius: var(--dsw-radius-lg)` = 16px (`MenuSurface.module.css .surface`) | `rounded(px(16.0))` hardcoded | `radius::LG` token | fixed (tokenized) |
| menu surface fill `--dsw-menu-surface-fill` + backdrop blur | `alias_bg_layer_3` | `menu_surface_fill` palette entry (light `rgba(252,253,254,.7)`, dark `rgba(48,49,54,.64)`, exact transcription in `palette.rs:168/409`) | fixed |
| menu `box-shadow: var(--dsw-elevation-prominent)` with `--dsw-elevation-stroke-color: var(--dsw-alias-border-l1)` (`Menu.module.css:18-20`) | `elevation_panel(alias_border_l2)` | `elevation_prominent(alias_border_l1)` | fixed |
| menu min-width `min(144px, 100vw-24px)`, padding `4px` | min 144 / p 4 | unchanged | already exact |
| menu offset `top: calc(100% + 4px)` below 36px anchor = 40px, `align="end"` → right-aligned | top 40 right 0 | unchanged | already exact |
| item `gap: 6px` (`Menu.module.css .item`) | `gap(px(16.0))` + `justify_between` | `gap(px(6.0))`, label `flex_1` | fixed |
| item `min-height: 34px; padding: 6px 8px` | fixed `h(34)` + `px(8)` only | `min_h(34) py(6) px(8)` | fixed |
| item `border-radius: var(--dsw-radius-md)` = 12 | `rounded(px(12.0))` | `radius::MD` token | fixed (tokenized) |
| item font `13px/20px` primary | 13/20 primary | unchanged | already exact |
| selected marker: trailing `IconCheckOutlineRegular` at **14x14**, `color: label-primary`, rendered **only when selected** (no reserved column) | 16px `check-outline` in `label_secondary`, always-reserved `w(16)` column | 14px `check-outline` in `label_primary`, conditional child only | fixed |
| selection fill transparent; hover/focus fill `interactive-bg-hover` | hover fill only | unchanged | already exact |

### Desktop channel row select popover (`views.rs::render_desktop_channel_row`)

| Oracle measurement/behavior | Rust before | Rust after | Status |
|---|---|---|---|
| selector pill radius `--dsw-radius-md` = 12, h36, px14, gap12 | all exact (`radius::MD`) | unchanged | already exact |
| selector `:hover` fill `interactive-bg-hover` | missing | added hover fill | fixed |
| chevron/loading icon: oracle default artwork size **16** (`IconChevronDownOutlineRegular`/`IconLoadingOutlineRegular` with no size prop) | 13px | 16px | fixed |
| popover top offset `anchor(bottom) + 4px` = 40px for a 36px anchor | `top(px(36.0))` | `top(px(40.0))` | fixed |
| popover min-width `min(144px, …)` | 140px | 144px | fixed |
| popover radius `--dsw-radius-lg` = 16 | `radius::MD` (12) | `radius::LG` (16) | fixed |
| popover fill `--dsw-menu-surface-fill`, no border, elevation prominent stroke l1 | `alias_bg_layer_2` + `border_1` + `elevation_soft` | `menu_surface_fill`, no border, `elevation_prominent(l1)` | fixed |
| popover padding `4px` on all sides | `py(4)` only | `p(4)` | fixed |
| item min-height `--dsh-menu-row-height: 34px`, padding `6px 8px`, radius `--dsw-radius-md` = 12 | fixed h30, px10, no radius | `min_h(34) py(6) px(8) rounded(MD)` | fixed |
| item font `13px/20px` | inherited 14px | explicit 13/20 | fixed |
| selected item: trailing 14px check in `label-primary`; text stays `label-primary` | brand-colored text, no check | trailing check, primary text | fixed |
| `aria-busy`/disabled semantics: busy or unavailable disables selection | preserved (`busy \|\| state.is_none()` gates the click) | unchanged | preserved |
| error copy `desktop.channel.readError`/`desktop.channel.error` keys and interpolation-free copy | same keys | unchanged | already exact |

Deliberate native-only deviation kept from prior lanes and re-confirmed here:
when the shell is disconnected (`state.is_none()`), the selector keeps the
oracle pill geometry but is dimmed `opacity(0.55)`; the oracle web row only
uses the `disabled` attribute. This preserves the native
Ready-vs-disconnected affordance the lane contract requires; the click/hover
behavior matches the oracle exactly in both states.

### Font-size stepper (`rows.rs::FontSettingsGroup::size_row`)

| Oracle measurement/behavior (`FontSizeRow.module.css`) | Rust before | Rust after | Status |
|---|---|---|---|
| pill `min-width: 72px; height: 36px; border-radius: var(--dsw-radius-md)` = 12, `background: bg-module-platform` | `rounded(px(8.0))` | `radius::MD` (12) | fixed |
| pill content `justify-content: center` — value stays pill-centered | `justify_between` with `px(12)`, value left-aligned | centered, no horizontal padding | fixed |
| value `min-width: 18px; text-align: center; font-variant-numeric: tabular-nums; 14px/22px` | plain 14px text, no tabular figures, no min-width/line-height | `min_w(18) text_center` + `FontFeatures tnum` on the text family + 14/22 | fixed |
| arrow column: `position: absolute; right: 8px`, vertical centering, `gap: 2px` | in-flow column at the pill's right edge | `absolute right(8) top(5)` (centers the 26px column in the 36px pill), `gap(2)` | fixed |
| arrows hidden `opacity: 0` until `.stepper:hover` / `:focus-within`; `@media (hover: none)` always visible | always visible | `group`/`group_hover` opacity reveal per role (`font-stepper-{role}`) — desktop targets always report hover capability, matching the oracle's `hover: hover` branch | fixed |
| arrow chips `width: 17px; height: 12px; border-radius: var(--dsw-radius-xs)` = 4, fill `color-mix(layer-1 75%, transparent)`, hover fill full `layer-1` | no chips (bare icons) | 17x12 chips, radius XS, layer-1 at alpha 0.75, hover full layer-1 | fixed |
| arrow icons `size 9` chevrons | 9px chevrons | unchanged | already exact |
| enabled arrow color `label-primary`; disabled `label-caption`, no pointer | opacity 0.35 dimming | caption color when disabled, primary when enabled | fixed |
| unit label `14px/22px label-secondary` after the pill, control gap 8 | 14px no line-height | added `line_height(22)` | fixed |
| row `gap 8, padding 16px 0, border-bottom 0.5px l2`; rowText `gap 4px, padding-right 48px` | exact (desc uses `mt(4)`, equivalent box) | unchanged | already exact |
| stepper write clamps to `FONT_SIZE_SPECS[role]` min/max and follows the persisted setting, never the click echo | `adjust()` clamps and writes through `ThemeRuntime`; render reads the runtime snapshot | unchanged | already exact |

### Font-settings disclosure (`rows.rs` expander)

| Oracle measurement/behavior | Rust before | Rust after | Status |
|---|---|---|---|
| expander button `24x24`, `border-radius: var(--dsw-radius-xs)` = 4, transparent, hover `interactive-bg-hover` | 28x28, `rounded(px(8.0))` | 24x24, `radius::XS` | fixed |
| expander glyph: one `IconChevronDownOutlineRegular` size 12, color `label-tertiary`, rotated 180° while open (`[aria-expanded='true'] svg { transform: rotate(180deg) }`) | icon swapped up/down, 12px, `label-secondary` | same chevron-down asset rotated via `Transformation::rotate(π)` when open, `label-tertiary` | fixed |
| region order: family text, family code, size code, family terminal, size terminal (`FontSettingsGroup.tsx:44-52`) | same order | unchanged | already exact |
| region starts collapsed on every mount | `open: false` initial | unchanged | already exact |

### Appearance row (`rows.rs::AppearanceRow`)

| Oracle measurement/behavior (`AppearanceRow.module.css`) | Rust before | Rust after | Status |
|---|---|---|---|
| group column `gap: 8px` | `gap(px(12.0))` | `gap(px(8.0))` | fixed |
| cube row `gap: 8px; flex-wrap: wrap` | `gap(px(12.0))`, no wrap | `gap(8)` + `flex_wrap()` | fixed |
| cube `flex: 1 1 180px`, content-driven height, `padding: 20px 32px` | fixed `w(183) h(84)` | `flex_1 flex_basis(180)`, padding-driven height | fixed |
| cube border `0.5px solid var(--dsw-alias-border-l4)` | `border(px(1.0))` `alias_border_l2` | `border(0.5)` `alias_border_l4` | fixed |
| cube `border-radius: var(--dsw-radius-xl)` = 20 | `rounded(px(20.0))` hardcoded | `radius::XL` token | fixed (tokenized) |
| selected cube: `background: bg-module-platform` + `border-color: border-selected` | bg `interactive-bg-hover` | bg `bg-module-platform` | fixed |
| hover (non-selected only): `background: interactive-bg-hover`, no border change | hover changed border to selected on all cubes | hover fill only, and only when not selected | fixed |
| cube icons `IconLight/Dark/FollowsystemOutlineMedium` at artwork default **16px**, color inherited = `label-primary` | `.medium() size 20` `label-secondary` | `.medium() size 16` `label-primary` | fixed |
| cube label `14px/22px label-primary`, icon-over-label `gap 4` | exact | unchanged | already exact |

### Font-family editors (`rows.rs::family_row`, `input.rs`)

| Oracle measurement/behavior (`Input.module.css`, `FontFamilyRow.module.css`) | Rust before | Rust after | Status |
|---|---|---|---|
| field `flex: 0 1 240px; min-width: 0` | fixed `w(220)` | `flex_basis(240) min_w_0` | fixed |
| input wrap `height: 32px; padding: 0 8px` | `h(36) px(10)` | `h(32) px(8)` | fixed |
| input border `0.5px solid border-l4`, `border-radius: --dsw-radius-md` = 12, `background: bg-layer-1` | exact in `input.rs` | unchanged | already exact |
| double chrome: row wrapper painted a second 36px/8px-radius/module-platform shell around the input | wrapper chrome present | wrapper removed; input paints the only chrome; read-only disconnected state mirrors the identical chrome | fixed |
| input font `14px/22px label-primary`, placeholder `label-tertiary` | exact | unchanged | already exact |
| commit on blur/Enter, IME composition never commits, `maxLength` 200, spellcheck/autocomplete off | `commit_family` on `Enter`/`Blur`, composition guard in `input.rs`, 200 cap | unchanged | already exact |
| empty field restores the built-in stack; field resets when the persisted list changes (`key={value}`) | `normalize_font_family` + `sync_inputs` revision tracking | unchanged | already exact |

## Responsive narrow behavior

The oracle gates narrow compaction on `@media (max-width: 767px)` **and**
`html:not([data-windows-titlebar]):not([data-platform='darwin'])` — the same
platform split the shell already implements (`uses_compact_panel`,
`views.rs:658`, tests at `views.rs:1199-1204`: 767 compact, 768 wide,
macOS/Windows always wide). Row-level narrow effects in the oracle:

- `.rowText` gutter shrinks `padding-right: 48px → 16px` (LanguageRow, FontSizeRow, DesktopChannelRow)
- appearance cubes switch to `flex: 1 1 0; padding: 12px 6px`
- family rows stack vertically (`.stacked`)
- family field flex-basis becomes `auto`

Rust status: the shell-level compact geometry is exact (prior lane evidence in
`ts2rust/V4-settings-sections-exact`'s predecessor `V4-settings-ack-mutation/evidence/settings-shell-static-parity.md`).
Row-level narrow compaction is **not yet wired** into the row entities — the
rows render the wide geometry at every panel width. This is a remaining gap,
recorded here rather than papered over; wiring requires threading the shell's
compact signal into the `Entity` rows (`set_compact` beside `set_writable`)
plus the `pr 48→16`, cube padding, and stacking branches.

### Live shell language selector (`apps/dsh-gpui/src/main.rs`)

Mismatch reproduction: the active desktop shell does **not** mount the locale
crate's `LanguageRow` entity — the General section body in `main.rs:11507-11600`
renders its own inline copy of the selector and popover, and that copy carried
the same pre-fix deviations (secondary chevron, `layer-3` fill,
`elevation_panel(l2)` shadow, `gap 16`/`justify_between` rows, fixed `h34`
without vertical padding, missing `20px` item line-height, 16px secondary
check inside an always-reserved `w(16)` column). The same oracle-exact fixes
were applied to the live inline implementation: chevron `label-primary`,
`menu_surface_fill` + `elevation_prominent(l1)` + `radius::LG` surface,
`gap 6`, `min_h(34) py(6) px(8)`, `radius::MD` rows, `13/20` text, trailing
14px `label-primary` check rendered only when selected.

### Desktop update indicator and badge (`views.rs`)

| Oracle measurement/behavior (`DesktopUpdateIndicator.module.css`, `.tsx`) | Rust before | Rust after | Status |
|---|---|---|---|
| color is `--dsw-alias-brand-primary-new-colorprimary-new-color` (blue) for text, border, fill and icons in **every** phase | `alias_brand_primary` (neutral black/white!) for icons/text, error red in error phases | `alias_brand_primary_new_colorprimary_new_color` everywhere; error never recolors | fixed |
| error glyph: 6px round dot in `currentColor` (`.errorDot`) | `warning-outline` icon in error red | 6px dot in brand blue | fixed |
| height `28px`, padding `0 8px` | `py(3) px(6)` (≈22px tall) | `h(28) px(8)` | fixed |
| border `1px` brand at 20% alpha | no border | brand at 20% alpha | fixed |
| fill brand at 8% alpha | `alias_interactive_bg_hover` (neutral) | brand at 8% alpha | fixed |
| radius `--dsw-radius-sm` = 8 | `radius::PILL` | `radius::SM` | fixed |
| font `12px/18px`, weight 500, nowrap | `12/16` normal weight, truncated to `max_w(128)` | `12/18` `FontWeight::MEDIUM`, nowrap, no max-width truncation | fixed |
| icon cell `14x14` grid-centered; download/loading icons size 14 | bare 12px icons | 14x14 centered cell, 14px glyphs | fixed |
| column-gap `4px` | 4px | unchanged | already exact |
| downloading label `.progress` uses tabular figures | plain | `tnum` font feature applied while downloading | fixed |
| badge dot: brand blue in every phase, `right/top 2px`, `6x6` | error red in failure phases | brand blue always | fixed |
| spinner rotation animation (`spin 1s linear infinite`) | static loading glyph | unchanged — gpui glyph animation is a documented approximation | gap (documented) |
| click affordance: `aria-disabled` phases keep default cursor, downloading stays clickable | same phase logic (`disabled`/`cursor_default`) | unchanged | already exact |

### Current version row (`views.rs::render_current_version_row`)

| Oracle measurement/behavior (`CurrentVersionRow.module.css`) | Rust before | Rust after | Status |
|---|---|---|---|
| `padding: 16px 0` | `py(14)` | `py(16)` | fixed |
| no border-bottom (the row never owns a separator) | `border_b(0.5) l2` | removed | fixed |
| `14px/22px label-primary`, `general.currentVersion` interpolation | exact | unchanged | already exact |

### Host release-change prompt — documented remaining gap

`render_host_release_prompt` (`views.rs:528+`) is structurally simpler than
the oracle `HostReleasePrompt.module.css`: the oracle lays transitions out on
a `max-content / minmax / 56px / minmax` grid with 1px connectors that carry
arrowheads (solid success-green when done, dashed tertiary when pending),
code-font release strings, `overflow-wrap: anywhere`, and a
`width: min(480px, 100%)` dialog. The Rust version uses per-row flex lines
with plain 28px connector bars, no arrowheads, no dashed/solid state styling,
no code font, and a fixed 460px dialog. recorded as a remaining exactness gap;
the copy keys and reload/later action wiring are already exact.

## Interaction/state semantics re-verified (unchanged)

- Selection follows the persisted preference/snapshot, never the click echo —
  language row, appearance cubes, and steppers all re-render from runtime
  snapshots (`sync()` paths in `main.rs:4549-4550`, `4844-4848`).
- `normalize_font_family` applied on commit; inputs re-sync when the persisted
  list changes (revision-tracked `sync_inputs`).
- Stepper writes clamp to `FONT_SIZE_SPECS` per role and are disabled at the
  bounds and while read-only.
- Channel mutation keeps optimistic `pending` presentation and toast outcomes
  in `desktop_channel_source.rs` (prior lane); this change only touched
  popover/selector presentation.
- No CSP/wasm/transcript/memory-related code was touched.

## Validation

- `cargo check -p dsh-client-locale` — clean
- `cargo check -p dsh-client-ui-theme` — clean, no warnings
- `cargo check -p dsh-client-ui-settings-general` — clean
- `cargo test -p dsh-client-ui-theme -p dsh-client-locale` — 30 passed, 0 failed
- `cargo fmt --check` on touched crates — clean
