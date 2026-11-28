# UI font/icon extraction oracle

Lane: `ui-font-icon-extraction`. This directory contains read-only extraction and validation output for the native Rust/GPUI rewrite. No production implementation, manifest, ownership file, TypeScript source, or Rust source was edited.

## How to regenerate and validate

```sh
python3 extract_ui_font_icon_oracle.py
python3 validate_tables.py
```

The extraction script reads only:

- TypeScript oracle: `/Users/devin/repos/deepseek-harness`
- GPUI checkout for comparison: `/Users/devin/repos/deepseek-harness-gpui`

Validation is not a compile or build. Latest local result:

```text
product glyphs: 106; target rows: 106; exact mismatches: 0
svg assets: 92; css font declarations: 1220
table validation passed
```

## Machine-readable artifacts

- `font-system.json` — exact font-family stacks, user settings/ranges, Montserrat faces and hashes, KaTeX faces and hashes, typography token expressions and default px evaluation.
- `font-usage-css.json` — 1,220 exact production CSS font declarations with file, line, selector, property, and value. This is an occurrence table, not a cascade resolver.
- `product-icons.json` — 106 product glyphs, exact Regular and Medium SVG strings, default sizes/aspect ratios, symbol ids, paint analysis, source lines, and sprite/replacement contract.
- `product-icon-component-exports.json` — 210 exported React icon component mappings to glyph and weight, including the AppsAdd compact variant special case.
- `code-file-icons.json` — all 48 full-color code-file icon inner-SVG payloads plus exact basename/prefix/suffix/extension classification tables.
- `inline-svg-inventory.json` — 65 production inline `<svg>` JSX blocks outside the central icon table, preserving exact JSX and deriving color/gradient/mask/foreignObject flags.
- `svg-asset-inventory.json` — 92 repository SVG files with exact path, byte size, SHA-256, root geometry, paint features, category, and a clearly labelled GPUI-relevance inference.
- `gpui-target-comparison.json` — read-only comparison of the oracle extraction with the current GPUI checkout.
- `extract_ui_font_icon_oracle.py` — self-contained regenerator.
- `validate_tables.py` — self-contained consistency validator.

## Verified font facts

### Family stacks and user overrides

Source: `packages/client/ui-theme/src/styles/base.css` lines 6-13 and 26-34.

Text built-in order, exactly:

1. `-apple-system`
2. `BlinkMacSystemFont`
3. `Segoe UI`
4. `PingFang SC`
5. `Hiragino Sans GB`
6. `Microsoft YaHei`
7. `Helvetica Neue`
8. `Helvetica`
9. `Arial`
10. `sans-serif`

Code built-in order, exactly:

1. `SF Mono`
2. `JetBrains Mono`
3. `Fira Code`
4. `Consolas`
5. `Liberation Mono`
6. `Menlo`
7. `Courier`
8. `PingFang SC`
9. `Microsoft YaHei`

`base.css` lines 3-5 explicitly says the code stack omits a bare `monospace` tail because Windows CJK otherwise falls back to SimSun. Brand text is `Montserrat` followed by the text stack (`base.css` line 10).

Terminal is separate. Source: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx` lines 184-189. Exact terminal fallback:

1. `ui-monospace`
2. `SFMono-Regular`
3. `Menlo`
4. `Consolas`
5. `monospace`

For all three roles, a normalized user list is prepended when set; empty means the built-in stack. The role fields and body variables are in `packages/client/ui-theme/src/theme-settings.ts` lines 52-89; normalization and generic-family quoting rules are lines 149-169.

### Sizes and typography

Exact integer settings (`theme-settings.ts` lines 52-69):

| role | field | CSS variable | min | max | default |
|---|---|---:|---:|---:|---:|
| text/content | `fontSize` | `--dsh-content-font-size` | 10 | 22 | 14 |
| code | `codeFontSize` | `--dsh-code-font-size` | 10 | 16 | 11 |
| terminal | `terminalFontSize` | `--dsh-terminal-font-size` | 10 | 20 | 13 |

`font-system.json` contains all 30 typography tokens from `packages/client/ui-theme/src/styles/gradient-shadow-text.css` lines 56-275. Important default evaluations at content 14/code 11:

- markdown H1/H2/H3: 21/30, 19/28, 18/26 px size/line-height, all weight 700
- markdown H4/base: 14/24; weights 600 and 400 respectively
- markdown strong: weight 600; italic variants use `font-style: italic`
- markdown table: 13/22 weight 400; table head weight 500
- markdown small: fixed 12/20
- inline code: default 12/19; code block: default 11/19; small code block: default 11/16
- fixed UI scale tokens: 24/32 weight 600; 20/28 weight 500; 16/28 weight 500; 16/24 weights 400/500; 14/22 weights 400/500; 13/20 weights 400/500; 12/18 weights 400/500; 11/14 weights 400/500

Direct production CSS `font-weight` declarations use values `300`, `400`, `500`, `510`, `600`, `650`, and `inherit` (see `font-usage-css.json`). Shorthand `font:` declarations are preserved as raw shorthand rows in the same file. `design-platform.css` lines 1-3 documents that Figma weight 510 normally renders as 500 because non-variable webfonts snap intermediate weights unpredictably; actual source occurrences of 510 and 650 are nevertheless preserved exactly.

### Embedded font files

Montserrat faces are declared in `packages/client/ui-theme/src/styles/brand-font.css` lines 2-24, all `font-style: normal`, `font-display: swap`, WOFF2:

| weight | file | SHA-256 |
|---:|---|---|
| 300 | `packages/client/ui-theme/src/styles/montserrat-light.woff2` | `da25f1327eb1dcc70c193897b5d7e00d31821d9518c0a49e073ff50d97a3f10a` |
| 400 | `packages/client/ui-theme/src/styles/montserrat-regular.woff2` | `0f4a15e29a9535af580a64db967929a8d6b202fad9a467be390619a591d2c4c5` |
| 500 | `packages/client/ui-theme/src/styles/montserrat-medium.woff2` | `8a81ca6f05cb6831d5487e4b287ce5a625a718c39226b736f155900adc394166` |

The license is `packages/client/ui-theme/src/styles/Montserrat-OFL.txt`.

Markdown imports `katex/dist/katex.min.css` at `packages/client/ui-primitives/src/markdown/MarkdownText.tsx` line 25. `packages/client/ui-primitives/package.json` line 34 uses `katex ^0.18.7`. `apps/web/katex-fonts.ts` lines 11-33 rewrites every KaTeX `@font-face` to keep WOFF2 URLs only and fails the build when one is absent. The extraction found 20 KaTeX families; exact names, weights, styles, file names, sizes, and hashes are in `font-system.json`.

## Verified icon facts

### Product icon sprite set

Source: `packages/client/ui-primitives/src/icons/artwork.ts` lines 8-22 and 140-161.

- 106 glyph keys; each has `regular` and `medium` output, so 212 sprite symbols.
- Regular stroke width is exactly `1` (`ICON_REGULAR_STROKE`, line 9).
- Medium stroke width is exactly `1.3` (`ICON_MEDIUM_STROKE`, line 12).
- Default rendered height distribution: 86 glyphs at 16 px, 16 at 14 px, 2 at 20 px, 1 at 12 px, 1 at 10 px.
- Only `tree-corner` has explicit non-square aspect metadata `[8, 10]`; its default height is 10 and default rendered width is `10 * 8 / 10 = 8`.
- Only `archive-off-outline` and `microphone-outline` use different geometry per weight rather than one shared template with a substituted stroke width.
- Paint analysis of Regular SVGs: 77 primarily stroked, 21 mixed fill+stroke, 8 primarily fill-only. Exact per-glyph classification is derived metadata in `product-icons.json`; the exact SVG strings are authoritative.

Rendering contract (`packages/client/ui-primitives/src/icons/index.tsx` lines 17-24):

- `size` is the rendered height in CSS px.
- width is `size * aspectWidth / aspectHeight`; absent aspect means square `[1, 1]`.
- the element is `<svg ... data-icon=... aria-hidden="true"><use href="#dsw-icon-..."/></svg>`.
- color rides `currentColor` where the glyph uses it.

Sprite contract (`packages/client/ui-theme/src/client/icon-sprite.ts` lines 13-21 and 31-57):

- one hidden document sprite contains one `<symbol id="dsw-icon-<glyph>-<weight>">` per output.
- conversion copies root attributes except `width`, `height`, `xmlns`, `class`, and `aria-hidden`; it moves all child nodes into the symbol.
- theme replacements are full SVG document strings keyed by the exact symbol id.

Theme replacement validation (`packages/client/ui-theme/src/client/index.ts` lines 515-543) requires:

- an SVG-namespace `<svg>` root,
- a `viewBox`,
- no `<style>` or `<script>`,
- every element id starts with `<symbol-id>-` so ids cannot collide across symbols.

### Code-file and other inline artwork

`code-file-icons.json` verifies 48 declared code file types and 48 artwork entries with no missing or extra keys. `CodeFileIcon` (`packages/client/ui-primitives/src/CodeFileIcon.tsx` lines 12-28) renders a square `viewBox="0 0 20 20"`, default size 20, and injects full-color inner markup. `__DSH_CODE_ICON_INSTANCE__` is replaced per React instance so gradients/clip paths do not collide.

`inline-svg-inventory.json` captures exact raw JSX for 65 production inline SVG occurrences. Notable GPUI-relevant cases:

- `packages/client/ui-primitives/src/plugin-artwork.tsx` lines 16-110: five fixed-palette 36×36 plugin glyphs. `PluginArtworkSearch` uses `<foreignObject>` plus CSS conic-gradient (lines 63-84), so a native SVG-only GPUI pipeline cannot reproduce it without a substitute raster/paint implementation.
- `packages/client/ui-primitives/src/FileTypeIcon.tsx` lines 150-285: 28×28 traditional file/folder glyphs use `currentColor` plus `--dsw-static-neutral-00` or `--dsw-static-neutral-400`; code types delegate to the 20×20 full-color set.
- `packages/client/ui-primitives/src/FishLogo.tsx`: fish logo is fill `currentColor`, viewBox ratio 23.16×17.04, and `size` means width there rather than height.
- `packages/client/ui-primitives/src/icons/shared-artwork.tsx` lines 13-71 duplicates/adapts several product glyph geometries for weighted composite icons.

### SVG files

`svg-asset-inventory.json` contains 92 SVG files. Categories are counts of inventory rows, not all necessarily runtime GPUI assets:

- 46 documentation/template artwork
- 31 plugin/package metadata icons
- 6 client runtime assets
- 3 desktop shell assets
- 2 desktop renderer assets
- 2 web shell assets
- 2 website assets

The 13 rows classified as `core_candidate` by inference are the six onboarding SVGs under `packages/client/ui-settings-account/src/client/assets/`, the two web favicons, three desktop app icons, `apps/desktop/renderer/assets/welcome-brand.svg`, and `apps/desktop/renderer/update-close.svg`. This classification is an inference; exact file facts and hashes are verified.

## Current GPUI checkout comparison

Verified by `gpui-target-comparison.json` and `validate_tables.py`:

- `rust/crates/ui-prelude/src/generated/icons.rs` currently has 106 `IconArtwork` rows.
- Every glyph, default size, aspect, exact Regular SVG, and exact Medium SVG matches the oracle extraction byte-for-byte as strings.
- The three Montserrat files in the GPUI checkout match the oracle byte-for-byte.
- `rust/crates/ui-prelude/src/theme.rs` lines 268-292 already records text/code family stacks and `Montserrat`; lines 306-323 choose platform starting families; lines 326-343 choose the first installed family and fall back to text when Montserrat is absent.

Narrow gap evidence, not a whole-implementation conclusion: the `Typography` struct shown in `rust/crates/ui-prelude/src/theme.rs` lines 296-323 has text/brand/code families and content/code sizes only. A read-only grep over `rust/crates` found no `terminal` font-family/font-size implementation corresponding to oracle `terminalFontFamily` and `terminalFontSize` defaults. Ownership of any implementation change belongs to the implementation lanes, not this support lane.

## Platform fallback interpretation (inference)

Verified browser behavior is ordered CSS font-family fallback. The oracle does not hard-code one family per operating system for text/code; it relies on availability order, with CJK families embedded in the stack. A GPUI equivalent should therefore preserve the complete ordered candidate list and per-glyph/script fallback rather than hard-code only `.SystemUIFont`, Segoe UI, or Helvetica. This is an inference from CSS semantics, not a literal oracle requirement.

Likewise, `ui-monospace`, `sans-serif`, and `monospace` are CSS generic keywords. GPUI needs explicit native mappings for those keywords. The exact mapping is not specified by the TypeScript oracle and must be treated as a platform-integration decision.

## Limitations

- `font-usage-css.json` is a line-oriented production CSS inventory. It preserves exact declarations but does not resolve cascade, inheritance, media queries, or multi-line shorthand parsing.
- `inline-svg-inventory.json` preserves raw JSX exactly; dynamic JSX expressions are not evaluated.
- Raster image assets (PNG/WebP) are outside this font/icon/SVG extraction except where the target comparison mentions already embedded assets.
- The `gpui_relevance_inference` field in `svg-asset-inventory.json` is explicitly inference. All hashes, dimensions, and feature flags are verified file facts.
