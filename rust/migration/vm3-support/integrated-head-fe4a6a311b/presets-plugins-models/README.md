# Integrated-head audit: presets, plugins, models, and provider metadata

Baseline: `fe4a6a311b4462f759e848d44f13435995e67ab2` (`fe4a6a311b`). Oracle checkout read: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. This lane was read-only: no production files were edited, no git mutation occurred, and no cargo check/build/test was run.

## Method

1. Inventoried shipped bundle and preset rows from the TypeScript oracle with `generate-preset-plugin-inventory.mjs` (copied/adapted into this artifact directory; it reads only the oracle and rewrite trees). Outputs: `parity-matrix.json`, `parity-matrix.csv`, `oracle-preset-inventory.json`, `ownership-map.json`, and `counts.json`.
2. Used the hardened `rust/tools/ts2rust-extract.mjs` unmodified to extract the pi-ai oracle surface into `llm-pi-ai-oracle-ir.json`, then compared exported adapter/auth/catalog/lifecycle symbols with the Rust crate.
3. Performed focused negative-space and wiring inspection with ripgrep/static reads for production construction, Cordis service/remote registration, preset mounting, persona/system-prompt integration, plugin lifecycle wiring, and GPUI settings integration.
4. Manually revalidated stale older audit candidates. In particular, app-boot `u093b/u093c/u093d` are no longer literal placeholders at this head, `NodeJsBridge` is now production-instantiated, and `ui-schedule` `u160a` is an intentional empty host `apply` matching the oracle.

The generator's original heuristic count object is preserved as `raw-inventory-counts.json`; the normalized `counts.json` removes its stale defect-count rows.

Machine-readable canonical output: `structured-output.json`. Defect-only copies: `defects.json` and `defect-matrix.csv`. Negative-space details: `static-evidence.json`.

## Inventory counts

- 4 shipped presets: `standard`, `ptc`, `minimal`, `cordis`.
- 109 flattened preset composition rows and 271 bundle plugin rows.
- 230 unique built-in plugin implementation surfaces across 225 packages.
- 230/230 surfaces have migration ownership; 229 have some non-placeholder Rust target-scope source. This is only static presence, not behavior parity.
- Only 6 surfaces have exact native factory registration evidence. Most behavior still relies on the explicit TypeScript/Node legacy compatibility boundary.
- pi-ai generated provider metadata rows match count-for-count: 42/42, including NVIDIA (`NVIDIA_API_KEY`, `https://integrate.api.nvidia.com/v1`). However, this is endpoint/environment metadata only; the installed model catalog is absent.

## Defect summary

- Total defects: **12**
- Critical: **6**
- High: **6**
- Medium/low: **0 / 0**

### Critical findings

1. **PPM-001 — LLM type-plane split and no production runtime.** `u085a` and `u085c` define incompatible `LlmAdapter` traits; DeepSeek implements the former while the production-shaped runtime accepts the latter, and `LlmRuntime::new` occurs only in tests.
2. **PPM-002 — pi-ai lifecycle absent.** No `PiAiAdapter`, auth/login flow, `apply`, dynamic adapter registration, model-discovery registration, or settings lifecycle exists in Rust production code.
3. **PPM-003 — DeepSeek API-key/account plugins are helpers only.** Neither effectful oracle plugin registration path exists.
4. **PPM-004 — preset composition mounting is unwired.** `register_presets` has no production caller and no production `PresetMounter`/`PresetMountDriver` implementation.
5. **PPM-005 — preset remote/durable session behavior missing.** No production Remote select/read wiring, session projection registration, inheritance/service lookup, or `tools/change` invalidation.
6. **PPM-006 — persona cannot reach system prompt.** `PromptRegistry` has only test implementations.

### High findings

7. **PPM-007 — pi-ai catalog/model metadata absent.** NVIDIA endpoint metadata is exact, but NVIDIA and all other pi-ai providers lack native installed model descriptors and catalog merge behavior.
8. **PPM-008 — built-in plugins remain legacy-hosted.** 230 surfaces are inventoried, but only 6 exact native registration surfaces were found.
9. **PPM-009 — Models settings UI not mounted.** About 19.7k lines of migrated settings-model Rust exist, but GPUI renders only title/intro.
10. **PPM-010 — Agent-preset UI is read-only.** No selection, default editing, composition view, guide, or creator path.
11. **PPM-011 — Plugin manager backend unwired.** Facade methods exist, but no production service construction, Remote namespace, or tool owner.
12. **PPM-012 — Plugin settings UI is static.** No install/update/uninstall/enable/version/progress operations.

## Positive parity and validation notes

- NVIDIA provider endpoint/environment metadata is present exactly in `rust/crates/llm/llm-pi-ai/src/units/u084c/provider_data.rs:160-163`; absence of model catalog/inference behavior is the defect, not that row.
- DeepSeek provider wire implementation is substantially present under `llm-deepseek/src/units/u087a` and `u087b` (`/messages`, `anthropic-version`, SSE/content-block translation, replay state, listing cache). This audit does **not** repeat the stale chat/completions incompatibility finding. The critical defect is registration/type-plane integration, not absence of the wire code.
- `NodeJsBridge` production construction at `rust/apps/dsh/src/runtime_boot.rs:394` means conditional `!!js` composition expressions have a compatibility execution path. The old “no production JS bridge” defect is therefore not reported.
- Because cargo was prohibited, this report makes no compile-success or compile-failure claim.

## Prioritized lane-sized remediation scopes

1. **RS-LLM-CORE (xlarge):** unify LLM core types/runtime and production service. Blocks all provider work.
2. **RS-PIAI-CATALOG (large):** materialize pi-ai provider/model catalog including NVIDIA.
3. **RS-PIAI-LIFECYCLE (xlarge):** implement pi-ai adapter/auth/login/dynamic lifecycle after core and catalog seams.
4. **RS-DEEPSEEK-PROVIDERS (large):** register API-key/account plugins and exact credential/listing behavior.
5. **RS-PRESET-RUNTIME (large):** implement real scoped preset mounting and boot wiring.
6. **RS-PRESET-REMOTE-PERSONA (large):** implement remote/session/settings behavior and production persona adapter.
7. **RS-BUILTIN-FACTORIES (xlarge):** inventory and register native built-in factories profile-by-profile with explicit legacy admissions.
8. **RS-MODELS-UI (large):** mount provider/credential/discovery Models settings UI.
9. **RS-PRESET-UI (medium):** mount preset selection/default/guide UI.
10. **RS-PLUGIN-LIFECYCLE (large):** wire plugin-manager backend service/remotes/tools and lifecycle UI.

Each scope is sized for one agent lane without intentionally spanning unrelated subsystems; cross-lane dependencies are explicit in `remediation-scopes.json`.
