# TS2RUST conversion-quality report — ui-conversation-tools

## Verdict

**complete-with-gaps**. The deterministic pipeline exits successfully and emits records for all 495 pipeline-eligible TypeScript/JavaScript files, but it is not yet a sufficient conversion oracle for this lane: 2 plain TypeScript files are misparsed through the TSX heuristic, 38 assigned CSS modules are silently outside the bundle, generated skeletons collapse cross-package names into duplicate single-file items, and classes/module augmentation/function-valued variables/type semantics are materially under-rendered.

## Inputs and reproducibility

- Rewrite baseline validated: `4e26708c6bbcd74823115e1e50aa333a6556a00e` (required final baseline `4e26708c6b`).
- Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Command run from `/Users/devin/repos/deepseek-harness-gpui`:

  `python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane ui-conversation-tools --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-ui-conversation-tools`
- Result: exit 0; `495` files extracted, `751` interfaces, `0` enums, `392` aliases, `1472` functions, `230` JSX roots.
- A repeat run at the final baseline produced byte-identical `bundle-manifest.json`, skeletons, index, and IR apart from the IR `generatedAt` timestamp. Compact hashes are in `conversion-quality.json`.
- Full generated IR/skeletons were temporary only and are not included here.

## Coverage summary

| Metric | Count | Denominator | Percent |
|---|---:|---:|---:|
| Pipeline-eligible files extracted | 495 | 495 | 100.00% |
| Plain .ts files forced to TSX with parse diagnostics | 2 | 9 | 22.22% |
| All assigned files represented | 495 | 533 | 92.87% |
| Function declarations rendered | 1472 | 1472 | 100.00% |
| Classes rendered | 0 | 182 | 0.00% |
| Function-like variables rendered | 0 | 114 | 0.00% |
| Module declarations rendered | 0 | 78 | 0.00% |

- Lane shape: 56 packages, 66 unit IDs, 533 assigned files, declared lane LOC `94426`.
- All assigned source measured: `94426` lines / `4087835` bytes, exactly matching the declared lane LOC. The 38 excluded CSS modules account for `6313` lines / `170720` bytes.
- Pipeline-eligible source measured: `88113` lines / `3917115` bytes. IR reports `88608` lines, inflated by `495` because every extracted file ends with a trailing newline and `split("\n")` counts a final empty fragment.
- Missing-file extraction failures: `0` of `495` eligible files. No unexpected extracted files. `bundle-manifest.json`, IR `files[]`, and `skeleton-index.json` all contain the same 495 eligible paths. However, `2` plain `.ts` files carry `116` ignored TSX parse diagnostics, so file presence is not proof of correct extraction.
- Excluded assigned files: `38` CSS modules. Example assignment: `packages/client/ui-chat/src/client/chat/ChatView.module.css`; example consumer `packages/client/ui-chat/src/client/chat/ChatView.tsx:25`.
- Extracted structure: `751` interfaces, `392` type aliases, `1472` function declarations, `182` classes, `878` variable statements, `78` module declarations, `176` export declarations, `230` JSX roots.

## Highest-confidence pipeline gaps

1. **critical — tsx-heuristic-misparses-plain-ts-files** (extractor correctness gap): count `2` / denominator `9` (22.22%). 9 plain .ts files are forced into TSX mode merely because output strings contain XML-like markup; 2 of them produce 58 TypeScript parse diagnostics each (116 total) while the extractor still emits apparently successful IR.
2. **critical — single-file-name-collisions** (skeleton/rendering gap): count `180` / denominator `2615` (6.88%). generated skeletons are not compilable Rust even before semantic conversion; duplicate type/function names collide and cross-package identity is lost.
3. **critical — classes-and-lifecycles-not-rendered** (skeleton/rendering gap): count `182` / denominator `182` (100.0%). 182 classes, including lifecycle/disposal and private-field state machines, have no skeleton item at all.
4. **critical — module-augmentation-not-structured-or-rendered** (extractor coverage gap): count `78` / denominator `78` (100.0%). Cordis service/context, event, slot, locale, and conversation-node augmentation maps are invisible as structured IR and absent from skeletons.
5. **high — css-modules-silently-excluded** (pipeline coverage gap): count `38` / denominator `533` (7.13%). 38 assigned CSS module files vanish from bundle-manifest.json/IR with no warning while 51 source files import CSS modules.
6. **high — functionlike-variables-and-components-not-rendered** (skeleton/rendering gap): count `114` / denominator `114` (100.0%). 114 function-like variable initializers, including 57 capitalized React/GPUI component candidates, produce no function skeleton.

Exact severity-ranked evidence is in `unhandled-constructs.json`; semantic risks are in `semantic-conversion-risks.md`.

## Representative conversion defects

- `packages/browser-use/browser-use/src/brand.ts:6` branded alias becomes `/tmp/.../types.generated.rs:6` `pub type BrowserUseProviderName = Branded;`, erasing the brand tag.
- `packages/client/ui-approval/src/client/contract/slots.ts:223` callback `canAnswer: () => boolean` becomes generated line 70 `pub can_answer: Boolean`, both wrong capitalization/type and wrong function semantics.
- `packages/client/ui-approval/src/client/index.ts:32` `Parameters<ApprovalListener>[0]` becomes generated line 85 `pub type ClientApprovalRequest = Parameters;`.
- `packages/fs/fs-local/src/fsio.ts:496` async generator becomes generated line 3930 `pub async fn stream_whole_text(target: LocalTarget, signal: AbortSignal) -> AsyncIterable`, losing streaming semantics and optionality of `signal`.
- Duplicate generated names include `Config` (27 type items), `ResolvedConfig` (11), and `apply` (31 functions), because all 56 packages render into one flat types/functions file.

## Oracle evidence

- Found `397` package-level TypeScript test/spec files across `55` lane packages.
- Snapshot inventory includes `82` web cases and `232` session cases. `oracle-fixture-plan.json` selects compact reusable fixtures without copying large files.
- Missing oracle evidence: none of those tests/snapshots are referenced by `bundle-manifest.json`, IR, or `skeleton-index.json`; the pipeline therefore validates transcription shape but not behavioral parity.

## Artifact guide

- `conversion-quality.json` — aggregate, per-package, and target-scope metrics plus hashes and command evidence.
- `crate-unit-coverage.csv` — one row per assigned package/target scope.
- `unhandled-constructs.json` — severity-ranked extractor/skeleton gaps with exact evidence.
- `semantic-conversion-risks.md` — concrete semantic risk register tied to source paths/lines.
- `oracle-fixture-plan.json` — compact test and snapshot fixture plan.
- `analyze_conversion.py` — reproducible analysis script used to generate these compact artifacts.

## Mandatory product-surface parity

Nehal's parity requirement is treated as non-optional: agent presets, built-in plugins, models/providers, General settings, and Settings/More surfaces are parity obligations, not optional polish.

- Production scope inventory: 56 scopes exist; 0 are missing; 6 are exact placeholder-only scopes and therefore parity defects.
- Curated product surfaces: 9; 8 are missing behavior in their production scope and 1 has production evidence.
- Literal `settings.more` accounting: No assigned oracle file registers a literal `settings.more` slot. The lane-owned More surface found is the conversation view overflow menu; it is audited as `conversation-views-more-menu`.

### Placeholder production scopes (parity defects)

- `dsh-fs-tool-fs-search` / `rust/crates/fs/tool-fs-search/src/units/u110a` — exact placeholder at `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:3`; oracle package `packages/fs/tool-fs-search` has 7 assigned files / declared LOC 1555.
- `dsh-ptc-runtime-ptc-runtime-node` / `rust/crates/ptc-runtime/ptc-runtime-node/src/units/u105a` — exact placeholder at `rust/crates/ptc-runtime/ptc-runtime-node/src/units/u105a/mod.rs:3`; oracle package `packages/ptc-runtime/ptc-runtime-node` has 32 assigned files / declared LOC 4137.
- `dsh-sandbox-sandbox-windows-acl` / `rust/crates/sandbox/sandbox-windows-acl/src/units/u108a` — exact placeholder at `rust/crates/sandbox/sandbox-windows-acl/src/units/u108a/mod.rs:3`; oracle package `packages/sandbox/sandbox-windows-acl` has 12 assigned files / declared LOC 2210.
- `dsh-shell-tool-pwsh` / `rust/crates/shell/tool-pwsh/src/units/u113b` — exact placeholder at `rust/crates/shell/tool-pwsh/src/units/u113b/mod.rs:3`; oracle package `packages/shell/tool-pwsh` has 3 assigned files / declared LOC 946.
- `dsh-ssh-ssh` / `rust/crates/ssh/ssh/src/units/u111b` — exact placeholder at `rust/crates/ssh/ssh/src/units/u111b/mod.rs:3`; oracle package `packages/ssh/ssh` has 8 assigned files / declared LOC 1515.
- `dsh-terminal-terminal-bash` / `rust/crates/terminal/terminal-bash/src/units/u113c` — exact placeholder at `rust/crates/terminal/terminal-bash/src/units/u113c/mod.rs:3`; oracle package `packages/terminal/terminal-bash` has 4 assigned files / declared LOC 1369.

### Required product surfaces

- **general-settings-link-opening** (General setting), owner `dsh-client-ui-chat` / `rust/crates/client/ui-chat/src/units/u115a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-chat/src/client/apply.ts:174`.
- **general-settings-transcript-view** (General setting), owner `dsh-client-ui-chat` / `rust/crates/client/ui-chat/src/units/u115a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-chat/src/client/apply.ts:212`.
- **general-settings-performance-usage** (General setting), owner `dsh-client-ui-chat` / `rust/crates/client/ui-chat/src/units/u115a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-chat/src/client/apply.ts:201`.
- **general-settings-composer-enter** (General setting), owner `dsh-client-ui-conversation` / `rust/crates/client/ui-conversation/src/units/u117a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-conversation/src/client/apply.ts:195`.
- **model-provider-composer-seat** (model/provider setting), owner `dsh-client-ui-conversation` / `rust/crates/client/ui-conversation/src/units/u117a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-conversation/src/client/contract/slots.ts:678`.
- **agent-preset-hero-and-submission** (agent preset), owner `dsh-client-ui-conversation` / `rust/crates/client/ui-conversation/src/units/u117a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-conversation/src/client/apply.ts:356`.
- **conversation-views-more-menu** (Settings/More surface), owner `dsh-client-ui-conversation` / `rust/crates/client/ui-conversation/src/units/u117a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx:27`.
- **built-in-session-source** (built-in plugin/session infrastructure), owner `dsh-client-ui-session` / `rust/crates/client/ui-session/src/units/u123a`: `missing-behavior-in-production-scope`. Oracle evidence starts at `packages/client/ui-session/src/client/index.ts:255`.
- **web-search-built-in-plugin-guidance** (built-in plugin settings guidance), owner `dsh-web-web-search-deepseek` / `rust/crates/web/web-search-deepseek/src/units/u108c`: `present-in-production-scope`. Oracle evidence starts at `packages/web/web-search-deepseek/src/provider.ts:424`.

Machine-readable owner/unit/oracle/production evidence is in `product-surface-parity.json` and mirrored into `conversion-quality.json`.
