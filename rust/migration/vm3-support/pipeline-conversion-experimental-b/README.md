# TS2RUST conversion-quality report — lane `experimental-b`

## Verdict

**Status: complete-with-gaps.** The deterministic pipeline runs end-to-end at rewrite baseline `4e26708c6b` and is useful as a file/statement inventory, but it is **not yet strong enough to serve as the sole deterministic conversion contract** for this lane. Extraction covers 100% of the 509 assigned code files, yet only 66.62% of the 734 TypeScript/JS files present under the assigned packages' `src/` trees are in the lane bundle, and the skeletons omit or actively distort several high-impact constructs.

Command run from `/Users/devin/repos/deepseek-harness-gpui`:

```sh
python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane experimental-b --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-experimental-b
```

Observed output:

```text
wrote /tmp/ts2rust-validation-experimental-b/ts2rust-ir.json: 509 files
wrote /tmp/ts2rust-validation-experimental-b: 739 interfaces, 0 enums, 410 aliases, 1461 functions, 214 jsx roots
wrote /tmp/ts2rust-validation-experimental-b: 509 source files
```

## Exact coverage summary

| Metric | Count / percentage |
|---|---:|
| Packages / target scopes | 49 / 49 |
| Assigned file entries | 517 |
| Assigned code files (`.ts/.tsx/.js/.mjs`) | 509 |
| Assigned non-code files excluded | 8 (8 CSS modules; 1.55% of all assigned entries) |
| Manifest / IR / skeleton source entries | 509 / 509 / 509 |
| Extraction coverage of assigned code files | 100.0% |
| Physical source lines / bytes examined | 80,471 / 3,606,699 |
| Package `src` code files vs assigned | 489 / 734 (66.62%) |
| Relative imports into existing files outside bundle | 324 imports to 140 files |
| Bare module imports / distinct modules | 963 / 192 |
| Parse diagnostics under extractor heuristic | 0 in 0 files |

The eight assigned-but-excluded files are CSS modules; see `conversion-quality.json` for exact paths. No relative import was unresolved, but the bundle does not close over 140 existing local dependency files.

## Extraction fidelity

| Construct | Oracle AST count | Extracted/rendered | Coverage / gap |
|---|---:|---:|---|
| Interfaces | 773 | 739 IR / 739 structs | 95.6% of all interfaces; 34 nested/module-augmented interfaces not structural |
| Type aliases | 412 | 410 IR / 355 type aliases + 55 literal-union enums | 99.51% extraction; rendering is lossy |
| Classes | 118 | 118 IR / **0 skeleton blocks** | 0% skeleton rendering; 1215 members omitted |
| Top-level function declarations | 1461 | 1461 IR / 1461 rendered | 100% signature inventory, all bodies `todo!` |
| All function declarations incl. nested | 1518 | 1461 independently extracted | 96.25%; nested bodies remain only inside containing text |
| Arrow functions / function expressions | 3262 / 14 | 0 independently rendered | not conversion units; 51 top-level variable initializers omitted |
| Methods / constructors | 845 / 92 | 0 rendered as methods | no class/object method skeletons |
| JSX outermost roots | 214 | 214 | 100% roots, but only 646/1242 element/fragment nodes serialized (52.01%) |

## Highest-impact objective gaps

`unhandled-constructs.json` ranks 18 gaps: 4 critical, 8 high, 5 medium, 1 low. The critical findings are:

1. **Type erasure/corruption**: 64 aliases erase utility types such as `Branded`, `Pick`, `Partial`, `Extract`; 45 generated alias right-hand sides exceed 100 characters because object unions/comments are concatenated into meaningless identifiers. Example: `ForgeLensId = Branded<'ForgeLensId'>` at `packages/experimental/client-ui-forge/src/types.ts:461` renders as `pub type ForgeLensId = Branded;`.
2. **Dependency closure absent**: 324 relative imports (15.56% of all imports) resolve to existing source files outside the bundle, including same-package files such as `packages/experimental/claude-code-mods/src/types.ts`.
3. **Classes absent**: 118 classes, 1215 class members, 232 non-public methods and 92 constructors are captured only as raw IR text with no generated conversion checklist.
4. **Generator/stream semantics obscured**: 17 generator functions (7 async) and 37 yield expressions exist, but extractor/skeleton records only an `async` boolean.
5. **UI evidence incomplete**: all 8 assigned CSS modules are excluded; JSX expressions hide 596 element/fragment nodes (47.99%).

## Product-surface parity account

Nehal's required parity scope is explicitly included: agent presets, built-in plugins, model/provider settings, General settings, and Settings/More surfaces are **not optional** in this report. Read-only inspection of all 49 assigned `target_scope` directories found **0 missing directories**, **23 placeholder-only scopes**, **1 scope with substantive files but a stale placeholder marker**, and **25 content-present scopes**. Under the strict product rule, **24/49 scopes (48.98%) are parity defects** because their owning production unit is missing or placeholder-marked.

Explicitly accounted lane-owned surfaces, with owning crate/unit and oracle evidence in `conversion-quality.json` → `product_surface_parity`:

| Surface | Owning crate/unit | Production status |
|---|---|---|
| permission/auto preset review gate | `dsh-experimental-auto-review` / `rust/crates/experimental/auto-review/src/units/u076a` | placeholder-only |
| MCP computer-use agent preset mount | `dsh-experimental-cua-mcp` / `rust/crates/experimental/cua-mcp/src/units/u077b` | placeholder-only |
| Webhook-created session agent preset | `dsh-experimental-webhook` / `rust/crates/experimental/webhook/src/units/u070a` | content-present |
| CUA detail-page default preset and execution-mode settings | `dsh-experimental-cua` / `rust/crates/experimental/cua/src/units/u045a` | placeholder-only |
| Computer Use built-in plugin bundle | `dsh-experimental-cua-bundle` / `rust/crates/experimental/cua-bundle/src/units/u080a` | placeholder-only |
| Ralph built-in plugin bundle | `dsh-experimental-ralph-bundle` / `rust/crates/experimental/ralph-bundle/src/units/u070a` | content-present |
| Voice input built-in plugin bundle | `dsh-experimental-voice-input-bundle` / `rust/crates/experimental/voice-input-bundle/src/units/u076a` | content-present |
| Stagehand native model/provider credentials | `dsh-experimental-browser-use-stagehand-native` / `rust/crates/experimental/browser-use-stagehand-native/src/units/u080a` | placeholder-only |
| Auto-review session model/provider routing | `dsh-experimental-auto-review` / `rust/crates/experimental/auto-review/src/units/u076a` | placeholder-only |
| Statistics model/provider/compaction visibility | `dsh-experimental-client-ui-stats` / `rust/crates/experimental/client-ui-stats/src/units/u055b` | placeholder-only |
| Webhook model/provider override | `dsh-experimental-webhook` / `rust/crates/experimental/webhook/src/units/u070a` | content-present |
| Speech transcription provider/defaultProvider setting | `dsh-experimental-speech-to-text` / `rust/crates/experimental/speech-to-text/src/units/u081a` | placeholder-only |
| Timeline plugin-detail General settings | `dsh-experimental-timeline` / `rust/crates/experimental/timeline/src/units/u053b` | placeholder-only |
| Forge Plugins-row worktree settings | `dsh-experimental-client-ui-forge` / `rust/crates/experimental/client-ui-forge/src/units/u048a` | placeholder-marker-with-content |
| Forge More menus and folded toolbar actions | `dsh-experimental-client-ui-forge` / `rust/crates/experimental/client-ui-forge/src/units/u048a` | placeholder-marker-with-content |

No application-global `settings/general`, `GeneralSettings`, `settings/more`, or `SettingsMore` owner was found in any assigned package tree (exact regex scan hits: 0 and 0). The lane does own plugin-detail General/settings surfaces (Timeline, CUA, Forge worktree) and user-facing More menus (Forge), all listed above. `unhandled-constructs.json` item `PRODUCTION-SCOPE-PLACEHOLDER-PARITY` enumerates every affected crate/unit with oracle tests.

## Semantic risk summary

See `semantic-conversion-risks.md` for exact source citations. Headline scan counts across the 509 extracted files:

- zod runtime schemas: 267 `z.object` matches in 40 files.
- process/wire boundaries: 167 matches in 52 files.
- lifecycle/disposal: 225 matches in 64 files.
- error typing: 1092 matches in 201 files.
- branded/opaque types: 53 matches in 21 files.
- persistence/schema evidence: 57 matches in 17 files.

## Oracle evidence

The lane packages contain 526 test files, 66 fixture files and 32 other TypeScript test-support files (excluding `node_modules`, `lib` and build outputs). 3 packages have zero test files. `oracle-fixture-plan.json` gives compact per-package selections and high-confidence snapshot directories; it intentionally does not duplicate large fixture content.

## Artifact guide

- `conversion-quality.json` — aggregate and per-package machine-readable metrics.
- `crate-unit-coverage.csv` — one row per package/target scope.
- `unhandled-constructs.json` — severity-ranked extractor/skeleton gaps with exact evidence.
- `semantic-conversion-risks.md` — semantic risk register tied to source paths/lines.
- `oracle-fixture-plan.json` — reusable oracle/fixture plan.
- `ast_probe.mjs`, `analyze_conversion.py`, and `augment_product_surfaces.py` — reproducible validation scripts used for these artifacts.

No production scopes, crate manifests, lane ownership files, original TypeScript files, or `rust/tools` files were modified.
