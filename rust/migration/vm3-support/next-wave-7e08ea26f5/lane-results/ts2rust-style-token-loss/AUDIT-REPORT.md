# TS2RUST style/token conversion-loss audit

Baseline under audit: `/Users/devin/dsh-main-7e08` at `7e08ea26f5` (read-only). TypeScript oracle: `/Users/devin/repos/deepseek-harness` (read-only). Fix branch/worktree: `vm3rem2/ts2rust-style-token-loss` at `/Users/devin/dsh2-lane-ts2rust-style-token-loss`.

## Verdict

A concrete conversion-loss defect was confirmed and fixed in the isolated branch.

At baseline, `rust/tools/ts2rust_bundle.py:112` filtered lane inputs to only `.ts`, `.tsx`, `.js`, and `.mjs`:

```py
files = [x for x in files if x and x.endswith(('.ts', '.tsx', '.js', '.mjs'))]
```

The lane assignments already contain 278 unique `.css` files across 7 lanes (`oracle-css-inventory.txt`), and all 278 exist in the oracle. Those files were silently omitted before extraction. The small before-probe assigned 4 inputs including `packages/client/ui-approval/src/client/ApprovalPanel.module.css`; the generated v2 manifest contained only 3 TypeScript files and 0 CSS files. This made exact design tokens, selectors, state rules, spacing, typography, colors, shadows, z-index, overflow, theme variables, and positioning unavailable to any lane that used the generated bundle as its oracle.

## Confirmed downstream production parity defect

The current Rust approval UI is hand-approximated in places where exact oracle CSS exists. This is a parity defect under the lane instruction even though the broad shape resembles the oracle. Examples:

| Oracle | Current Rust | Loss |
| --- | --- | --- |
| `packages/client/ui-approval/src/client/ApprovalPanel.module.css:5` — `padding: 8px calc(var(--dsh-composer-side-clearance) + 16px) 12px` | `rust/crates/client/ui-approval/src/units/u124a/card.rs:392-394` — `.px(px(16.0)).pt(px(8.0)).pb(px(12.0))` | composer clearance token/calc dropped |
| `ApprovalPanel.module.css:11,15` — `max-width: var(--dsh-chat-content-width)`, `box-shadow: var(--dsw-shadow-lv2)` | `card.rs:414` hardcodes `.max_w(px(760.0))`; no shadow call in the card chain | token and shadow lost |
| `ApprovalPanel.module.css:36-37` — `max-height: var(--dsh-composer-text-max-height); overflow-y: auto` | `card.rs:274-275` — `.max_h(px(240.0)).overflow_hidden()` | token sizing and scroll behavior replaced by fixed clipping |
| `ApprovalWarning.tsx:88-94` creates positioned dialog `MenuSurface`; `ApprovalPanel.module.css:76-103` has fixed/anchor/position-try/z-index/overflow behavior; `:65-74` has hover/active `color-mix` states | `card.rs:194-201` reduces this to `.tooltip()`; `card.rs:223-228` hardcodes width/height/padding without anchor/position-try/z-index semantics | manual redesign, not mechanical conversion |
| `ApprovalCard.tsx:69` renders `subject.icon` as an image with width/height 40 | `card.rs:295-299` always draws neutral `puzzle-outline` | oracle visual asset/icon input replaced |

No product implementation files were edited in this lane, per instruction. The pipeline fix supplies the missing mechanical evidence needed for a later product parity correction.

## Implemented fix

Committed tooling changes in the isolated branch:

1. `rust/tools/ts2rust_bundle.py`
   - accepts `.css` lane inputs instead of filtering them out;
   - fails loud for any assigned missing source file;
   - runs style extraction and style/token-map generation for every bundle;
   - emits manifest schema `dsh-ts2rust-bundle-v3` with `stylesheet_file_count`, `styles`, and `styleTokenMap`.
2. `rust/tools/ts2rust-style-extract.py` (new)
   - preserves every assigned stylesheet byte-for-byte as `raw` plus sha256;
   - indexes rules, classes, declarations, custom property values/theme scopes, visual properties, state pseudo-classes, at-rules, CSS functions, and parse diagnostics.
3. `rust/tools/ts2rust-style-map.py` (new)
   - joins CSS-module imports and JSX evidence to extracted styles;
   - records exact `className`, inline `style`, measurement-like attributes, static class references, dynamic lookups such as `css[variant]`, candidate classes, and resolution status.
4. `rust/tools/ts2rust-skeleton.mjs`
   - accepts `--styles` and emits `dsh-ts2rust-skeleton-index-v3` with a deterministic stylesheet inventory;
   - generated README now marks style artifacts mandatory for UI conversion.
5. `rust/tools/test_ts2rust_style_tools.py` (new)
   - cargo-independent regression tests for byte-exact CSS, compound selectors, custom properties, state/media constructs, dynamic class references, inline styles, and measurements.
6. `rust/tools/TS2RUST.md`
   - documents `styles.generated.json` and `style-token-map.generated.json` as mandatory UI conversion inputs and forbids hand-approximating missing visual behavior.

## Coverage matrix summary

The complete machine-readable matrix is `coverage-matrix.json`. Key extraction evidence:

| Surface | Before | After fix |
| --- | ---: | ---: |
| Assigned migration-lane CSS inputs reaching bundle | 0/278 (0%) | 278/278 standalone extraction, byte-exact (100%) |
| `packages/client` CSS files byte-exact | 0 available through TS2RUST | 233/233 byte-exact, 0 parse diagnostics |
| `ui-conversation-tools` lane stylesheets | 0/38 | 38/38, stylesheet extraction ratio 1.0 |
| `ui-foundation` lane stylesheets | 0/108 | 108/108, stylesheet extraction ratio 1.0 |
| Approval probe static class references | stylesheet unavailable | 17/17 resolved (1.0) |
| `ui-conversation-tools` exact `className` attr evidence | raw JSX yes, CSS resolution no | 443/443 exact (1.0), 500/503 static refs resolved; 3 are oracle-missing `css.actions` entries |
| `ui-foundation` exact `className` attr evidence | raw JSX yes, CSS resolution no | 1208/1208 exact (1.0), 1348/1350 static refs resolved; 2 are oracle-missing classes |
| Dynamic class references | raw expression only | 6/6 preserved in `ui-foundation` with exact expression and complete candidate class inventory |

Assigned-lane CSS construct totals after extraction:

- 6,761 rules, 3,927 classes, 804 unique custom property names, 5,873 custom-property references.
- State selectors: hover 442, focus 339, focus-visible 280, active 15, disabled 214.
- At-rules: `@media` 505, `@supports` 6, `@container` 34, `@keyframes` 67, `@position-try` 61, `@property` 11.
- Functions: `var()` 5,873, `calc()` 527, `color-mix()` 134, `anchor()` 77, `clamp()` 18.
- Visual properties: z-index 153, overflow 484 plus overflow-x 45/overflow-y 80, border 538, border-radius 674, box-shadow 106, padding 1094, margin 604, gap 1000, font-size 913, line-height 721, color 1935, background 1236, width 823, height 781.
- Theme probe: `design-platform.css` contributes 474 custom-property declaration occurrences / 237 unique names, including light/dark theme scopes; declarations retain value, selector, line, and at-rule context.

Residual static-resolution misses are oracle anomalies, not hidden extraction loss: `css.actions` in `packages/client/ui-chat/src/client/chat/MessageItem.tsx`, `css.expandIcon` in `packages/client/ui-primitives/src/JsonTree.tsx`, and `css.chevron` in `packages/client/ui-tool/src/client/tool/components/QuestionToolRow.tsx` have no corresponding class in their oracle stylesheets. The map reports them explicitly.

## Validation evidence

Cargo was not used. Commands and outputs are in this artifact directory:

- `unit-test-command.txt` — `python3 rust/tools/test_ts2rust_style_tools.py`, 2 tests passed.
- `pycompile-command.txt` — Python syntax compilation passed.
- `node-check-command.txt` — `node --check rust/tools/ts2rust-skeleton.mjs` passed.
- `probe-before-command.txt` and `probe-before/` — baseline probe, CSS omitted.
- `probe-after-command.txt` and `probe-after/` — fixed approval probe, 1/1 stylesheet, 17/17 static refs resolved.
- `theme-probe-after-command.txt` and `theme-probe-after/` — theme/dynamic-class probe, 5/5 stylesheets, 3/3 static refs, 3 dynamic refs.
- `lane-probe-after-command.txt` and `lane-probe-after/` — full `ui-conversation-tools` lane bundle.
- `ui-foundation-probe-after-command.txt` and `ui-foundation-probe-after/` — full `ui-foundation` lane bundle.
- `all-assigned-css-extract-command.txt` and `all-assigned-css-styles.generated.json` — 278/278 assigned lane CSS byte-exact, 0 parse diagnostics.
- `all-client-css-extract-command.txt` and `all-client-css-styles.generated.json` — 233/233 client CSS byte-exact, 0 parse diagnostics.
- `missing-css-command.txt` — missing assigned CSS now fails loud with exit 1.
- `validation-summary.json` — machine-readable post-commit validation summary.
- `oracle-missing-class-evidence.txt` — grep evidence for the residual oracle-missing class names.

## Remaining conversion risk

The pipeline now preserves and indexes the required inputs; it does not automatically implement GPUI rendering semantics. CSS anchor positioning, scrollbars, shadows, media/container queries, keyboard focus behavior, and theme tokens still require deliberate Rust/GPUI conversion or a compatibility layer. The difference is that conversion lanes now receive byte-exact machine-readable evidence instead of being forced into hand approximation.
