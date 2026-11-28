#!/usr/bin/env python3
import csv
import json
from datetime import datetime, timezone
from pathlib import Path

OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/conversion-quality-integrated-delta')
BASE = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support')
scan = json.load(open(OUT / 'integrated-head-static-scan.json'))
rows_by_scope = {r['target_scope']: r for r in scan['rows']}
lanes = json.load(open('/Users/devin/repos/deepseek-harness-gpui/rust/migration/lanes.json'))['lanes']
principal_scopes = {p['target_scope'] for lane in lanes for p in lane['packages']}
principal_rows = [r for r in scan['rows'] if r['target_scope'] in principal_scopes]
nonprincipal_rows = [r for r in scan['rows'] if r['target_scope'] not in principal_scopes]

def status_counts(rows):
    out = {}
    for row in rows:
        out[row['implementation_status']] = out.get(row['implementation_status'], 0) + 1
    return out

def scope(scope):
    r = rows_by_scope[scope]
    return {
        'target_scope': scope,
        'crate': r['crate'],
        'unit_id': r['unit_id'],
        'owner_lane': r['original_lane'],
        'support_lanes': sorted(set(r['support_lanes'])),
        'oracle_loc': r['oracle_loc'],
        'rust_lines': r['rust_lines'],
        'rust_file_count': r['rust_file_count'],
        'implementation_status': r['implementation_status'],
    }

def s(scope):
    r = rows_by_scope[scope]
    return f"{scope}: {r['rust_lines']} Rust lines/{r['rust_file_count']} .rs files, status={r['implementation_status']}, oracle LOC={r['oracle_loc']}"

pipeline_reports = []
def report(name, baseline, evidence_class, valid, stale, delta):
    pipeline_reports.append({
        'report': name,
        'artifact_dir': f'rust/migration/vm3-support/{name}/',
        'evidence_baseline': baseline,
        'evidence_class': evidence_class,
        'valid_pipeline_or_source_extraction_conclusions': valid,
        'stale_or_implementation_dependent_conclusions': stale,
        'integrated_head_delta': delta,
    })

pre = '4e26708c6bbcd74823115e1e50aa333a6556a00e'
head = '57a22bc1c9747bb065bf72aa8a7435697f503641'
report('pipeline-bootstrap-resolution', pre, 'pre-integration pipeline-only',
         'createRequire bootstrap works; raw IR is not byte deterministic because generatedAt is wall-clock; export/variable/top-level skeleton defects are tool semantics.',
         'The smoke percentages are fixture measurements, not integrated implementation coverage; they do not measure post-integration Rust correctness.',
         'Still valid for rust/tools because 4e26708c6..57a22bc1c9 changed zero rust/tools files.')
report('pipeline-conversion-api-model', pre, 'pre-integration mixed',
         '343/343 supported lane files extracted; only 1134/2714 callable IR units rendered; classes, zod variables, module augmentation and complex types remain conversion risks.',
         'Any inference that api-model production target scopes were absent is implementation-dependent and stale.',
         f"At 57a all 53 broad principal api-model target scopes are substantive-static-unverified, but fine-split placeholders remain in llm/typert; behavior is unproven.")
report('pipeline-conversion-core-runtime', pre, 'pre-integration mixed',
         '489/490 assigned files extracted; one CSS input filtered; only 1719/3109 immediate callable sites and 1719/5361 all implementation function-like sites skeleton-rendered; 4282/11867 annotation sites are feature-bearing/lossy.',
         'Target implementation presence/absence and any placeholder judgment are stale after integration.',
         'Core fine-split units still show compression/placeholders: core/session u023b/u023c and core/tools u022b are placeholder-only at 57a.')
report('pipeline-conversion-experimental-a', pre, 'pre-integration pipeline-only',
         '421/451 files extracted (30 CSS/Python filtered); 1403 top-level functions rendered while 136 classes, 875 class methods, 739 variables and decorators are unrendered/incomplete.',
         'No product implementation conclusion should be carried forward without rescanning integrated Rust.',
         'Pipeline findings remain valid; current broad principal experimental-a scopes are substantive/static but still need compile+oracle behavior validation.')
report('pipeline-conversion-experimental-b', pre, 'pre-integration mixed',
         '509/509 code files extracted, 8 CSS excluded; 324 relative imports to 140 outside files; 118 classes/1215 members absent from skeletons; utility/tagged types corrupted.',
         'The claim that 24/49 production target scopes were placeholder defects is stale for broad principal scopes: at 57a 46 are substantive, 2 substantive with stale marker, 1 small-surface.',
         'Nonprincipal fine chunks still contain 64 placeholder-only rows in experimental-b; product parity remains unproven.')
report('pipeline-conversion-plugin-apps-shell', pre, 'pre-integration mixed',
         '441/441 supported files extracted; 22 CSS/Python excluded; 4876 implementation-bearing function-like constructs vs 1276 rendered top-level signatures; flat duplicate names and lifecycle/export gaps remain.',
         'The 16 broad placeholder production-scope parity defects are stale: at 57a all 38 broad principal scopes have substantive or small-surface content.',
         'Runtime composition is still not answered: boot/app-boot u093b/u093c/u093d and plugin-manager u094b/u094c remain placeholder-only even though sibling principal units are substantive.')
report('pipeline-conversion-ui-conversation-tools', pre, 'pre-integration mixed',
         '495/495 eligible files extracted, 38 CSS filtered; 9 .ts files forced to TSX, 2 with 58 parse errors each; classes/module augmentation/function-like variables absent; duplicate flat names.',
         'The 6 exact broad placeholder scope defects are implementation-dependent and stale at principal-scope granularity.',
         'Fine-split nonprincipal units still have 38 placeholder-only rows in ui-conversation-tools; UI mounting and behavior require revalidation.')
report('pipeline-conversion-ui-foundation', pre, 'pre-integration pipeline-only',
         '587/587 TS/TSX extracted; 108 CSS excluded; 75 classes/611 methods, 972 variable statements, interface methods and type semantics silently absent.',
         'No conclusion about current integrated Rust implementation correctness follows from skeleton coverage.',
         'Pipeline gaps remain valid; broad target placeholders were answered statically but trajectory/dockkit fine chunks remain high-LOC placeholders.')
report('pipeline-conversion-ui-settings-workspace', pre, 'pre-integration mixed',
         '565/565 supported TS/TSX extracted; 87 CSS excluded; 120 duplicate flat definitions, 715 omitted variables, 62 classes and 122 interface methods dropped.',
         'Any broad production placeholder conclusion is stale after integration: all 31 principal lane scopes have substantive content at 57a.',
         'Settings ownership compression is unresolved: ui-settings-general u158b/u158c and ui-settings-models u150b/u150c remain placeholder-only while sibling units implement parts of their behavior.')
report('pipeline-function-class-coverage', pre, 'pre-integration pipeline-only',
         '750 behavior/contract constructs sampled; 488 structured; 204/634 executable constructs had shells; 205/205 class constructors/methods/accessors absent from skeletons; interface methods/object literals/parameters weak.',
         'Nothing in this report proves production Rust behavior; it is solely extractor/renderer evidence.',
         'Valid and still blocking deterministic mechanical conversion because tools are unchanged.')
report('pipeline-import-export-graph', pre, 'pre-integration pipeline-only',
         'Import declarations captured, but webworker barrel captures 0/92 explicit re-exports; corpus has 2927 vulnerable exported variables, 1498 uninterpreted export declarations, 61 cyclic SCCs/195 files, and 57.19% lane ordering inversions.',
         'None; this is source/tool topology evidence, not implementation evidence.',
         'Valid at 57a and independently confirmed by pipeline-ir-construct-coverage.')
report('pipeline-ir-construct-coverage', head, 'integrated-head pipeline-only',
         'Rerun at integrated head. Exhaustive inventory: 3783 TS/TSX inputs; 1520 export declarations, 2986 exported variable names, 1043 generic declarations, 1935 interface methods, 23328 arrows, 4134 expression-nested JSX nodes; TSX heuristic misclassifies 41 .ts files and causes 116 diagnostics in 2 files.',
         'No implementation-dependent findings were made.',
         'This is the controlling integrated-head pipeline-semantics oracle for this delta report.')
report('pipeline-jsx-ui-fidelity', pre, 'pre-integration pipeline-only',
         '1154/1154 outer JSX roots captured; only 2961/5834 JSX syntax nodes structured; 2873 nodes hidden in opaque expressions/attributes; component map is not schema-versioned JSON.',
         'None as a pipeline conclusion; it does not measure integrated GPUI views.',
         'Valid at 57a because extractor lines 52-74 and renderer lines 123-125 are unchanged.')
report('pipeline-test-fixture-extraction', pre, 'pre-integration pipeline-only',
         '15 fixtures manually selected across 5 domains; pipeline emits zero fixtures; generatedAt breaks byte determinism; probe has 13 mislabeled variable statements and zero class skeleton coverage.',
         'Oracle test availability inventory remains source evidence, but current Rust test sufficiency is unknown.',
         'Valid. Integrated Rust has many inline test markers, but no migration fixture carrier or oracle-derived harness is produced by the pipeline.')
report('pipeline-type-mapping-semantics', pre, 'pre-integration pipeline-only',
         '41-case corpus: pass 8, partial 6, fail 27; 23 critical; 7 invalid-Rust cases; oracle impact includes 2606 invisible export-const statements, 76 branded-type files, 346 discriminated-union files and 5091 optional members.',
         'None as type-conversion evidence; it does not assess handwritten/integrated Rust type correctness.',
         'Valid at 57a; upperCamel fallthrough at ts2rust-skeleton.mjs:52 remains unchanged.')

matrix = []
def add(id, report_name, classification, conclusion, pre_evidence, integrated_evidence, severity, owner, oracle_evidence, expected, validation, action):
    matrix.append({
        'id': id,
        'report': report_name,
        'classification': classification,
        'conclusion': conclusion,
        'pre_integration_evidence': pre_evidence,
        'integrated_head_evidence': integrated_evidence,
        'severity': severity,
        'crate_unit_ownership': owner,
        'oracle_evidence': oracle_evidence,
        'expected_behavior': expected,
        'validation_oracle': validation,
        'required_action': action,
    })

add('DQ-001','pipeline-bootstrap-resolution','valid-pipeline-semantics',
    'Raw IR is not byte-for-byte deterministic because generatedAt embeds wall-clock time.',
    'raw_ir_identical_runs=0; repeat hashes differed in fixture extraction probe.',
    'rust/tools/ts2rust-extract.mjs:136 still emits generatedAt:new Date().toISOString(); rust/tools diff 4e26708c6..57a22bc1c9 is empty.',
    'critical','rust/tools/ts2rust-extract.mjs (pipeline toolchain; no migration unit)',
    'pipeline-test-fixture-extraction/probe.repeat_ir_byte_identical=false',
    'Identical source input and arguments must produce byte-identical IR and manifests across runs.',
    'Run extractor twice over the 60-file validation set and compare SHA-256 byte-for-byte and after schema canonicalization.',
    'Remove wall-clock output or isolate it behind an explicit nondeterministic metadata sidecar; add a determinism gate.')
add('DQ-002','pipeline-ir-construct-coverage','valid-pipeline-semantics',
    'Export surface is not machine-safe: re-exports/export assignments are raw-only and exported variable names collapse to FirstStatement/kind placeholders.',
    'Integrated-head audit: 1520 export declarations, 1461 re-exports, 3731 named re-export specifiers, 324 export assignments, 2986 exported variable names; webworker barrel 0/92 in import-export report.',
    'ts2rust-extract.mjs:109-127 unchanged; line 23 reverse-kind aliasing and line 127 exports[] fallback remain.',
    'critical','rust/tools/ts2rust-extract.mjs (pipeline toolchain; no migration unit)',
    'packages/experimental/webworker-runtime/src/index.ts 19 export declarations/92 explicit entries; packages/settings/settings/src/index.ts lines 15-17 and default at 432.',
    'Every public export, alias, type-only export, default export, namespace/star re-export and export assignment must be represented with source spans and resolved identity.',
    'Replay the controlled fixture plus webworker/settings barrels; assert 100% export-name/specifier/default/export-assignment capture and deterministic dependency ordering.',
    'Model export clauses and variable declarator identity structurally before relying on generated skeletons.')
add('DQ-003','pipeline-type-mapping-semantics','valid-pipeline-semantics',
    'Type conversion silently corrupts or invalidates TypeScript semantics.',
    '41-case corpus: pass 8/41, partial 6/41, fail 27/41; 23 critical; 7 invalid-Rust cases; 2606 export const statements invisible; 346 discriminated-union files.',
    'ts2rust-skeleton.mjs:52 still upperCamel-falls through unknown types; lines 56-66 still drop non-property interface members.',
    'critical','rust/tools/ts2rust-skeleton.mjs (pipeline toolchain; no migration unit)',
    'packages/core/session and packages/llm/llm type-heavy oracle files; oracle impact scan in pipeline-type-mapping-semantics/coverage-report.json',
    'Unions, intersections, branded/opaque types, utility types, generics, tuples, callbacks, literals, optional/rest/destructured parameters and serde wire tags must have explicit lossless mappings or hard diagnostics.',
    'Re-run the 41-case corpus plus oracle-derived type fixtures; require zero silent semantic-corruption cases and invalid-Rust count 0.',
    'Replace fallthrough generation with explicit typed IR lowering and fail-loud unsupported-construct diagnostics.')
add('DQ-004','pipeline-function-class-coverage','valid-pipeline-semantics',
    'Executable behavior is mostly absent from generated skeletons even when extracted.',
    '750 sampled behavior/contract constructs; 488 structured; only 204/634 executable constructs had shells; 205/205 class constructors/methods/accessors absent.',
    'ts2rust-skeleton.mjs:99-107 still renders only FunctionDeclaration; class member extraction at ts2rust-extract.mjs:87-95/119-120 has no renderer consumer.',
    'critical','rust/tools/ts2rust-skeleton.mjs (pipeline toolchain; no migration unit)',
    'packages/core/agent-loop, packages/core/session, packages/llm/llm, packages/session/session-projection, packages/shell/shell, packages/util/native-command representative corpus.',
    'Every behavior-bearing function-like construct—including methods, constructors, accessors, arrows, object methods, generators and overload implementations—must be inventoryed, ownership-mapped and either converted or explicitly diagnosed.',
    'Re-run function/class coverage fixture and require per-construct IDs, source spans, owner unit, rendered/converted status and oracle test linkage.',
    'Extend skeleton/IR schema for callable identity and class/object lifecycle before further mechanical conversion.')
add('DQ-005','pipeline-import-export-graph','valid-pipeline-semantics',
    'Dependency topology is absent and cyclic ordering is unresolved.',
    'Corpus: 3300 source files, 7612 resolved relative edges, 61 cyclic SCCs covering 195 files, 3290/5753 lane dependency-order inversions (57.19%).',
    'No graph/resolution/topological stage exists in ts2rust_bundle.py:57-70; tools unchanged at 57a.',
    'critical','rust/tools/ts2rust_bundle.py (pipeline toolchain; no migration unit)',
    'packages/*/*/src corpus scan in pipeline-import-export-graph/coverage-report.json',
    'Conversion order must be deterministic, cycle-aware, package-boundary-aware and able to distinguish relative/package/builtin/type-only edges.',
    'Validate graph JSON against the corpus: 100% relative-edge resolution or explicit unresolved diagnostics, SCC output, and stable topological layers.',
    'Add a dependency graph stage and fail closed on unresolved or ambiguous imports.')
add('DQ-006','pipeline-jsx-ui-fidelity','valid-pipeline-semantics',
    'JSX capture is exact only for outer roots; half of UI syntax is opaque.',
    '399 TSX files: 1154/1154 outer roots exact, but 2961/5834 nodes structured and 2873 hidden; 1647 full-lane files produce 1156 roots with 2 false non-TSX roots.',
    'ts2rust-extract.mjs:61/69-73 still flattens expressions and stops at first JSX root; line 101 TSX heuristic unchanged.',
    'critical','rust/tools/ts2rust-extract.mjs + rust/tools/ts2rust-skeleton.mjs (pipeline toolchain)',
    'packages/client/ui-approval/src/client/ApprovalCard.tsx:68-77 example in pipeline-jsx-ui-fidelity; shell false positives at packages/shell/tool-bash-persistent/src/index.ts:405 and tool-pwsh-persistent/src/index.ts:415.',
    'GPUI conversion must preserve conditional/logical/map nesting, attribute expressions, fragments, spreads, ordering, dynamic tags, whitespace and localized text structurally.',
    'Compare schema-versioned JSX IR against the independent 399-file TSX oracle inventory; require exact node counts and zero false roots/parse diagnostics.',
    'Parse by extension, recurse into expression-contained JSX and emit machine-readable component JSON with diagnostics/source spans.')
add('DQ-007','pipeline-test-fixture-extraction','valid-pipeline-semantics',
    'No behavior fixture extraction/validation stage exists.',
    'Pipeline fixture emitter count 0; lane input references contain 0 test/spec files out of 4144; manual pass extracted 15 fixtures across 5 domains.',
    'ts2rust_bundle.py:57-70 still writes only IR/skeleton/manifest; unchanged at 57a.',
    'critical','rust/tools/ts2rust_bundle.py (pipeline toolchain; no migration unit)',
    'Oracle test inventory: 2788 visible oracle test files for assigned packages; 13 TypeScript packages and 11 non-package/vendor areas lack colocated tests.',
    'Every migration unit must carry oracle-derived behavioral fixtures or an explicit owner-approved no-oracle justification.',
    'Run generated fixtures against TypeScript oracle and Rust port; include plugin lifecycle, model streaming, persistence, core runtime and UI state domains.',
    'Add fixture discovery/extraction, snapshot references and a validation harness to the conversion pipeline.')
add('DQ-008','pipeline-conversion-api-model','valid-pipeline-semantics',
    'API/model lane extraction is complete for supported inputs but callable/type semantics are incomplete.',
    '343/343 files extracted; callable skeleton coverage 1134/2714 (41.78%); 193 classes/1567 callable members, 535 variables, 83 module declarations, 279 export declarations and 46 export assignments.',
    'Pipeline tools unchanged; lane input inventory unchanged at 57a per pipeline-ir-construct-coverage.',
    'high','lane api-model broad target scopes; pipeline toolchain',
    'packages/api/*, packages/llm/*, packages/typert/* oracle inputs in rust/migration/lanes.json',
    'Cordis service seams, Remote decorators, event maps, injection/disposal, zod schemas, branded ids and provider wire types must survive conversion.',
    'Run oracle package tests plus Rust behavior fixtures for api/model service seams and compare session/wire/provider snapshots.',
    'Keep extraction counts as valid pipeline evidence; do not treat them as production parity evidence.')
add('DQ-009','pipeline-conversion-core-runtime','valid-pipeline-semantics',
    'Core-runtime callable conversion coverage is low and type analysis is materially lossy.',
    '489/490 files extracted; skeleton 1719/3109 immediate callables (55.29%) and 1719/5361 all implemented function-like sites (32.06%); 4282/11867 annotation sites feature-bearing.',
    'Pipeline unchanged; integrated core implementation must be separately validated.',
    'critical','lane core-runtime; rust/crates/core/* units',
    'packages/core/agent-loop/src/index.ts, packages/core/session/src/index.ts, packages/session/session-persistence-jsonl/src/index.ts',
    'Agent loop, session lifecycle, tool execution, persistence and cancellation semantics must be behaviorally identical, not approximated by signatures.',
    'Replay core oracle unit/session snapshot tests against Rust implementations; verify cancellation, disposal, event ordering and durable format behavior.',
    'Revalidate integrated core behavior after fixing mechanical IR coverage.')
add('DQ-010','pipeline-conversion-experimental-b','mixed-partly-stale',
    'Experimental-b extraction/type gaps remain valid, but the pre-integration 24/49 broad target-placeholder verdict is stale.',
    'Pre-integration product parity target_scope_status_counts: placeholder-only 23, marker-with-content 1, content-present 25; 24/49 placeholder defects.',
    'At 57a broad principal experimental-b scopes: 46 substantive, 2 substantive-with-stale-placeholder-marker, 1 small-surface; however fine-grained experimental-b target rows still include 64 placeholder-only rows.',
    'high','lane experimental-b; fine target scopes in rust/crates/experimental/*',
    'packages/experimental/* oracle inputs; pre report product-surface parity rows',
    'Every required experimental and product surface must either be implemented in its owning unit or have an explicit documented supersession with equivalent behavior.',
    'Run a fine-scope ownership diff mapping each oracle file to implementing Rust file; then compile and execute package-specific oracle-derived fixtures.',
    'Mark broad placeholder conclusions superseded; audit nonprincipal compression/placeholders instead.')
add('DQ-011','pipeline-conversion-plugin-apps-shell','mixed-partly-stale',
    'Plugin/apps/shell broad placeholder conclusions are stale, but runtime composition and split chunks remain blockers.',
    'Pre report: 16 broad placeholder production-scope parity defects; 4876 implementation-bearing recursive function-like constructs vs 1276 rendered top-level signatures.',
    'At 57a broad principal scopes are non-placeholder; yet boot/app-boot u093b/u093c/u093d and boot/plugin-manager u094b/u094c remain placeholder-only; register_presets has no production caller outside tests.',
    'critical','plugin-apps-shell; vm2-boot-plugin-system; rust/crates/boot/app-boot u093b/u093c/u093d; rust/crates/boot/plugin-manager u094b/u094c',
    'packages/boot/app-boot/src/profile-resolution/resolver.ts (1072 oracle LOC) and profile-plugins.ts; packages/boot/plugin-manager oracle files',
    'Native boot must resolve profiles, reconcile plugins, mount built-ins/presets and preserve lifecycle/config/disable semantics end to end.',
    'Boot composed native profiles/presets; assert activation, disable conditions, service/tool registration, HMR/disposal and remote/plugin-manager behavior against oracle composition tests.',
    'Supersede broad static-placeholder rows; prioritize composition wiring and fine-scope ownership completion.')
add('DQ-012','pipeline-conversion-ui-conversation-tools','mixed-partly-stale',
    'UI conversation extraction defects remain valid, but six broad exact-placeholder scopes are stale.',
    'Pre report: 6 exact broad placeholder scopes; 38 CSS files excluded; 9 .ts files forced into TSX, 2 with 58 parse errors each; duplicate generated names.',
    'At 57a all 56 broad principal lane scopes are substantive-static-unverified, but 38 nonprincipal fine rows remain placeholder-only.',
    'high','ui-conversation-tools; rust/crates/client/ui-* fine units',
    'packages/client/ui-chat, ui-conversation, ui-approval, fs/tool-fs-search, ptc-runtime/ptc-runtime-node oracle inputs',
    'Conversation/tool UI behavior, tool execution and PTC runtime must be reachable and behaviorally equivalent in the native shell.',
    'Run UI interaction matrix and model/tool execution fixtures; verify parse-sensitive shell/PTC behavior and CSS/visual states.',
    'Re-scope stale placeholder findings to fine units and runtime mounting.')
add('DQ-013','integrated-head-scan','integrated-head-confirmed-gap',
    'Integration answered broad static placeholders but left the fine-grained ownership map largely unconverted.',
    'Pre-integration lane reports scanned lanes.json principal target scopes and often reported broad placeholders.',
    'At 57a: 418/427 principal target rows are substantive/static (97.89%; 9 small-surface remain). Of 235 nonprincipal fine target rows, 222 are placeholder-only (94.47%), covering 310418/329558 oracle LOC in those rows (94.19%) and 44.91% of total manifest oracle LOC.',
    'critical','all migration lanes; 222 unique placeholder unit ids across 64 crates/source packages',
    'rust/migration/manifest.json 472 implementation units / 691152 oracle LOC; lanes.json 427 principal package entries',
    'Each manifest unit/target scope must own a deterministic, traceable Rust implementation for its assigned oracle files, or an explicit supersession record with equivalent implementing path.',
    'Generate an oracle-file-to-Rust-file accountability matrix; fail validation for placeholder-only units and undocumented cross-unit compression.',
    'This is the central integrated delta: do not close migration based on principal-scope non-placeholder scans.')
add('DQ-014','integrated-head-sample-agent-presets','integrated-head-answered-but-unvalidated',
    'Agent preset implementation units are now substantive, but preset runtime mounting/UI reachability is still unproven.',
    'Pre-integration reports treated preset/plugin surfaces as broad placeholder or unimplemented static scope.',
    f"{s('rust/crates/preset/agent-preset/src/units/u102a')}; {s('rust/crates/preset/agent-preset-registry/src/units/u103b')}; {s('rust/crates/client/ui-agent-preset/src/units/u154a')}; {s('rust/crates/client/ui-agent-preset/src/units/u154b')}. register_presets occurrences are only definition/test/re-export; no production caller found. dsh-gpui has zero AgentPreset references.",
    'critical','plugin-apps-shell/support-app-profiles: dsh-preset-agent-preset u102a, dsh-preset-agent-preset-registry u103b; ui-settings-workspace: dsh-client-ui-agent-preset u154a/u154b',
    'packages/preset/agent-preset/src/index.ts:10-33; packages/preset/agent-preset-registry/src/index.ts:118-137 activation and :209-245 remote list/read; packages/client/ui-agent-preset src TSX/stores',
    'All four shipped presets (standard, ptc, minimal, cordis), persona, composition mounting, blank-session selection, Settings/Create-plugin UI and analytics must work end to end.',
    'Boot native web/headless compositions for all 4 presets; run agent-preset-registry oracle tests and UI interaction matrix; assert service/tool registration, selection locking, event projection, analytics and disposal.',
    'Revalidate behavior; do not rely on stale missing-unit claims nor on substantive line counts as parity proof.')
add('DQ-015','integrated-head-sample-built-in-plugins','integrated-head-answered-but-unvalidated',
    'Plugin-manager and Plugins UI now have substantive Rust, but built-in plugin registration/runtime activation remains incomplete.',
    'Pre-integration parity reports listed plugin manager/page target scopes as placeholders.',
    f"{s('rust/crates/boot/plugin-manager/src/units/u094a')}; {s('rust/crates/client/ui-plugin-manager/src/units/u151a')}; u153a/u153b/u153c/u159a are substantive. Yet u094b/u094c and u151b remain placeholder-only; rust/apps/dsh only starts HostState::default serve_until; dsh-gpui dependencies lack plugin/settings UI crates.",
    'critical','plugin-apps-shell/vm2-boot-plugin-system: dsh-boot-plugin-manager u094a-u094c; ui-settings-workspace/vm1-ui-schedule-plugin-manager: dsh-client-ui-plugin-manager u151a/u151b/u153a-u153c/u159a',
    'packages/boot/plugin-manager src; packages/client/ui-plugin-manager src; packages/bundle/base/cordis.patch.yml and web-app/cordis.patch.yml built-in rows',
    'Every built-in plugin row, conditional disable expression, service, tool, settings page and plugin-market/manager lifecycle must activate in the shipped native runtime.',
    'Compose base/web/headless native profiles; compare flattened row activation, service/tool inventory, settings UI, install/uninstall/update/enable behavior and HMR disposal against oracle tests.',
    'Implement/wire runtime registration and complete fine chunks, then revalidate all 230 inventoried plugin surfaces.')
add('DQ-016','integrated-head-sample-model-providers','integrated-head-confirmed-gap',
    'Model/provider conversion is not parity: pi-ai catalog/runtime and DeepSeek auth/endpoint diverge despite substantive helper code.',
    'Pre-integration conversion reports flagged branded/types/providers only as conversion risks; earlier settings reports treated model units as placeholders.',
    f"{s('rust/crates/llm/llm-pi-ai/src/units/u084a')} but u084b/u084c are placeholder-only; provider_data has 10 hardcoded entries while oracle has 42, missing 34 including nvidia. llm-deepseek u087a uses PUBLIC_BASE_URL https://api.deepseek.com at line 15 and bearer_auth at 1210/1311; oracle config.ts:125 uses https://api.deepseek.com/anthropic and api-key auth declares x-api-key at llm-deepseek-api-key/src/index.ts:54. llm u085b/u085c and llm-deepseek u087b remain placeholder-only.",
    'critical','api-model/support-llm-typert: dsh-llm-llm-pi-ai u084a-u084c, dsh-llm-llm-deepseek u087a/u087b, dsh-llm-llm u085a-u085c',
    'packages/llm/llm-pi-ai/src/provider-data.generated.ts:9-42 (42 providers, nvidia at line 32); packages/llm/llm-deepseek/src/config.ts:125; packages/llm/llm-deepseek-api-key/src/index.ts:49-55',
    '42 built-in providers/1614 catalog models, correct endpoints/auth/discovery/login/adapters, DeepSeek Messages/Files behavior, retry/runtime routing and model-switch notices must match the oracle.',
    'Run provider matrix and recorded wire fixtures for every provider; verify NVIDIA presence, endpoint/auth headers, dynamic discovery, streaming, retries, errors and Settings-driven credential flows.',
    'Treat as blocking conversion-quality and product-parity gap; implement missing runtime and fine units before behavior validation can pass.')
add('DQ-017','integrated-head-sample-model-settings-ui','integrated-head-answered-but-unvalidated',
    'Models settings UI units are substantially implemented but still adapter/shell-unbound; some split target scopes remain placeholders.',
    'Pre-integration settings parity claimed u150a/u155-related broad targets were placeholder or unassembled.',
    f"{s('rust/crates/client/ui-settings-models/src/units/u150a')}; {s('rust/crates/client/ui-settings-models/src/units/u155b')}; {s('rust/crates/client/ui-settings-models/src/units/u155c')}. u150b/u150c remain placeholder-only. u155b README lines 5-9 explicitly require host adapters for schema validation, credentials, discovery and overlays; dsh-gpui has no settings references/dependency.",
    'critical','ui-settings-workspace/vm1-ui-settings-models-account: dsh-client-ui-settings-models u150a-u150c/u155a-u155c',
    'packages/client/ui-settings-models/src/client/ModelsSection.tsx, ProviderEditor.tsx, DeepSeekOnboardingDialog.tsx, store.ts and schema operations; packages/client/ui-settings-general welcome notice contract',
    'The Models page must be reachable, editable, credential-aware, discovery-aware, localized, accessible and revision-safe for all providers.',
    'Mount in native Settings and run UI interaction plus provider/credential/schema oracle fixtures; verify drafts, validation, onboarding, masking, overlays, keyboard/focus and error states.',
    'Wire shell/adapters and resolve/document u150b/u150c supersession before final parity validation.')
add('DQ-018','integrated-head-sample-general-settings','integrated-head-confirmed-gap',
    'General settings is compressed into a sibling unit and formally incomplete; it is not reachable in the shipped shell.',
    'Pre-integration scan saw broad placeholder/static scope; integration later added u158a implementation.',
    f"{s('rust/crates/client/ui-settings-general/src/units/u158a')}; u158b and u158c remain placeholder-only at line 3. u158a does implement portions of document/update/channel state, but oracle u158b is 1775 LOC and u158c is 763 LOC, so ownership mapping is not deterministic. rust/apps/dsh-gpui/Cargo.toml lines 12-16 has no settings dependencies and main.rs actions lines 23-33 has no settings.open; grep found zero settings matches under rust/apps/dsh-gpui/src.",
    'critical','ui-settings-workspace/vm1-ui-settings-models-account: dsh-client-ui-settings-general u158a-u158c',
    'packages/client/ui-settings-general/src/client/GeneralSection.tsx:14-19 renders settings.general.item; settings-document-store.ts:19-70 owns mirror/open behavior; manifest assigns u158b 1775 LOC and u158c 763 LOC',
    'Complete General settings including shell chrome, slots, version/update/channel/developer tools, settings-document action, persistence and interaction states must be reachable and behaviorally equivalent.',
    'Open native Settings/General and execute oracle-derived interaction tests for every row/control, shell action, desktop update state and document-open behavior; compare screenshots/accessibility/focus.',
    'Complete or explicitly remap u158b/u158c and mount Settings in dsh-gpui before parity signoff.')
add('DQ-019','integrated-head-sample-settings-more','integrated-head-confirmed-gap',
    'Settings/More product surfaces remain unreachable even where feature libraries exist.',
    'Pre-integration parity-settings-more report contained stale per-scope placeholder examples, but its runtime-mounting conclusion remains directionally valid.',
    'Integrated dsh-gpui dependencies are only dsh-ui-prelude, gpui, dsh-host, tokio (Cargo.toml:12-16); actions at main.rs:23-33 omit settings/more; keybindings lines 873-880 contain no settings.open. grep found zero settings or AgentPreset references in rust/apps/dsh-gpui/src.',
    'critical','ui-settings-workspace + ui-foundation + app shell owner; rust/apps/dsh-gpui',
    'Oracle Settings/More inventory in parity-settings-more-complete/parity-matrix.json: 118 surfaces across 9 categories',
    'Every Settings and More surface—not a subset—must be reachable through the native product, dynamic slot/factory composition preserved.',
    'Run the 118-surface Settings/More matrix end to end in the native app, including plugins, models, account, presets, remote connection, shell, automation, empty/loading/error/accessibility/persistence cases.',
    'Integrate the app shell first; then re-run surface inventory because pre-integration per-scope status rows are stale.')
add('DQ-020','integrated-head-sample-core-runtime','integrated-head-confirmed-gap',
    'Core runtime integration is compressed and incomplete at fine-unit granularity.',
    'Pre-integration core conversion report measured pipeline coverage, not integrated implementation coverage.',
    f"{s('rust/crates/core/agent-loop/src/units/u029a')} is only 373 Rust lines for 2066 oracle LOC; {s('rust/crates/core/session/src/units/u023a')} is substantive but u023b/u023c are placeholder-only; core/tools u022b is placeholder-only.",
    'critical','core-runtime/vm2-core-agent-loop: dsh-core-agent-loop u029a, dsh-core-session u023a-u023c, dsh-core-tools u022a/u022b',
    'packages/core/agent-loop/src/index.ts and runtime-context/inbox files; packages/core/session/src/index.ts; packages/core/tools/src/index.ts plus oracle tests',
    'Agent-loop turns, inbox ordering, interruption/cancellation, tool registration/execution, session events, prompts and disposal must match model-visible oracle behavior.',
    'Replay session snapshots and core unit/e2e oracle tests through native runtime; assert event ordering, model-visible reconstruction, cancellation/disposal and error containment.',
    'Map compressed behavior back to assigned units and complete placeholders before relying on integrated line counts.')
add('DQ-021','integrated-head-sample-api-gateway','integrated-head-answered-but-unvalidated',
    'Gateway/API implementation exists at integrated head, but behavioral parity defects remain open.',
    'Pre-integration implementation readiness treated missing/incomplete gateway units as blockers.',
    f"{s('rust/crates/api/gateway/src/units/u001')}. completed-baseline-parity-audit at integrated head reports missing permessage-deflate compression, binary attachment representation and exact JavaScript negative-zero behavior.",
    'critical','api-model: dsh-api-gateway u001',
    'packages/api/gateway/src/stream-protocol.ts, stream-server.ts, client/stream-client.ts and journal/stream tests',
    'Wire protocol must preserve framing, compression negotiation, binary attachment representation, numeric edge cases, stream ordering, cancellation and reconnection semantics.',
    'Run wire-protocol fixture matrix against TypeScript gateway and Rust gateway, including compression, binary frames, negative zero, malformed input, cancellation and reconnect.',
    'Behaviorally revalidate and fix known drift; static substantive status is not an answer.')
add('DQ-022','integrated-head-scan','integrated-head-answered-but-unvalidated',
    'Placeholder text alone is no longer reliable evidence: some substantive units retain stale placeholder comments.',
    'Pre-integration scans often classified scopes by exact placeholder marker in mod.rs.',
    'At 57a only 2 substantive scopes retain the exact placeholder sentence: experimental/client-ui-forge u048a (12701 Rust lines) and experimental/webworker-runtime u052a (1099 Rust lines); both are not placeholder-only.',
    'medium','experimental-b/vm1-experimental-webworker-timeline: dsh-experimental-client-ui-forge u048a and dsh-experimental-webworker-runtime u052a',
    'packages/experimental/client-ui-forge and packages/experimental/webworker-runtime oracle inputs',
    'Migration status classification must inspect recursive implementation content and oracle-file ownership, not only mod.rs marker text.',
    'Static scanner must report marker-only, substantive-with-stale-marker, and file-accountability status separately; spot-check behavior with package tests.',
    'Update validation methodology; clean stale comments only through owning implementation lanes, not this support artifact.')
add('DQ-023','pipeline-conversion-ui-settings-workspace','valid-pipeline-semantics',
    'UI/settings extraction and flat rendering are mechanically unsafe.',
    '652 assigned files; 87 CSS excluded; 565/565 supported inputs extracted; 120 duplicate flat definitions, 715 omitted variable statements, 62 classes, 122 interface methods, lossy type algebra, opaque JSX and no diagnostics/source spans.',
    'Pipeline unchanged; current integrated implementations were handwritten/integrated and do not invalidate extraction findings.',
    'high','rust/tools + lane ui-settings-workspace',
    'packages/client/ui-settings*, ui-workspace, ui-plugin-manager oracle inputs',
    'Generated conversion artifacts must be collision-free, source-spanned, diagnostic, asset-aware and semantically lossless enough for deterministic review.',
    'Run lane bundle and compare machine-readable coverage index; require all source constructs accounted for with explicit status.',
    'Fix pipeline before using it as a deterministic migration contract.')
add('DQ-024','pipeline-conversion-ui-foundation','valid-pipeline-semantics',
    'Silent skeleton omission is a migration-blocking failure mode.',
    'ui-foundation: 75 classes/611 methods never rendered; 972 variable statements omitted; no marker in output/index for dropped constructs.',
    'Same renderer dispatch remains unchanged at 57a.',
    'critical','rust/tools/ts2rust-skeleton.mjs (pipeline toolchain)',
    'packages/client/ui-primitives, ui-theme, ui-trajectory, client/store oracle inputs',
    'Every unconverted construct must appear in coverage output with reason and owner; silence is unacceptable.',
    'Diff AST construct inventory against skeleton index; require 100% accounted status and zero silent drops.',
    'Add coverage ledger and fail the bundle on unaccounted behavior-bearing constructs.')
add('DQ-025','all-pipeline-reports','revalidation-required',
    'Integrated Rust is substantial but almost entirely behaviorally unverified by this audit class.',
    'Pre-integration reports validated extractor/skeleton behavior only; integration reports explicitly avoided broad compilation.',
    'At 57a 430 fine target rows are substantive/static (428 clean + 2 stale-marker), 374/430 have inline test markers, but no broad compile/test was run in this audit and static markers do not prove oracle equivalence.',
    'critical','all crates/units',
    'Oracle checkout 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 package tests, snapshots and recorded sessions',
    'Native implementation must compile, pass unit/integration tests and reproduce oracle behavior/session/wire/UI outputs.',
    'Owned validation lanes must run focused cargo checks/tests plus oracle-derived fixtures; no broad compile was run here by constraint.',
    'Treat every substantive-static-unverified row as requiring behavior validation, especially product-critical seams.')

# Compact CSV rows.
csv_path = OUT / 'staleness-matrix.csv'
with csv_path.open('w', newline='') as f:
    fields = ['id','report','classification','severity','conclusion','pre_integration_evidence','integrated_head_evidence','crate_unit_ownership','oracle_evidence','expected_behavior','validation_oracle','required_action']
    w = csv.DictWriter(f, fieldnames=fields)
    w.writeheader()
    for row in matrix:
        w.writerow({k: row[k] for k in fields})

integrated_counts = {
    'manifest_implementation_units': scan['manifest_implementation_units'],
    'manifest_target_scope_rows': scan['manifest_target_scope_rows'],
    'status_counts': scan['status_counts'],
    'placeholder_or_missing_count': scan['placeholder_or_missing_count'],
    'placeholder_or_missing_percent_of_target_rows': round(scan['placeholder_or_missing_count'] / scan['manifest_target_scope_rows'] * 100, 2),
    'placeholder_oracle_loc': sum(r['oracle_loc'] for r in scan['rows'] if r['implementation_status'] == 'placeholder-only'),
    'total_oracle_loc': sum(r['oracle_loc'] for r in scan['rows']),
    'placeholder_oracle_loc_percent': round(sum(r['oracle_loc'] for r in scan['rows'] if r['implementation_status'] == 'placeholder-only') / sum(r['oracle_loc'] for r in scan['rows']) * 100, 2),
    'substantive_static_unverified_count': scan['substantive_static_unverified_count'],
    'substantive_with_test_marker_count': sum(1 for r in scan['rows'] if r['implementation_status'].startswith('substantive') and r['rust_test_marker_count'] > 0),
    'principal_target_rows': len(principal_rows),
    'principal_status_counts': status_counts(principal_rows),
    'principal_substantive_count': sum(1 for r in principal_rows if r['implementation_status'].startswith('substantive')),
    'principal_substantive_percent': round(sum(1 for r in principal_rows if r['implementation_status'].startswith('substantive')) / len(principal_rows) * 100, 2),
    'nonprincipal_target_rows': len(nonprincipal_rows),
    'nonprincipal_status_counts': status_counts(nonprincipal_rows),
    'nonprincipal_placeholder_count': sum(1 for r in nonprincipal_rows if r['implementation_status'] == 'placeholder-only'),
    'nonprincipal_placeholder_percent': round(sum(1 for r in nonprincipal_rows if r['implementation_status'] == 'placeholder-only') / len(nonprincipal_rows) * 100, 2),
    'nonprincipal_oracle_loc': sum(r['oracle_loc'] for r in nonprincipal_rows),
    'nonprincipal_placeholder_oracle_loc': sum(r['oracle_loc'] for r in nonprincipal_rows if r['implementation_status'] == 'placeholder-only'),
    'nonprincipal_placeholder_oracle_loc_percent': round(sum(r['oracle_loc'] for r in nonprincipal_rows if r['implementation_status'] == 'placeholder-only') / sum(r['oracle_loc'] for r in nonprincipal_rows) * 100, 2),
    'by_original_lane': scan['by_original_lane'],
}

sample_scopes = [
    scope('rust/crates/preset/agent-preset/src/units/u102a'),
    scope('rust/crates/preset/agent-preset-registry/src/units/u103b'),
    scope('rust/crates/client/ui-agent-preset/src/units/u154a'),
    scope('rust/crates/client/ui-agent-preset/src/units/u154b'),
    scope('rust/crates/boot/plugin-manager/src/units/u094a'),
    scope('rust/crates/boot/plugin-manager/src/units/u094b'),
    scope('rust/crates/client/ui-plugin-manager/src/units/u151a'),
    scope('rust/crates/client/ui-plugin-manager/src/units/u151b'),
    scope('rust/crates/llm/llm-pi-ai/src/units/u084a'),
    scope('rust/crates/llm/llm-pi-ai/src/units/u084b'),
    scope('rust/crates/llm/llm/src/units/u085a'),
    scope('rust/crates/llm/llm/src/units/u085b'),
    scope('rust/crates/llm/llm-deepseek/src/units/u087a'),
    scope('rust/crates/llm/llm-deepseek/src/units/u087b'),
    scope('rust/crates/client/ui-settings-models/src/units/u150a'),
    scope('rust/crates/client/ui-settings-models/src/units/u150b'),
    scope('rust/crates/client/ui-settings-models/src/units/u155b'),
    scope('rust/crates/client/ui-settings-general/src/units/u158a'),
    scope('rust/crates/client/ui-settings-general/src/units/u158b'),
    scope('rust/crates/client/ui-settings-general/src/units/u158c'),
    scope('rust/crates/core/agent-loop/src/units/u029a'),
    scope('rust/crates/core/session/src/units/u023a'),
    scope('rust/crates/core/session/src/units/u023b'),
    scope('rust/crates/core/tools/src/units/u022a'),
    scope('rust/crates/core/tools/src/units/u022b'),
    scope('rust/crates/api/gateway/src/units/u001'),
]

report_json = {
    'schema': 'dsh-vm3-conversion-quality-integrated-delta-v1',
    'lane': 'conversion-quality-integrated-delta',
    'status': 'complete-with-gaps',
    'generated_at': datetime.now(timezone.utc).isoformat(),
    'baselines': {
        'pre_integration_report_baseline': pre,
        'integrated_head': head,
        'oracle_checkout': '/Users/devin/repos/deepseek-harness',
        'oracle_revision': '4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
        'rewrite_checkout': '/Users/devin/repos/deepseek-harness-gpui',
    },
    'method': {
        'read_only': True,
        'production_or_oracle_files_modified': 0,
        'git_mutations': 0,
        'broad_compilation_run': False,
        'integrated_scan_script': 'rust/migration/vm3-support/conversion-quality-integrated-delta/scan_integrated_head.py',
        'note': 'Static integrated-head scan classifies structure/ownership, not behavioral parity. Principal means lanes.json package target_scope; nonprincipal means additional fine manifest target scopes.'
    },
    'pipeline_tool_delta': {
        'rust_tools_files_changed_4e267_to_57a': 0,
        'rust_crates_files_changed_4e267_to_57a': 1157,
        'rust_crates_apps_diff_shortstat': '1171 files changed, 367555 insertions(+), 29699 deletions(-)',
        'controlling_integrated_pipeline_audit': 'pipeline-ir-construct-coverage/README.md baseline note: tools diff empty and validation commands rerun at 57a22bc1c9',
    },
    'pipeline_report_audit': pipeline_reports,
    'integrated_head_static_counts': integrated_counts,
    'staleness_matrix_rows': matrix,
    'integrated_head_samples': sample_scopes,
    'already_answered_by_57a22bc1c9': [
        'Pipeline-source semantics are answered for the integrated head: pipeline-ir-construct-coverage reran at 57a and the rust/tools diff from 4e267 to 57a is empty.',
        'Broad principal-scope placeholder scans are stale: 418/427 lanes.json principal target rows now have substantive static content; zero are placeholder-only.',
        'Several explicitly cited pre-integration placeholders are now substantive: boot/plugin-manager u094a (2101 lines), ui-settings-models u150a (3243), ui-settings-account u152a (219), remote-connection u134a (1281), ui-schedule u148a (9492), ui-plugin-manager u151a (517), preset registry/persona/ui units.',
        'Placeholder-marker-only classification is answered as insufficient: two substantive units retain stale marker text, while many formal placeholder units are compressed into siblings.'
    ],
    'must_be_revalidated': [
        'Compile and unit/integration test status for all substantive-static-unverified scopes; this audit ran no broad compilation by constraint.',
        'Oracle-file-to-Rust-file accountability for every nonprincipal fine unit, especially where behavior was compressed into principal sibling scopes.',
        'End-to-end native composition for base/web/headless profiles, all four presets, built-in plugins, Settings/More and dsh-gpui mounting.',
        'Provider matrix: 42 oracle providers/1614 catalog models, DeepSeek endpoint/auth/Files/discovery/runtime/retry semantics.',
        'Core agent-loop/session/tools cancellation, disposal, ordering and model-visible session reconstruction.',
        'API gateway wire protocol, compression, binary attachment and JavaScript numeric edge behavior.',
        'UI behavior/visual/accessibility localization matrix once the shell mounts Settings/More/conversation surfaces.'
    ],
    'blocking_conversion_quality_gaps': [
        {'gap': 'nondeterministic IR', 'evidence': 'generatedAt wall clock at ts2rust-extract.mjs:136', 'severity': 'critical'},
        {'gap': 'silent construct omission/no coverage ledger', 'evidence': 'renderer drops classes/variables/interface methods without diagnostics', 'severity': 'critical'},
        {'gap': 'export/import topology incomplete', 'evidence': '0/92 controlled barrel entries; 61 cyclic SCCs/195 files; no graph stage', 'severity': 'critical'},
        {'gap': 'type semantics corruption', 'evidence': '8/41 pass, 27/41 fail, upperCamel fallthrough at skeleton line 52', 'severity': 'critical'},
        {'gap': 'callable behavior coverage low', 'evidence': 'core all implementation function-like skeleton coverage 1719/5361 (32.06%); function/class audit class callables absent', 'severity': 'critical'},
        {'gap': 'TSX/JSX and assets unsafe', 'evidence': '41 .ts files misclassified by heuristic; 2873 hidden JSX nodes; CSS filtered by ts2rust_bundle.py:50', 'severity': 'critical'},
        {'gap': 'oracle fixtures absent', 'evidence': 'pipeline_fixture_emitter_count=0 and 0 test/spec inputs in 4144 lane references', 'severity': 'critical'},
        {'gap': 'integrated ownership compression', 'evidence': '222/235 nonprincipal fine rows placeholder-only, representing 310418 oracle LOC', 'severity': 'critical'},
        {'gap': 'product runtime unmounted', 'evidence': 'dsh-gpui has no settings/AgentPreset references and dependencies omit feature crates', 'severity': 'critical'}
    ],
    'critical_findings': [
        'The integrated head invalidates broad pre-integration implementation-placeholder conclusions but does not close migration: 222 fine target rows remain placeholder-only and cover 44.91% of total manifest oracle LOC.',
        'The dominant new defect is ownership compression/traceability loss: principal units are substantive while sibling assigned chunks remain placeholders, sometimes containing portions of sibling behavior.',
        'Pipeline semantics conclusions remain valid because rust/tools is unchanged and pipeline-ir-construct-coverage was rerun at 57a; deterministic mechanical conversion is still blocked.',
        'Nehal-required surfaces are not parity-complete: presets/plugins/models/General/Settings-More have substantive fragments but critical runtime wiring/provider/placeholder gaps.'
    ],
    'artifacts': [
        'integrated-delta-report.json',
        'staleness-matrix.csv',
        'revalidation-plan.md',
        'README.md',
        'integrated-head-static-scan.json',
        'scan_integrated_head.py',
        'generate_delta_artifacts.py',
        'structured-output.json'
    ]
}
(OUT / 'integrated-delta-report.json').write_text(json.dumps(report_json, indent=2) + '\n')

# Revalidation plan markdown.
plan = f"""# Conversion-quality integrated delta revalidation plan

Integrated head audited: `{head}` (`57a22bc1c9`). Pre-integration pipeline baseline: `{pre}`. Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

This pass was read-only. It did not edit production `rust/crates`, manifests, workspace/ownership files, `rust/tools`, oracle files, or git state, and it did not run broad compilation.

## 1. What 57a22bc1c9 already answers

- **Pipeline semantics are current evidence, not stale.** `pipeline-ir-construct-coverage` was rerun at `57a22bc1c9`; its README records an empty diff for `rust/tools/TS2RUST.md`, `ts2rust-extract.mjs`, `ts2rust-skeleton.mjs`, and `ts2rust_bundle.py` from `4e26708c6` to integrated head. Independently, `git diff --name-only 4e26708c6..57a22bc1c9 -- rust/tools` has **0 files**.
- **Broad pre-integration placeholder scans are stale.** At integrated head, **418/427 principal lanes.json target rows (97.89%)** are substantive static content; **0** are placeholder-only. Nine are small surfaces requiring review and two substantive rows retain stale placeholder comments.
- **Named former placeholders now have substantive content.** Examples: `boot/plugin-manager u094a` 2101 lines, `ui-settings-models u150a` 3243 lines, `ui-settings-account u152a` 219 lines, `remote-connection u134a` 1281 lines, `ui-schedule u148a` 9492 lines, `ui-plugin-manager u151a` 517 lines, plus preset registry/persona/UI units.
- **Marker-only status is unreliable.** `client-ui-forge u048a` (12,701 lines) and `webworker-runtime u052a` (1,099 lines) still contain the exact placeholder sentence in `mod.rs` but are substantive; conversely many four-line placeholder units are real gaps.

## 2. What is stale in the pipeline reports

The stale portions are implementation-dependent production-scope conclusions, especially broad target-scope placeholder/product-parity rows in:

- `pipeline-conversion-experimental-b` — pre: 24/49 broad targets placeholder; integrated: broad principal scopes are substantive or small, though fine chunks remain defective.
- `pipeline-conversion-plugin-apps-shell` — pre: 16 broad placeholder defects; integrated: broad principal scopes non-placeholder, but boot/plugin split chunks and runtime composition remain blockers.
- `pipeline-conversion-ui-conversation-tools` — pre: 6 exact broad placeholder scopes; integrated: all 56 principal scopes substantive, but 38 nonprincipal rows remain placeholder-only.
- `pipeline-conversion-ui-settings-workspace` and downstream Settings parity summaries that cite `u150a`, `u152a`, `u151a`, `u134a`, or `u148a` as placeholders. Those citations are stale at 57a.

Do not use those rows to close or re-open implementation status without a fresh fine-grained ownership scan.

## 3. What remains valid pipeline/source-extraction evidence

Because `rust/tools` is unchanged, these remain valid and blocking:

1. **Nondeterminism:** `ts2rust-extract.mjs:136` emits wall-clock `generatedAt`; repeated IR bytes differ.
2. **Export identity/topology:** export declarations/assignments are raw-only; variable exports collapse to `FirstStatement`; no dependency graph, cycle detection or topological order exists.
3. **Callable coverage:** classes, constructors, methods/accessors, arrows, object-literal methods, generators and overload relationships are extracted incompletely or not rendered.
4. **Type semantics:** unions/intersections/brands/generics/utility types/discriminated unions/optional and function types are corrupted or erased; the 41-case corpus passed only 8 cases.
5. **TSX/JSX:** the `</`/`/>` heuristic misclassifies `.ts` files; expression-contained JSX remains opaque; CSS/assets are filtered without an asset manifest.
6. **Fixtures:** the pipeline emits zero behavior fixtures and lane inputs carry zero test/spec files.
7. **Silent omissions:** skeleton outputs lack a complete machine-readable coverage ledger, source spans, owner IDs and fail-loud diagnostics.

## 4. Integrated-head delta that blocks deterministic migration

The central new finding is **ownership compression without traceability**:

- Manifest rows scanned: **662 target-scope rows** across **472 implementation units**.
- Placeholder-only rows: **222/662 (33.53%)**, covering **310,418/691,152 oracle LOC (44.91%)**.
- Principal rows: **427**; 418 substantive/static, 9 small-surface, **0 placeholder-only**.
- Nonprincipal fine rows: **235**; **222 placeholder-only (94.47%)**, covering **310,418/329,558 nonprincipal oracle LOC (94.19%)**.
- Placeholder rows span **222 unique unit IDs** and **64 crates/source packages**.

This means integration made broad package-entry scopes look complete while leaving most fine split chunks formally empty. In sampled cases (`ui-settings-general`, `ui-settings-models`, `boot/app-boot`, `plugin-manager`, core session/tools), portions of the missing chunk behavior appear compressed into sibling principal units. That may be useful implementation work, but it is not deterministic migration ownership: an auditor cannot mechanically prove which Rust file implements each assigned oracle file.

## 5. Product-critical samples at 57a22bc1c9

| Surface | Integrated evidence | Verdict |
|---|---|---|
| Agent presets | `preset/agent-preset u102a` 216 lines; registry `u103b` 1800; UI `u154a` 3516/`u154b` 4587. `register_presets` has no production caller outside tests; `dsh-gpui` has zero `AgentPreset` references. | static implementation present; runtime parity unproven/blocking |
| Built-in plugins | `boot/plugin-manager u094a` 2101 and UI units substantive, but `u094b/u094c` and `u151b` placeholder-only; `rust/apps/dsh` starts only `HostState::default` host service. | incomplete composition/activation |
| Models/providers | pi-ai `u084a` 431 lines but `u084b/u084c` placeholders; Rust has 10 hardcoded provider entries vs oracle 42 and misses NVIDIA; DeepSeek endpoint/auth diverge. | critical parity defect |
| Models settings | `u150a` 3243, `u155b` 7369, `u155c` 4694 substantive; `u150b/u150c` placeholders; `u155b/README.md:5-9` still requires host adapters. | substantial fragments, unbound/unvalidated |
| General settings | `u158a` 2330 substantive; `u158b` 1775 oracle LOC and `u158c` 763 oracle LOC remain 4-line placeholders; no `settings` reference in `dsh-gpui`. | ownership compression + unreachable surface |
| Settings/More | `dsh-gpui/Cargo.toml:12-16` has only prelude/gpui/host/tokio; `main.rs:23-33` actions omit Settings/More; keybindings `main.rs:873-880` have no `settings.open`. | product runtime absent |
| Core runtime | agent-loop `u029a` 373 lines for 2066 oracle LOC; session `u023b/u023c` and tools `u022b` placeholders. | compressed/incomplete |
| API gateway | `u001` 7956 lines/16 files substantive; integrated baseline audit still reports compression, binary attachment and negative-zero drift. | requires behavioral correction/validation |

## 6. Revalidation sequence

### P0 — accountability before more conversion

1. Generate an oracle-file → manifest unit → owner lane/support lane → implementing Rust file matrix for all 4,144 manifest file references.
2. For each of the 222 placeholder-only rows, choose exactly one disposition:
   - implement in-place;
   - document supersession by an exact implementing Rust file/range and update ownership metadata through the owning process;
   - or explicitly retire the oracle behavior with product approval (not expected for required scope).
3. Fail validation on undocumented cross-unit compression. Line count is not evidence of parity.

### P1 — deterministic conversion pipeline

1. Remove wall-clock bytes from deterministic IR or isolate nondeterministic metadata.
2. Implement structured export/import graph and stable topological/cycle output.
3. Add a complete construct coverage ledger: every AST behavior/type/UI construct gets `converted`, `deferred`, `unsupported`, or `rejected` plus owner/source span/reason.
4. Replace type fallthrough with explicit lowering and hard diagnostics.
5. Parse TS/TSX by extension; structurally recurse into JSX expressions; carry CSS/asset manifests.
6. Emit oracle fixture references and machine-readable validation harness manifests.

### P1 — compile and product wiring

1. Run owned compile/test validation outside this constrained support lane. Start with the crates implicated above, then the workspace gate.
2. Wire native composition: base/web/headless profile boot, built-in plugin registry, preset registry/mounter, conditional `!!js` bridge, and service/tool registration.
3. Mount Settings/More in `dsh-gpui`; add dependencies/routes/actions/keybindings and preserve dynamic slot/factory composition.

### P1 — Nehal-required product surfaces

- **Agent presets:** all four presets (`standard`, `ptc`, `minimal`, `cordis`), persona, remote list/read/select, blank-session locking, composition inventory, analytics, Settings/Create-plugin UI and disposal.
- **Built-in plugins:** all 230 inventoried plugin surfaces/271 bundle rows, conditional rows, tools/services/settings exposure, plugin manager/market lifecycle.
- **Models/providers:** all 42 providers/1,614 catalog models including NVIDIA, DeepSeek `/anthropic` + `x-api-key` behavior, Files/discovery/auth/retry/runtime and model-switch notices.
- **General settings and Settings/More:** complete 118-surface matrix with reachability, persistence, accessibility, keyboard/focus, loading/error/empty states and localization.

### P2 — behavior oracle replay

Use focused oracle-derived fixtures rather than broad uncontrolled tests:

- core session snapshots/model-visible reconstruction;
- gateway wire-protocol frames including compression/binary/negative-zero/cancellation;
- LLM provider recorded streams and error/retry matrices;
- plugin lifecycle/HMR/disposal composition tests;
- UI interaction screenshots and accessibility matrix after mounting.

## 7. Acceptance gates

A deterministic migration claim should not be accepted until all are true:

- 0 unexplained placeholder-only target rows; every supersession explicit and machine-readable.
- Byte-identical repeated pipeline output for identical input.
- 100% construct accountability; 0 silent drops.
- Export/specifier/default/type-only coverage 100% in controlled and oracle barrel fixtures.
- Type corpus: 0 invalid Rust and 0 silent semantic corruption.
- Native boot composes required profiles/presets/plugins and exposes Settings/More in `dsh-gpui`.
- Focused oracle behavior fixtures pass for the product-critical surfaces above.
"""
(OUT / 'revalidation-plan.md').write_text(plan)

readme = f"""# Conversion-quality integrated delta

Status: **complete-with-gaps**  
Integrated baseline: `{head}` (`57a22bc1c9`)  
Pre-integration pipeline baseline: `{pre}`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Bottom line

The old pipeline reports split cleanly into two kinds of evidence:

1. **Pipeline/source-extraction semantics remain valid.** `rust/tools` changed zero files from `4e26708c6` to `57a22bc1c9`, and `pipeline-ir-construct-coverage` explicitly reran its validation at the integrated head.
2. **Implementation-dependent pre-integration placeholder conclusions are often stale.** Broad principal scopes were filled during integration, but the integrated head now shows a different blocker: fine-grained unit compression and incomplete ownership traceability.

Exact integrated static counts:

- **662** manifest target-scope rows, **472** implementation units.
- **222/662 (33.53%)** rows are placeholder-only, covering **310,418/691,152 oracle LOC (44.91%)**.
- Principal `lanes.json` rows: **418/427 (97.89%)** substantive static, **0 placeholder-only**.
- Nonprincipal fine rows: **222/235 (94.47%)** placeholder-only, covering **94.19%** of nonprincipal oracle LOC.
- **430** rows are substantive static but unverified; **374** of those have inline test markers. No broad compile/test was run here.

## Required reading order

1. `integrated-delta-report.json` — machine-readable audit, report classifications, counts, samples, blockers.
2. `staleness-matrix.csv` — compact row-level classification with oracle/Rust evidence, severity, ownership, expected behavior, and validation oracle.
3. `revalidation-plan.md` — actionable ordered plan.
4. `integrated-head-static-scan.json` — raw static target-scope scan.
5. `scan_integrated_head.py` / `generate_delta_artifacts.py` — reproducible artifact generators.

## Critical caveats

- This is static validation support. It does **not** prove compilation or behavior.
- `substantive-static-unverified` means non-placeholder Rust exists; it is not parity.
- A placeholder-only unit can have some behavior compressed into a sibling. That does not clear the defect unless ownership metadata explicitly maps the oracle files to the implementing Rust files.
- Nehal-required agent presets, built-in plugins, models/providers, General settings, and Settings/More are all still incomplete or unvalidated at product runtime level.
"""
(OUT / 'README.md').write_text(readme)

structured = {
    'lane': 'conversion-quality-integrated-delta',
    'status': 'complete-with-gaps',
    'summary': 'Audited all 15 pipeline-* reports against integrated head 57a22bc1c9. Pipeline/source-extraction conclusions remain valid because rust/tools is unchanged and pipeline-ir-construct-coverage was rerun at 57a; broad pre-integration implementation-placeholder conclusions are largely stale. Integrated static scan of 662 target-scope rows found 418/427 principal rows substantive but 222/235 nonprincipal fine rows placeholder-only, covering 310418/691152 oracle LOC (44.91%). Product-critical presets/plugins/models/General/Settings-More have substantive fragments but remain unwired, divergent, or unvalidated.',
    'artifacts': [
        str(OUT / 'integrated-delta-report.json'),
        str(csv_path),
        str(OUT / 'revalidation-plan.md'),
        str(OUT / 'README.md'),
        str(OUT / 'integrated-head-static-scan.json'),
        str(OUT / 'scan_integrated_head.py'),
        str(OUT / 'generate_delta_artifacts.py'),
        str(OUT / 'structured-output.json'),
    ],
    'critical_findings': 'Central delta: integration answered broad static placeholders (0/427 principal rows placeholder-only) but did not close deterministic migration: 222 fine target rows remain placeholder-only across 64 crates/source packages, covering 44.91% of manifest oracle LOC; ownership compression into sibling units is undocumented. Conversion pipeline remains nondeterministic and lossy (generatedAt, exports/graph, types, callables, JSX/CSS, fixtures, silent omissions). Nehal-required surfaces are not parity-complete: dsh-gpui has no Settings/AgentPreset references; pi-ai has 10 hardcoded provider entries vs oracle 42 and misses NVIDIA; DeepSeek endpoint/auth diverge; preset registration lacks a production caller. No broad compile/test was run by constraint.',
}
(OUT / 'structured-output.json').write_text(json.dumps(structured, indent=2) + '\n')

print(json.dumps({
    'wrote': [str(p) for p in [OUT/'integrated-delta-report.json', csv_path, OUT/'revalidation-plan.md', OUT/'README.md', OUT/'structured-output.json']],
    'matrix_rows': len(matrix),
    'pipeline_reports': len(pipeline_reports),
    'status': report_json['status'],
}, indent=2))
