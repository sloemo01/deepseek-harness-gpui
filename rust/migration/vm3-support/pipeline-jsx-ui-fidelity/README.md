# JSX/UI fidelity validation of the TypeScript-to-Rust pipeline

Baseline: rewrite checkout `/Users/devin/repos/deepseek-harness-gpui` at `gpui-rust-rewrite` `4e26708c6b`; TypeScript oracle `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1`.

Verdict: **complete-with-gaps**. The pipeline is deterministic and capture of outer JSX roots is exact in the TSX corpus, but `components.generated.jsxmap` is **not yet a sufficient GPUI render-tree oracle**: almost half of JSX syntax nodes are hidden inside opaque expressions or attributes, control flow is not represented, and two non-TSX files produce false JSX roots.

## Commands used

Full original UI lanes:

```sh
python3 /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust_bundle.py \
  --assignments /Users/devin/repos/deepseek-harness-gpui/rust/migration/lanes.json \
  --lane <lane> \
  --repo-root /Users/devin/repos/deepseek-harness \
  --tools-root /Users/devin/repos/deepseek-harness-gpui \
  --out /tmp/dsh-jsx-ui-fidelity/full-bundles/<lane>
```

TSX-only fidelity corpus (all `.tsx` files from the same three lanes, using temporary filtered assignments `/tmp/dsh-jsx-ui-fidelity/ui-tsx-assignments.json`):

```sh
python3 /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust_bundle.py \
  --assignments /tmp/dsh-jsx-ui-fidelity/ui-tsx-assignments.json \
  --lane <lane> \
  --repo-root /Users/devin/repos/deepseek-harness \
  --tools-root /Users/devin/repos/deepseek-harness-gpui \
  --out /tmp/dsh-jsx-ui-fidelity/bundles/<lane>
```

Validation harness:

```sh
node /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-jsx-ui-fidelity/validate-jsx-fidelity.mjs
```

Fixture probe:

```sh
node /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust-extract.mjs \
  --root /Users/devin/repos/deepseek-harness \
  --out /tmp/dsh-jsx-ui-fidelity/fixture-out/ir.json \
  ../../dsh-vm3-support-output/rust/migration/vm3-support/pipeline-jsx-ui-fidelity/fixtures/jsx-oracle-fixture.tsx \
  ../../dsh-vm3-support-output/rust/migration/vm3-support/pipeline-jsx-ui-fidelity/fixtures/generic-arrow.ts
```

Lanes: `ui-conversation-tools`, `ui-foundation`, `ui-settings-workspace`.

## Headline metrics

### Full original lane runs

| Lane | Files in original lane | JSX roots emitted | TSX files in fidelity corpus | TSX-only JSX roots |
|---|---:|---:|---:|---:|
| `ui-conversation-tools` | 495 | 230 | 76 | 228 |
| `ui-foundation` | 587 | 482 | 146 | 482 |
| `ui-settings-workspace` | 565 | 444 | 177 | 444 |
| **Total** | **1,647** | **1,156** | **399** | **1,154** |

The two extra full-lane roots are false positives in non-TSX files, not real UI roots; see below.

### TSX structural fidelity corpus

Denominator: all 399 `.tsx` files in the three UI lanes, 63,264 lines.

| Metric | Count | Percent |
|---|---:|---:|
| Independent TypeScript AST JSX syntax nodes | 5,834 | 100% |
| Structured element/fragment nodes in IR | 2,961 | **50.75%** |
| Hidden/not structured JSX nodes | **2,873** | **49.25%** |
| Independent outer JSX roots | 1,154 | 100% |
| IR outer JSX roots | 1,154 | **100.00% capture** |
| Missed outer roots | **0** | 0% |
| Extra outer roots in TSX corpus | **0** | 0% |
| `components.generated.jsxmap` blocks parsed by custom splitter | 1,154/1,154 | 100% |
| Invalid JSON blocks under that custom splitter | 0 | 0% |
| Exact duplicate root instances | 73 | 6.33% of roots |
| Exact duplicate root shapes | 30 | — |
| Files with multiple outer roots | 187/399 | 46.87% |
| TSX files with zero JSX roots | 19/399 | 4.76% |

Important qualifier: the concatenated comment-plus-object `.jsxmap` is not itself one valid JSON document. The 1,154/1,154 parse result used a purpose-built splitter in `validate-jsx-fidelity.mjs`; see `rust/tools/ts2rust-skeleton.mjs:111` and `:123-125` for the rendering format.

Independent cross-checks exactly matched the extractor's behavior, confirming the measurement model:

- outer roots: source 1,154 vs IR 1,154;
- visible nonempty child expressions: 1,637 vs IR expression nodes 1,637;
- visible empty child expressions: 61 vs IR empty expression nodes 61;
- visible significant text nodes: 14 vs IR text nodes 14;
- visible spread attributes: 187 vs IR spread props 187;
- visible fragments: 104 vs IR fragments 104;
- independent hidden-node count: 2,873 vs structured-node difference 2,873.

Per-lane structural coverage:

| Lane | TSX files | JSX syntax nodes | IR roots | Structured-node coverage | Hidden nodes |
|---|---:|---:|---:|---:|---:|
| `ui-conversation-tools` | 76 | 863 | 228 | 55.97% | 380 |
| `ui-foundation` | 146 | 2,173 | 482 | 51.96% | 1,044 |
| `ui-settings-workspace` | 177 | 2,798 | 444 | 48.21% | 1,449 |

## Feature comparison

“Visible” below means the feature occurs in JSX that survives as a structured element/fragment in the map. It does **not** mean the semantics are structured: most visible expressions remain raw TypeScript strings.

| Feature | Source count | Visible in structured map | Visible % | Main gap |
|---|---:|---:|---:|---|
| Fragments | 204 | 104 | 50.98% | hidden fragments vanish with expression branches |
| JSX parents with direct JSX children | 1,929 | 1,097 | 56.87% | direct nesting is preserved only for visible JSX |
| JSX nodes with any children | 4,044 | 1,993 | 49.28% | child structure follows hidden-branch loss |
| Nonempty JSX child expressions | 3,239 | 1,637 | 50.54% | all remain opaque expression text |
| Conditional expressions containing JSX | 576 | not structurally represented | 0% branch fidelity | no branch edge/node model |
| Logical `&&`/`||` expressions containing JSX | 665 | not structurally represented | 0% branch fidelity | no branch edge/node model |
| `.map` callbacks returning JSX | 213 | not structurally represented | 0% iteration fidelity | no collection/item/key model |
| Spread attributes | 235 | 187 | 79.57% | ordering is implicit in JSON object keys; spread value is opaque |
| Elements with multiple spreads | 16 | — | — | explicit ordering required |
| Spread followed by later normal attribute | 115 | 88 visible | — | order-critical override semantics at risk |
| Dynamic/property-access tags | 12 | 10 | 83.33% | tag is a string; symbol/import resolution absent |
| Empty JSX expressions/comments | 96 | 61 | 63.54% | even visible entries are `{type:'expression',text:''}` and lose comment payload |
| Significant JSX text nodes | 43 | 14 | 32.56% | text hidden in branches; visible text normalized |
| Visible significant text nodes with whitespace altered | — | 6/14 | 42.86% | exact spacing unavailable |
| Locale-looking `t(...)` expressions in JSX | 2,356 | 1,177 | 49.96% | no key extraction or dictionary link |
| Event-handler attributes | 1,421 | 712 | 50.11% | raw opaque TypeScript callbacks |
| Styling attributes (`className`/`class`/`style`) | 3,400 | 1,730 | 50.88% | no CSS-module/theme-token resolution |
| `className` attributes | 3,301 | 1,670 | 50.59% | same styling risk |
| Icon/asset-ish element nodes (lexical heuristic) | 666 | 300 | 45.05% | no import/asset inventory or GPUI resource mapping |
| Literal asset references in TSX source | 15 | — | — | not resolved as assets |

## Concrete evidence

1. **Nested conditional JSX becomes one opaque expression.** `/Users/devin/repos/deepseek-harness/packages/client/ui-approval/src/client/ApprovalCard.tsx:68-77` contains a `<div>` subject branch, nested `<img>`, `<strong>`, `<ApprovalWarning>`, `<p>` and command `<div>` inside `&&` expressions. In the generated map these are expression text, not structured nodes. This is caused by `rust/tools/ts2rust-extract.mjs:61` and root cutoff at `:69-73`.
2. **JSX inside attribute expressions is also hidden.** `/Users/devin/repos/deepseek-harness/packages/client/remote-connection/src/client/LoginLinkToast.tsx:14-15` embeds `<IconWarningOutlineMedium />` inside a spread object. `/Users/devin/repos/deepseek-harness/packages/client/ui-settings-general/src/client/DesktopChannelRow.tsx:39-45` embeds a whole `<button>` tree in the `anchor` prop.
3. **Whitespace is lossy.** `/Users/devin/repos/deepseek-harness/packages/client/ui-user-questions/src/client/QuestionComposer.tsx:694` has text `/ `; extraction normalizes it to `/` because `rust/tools/ts2rust-extract.mjs:63-64` collapses and trims all JSX text.
4. **Comments are lossy.** Examples include `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/ChatView.tsx:298` and `:302`; visible comment-only JSX expressions become empty expression objects.
5. **Spread ordering is under-specified.** `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/ChatFlow.tsx:55-59` uses normal props before and after conditional spreads. `rust/tools/ts2rust-extract.mjs:43-49` stores props in an object and represents spreads as keys valued `'spread'`.
6. **False non-TSX roots.** `rust/tools/ts2rust-extract.mjs:101` switches to TSX when a `.ts` file merely contains `</` or `/>` in strings. Markup-like truncation strings trigger this in 15 non-TSX files across the full lanes. In two files the generic arrow `async <T>` then becomes a false `<T>` JSX root:
   - `/Users/devin/repos/deepseek-harness/packages/shell/tool-bash-persistent/src/index.ts:405`
   - `/Users/devin/repos/deepseek-harness/packages/shell/tool-pwsh-persistent/src/index.ts:415`
7. **Arrow/function-variable components are omitted from function skeletons.** `rust/tools/ts2rust-skeleton.mjs:99-106` accepts `VariableStatement` in its guard but returns `null` for it. The corpus has 27 top-level function-valued variable declarators; 15 are capitalized JSX components, including `/Users/devin/repos/deepseek-harness/packages/client/ui-attachment/src/DropOverlay.tsx:43` and `:65`.
8. **No regression oracle was found.** `grep -R "ts2rust" /Users/devin/repos/deepseek-harness-gpui/rust/` finds only the three tools and `TS2RUST.md`; no test/spec fixture exists.

## Small fixture result

`fixtures/jsx-oracle-fixture.tsx` covers nested conditionals, fragments, map callbacks, spread ordering, comments, whitespace, locale copy, icons/assets, event handlers, dynamic tags and multiple roots. Current extraction finds both outer roots but structures only 5 of 9 JSX syntax nodes: the conditional `<section>/<img>/<strong>` branch and the mapped `<span>` remain opaque. `fixtures/generic-arrow.ts` should have zero roots but produces one false `<T>` root. Compact observations are in `fixture-observations.json`; no full generated IR or skeleton is included.

## Interpretation by gap type

- **Extractor coverage gaps:** hidden expression/attribute JSX (2,873 nodes), comments, whitespace, spread ordering, zero-root classification, false TSX parsing.
- **Skeleton/rendering gaps:** `.jsxmap` is not a single machine-readable JSON document, lacks schema/provenance/imports, and function-variable components are omitted.
- **Semantic conversion risks:** conditional/logical branches, map iteration, locale keys, event handlers, styling/tokens, dynamic tags, icons/assets.
- **Missing test/oracle evidence:** no keyless `ts2rust` fixtures or invariants exist under `rust/`.

## Artifact index

- `coverage-report.json` — full machine-readable metrics, lane details, cross-checks, examples and gaps.
- `gap-matrix.csv` — row-per-gap validation matrix (`JSX-001` through `JSX-018`).
- `patch-recommendations.md` — proposed pipeline patches with unified diff fragments.
- `validate-jsx-fidelity.mjs` — read-only validation harness used to generate the report.
- `fixtures/jsx-oracle-fixture.tsx` and `fixtures/generic-arrow.ts` — compact regression fixture proposals.
- `fixture-observations.json` — compact fixture observations, not full generated output.
