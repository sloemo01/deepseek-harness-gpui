# Agent presets and built-in plugins parity validation

Integrated baseline inspected: `/Users/devin/repos/deepseek-harness-gpui` at **`57a22bc1c9747bb065bf72aa8a7435697f503641`** (`57a22bc1`, integrated head; the checkout was verified with `git rev-parse HEAD`). Oracle inventoried first from `/Users/devin/repos/deepseek-harness`. This was a static validation pass: no git mutation, no production-scope edits, no broad compile, and no `cargo check --workspace`. The integration notice says cargo check/fmt/typecheck pass; those signals were not rerun here.

## Executive summary

The oracle surface is explicitly inventoried:

- **4 shipped agent presets**: `standard`, `ptc`, `minimal`, and `cordis` in `packages/bundle/web-app/presets/*.patch.yml`.
- **109 flattened preset composition rows** and **271 bundle plugin rows** across `acp-app` (2), `base` (101), `headless` (2), `sdk-app` (19), `sdk-minimal` (37), and `web-app` (110).
- **230 unique built-in plugin registration surfaces** spanning **225 unique packages**; 6 surfaces are subpath exports (`/startup`, `/tools`, `/host`, `/model-selection-settings`).
- **31 rows have conditional `disabled: !!js` expressions**, **8 rows are statically disabled**, and **11 rows are structural Cordis groups**. Row-level config values such as minimal's `tool-fs` `read=false;readImage=true;write=false;edit=false` are preserved in `parity-matrix`.
- **88 plugin surfaces have Settings/UI exposure**, **62 contain TSX**, **31 contain direct tool-registration call sites**, **30 yielded statically identifiable tool names**, **37 expose a detectable Config schema**, and **99 provide detectable Cordis services**.

Ownership mapping is complete at the inventory level: all **230/230** unique plugin surfaces resolve to a migration lane/crate/target scope through `rust/migration/lanes.json` plus fine units in `rust/migration/manifest.json`. That does **not** mean behavior parity.

Integrated-head static Rust target-scope coverage for the 230 unique plugin surfaces:

| Rust static status | Unique plugin surfaces |
|---|---:|
| `present-static` (non-placeholder code in every owned unit; behavior unverified) | 190 |
| `partial` (at least one owned unit remains a literal placeholder) | 40 |
| `placeholder` (all owned target scope content is missing/trivial/placeholder) | 0 |
| `missing` / `unmapped` | 0 / 0 |

The apparent tension is important: integration eliminated every *wholly placeholder* inventoried plugin surface, but **40 surfaces remain partial** because one or more owned fine-grained units are still 3/4-line placeholders. The defect register contains **122 rows**: **112 automatically detected placeholder target-unit rows** across those 40 plugin surfaces, plus **10 manually inspected integration/divergence defects**. Seven manual defects are critical. `implemented-static-unverified` is not a passing behavioral verdict: it only means source exists in every owned target scope.

Preset composition static risk after integration:

| Preset | Flattened rows | Unique plugin packages | Packages not fully present statically | Residual partial rows |
|---|---:|---:|---:|---|
| `standard` | 33 | 29 | 3 | `tool-fs`, `tool-cordis`, `tool-plugin-manager` |
| `ptc` | 33 | 29 | 2 | `tool-fs`, `tool-plugin-manager` |
| `minimal` | 11 | 8 | 1 | `tool-fs` |
| `cordis` | 32 | 28 | 3 | `tool-fs`, `tool-cordis`, `tool-plugin-manager` |

The exact residual units are high-value: `tool-fs` still has placeholder `rust/crates/fs/tool-fs/src/units/u107b` for patch execution/plan/preflight; `tool-cordis` still has placeholder `u101a` for config/host/index/present/providers; plugin-manager still has placeholders `u094b` and `u094c` covering installation and operations/tools/registry/run-tree behavior.

## Highest-risk defects

1. **PARITY-AP-113 — preset runtime mounting is absent (critical).** Oracle `packages/preset/agent-preset-registry/src/index.ts:118-137` eagerly mounts compositions into scoped Loader revisions. Rust has two unconnected mounting seams: `PresetMounter`/`MountedPreset` implementations occur only in the unit test at `rust/crates/boot/app-boot/src/units/u093a/presets.rs:70-98`, while the newer `PresetMountDriver` in `agent-preset-registry/registry.rs:95-101` likewise has only test drivers; `register_presets` also has no production caller.
2. **PARITY-AP-114 — remote preset API and blank-session selection are missing (critical).** Oracle `@Remote` `list`/`read`/`select` behavior is at `packages/preset/agent-preset-registry/src/index.ts:209-245` and `363-382`. Integrated `u103b/registry.rs` now contains a substantial pure state machine (`remote_list`, `read_document`, `assert_selection_unlocked`, composition inventory), but no production construction or Remote endpoint wiring was found; `select`, `recompose`, `composeFrom`, `acquireScope`, `serviceFor`, and the session-append operation remain absent.
3. **PARITY-AP-115 — durable preset session projection/settings/tools interactions are missing (critical).** Oracle init/projection/settings/event behavior is at `index.ts:71-77` and recomposition emits `tools/change` at `349-353`. Integrated `u103b/types.rs` has pure `projection_init`/`projection_apply` helpers, but `rg` finds no production registration/use, settings volatile binding, event forwarding, recomposition, or `tools/change` integration.
4. **PARITY-AP-116 — persona cannot reach a production system-prompt service (critical).** Rust persona expects its local `PromptService` wrapper at `rust/crates/preset/persona/src/units/u103b/mod.rs:43-46`, but no production `impl PromptRegistry` or `PromptService` construction exists. This blocks every preset persona, including `minimal`'s complete prompt replacement and suppression of runtime context.
5. **PARITY-AP-117/118 — profile resolution and plugin enablement remain literal placeholders (critical).** `rust/crates/boot/app-boot/src/units/u093d/mod.rs:3` and `u093b/mod.rs:3` both say `Replace this placeholder with the Rust implementation owned by this unit.` Integrated `u093a` now contains substantial profile/composition code, but these owned units still have no implementation for their assigned oracle files or an unaccounted consolidation; the oracle resolver alone is 1,072 LOC (`packages/boot/app-boot/src/profile-resolution/resolver.ts`), and profile/plugin reconciliation is behavior-bearing (`profile-plugins.ts:65-133`).
6. **PARITY-AP-120 — agent preset GPUI/settings UI is not integrated (critical).** The oracle client contributes the session preset seat, label, guide, Create-plugin action and Settings section. `rust/apps/dsh-gpui/src/main.rs:41-52` is still local sidebar/composer/message demo state, and `rust/apps/dsh-gpui/Cargo.toml:12-16` does not depend on `dsh-client-ui-agent-preset`; no `AgentPreset` reference exists in `rust/apps`.
7. **PARITY-AP-121 — built-in plugin native registration is effectively absent (high, blocking native parity).** Oracle base+web compositions declare 211 rows before other profiles. Loader-factory registration evidence exists only for the three preset/persona plugins and web startup; worse, the preset registration function is unwired. Most rows therefore have no production native activation path even when their crates contain migrated logic.
8. **PARITY-AP-122 — conditional composition expressions have no shipped production bridge wiring (high).** `NodeJsBridge` exists, but production instantiation was not found outside tests. This affects platform shell selection, `profileContext` gating, env-derived model/permission configuration, `dshHomePath`, and preset skill paths.

Largest `partial` surfaces by oracle implementation size include `@deepseek-ai/dsh-client-ui-conversation` (18,433 oracle LOC), `@deepseek-ai/dsh-client-ui-chat` (17,175), `@deepseek-ai/dsh-tool-cordis` (12,419), `@deepseek-ai/dsh-client-ui-trajectory` (10,994), `@deepseek-ai/dsh-cordis-client-runner` (10,082), `@deepseek-ai/dsh-api-session-controller` (9,739), `@deepseek-ai/dsh-client-ui-schedule` (8,461), and `@deepseek-ai/dsh-client-ui-plugin-manager` (7,759). These now often have substantial first-unit implementations, but their remaining placeholder units are still parity defects under the validation rule.

## Artifact guide

- `parity-matrix.csv` / `parity-matrix.json`: **614 rows** — 4 presets, 230 plugin implementation rollups, 109 preset rows, 271 bundle rows. Includes owner lane/crate/unit, oracle evidence, conditional config, tools/services/schema/lifecycle indicators, TS2RUST relevance, and Rust unit metrics.
- `parity-defects.json`: **122 defects** with required owner/evidence/expected-behavior/validation fields.
- `ownership-map.json`: file-level ownership map used here; **349 package/unit rows** covering the inventoried plugin packages plus directly inspected infrastructure (`packages/boot/app-boot`, `packages/core/system-prompt`).
- `oracle-preset-inventory.json`: oracle-first raw preset and bundle row inventory.
- `counts.json`: compact machine-readable counts.
- `generate-artifacts.mjs`: reproducible static extractor used for this report.

## Validation caveats

- This pass did not compile or execute the Rust baseline. `present-static` must be revalidated behaviorally.
- Tool-name extraction is static. Dynamic names are represented as `dynamic-default:<name>` where the oracle default is visible (for example `subagent` and `workflow`); configuration can rename them.
- Model/provider and general/settings rows are included because they are built-in composition rows, but deep provider/model behavior remains owned by the `api-model` lane. This report's lane-specific verdict is registration/preset/settings exposure and static migration coverage, not exhaustive provider semantics.
