# UI theme token diff

Validation lane: `ui-theme-token-diff`. This directory is support/harness output only; no production implementation files were edited.

## Bottom line

**Numeric color-token parity is exact at the generated-palette level.** Independently resolving the TypeScript oracle CSS and comparing it with the Rust/GPUI generated `Palette` constants produced:

| Rust palette | Oracle selector context | CSS-defined tokens compared | Matches | Mismatches | Missing in Rust | Extra Rust-only token slots |
|---|---:|---:|---:|---:|---:|---:|
| `LIGHT` | `body` | 228 | 228 | 0 | 0 | 9 |
| `DARK` | `body[data-ds-dark-theme]` | 228 | 228 | 0 | 0 | 9 |
| `DARWIN_LIGHT` | `html[data-platform='darwin'] body` | 237 | 237 | 0 | 0 | 0 |
| `DARWIN_DARK` | `html[data-platform='darwin'] body[data-ds-dark-theme]` | 237 | 237 | 0 | 0 | 0 |

The largest per-channel delta among matches is `4.901960785e-7`, caused by the Rust generator printing normalized channels to six decimal places; there is no semantic color mismatch. The nine extra non-Darwin Rust slots are Darwin-only sidebar glass/wash/tint tokens represented as transparent black when the CSS does not declare them.

This is **not** full visual parity yet. The current Rust shell has verified composition and runtime gaps: the macOS sidebar wash gradient uses two stops instead of the oracle's four-stop form, the non-Darwin sidebar separator uses `border-l1` instead of `border-l3`, the Darwin center separator and reduced-transparency fallback are absent, and the `client/ui-theme` crate remains placeholder-only.

## Artifacts

- `theme-token-diff.json` — exhaustive machine-readable token extraction and comparison, including source declaration text, CSS line, Rust line, RGBA channels, status, and delta for every token/palette.
- `theme-token-diff.csv` — the same comparison in row form for spreadsheet/diff inspection.
- `semantic-implementation-diff.json` — verified semantic/composition parity notes outside the raw numeric token comparison.
- `validate_theme_tokens.py` — self-contained read-only extractor/validator used to generate the JSON and CSV.

Run validation again with:

```sh
python3 validate_theme_tokens.py
```

The script exits nonzero if any CSS-defined token is missing in Rust, fails to resolve, or numerically mismatches. It does not compile or mutate either checkout.

## Inputs and identity

Oracle:

- `/Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/styles/design-platform.css`, lines 4-511.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/boot-theme.ts`, lines 15-24.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-layout/src/client/theme-presenter.ts`, lines 81-108.

Rust/GPUI implementation:

- `/Users/devin/repos/deepseek-harness-gpui/rust/crates/ui-prelude/src/generated/tokens.rs`, especially `LIGHT` at lines 732-970, `DARK` at 973-1211, `DARWIN_LIGHT` at 1214-1452, and `DARWIN_DARK` at 1455-1693.
- `/Users/devin/repos/deepseek-harness-gpui/rust/crates/ui-prelude/src/theme.rs`, lines 10-149.
- `/Users/devin/repos/deepseek-harness-gpui/rust/crates/ui-prelude/tools/gen_assets.py`, lines 102-153.

The oracle copy inside the GPUI checkout is byte-identical to the original TypeScript oracle checkout. SHA-256 for both `design-platform.css` files is:

`3234f318769ea5065013793d58d98b235948486789d69ea16e850bd3713babcc`

## Token inventory and light/dark movement

The generated Rust `Palette` exposes 237 token slots in each palette:

- 82 `--dsw-static-*` tokens.
- 132 `--dsw-alias-*` tokens.
- 22 `--dsw-specific-*` tokens.
- 1 `--dsw-menu-surface-fill` token.

For non-Darwin CSS, 228 tokens are defined. The remaining 9 are only defined under the Darwin selectors: sidebar glass collapsed fill/hover, glass fill/hover, tint, wash top/bottom, and wash top/bottom clear.

Among the 228 non-Darwin CSS-defined tokens, 119 resolved values change from light to dark:

- 1 of 82 static tokens changes: `--dsw-static-neutral-bluish-60` is `rgb(245, 246, 247)` in light at `design-platform.css:68` but `rgb(249, 250, 251)` in dark at line 154.
- 105 of 132 alias tokens change; 27 aliases are shared across both schemes.
- 12 of the 13 non-Darwin specific tokens change; `--dsw-specific-file-upload-track` intentionally remains black 8% in both schemes (`design-platform.css:310-311` and 462).
- `--dsw-menu-surface-fill` changes.

Important semantic anchors:

| Token | Light | Dark |
|---|---|---|
| `--dsw-alias-bg-base` | `#ffffff` | `#151517` |
| `--dsw-alias-bg-layer-1` | `#ffffff` | `#232324` |
| `--dsw-alias-bg-layer-2` | `#ffffff` | `#2c2c2e` |
| `--dsw-alias-bg-layer-3` | `#ffffff` | `#353638` |
| `--dsw-alias-label-primary` | `#0f1115` | `#f9fafb` |
| `--dsw-alias-label-secondary` | `#61666b` | `#cfd3d6` |
| `--dsw-alias-label-tertiary` | `#81858c` | `#adb2b8` |
| `--dsw-alias-brand-primary` | `#0f1115` | `#f9fafb` |
| `--dsw-alias-state-business-primary` | `#4176e6` | `#7aaaff` |
| `--dsw-alias-state-error-primary` | `#ec1313` | `#f25a5a` |
| `--dsw-alias-state-success-primary` | `#22c55e` | `#22c55e` |
| `--dsw-alias-state-warn-primary` | `#f59e0b` | `#f59e0b` |
| `--dsw-specific-sidebar-fill` | `#f9fafb` | `#1b1b1c` |

The boot/pre-paint canvas uses the same endpoints: `#fff` light and `#151517` dark in `boot-theme.ts:15-24`. `ThemePresenter` then publishes `color-scheme`, toggles `body[data-ds-dark-theme]`, applies active token overrides, and mirrors the computed body background into `meta[name="theme-color"]` (`theme-presenter.ts:81-108`).

## Alpha/channel behavior

The independent validator resolves legacy comma `rgb()/rgba()`, modern space/slash syntax, hex colors, named `white`/`black`/`transparent`, `var()` chains, and two-item `color-mix(in srgb, ...)` with premultiplied channels. That premultiplied behavior is essential: mixing an opaque color with `transparent` reduces alpha while preserving the color channels.

Counts of CSS-defined tokens with alpha below 1:

- Light non-Darwin: 35.
- Dark non-Darwin: 36.
- Darwin light: 44.
- Darwin dark: 45.

Representative exact source-to-resolved behavior:

| Token | Scheme | CSS source | Resolved behavior |
|---|---|---|---|
| `--dsw-alias-bg-document-selection` | both | `color-mix(... blue-500 40%, transparent)` at lines 179/331 | blue channels unchanged, alpha 0.40 |
| `--dsw-alias-card-tile-fill` | light | neutral white 50% with transparent at line 222 | white, alpha 0.50 |
| `--dsw-alias-card-tile-fill` | dark | neutral white 5% with transparent at line 374 | white, alpha 0.05 |
| `--dsw-alias-label-deep-diving` | light | deepseek-500 70% + blue-950 at line 251 | opaque sRGB interpolation |
| `--dsw-alias-label-deep-diving` | dark | deepseek-450 55% + neutral-bluish-400 at line 403 | opaque sRGB interpolation |
| `--dsw-alias-label-shimmer` | light | black 30% + transparent at line 261 | black, alpha 0.30 |
| `--dsw-alias-label-shimmer` | dark | white 45% + transparent at line 413 | white, alpha 0.45 |
| `--dsw-alias-tooltip-key-bg` | both | tooltip bg + `white 18%` at lines 303/457 | omitted first percentage resolves as 82% |

Border inversion is a channel inversion, not merely an alpha change: light borders use black at alphas 0.04/0.10/0.12/0.16 for l1-l4 (`design-platform.css:195-199`), while dark borders use white at 0.06/0.12/0.16/0.20 (`design-platform.css:347-351`). The generated Rust values match these exactly.

## Vibrancy and background composition

Darwin-only tokens in the oracle (`design-platform.css:477-511`) resolve as follows:

| Token | Darwin light | Darwin dark |
|---|---|---|
| `--dsw-specific-sidebar-glass-collapsed-fill` | transparent | white alpha 0.15 |
| `--dsw-specific-sidebar-glass-collapsed-hover` | `rgba(38,49,72,0.06)` | white alpha 0.20 |
| `--dsw-specific-sidebar-glass-fill` | white alpha 0.55 | white alpha 0.15 |
| `--dsw-specific-sidebar-glass-hover` | white alpha 0.30 | white alpha 0.20 |
| `--dsw-specific-sidebar-tint` | nested source expression at line 496; normalized RGB `(0.96152941, 0.96921569, 0.98301961)`, alpha 0.40 | `#1b1b1c` channels with alpha 0.50 |
| `--dsw-specific-sidebar-wash-top` | `rgba(122,155,240,0.10)` | `rgba(122,155,240,0.08)` |
| `--dsw-specific-sidebar-wash-bottom` | `rgba(143,137,184,0.09)` | `rgba(143,137,184,0.07)` |
| `--dsw-specific-sidebar-wash-top-clear` | same RGB as top, alpha 0 | same RGB as top, alpha 0 |
| `--dsw-specific-sidebar-wash-bottom-clear` | same RGB as bottom, alpha 0 | same RGB as bottom, alpha 0 |
| `--dsw-specific-menu` | `rgba(248,249,250,0.94)` | `rgba(48,49,54,0.94)` |

Verified native composition facts:

1. The oracle makes the whole frame transparent on Darwin (`AppFrame.module.css:85-92`), paints center and right columns opaque with `alias-bg-base` (`:149-161`), and keeps the sidebar translucent.
2. The oracle sidebar background is a four-stop gradient layered over tint: wash top at 0%, top-clear at 35%, bottom-clear at 68%, wash bottom at 100% (`AppFrame.module.css:123-137`).
3. The oracle replaces that treatment with a 90%-opaque sidebar fill under `prefers-reduced-transparency` (`AppFrame.module.css:140-147`).
4. Rust selects Darwin palettes through `Theme::palette_for` (`theme.rs:121-128`), makes the window clear color transparent over vibrancy (`theme.rs:204-211`), requests a blurred window (`window.rs:26-30`), and patches the visual-effect material to `Sidebar` (`apps/dsh-gpui/src/main.rs:789-819`).
5. Rust currently draws only a two-stop gradient from `specific_sidebar_wash_top` at 0.0 to `specific_sidebar_wash_bottom` at 1.0 (`main.rs:285-291`). It does not use the generated `*_clear` tokens in that gradient and has no observed reduced-transparency fallback.

## Semantic implementation diff

These are verified current-tree facts, separated from the numeric palette result:

1. **Runtime crate gap.** `rust/crates/client/ui-theme` is placeholder-only: `src/lib.rs:1-7` just exports `units`, and `u138a/u138b/u138c` each say to replace the placeholder (`mod.rs:1-3`). The active native implementation is in `ui-prelude`.
2. **Dynamic themes and token overrides are absent.** TypeScript supports registered theme definitions (`client/index.ts:72-83`, registration at 344-370), stacked `overrideTokens` layers (372-397), and per-scheme composition (418-432). Rust `Theme` only chooses one of four fixed palettes (`theme.rs:95-149`).
3. **Settings persistence is absent.** TypeScript persists preference plus text/code/terminal font sizes and families (`theme-settings.ts:5-21`, `57-69`, `138-147`). Rust exposes `ThemePreference` and `set_preference` (`theme.rs:30-56`, `141-144`), but no production caller/settings wiring was found in `rust/crates` or `rust/apps`.
4. **System appearance tracking is present.** TypeScript listens to `prefers-color-scheme` (`client/index.ts:202-218`); Rust observes GPUI window appearance (`apps/dsh-gpui/src/main.rs:57-60`) after initializing from the current appearance (`main.rs:871-872`).
5. **Separator mismatch.** The oracle non-Darwin sidebar separator is `0.5px` in `--dsw-alias-border-l3` (`AppFrame.module.css:59-66`); Rust uses `alias_border_l1` at the same width (`main.rs:295-297`).
6. **Darwin separator missing.** The oracle puts a `0.5px` left border in `border-l3` on the opaque center column (`AppFrame.module.css:149-152`). Rust's conversation container chain paints `alias_bg_base` but has no border call (`main.rs:681-690`).
7. **Focus ring partially matches.** Color and width match: business-primary and 2px (`focus.css:2-13`; `theme.rs:151-155`, `194-202`; `metrics.rs:53`). However, CSS keeps pointer-modality rings on editable/read-write controls (`focus.css:15-21`), while Rust suppresses all rings when modality is not keyboard (`components.rs:45-68`).
8. **Elevation recipes match when given the same stroke.** The stroke and soft/panel/prominent shadow parameters in `gradient-shadow-text.css:31-40` exactly match `theme.rs:167-192` and `214-237`. Rust requires each caller to pass the stroke color rather than implementing the CSS default/rebinding custom-property mechanism.
9. **Scrollbar colors and width match; rendering mechanism differs.** Rust maps L1/L2 normal/hover pairs correctly (`theme.rs:156-165`) and uses 5px (`metrics.rs:57-59`), but draws a custom overlay thumb (`components.rs:122-184`) rather than the oracle's native Firefox/WebKit CSS paths (`scrollbar.css:60-112`).
10. **Menu color tokens match, backdrop filtering is missing.** `--dsw-specific-menu` correctly becomes 94% opaque on Darwin, but the oracle's `blur(40px) saturate(150%)` backdrop filter (`gradient-shadow-text.css:17-20`, consumed by `MenuSurface.module.css:26-27`) has no observed Rust equivalent.

`semantic-implementation-diff.json` records these items with exact evidence paths and line ranges.

## Fact/inference boundary

Verified facts above come from direct file reads or the reproducible validator. The only inferences are:

- The placeholder state of `crates/client/ui-theme` means several runtime gaps are expected migration incompleteness rather than necessarily final product decisions.
- Numeric palette equality does not by itself imply visual equality; composition, consumers, dynamic overrides, accessibility media behavior, and backdrop filtering determine the rendered result.

No production implementation files, manifests, ownership files, TypeScript sources, or git state were modified.
