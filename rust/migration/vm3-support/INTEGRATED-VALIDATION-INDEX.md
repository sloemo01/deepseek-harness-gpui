# VM3 integrated validation index

Current validation branch: `devin/vm3-central6eebbc-ui-validation` at `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (central eb495 integrated head, central-forward through `eb495ec39`).
Output branch: `devin/vm3-support-output`.

## Latest rolling validation waves

| Artifact | Use |
|---|---|
| `next-wave-b1d60b2a/wave26-index.json` | Wave-26 machine-readable integration/runtime index: memory/workspace/upload-jobs/cancel integration, validation head, runtime memory/relaunch/blocker evidence. |
| `next-wave-b1d60b2a/lane-results/` | Wave-26 central-merge, lane, integration, and runtime evidence. Committed artifacts exclude Mach-O helpers, target dirs, node_modules, and payload caches. |
| `fleet40-b94d86436/fleet40-index.json` | Completed 40-lane shared/free validation fleet against central `b94d86436`: 1 pass, 38 fail, 217 embedded defects; central-baseline evidence requires recheck against validation `93fbcdf13` before implementation. |
| `fleet42-central7ee3-b024858/integration/result.json` | Central `7ee3c571` merge integration evidence: conflict resolutions, release-build pass, fresh binary manifest, and fleet42 workflow launch. |
| `fleet44-central26c6-2675a9d/integration/result.json` | Central `26c6a216` merge integration evidence: conflict resolutions, release-build pass, fresh binary manifest, and fleet44 workflow launch. |
| `fleet45-central028-94dca89/integration/result.json` | Central `028c2cb85` merge integration evidence: conflict resolutions, release-build pass, fresh binary manifest, and fleet45 workflow launch. |
| `fleet46-centralec5-31fa71b/integration/result.json` | Central `ec5e99a5d` merge integration evidence: conflict resolutions, release-build pass, fresh binary manifest, and fleet46 workflow launch. |
| `fleet47-centraleb-a70f872/integration/result.json` | Central `eb495ec39` merge integration evidence: conflict resolutions, release-build pass, fresh binary manifest, and fleet47 workflow launch. |

## Historical integrated validation index

Baseline for earlier integrated validation: `gpui-rust-rewrite` at `57a22bc1c9`.


## Next-wave routing — `2de7d16d3d` + vm4 `9a2c28a3`

| Artifact | Use |
|---|---|
| `next-wave-2de7d16d3d/next-wave-routing.json` | 150-lane routing inventory split 38/37/38/37 across vm4 backend, vm5 product/web, vm3 validation/memory/parity, and primary integration/composer, with defect statuses and branch-relationship evidence. |
| `next-wave-2de7d16d3d/lane-results/` | Results from the first 8 shared-VM verify-and-fix lanes. |
| `next-wave-2de7d16d3d/verify-fix-summary.md` | Aggregated verify/fix evidence, pushed lane branches, residual parity gaps, and integration overlap risks. |
| `next-wave-7e08ea26f5/README.md` | Wave 2 verify/fix routing from central `7e08ea26f5`: elapsed-time parity, stats projection wiring, memory validation, and disjoint parity lanes. |

## Fresh integrated-head audit — `fe4a6a311b`

| Artifact | Use |
|---|---|
| `integrated-head-fe4a6a311b/central-defect-register/README.md` | Prioritized central register: 95 defects — 26 critical, 48 high, 19 medium, 2 low — with exact paths and lane-sized remediation scopes. |
| `integrated-head-fe4a6a311b/remediation-assignments/` | Executable remediation assignments: 54 dependency-ordered lanes covering 93 active defects plus composer-execution gap GAP-COMPOSER-001; WEB-UI-001/002 marked stale/externally owned; vm4/vm5 split included. |
| `integrated-head-fe4a6a311b/placeholders-shallow/` | Integrated placeholder, duplicate, facade, echo-function, and composition-projection audit. |
| `integrated-head-fe4a6a311b/settings-more-parity/` | Settings/More/General parity and localization audit. |
| `integrated-head-fe4a6a311b/presets-plugins-models/` | Agent presets, built-in plugins, model/provider runtime and settings audit. |
| `integrated-head-fe4a6a311b/workspace-terminal-branching/` | Workspace management, terminal integration, session branching, and persistence audit. |
| `integrated-head-fe4a6a311b/statspills-usage-popover/` | StatsPills, ContextMeter, turn-tail usage, compaction, and token-projection audit. |
| `integrated-head-fe4a6a311b/web-ui-runtime-gaps/` | Rust web UI launchability, runtime, endpoint, and product-surface gap audit. |
| `integrated-head-fe4a6a311b/ts2rust-conversion-quality/` | Hardened TS2RUST conversion-quality validation for representative high-risk units. |

## Highest-value integrated-head artifacts

| Artifact | Use |
|---|---|
| `integrated-production-placeholder-scan/README.md` | Global production placeholder/stub scan: 222 empty generated production placeholders covering 310,418/691,152 oracle LOC (44.91%). |
| `conversion-quality-integrated-delta/README.md` | Separates durable TS2RUST pipeline findings from stale pre-integration implementation findings and lists revalidation priorities. |
| `parity-settings-more-integrated-refresh/README.md` | Integrated Settings/More + General parity matrix: 138 rows, 25 defects, no product-composed Settings/More surfaces. |
| `parity-agent-presets-builtin-plugins/README.md` | Agent preset and built-in plugin parity: 230 oracle surfaces mapped, 190 present-static, 40 partial, 122 defects. |
| `parity-model-provider-settings/README.md` | Model/provider parity: oracle 42 providers/1,614 models vs Rust hardcoded partial metadata; 28 defects. |
| `rust-web-ui/README.md` | Implementation-ready Rust browser UI architecture: Leptos+WASM CSR on Axum, `ui-core` extraction boundary, first lanes. |

## TS2RUST pipeline audits

| Artifact | Primary evidence |
|---|---|
| `pipeline-bootstrap-resolution/README.md` | Invocation/dependency resolution and baseline fix validation. |
| `pipeline-type-mapping-semantics/README.md` | Type conversion corpus: 8/41 pass, 27/41 fail, 6/41 partial; invalid/corrupt Rust cases. |
| `pipeline-jsx-ui-fidelity/README.md` | JSX extraction fidelity: 1,154/1,154 outer roots captured, but 2,873/5,834 JSX syntax nodes hidden inside opaque expressions/attributes. |
| `pipeline-function-class-coverage/README.md` | Function/class/callable extraction and skeleton omissions. |
| `pipeline-import-export-graph/README.md` | Import/export/re-export/dependency graph coverage. |
| `pipeline-ir-construct-coverage/README.md` | AST construct inventory and unhandled-construct matrix. |
| `pipeline-test-fixture-extraction/README.md` | Oracle fixture extraction, nondeterminism, and missing fixture-validation stage evidence. |

## Per-original-lane conversion-quality reports

- `pipeline-conversion-api-model/`
- `pipeline-conversion-core-runtime/`
- `pipeline-conversion-experimental-a/`
- `pipeline-conversion-experimental-b/`
- `pipeline-conversion-plugin-apps-shell/`
- `pipeline-conversion-ui-conversation-tools/`
- `pipeline-conversion-ui-foundation/`
- `pipeline-conversion-ui-settings-workspace/`

## Original validation/support lanes

The earlier 50 validation/support lane directories remain in this namespace. Treat implementation-dependent findings in pre-integration artifacts as historical unless the integrated delta report marks them still valid.
