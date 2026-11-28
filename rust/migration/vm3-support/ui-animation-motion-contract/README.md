# UI animation/motion oracle contract

Lane: `ui-animation-motion-contract`

This directory is a **support artifact only** for the native Rust/GPUI rewrite. It does not implement production code and does not own any implementation target. It extracts the TypeScript/CSS oracle's observable motion contract into machine-readable inventories and a semantic contract.

## Oracle and reference inputs

- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness`
- Oracle HEAD at extraction: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Scanned oracle root: `/Users/devin/repos/deepseek-harness/packages/client`
- Native reference checkout: `/Users/devin/repos/deepseek-harness-gpui`
- Native reference HEAD when spot-checked: `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`

The ownership report was read first. This lane did not edit any production `src/units` implementation directory, crate manifest, workspace file, migration ownership file, original TypeScript, test, or implementation code. No git mutation or broad cargo check/build was run.

## Artifacts

| Artifact | Format | Purpose |
|---|---:|---|
| `animation-motion-contract.json` | JSON | Semantic migration contract: global tokens, exact component behaviors, reduced-motion exceptions, oracle/native citations, and inferred GPUI requirements. |
| `css-motion-rules.csv` | CSV | Mechanical inventory of 266 `animation*`/`transition*` declarations in oracle CSS. |
| `css-keyframes.json` | JSON | Mechanical inventory of 59 `@keyframes` blocks, including exact step selectors, declarations, files and lines. |
| `css-interaction-state-rules.csv` | CSV | Mechanical inventory of 573 rules whose selectors contain `:hover`, `:active`, `:focus`, `:focus-visible` or `:focus-within`; declarations are embedded as JSON. |
| `running-whale-apng.json` | JSON | Chunk-level timing metadata for `running-whale@2x.png`. |
| `extract_motion_contract.py` | Python | Self-contained scanner used to generate the three CSS inventories. |
| `inspect_running_whale_apng.py` | Python | Self-contained APNG parser used to generate `running-whale-apng.json`. |

## Regeneration and validation

From a copy of this directory:

```sh
python3 extract_motion_contract.py \
  --oracle /Users/devin/repos/deepseek-harness/packages/client \
  --out .

python3 inspect_running_whale_apng.py \
  --asset /Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/assets/running-whale@2x.png \
  --out running-whale-apng.json
```

The scripts use only the Python standard library. During extraction they were syntax-checked with `python3 -m py_compile`; the CSS scanner completed with zero parser warnings. No TypeScript or Rust build was run.

## Scanner scope and caveats

The CSS scanner is deliberately small and transparent:

- It scans `*.css` files under `packages/client` (including CSS modules, whose filenames end in `.module.css`), excluding paths containing `node_modules`.
- It handles the oracle's ordinary flat CSS, nested `@media`/`@supports` contexts, keyframes, pseudo-element selectors and comma-separated selectors.
- It records exact source text; it does not evaluate custom properties or browser cascading.
- It records whether a rule occurs in a `prefers-reduced-motion: reduce` context separately from a `no-preference` context. This distinction matters because many entrance animations are declared only under `no-preference` rather than explicitly reset under `reduce`.
- For comma-separated interaction selectors, a row can contain several selectors. Consumers must split/filter selectors before interpreting state specificity.
- It does not execute JavaScript. Behavioral constants from TS are hand-extracted and directly cited in `animation-motion-contract.json`.

These are extraction facts, not browser emulation. Entries in the semantic contract are marked `verified` only where direct source citations are given. Statements marked `derived-from-verified-css-inventory` are aggregates of those rows. GPUI implementation requirements are explicitly labelled as inference.

## High-confidence extraction results

### Global motion tokens

Verified in `packages/client/ui-theme/src/styles/base.css:14-17`:

- standard duration: `0.2s` / 200 ms
- fast duration: `0.1s` / 100 ms
- slow duration: `0.3s` / 300 ms
- standard easing: `cubic-bezier(0.4, 0, 0.2, 1)`

The native checkout already contains matching constants in `rust/crates/ui-prelude/src/metrics.rs:14-29`.

### Mechanical inventory totals

- 233 CSS files scanned
- 266 motion declarations (`113` animation-property rows, `153` transition-property rows)
- 59 keyframe blocks, 54 distinct keyframe names
- 573 interaction-state rules
- 63 motion declarations inside reduce contexts across 46 files
- 13 motion declarations inside no-preference contexts across 4 files
- zero scanner warnings

### The reduced-motion contract is not global

The oracle uses several distinct strategies:

1. remove movement/animation outright;
2. gate entrance animation behind `prefers-reduced-motion: no-preference` so it never starts;
3. preserve non-spatial fades because they carry state;
4. slow or quantise motion instead of deleting it.

Important verified exceptions:

- composer sending spinner: `800ms linear infinite`; under reduced motion it is slowed to `2400ms`, not removed (`ui-conversation/src/client/skeleton/InputBar.module.css:426-445`);
- toast: slide-in is removed, but the delayed opacity fade is retained (`ui-primitives/src/Toast.module.css:77-102`);
- right-sidebar reveal flash: reduced motion uses `step-end`, producing a steady glow for the same duration according to the local comment (`ui-sidebar-right/src/client/shell/SidebarRight.module.css:219-305`);
- StateDot spinner: both rotation/dash animations are removed and a static arc geometry is substituted (`ui-primitives/src/StateDot.module.css:34-95`);
- several animated surfaces have no same-file reduced-motion override, including session panel slide, boot spinner, terminal cursor blink and parts of attachment progress. These are listed in the semantic JSON and must not be "fixed" silently during migration.

### Streaming and loading contracts

Key verified behaviors in `animation-motion-contract.json` include:

- `TextShimmer`: decorative duplicate text, `1.5s`, `0.3s` delay, `steps(48,end)`, mask fade, removed under reduced motion;
- running chat status: one-second elapsed clock, 28px whale row, 140ms steering-slot entrance, static whale fallback under reduced motion/unsupported mask/forced colors;
- running whale APNG: 28x28 canvas, 60 frames, uniform `0.05s` frame delay, nominal 3s cycle, play count zero/infinite;
- StateDot ongoing spinner: quiet ring plus a synchronized breathing dash arc, both 1.5s;
- composer machine-pending dot and sending spinner;
- skeleton pulse family: 2s opacity pulse, with surface-specific reduced-motion coverage;
- reasoning streaming uses a 48px right-edge mask, not an animated cursor.

### Panel, layout and overlay contracts

Key verified behaviors include:

- chat fold/expand: 70ms fade, 50ms close delay, 110ms geometry close/open, cubic-bezier `(0.4,0,0.2,1)`, RAF synchronisation with scrollport geometry, immediate geometric completion under reduced motion;
- AppFrame tracks: 300ms standard slow token and standard easing; dragging and pure viewport resizing are instant; JS settle fallback is 600ms;
- left sidebar: collapse uses frozen wide-content crossfade/slide; wide content unmounts after 150ms; rail/wide entrance timings are asymmetric;
- right sidebar: docked children slide over 300ms with visibility deliberately delayed while closing and immediate before opening; flash reveals repeat by alternating odd/even keyframe names;
- session panel: 160ms translate/opacity enter/exit, exit is `forwards` and pointer-inert; transcript end reserve uses the same curve while moving;
- modal, menu, toast and tooltip each have separate timings and reduced-motion exceptions; they should not be collapsed into one overlay duration.

### Hover/active/focus contracts

The exhaustive low-level facts are in `css-interaction-state-rules.csv` and `css-motion-rules.csv`. Important semantic facts:

- focus visibility is controlled by input modality, not animation: global focus ring width is 2px; pointer modality suppresses the ring for non-editable focus targets (`ui-theme/src/styles/focus.css:1-21`);
- repeated disclosure rows use 100ms color/chevron transitions, with reduced-motion resets;
- hover marquee speed is exactly `0.03 px/ms` (30 px/s), with an 8px minimum overflow threshold and a 12px edge fade;
- the hero fish swim is hover-capable-pointer only, 1.6s ease-in-out infinite, and exists only inside a no-preference media block.

### Scroll-driven behavior

`QuestionComposer` uses CSS scroll timelines rather than time-based animation for clipping and toggle visibility. A no-scroll-timeline fallback shows the copy in full. Treating this as an ordinary keyframe animation would lose the oracle behavior.

## Native reference observations

These are not a full implementation audit; they are spot checks included to prevent mismatched transcription:

- `rust/crates/ui-prelude/src/metrics.rs` already has the global duration/easing constants.
- `rust/crates/ui-prelude/src/assets.rs` embeds the exact oracle whale PNG bytes.
- `rust/crates/ui-prelude/src/navigation.rs` has a repeated 1500ms rotation. From the cited code alone it does not reproduce the oracle StateDot breathing dash pair or reduced-motion static arc.
- Some feature units already accept reduced-motion inputs. That is compatible with the oracle only if behavior remains component-specific; a single global switch is insufficient.

## Recommended consumption by implementation lanes

1. Start with `animation-motion-contract.json` for semantic behavior and citations.
2. Use the CSV/JSON inventories as the exhaustive low-level checklist.
3. Preserve exact durations/easing before refactoring into shared helpers.
4. Model trigger predicates and reduced-motion exceptions explicitly.
5. Do not interpret absence of a same-file reduced-motion override as permission to remove motion in the rewrite; record and resolve it deliberately with product/design ownership.
