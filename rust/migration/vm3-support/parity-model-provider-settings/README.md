# Model/provider settings parity validation

Baseline inspected: **integrated head `57a22bc1c9747bb065bf72aa8a7435697f503641`** (`57a22bc1`, all support branches + vm4 lanes) in `/Users/devin/repos/deepseek-harness-gpui`; TypeScript oracle `/Users/devin/repos/deepseek-harness`. This supersedes the earlier `4e26708c6b` inspection. This is static parity validation only; no production files were edited and no broad compile/test was run.

## Executive summary

- Oracle built-in pi-ai inventory: **42 providers / 1,614 upstream catalog models**.
- Rust pi-ai inventory remains **10 hardcoded provider entries / 0 upstream catalog models**. Only **8 entries overlap oracle provider ids** and only **7 match both endpoint and credential metadata**; `azure-openai` and `bedrock` are non-oracle keys for oracle `azure` and `amazon-bedrock`.
- **34/42 oracle provider ids are missing**, including explicitly requested **NVIDIA** (`packages/llm/llm-pi-ai/src/provider-data.generated.ts:32`, 20 models, `https://integrate.api.nvidia.com/v1`).
- Matrix rows: **88** (**42 provider rows**, **46 behavior/settings rows**). Defect register rows: **28** (critical: 16, high: 11, medium: 1).
- Direct relevant placeholder production scopes remaining at this head: **7** (`llm` u085b/u085c, `llm-pi-ai` u084b/u084c, `llm-deepseek` u087b, `ui-settings-models` u150b/u150c).
- Integrated-head improvements credited in the matrix: `u150a` model-list editing (3,237 Rust lines), `u152a` account configuration boundary, `account/deepseek-account` u010a types/projections/helpers, correct `adapterDefaults` handling in the model-selection projection, and an 878-line headless model-selection state/filter/menu implementation.

## Highest-risk defects at 57a22bc1c9

1. **All pi-ai provider runtime/settings remain absent** (MPD-002..MPD-007): no profile schema, adapter registration, provider construction, credential/OAuth flows, endpoint discovery, full context conversion or catalog resolution. The 430-line helper unit is not provider parity.
2. **Default DeepSeek transport still cannot match the oracle** (MPD-008/MPD-009): oracle default base is `https://api.deepseek.com/anthropic`, while Rust uses `https://api.deepseek.com`; oracle Messages auth uses `x-api-key`, while Rust sends bearer auth.
3. **DeepSeek image/Files and dynamic catalog behavior is missing** (MPD-011/MPD-014), and V4 Pro is incorrectly advertised as image-capable (MPD-010).
4. **Official/account provider plugins are not mounted end to end** (MPD-015/MPD-016). The account crate now has useful client-safe types/projections, but not the oracle remote service/network/sign-in implementation.
5. **Core LLM runtime/call semantics and durable retry execution are missing** (MPD-017..MPD-020), so even implemented serializers do not have oracle routing, interception, defaulting, retry, or failure guarantees.
6. **Model-switch notices remain absent** (MPD-023), even though the projection's `adapterDefaults` defect was fixed in this integration.
7. **The user-facing model selector remains unbound** (MPD-024): the integrated head adds substantial headless catalog/filter/menu state but still no Render implementation, plugin/command/slot/localization binding, or concrete GPUI view.

## Coverage-status distribution

```json
{
  "divergent": 3,
  "divergent-and-missing": 1,
  "divergent-missing-validation": 1,
  "divergent-provider-metadata; runtime-missing": 1,
  "divergent-schema": 1,
  "implemented-unverified": 11,
  "missing": 11,
  "missing-provider-metadata-and-runtime": 34,
  "missing-runtime-integration": 4,
  "missing-ui-integration": 1,
  "partial": 4,
  "partial-divergent": 1,
  "partial-divergent-backend": 1,
  "partial-facade-unbound": 2,
  "partial-improved": 1,
  "partial-integration-dependent": 1,
  "partial-missing-service": 1,
  "partial-state-and-headless-menu-model": 1,
  "partial-static-metadata-only; runtime-missing": 7,
  "placeholder": 1
}
```

## Artifacts

- `parity-matrix.json` / `parity-matrix.csv`: row-per-provider and row-per-surface inventory, exact oracle/Rust evidence, ownership, status, and TS2RUST relevance.
- `parity-defects.json`: 28 defects with owner crate/unit, oracle evidence, Rust evidence, expected behavior, validation oracle, and missing/placeholder/divergent classification.
- `ownership-map.json`: package-to-lane/crate/unit mapping used, including observed split units and integrated-head placeholder resolution.
- `conversion-quality-notes.md`: TS2RUST conversion implications for this surface.

## Validation gaps

Static inspection cannot prove async runtime equivalence. Rows marked `implemented-unverified` have substantial Rust code but still require oracle-derived behavior tests. Residual ownership ambiguity is reduced but not eliminated: `u150b`/`u150c` placeholders may be intentionally superseded by split units, but ownership inputs do not document that supersession, so they remain defects under the validation rule.
