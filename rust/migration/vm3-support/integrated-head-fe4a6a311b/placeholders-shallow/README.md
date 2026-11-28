# Integrated-head placeholder and shallow-implementation audit

Baseline: `fe4a6a311b4462f759e848d44f13435995e67ab2` (`fe4a6a311b`). Lane: `placeholders-shallow`.

## Method

Read-only static audit of `rust/crates` and `rust/apps` in the rewrite checkout, using the TypeScript checkout only as the behavioral oracle. No production file was edited; no branch, commit, deletion, cargo build/check/test, or broad compilation was run. Evidence combines:

- production-file inventory and comment-stripped structural classification (`file-inventory.*`);
- migration-unit ownership and oracle LOC comparison (`unit-inventory.*`);
- exact normalized whole-file and function duplicate hashes (`duplicate-*.json`);
- Cargo manifest dependency inspection (`cargo-dependency-evidence.json`);
- composition-root and oracle patch static inventory (`native-factory-and-oracle-composition.json`);
- focused comparison of assigned oracle files with the Rust implementation content.

## Inventory counts and interpretation

The scan covered **4423 Rust files** and **660 migration unit directories**. Raw static signals: **8 comment-only files**, **396 re-export-only files**, **847 module-wiring files**, **712 simple empty/default/echo function bodies**, **62 files explicitly marked as cross-lane facades**, **16 exact duplicate file groups**, and **1639 repeated nontrivial function-body groups**.

These are triage signals, not defect counts. Most module-only files are legitimate barrels; many empty functions are deliberate no-op disposers or trait defaults; several zero-row bundle modules faithfully mirror declarative TypeScript bundles. Manual review reduced unexpected compiled comment-only implementation modules to **2** (`ui-chat` locale leftovers). The raw scanner also over-recognizes test-only files because it is deliberately lexer-based rather than a Rust parser.

The strongest composition signal is not textual: the oracle base/web/preset patch layers contain **224 unique plugin names / 231 entry ids**, while the Rust composition root statically registers only **6 native factory package specifiers** and resolves the rest through the legacy TypeScript/Node bridge.

## Defect summary

- Total curated defects: **14**
- Critical: **4**
- High: **6**
- Medium: **3**
- Low: **1**

### Critical

1. **PS-001 — composition root still runs product behavior through TypeScript/Node.** `apps/dsh/src/runtime_boot.rs:433-439` installs `RuntimeLegacyResolver`; `u093a/mod.rs:108-110` adds only preset declarations and web startup. Required rows such as agent-loop, executors, webserver, connection, runners, ACP, and SDK server have no native factories at that root.
2. **PS-002 — shadow core tool vocabulary.** `crates/core/src/lib.rs:215-234` invents `input_schema` and simplified tool-result shapes while canonical oracle `ToolSchema` uses `parameters` and richer execution contracts. 27 manifests consume `dsh-core`; only 2 consume `dsh-core-tools`.
3. **PS-003 — core-tool consumer facades remain unwired.** Todo/present/ask-user/timeout code copies errors, schema compilation inputs, contexts, or registration traits and tests recorder fakes even though `crates/core/tools` now has substantive implementations.
4. **PS-004 — projection contributors remain unwired.** sessionStats and todo explicitly target local facades and stale “registry missing” assumptions despite the substantive `dsh-session-session-projection` implementation.

### High

- **PS-005** system-prompt sections mirror owner constants/traits instead of registering with `dsh-core-system-prompt`.
- **PS-006** checkpoint policy remains generic copied contract combinators rather than installed waterfall durability listeners.
- **PS-007** web launcher hard-fails oracle-supported TLS/public-url/trusted-host/hostname deployments (`apps/dsh/src/main.rs:62-73`).
- **PS-008** StatsTable lane is a tiny invented aggregation helper, not the assigned 1,908-line table UI.
- **PS-009** voice input is a state/helper shell without capture, device, preparation, transcription, dialog, waveform UI, or mounting.
- **PS-013** open-in-app duplicates snapshot-store behavior after `client/store` landed.

### Medium/low

- **PS-010** apps/web is explicitly only a boot compatibility contract.
- **PS-011** generated locale/icon/metric assets are exact production duplicates, including two 2.84 MB locale files.
- **PS-012** workspace path/resource logic is duplicated verbatim in ui-chat.
- **PS-014** two compiled chat locale files are intentional empty leftovers.

Exact evidence and lane-sized scopes are in `structured-output.json` and `defects.csv`.

## Prioritized remediation lanes

1. **Composition truth lane (xlarge):** implement/register native factories and prove no required first-party row falls through the TypeScript bridge. Depends on core contract lanes.
2. **Canonical core vocabulary lane (large):** remove/narrow shadow `dsh-core::tools`, then align schema/result wire shapes and consumers.
3. **Tool-seam integration lane (large):** move todo/present/ask-user/timeout onto canonical core-tools registration and execution types.
4. **Projection integration lane (large):** register todos/sessionStats/turnOutline and related folds through `dsh-session-session-projection`.
5. **Web deployment lane (large):** TLS, public URL, trusted authorities, and hostname support in Host/Connection.
6. **Durability/policy lane (medium):** real checkpoint waterfall listeners using canonical types.
7. **System-prompt lane (medium):** central constants and real section registration.
8. **Stats/voice vertical UI lanes (large/xlarge):** implement assigned user-visible oracle behavior, not helper-shaped stand-ins.
9. **Asset/store deduplication lanes (small/medium):** single-owner generated assets, workspace-path, and client-store adoption.
10. **Compatibility cleanup lane (small):** remove accidental empty modules or convert them to explicit owner re-exports.

## Caveats

- LOC ratios in `unit-inventory.*` are not completion scores. Rust integration sometimes moved code outside `src/units`, and generated dictionaries/styles are intentionally dense. Ratios were used only to select files for direct oracle comparison.
- Exact duplicate hashes identify copies, not automatically incorrect duplication. The report separates mass generated-data duplication and cross-owner utility duplication from legitimate re-export consolidation.
- No runtime behavior was executed. Findings marked high confidence have direct source evidence of missing wiring, explicit incompatibility, or assigned oracle behavior absent from the Rust file.
