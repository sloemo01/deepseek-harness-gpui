# TS2RUST JSX structure-loss audit

## Result

Status: **fix-committed** in local branch `vm3rem2/ts2rust-jsx-structure-loss`, commit `029ea5105a040e9fc9ba375dc0d0f02e1c8a1e87`. No push, no PR, no cargo build.

The objective result is nuanced: the hardened v2 extractor already represented every counted JSX element, fragment, JSX expression, attribute, spread, and event attribute in the representative corpus. The concrete conversion loss was not simple node absence. It was loss of **position and control structure**: conditional/logical/map expressions were raw TypeScript strings with flat disconnected nested-JSX inventories; independent JSX roots had no source position, owning function chain, or if/return context; inline event-handler callbacks were raw text; and JSX text whitespace was normalized without preserving the raw source text.

## Oracle corpus

Oracle root: `/Users/devin/repos/deepseek-harness`

Representative files:

- `packages/client/ui-chat/src/client/chat/ChatView.tsx`
- `packages/client/ui-chat/src/client/chat/ChatFlow.tsx`
- `packages/client/ui-chat/src/client/chat/MessageItem.tsx`
- `packages/client/ui-settings-models/src/client/ModelsSection.tsx`
- `packages/client/ui-settings-models/src/client/ModelListEditor.tsx`
- `packages/client/ui-settings-account/src/client/DesktopOnboarding.tsx`
- `packages/client/ui-agent-preset/src/client/AgentPresetSection.tsx`
- `packages/client/ui-permission-presets/src/client/PermissionSelect.tsx`

In that corpus the AST scan found 45 conditional expressions, 16 logical `&&`/`||`/`??` expressions containing JSX, 7 direct `.map` expressions containing JSX, and 48 arrow-function JSX expressions. See `probes/representative-audit-before.json`.

## Coverage measurements

Representative oracle, before v2 extraction (`probes/representative-validation-before-control-scan.json`):

- elements: 211/211
- fragments: 5/5
- JSX expressions: 627/627
- empty JSX expressions: 7/7
- attributes: 586/586
- spreads: 18/18
- event attributes: 65/65
- lowered control expressions: **0**
- root metadata coverage: **0/45** (no position/functionChain/controlAncestors fields)

Representative oracle, after v3 extraction (`probes/representative-validation-after.json`):

- elements: 211/211
- fragments: 5/5
- JSX expressions: 627/627
- empty JSX expressions: 7/7
- attributes: 586/586
- spreads: 18/18
- event attributes: 65/65
- lowered control expressions: **176** (`conditional: 72`, `logical: 56`, `parenthesized: 39`, `map: 9`)
- callable expressions: **48**
- root metadata coverage: **45/45**

Focused construct fixture (`probes/jsx-structure-fixture.tsx`):

- before: elements 7/7, fragments 1/1, expressions 11/11, attributes 7/7, spreads 1/1, event attributes 1/1, text nodes 5/5, but rawText **0/5**, controls **0**, callables **0**; validator exit 1 because raw text was lost.
- after: same 100% construct coverage plus rawText **5/5**, controls **6**, callable **1**; validator exit 0.

## Confirmed loss examples

1. `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/ChatView.tsx:237-245`:
   `scroll.initialized && <TurnNavigator ...>`. In v2 `<TurnNavigator>` was only in the expression's flat `jsx` inventory beside raw `BinaryExpression` text. In v3 the expression has `control.type: "logical"`, `operator: "&&"`, `left.text: "scroll.initialized"`, and the right/parenthesized branch contains the `TurnNavigator` tree.
2. `/Users/devin/repos/deepseek-harness/packages/client/ui-settings-models/src/client/ModelsSection.tsx:428-466`:
   `configured.map((row) => { ... const error = ... <p role="alert"> ... })`. In v2 callback parameters, statement order, early returns, and the local error conditional were only raw text/flat JSX. In v3 the map control exposes subject `configured`, param `row`, ordered `VariableStatement`/`IfStatement`/`ReturnStatement` entries, and the local error initializer's own `conditional` control.
3. `/Users/devin/repos/deepseek-harness/packages/client/ui-settings-account/src/client/DesktopOnboarding.tsx:78-101`:
   early-returned `<OnboardingSurface>`. In v2 the root had only tree fields, no owning component or control context. In v3 it carries line/column position, `DesktopOnboarding` in `functionChain`, and `controlAncestors` for `if` branch `then` with condition `state.visible && state.status === 'loading'` followed by `return`.
4. Focused fixture: `Hello <b>world</b>!` previously emitted normalized text `Hello` and `!` with no raw spacing. v3 retains `rawText: "Hello "` and `rawText: "!\n        "` beside normalized convenience text.
5. Focused fixture: an arrow event handler `(event) => { onClick(event) }` now exposes `callable.params`, `bodyKind`, and structured `ExpressionStatement` instead of requiring re-parsing.

Full machine-readable details: `evidence-summary.json`.

## Current Rust production parity evidence

Static comparison confirms hand-authored production restructuring remains outside this tooling fix:

- Oracle: `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/ChatView.tsx:235-328`
- Rust: `/Users/devin/dsh-main-7e08/rust/crates/client/ui-chat/src/units/u115a/view.rs:1772-1914`
- Rust navigator helper: `/Users/devin/dsh-main-7e08/rust/crates/client/ui-chat/src/units/u115a/view.rs:1572-1581`
- Rust models composition admission: `/Users/devin/dsh-main-7e08/rust/apps/dsh-gpui/src/models_settings.rs:1-6`

The Rust chat implementation manually constructs `flow`, `column`, `transcript`, and right-rail chrome in `render_chat`; it does not mechanically preserve the oracle frame order or the explicit `scroll.initialized && <TurnNavigator>` render edge. Under the lane rule this is a production parity defect requiring reconversion by the product/integration owner. This lane intentionally did not edit production implementation units.

## Fix committed

Branch/worktree: `vm3rem2/ts2rust-jsx-structure-loss` at `/Users/devin/dsh2-lane-ts2rust-jsx-structure-loss` from `7e08ea26f59d760bd27f63eba118d3a09d0a669a`.

Commit: `029ea5105a040e9fc9ba375dc0d0f02e1c8a1e87` (`Preserve JSX control structure in ts2rust extraction`).

Files changed:

- `rust/tools/ts2rust-extract.mjs`
  - schema `dsh-ts2rust-ir-v3`
  - structured conditional/logical/parenthesized/map controls
  - structured map-callback parameters and block statements
  - structured inline arrow/function callable parameters and bodies for event handlers/render callbacks
  - root position, enclosing function chain, and control ancestors
  - exact JSX `rawText`
  - semantic SyntaxKind names instead of `First*` aliases
- `rust/tools/ts2rust-skeleton.mjs`
  - emits `dsh-ts2rust-jsxmap-v3` for v3 IR while retaining v2 labeling for old IR
- `rust/tools/TS2RUST.md`
  - documents authoritative control/callable ownership and root metadata
- `rust/tools/test-ts2rust-jsx-structure.mjs`
  - focused regression probe covering fragments, dynamic component tags, spreads, attributes, arrow event handlers, conditional/logical rendering, nested `.map`, block statements, early returns, and raw text

## Validation evidence

All validation was cargo-independent:

```sh
node /Users/devin/dsh2-lane-ts2rust-jsx-structure-loss/rust/tools/test-ts2rust-jsx-structure.mjs \
  --oracle-root /Users/devin/repos/deepseek-harness
# ts2rust JSX structure probe passed
```

```sh
node probes/validate-jsx-v3.mjs /Users/devin/repos/deepseek-harness probes/representative-ir-after.json
# exit 0; all exact coverage booleans true
```

```sh
python3 /Users/devin/dsh2-lane-ts2rust-jsx-structure-loss/rust/tools/ts2rust_bundle.py \
  --assignments probes/assignments-probe.json --lane jsx-structure-probe \
  --repo-root /Users/devin/repos/deepseek-harness \
  --tools-root /Users/devin/dsh2-lane-ts2rust-jsx-structure-loss \
  --out probes/bundle-after
# exit 0; ir dsh-ts2rust-ir-v3, jsxmap dsh-ts2rust-jsxmap-v3, 13 roots, 69 oracle test files inventoried
```

```sh
node --check rust/tools/ts2rust-extract.mjs
node --check rust/tools/ts2rust-skeleton.mjs
node --check rust/tools/test-ts2rust-jsx-structure.mjs
# passed
```

Repeated fixture extraction was byte-identical (`probes/determinism.log`). `git diff --check` passed before commit. No cargo target directory was created.

## Remaining boundary

The extractor is now substantially more mechanical for JSX render structure, but it does not itself resolve imported component identities, CSS module values, locale strings, assets, or framework-specific GPUI/Leptos composition. Those remain conversion responsibilities. The already-present hand-restructured production UI still needs integration-owner reconversion against the v3 jsxmap; this lane only fixed the extraction oracle.
