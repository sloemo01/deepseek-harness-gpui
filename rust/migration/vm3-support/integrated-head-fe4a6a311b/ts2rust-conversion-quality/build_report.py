import json
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/ts2rust-conversion-quality')

defects=[
{
'id':'TS2RUST-FE4A6A311B-001','title':'SettingsForms service lifecycle, enumeration, legacy import, and persistence boundary are missing','severity':'critical','confidence':'high','area':'settings',
'rustPaths':['rust/crates/settings/settings/src/units/u041a/mod.rs'],
'oraclePaths':['packages/settings/settings/src/index.ts','packages/settings/settings/src/types.ts'],
'evidence':[
'Oracle `SettingsForms` is a Cordis `Service` with `configEditor`/`profileContext` injection, close/invalidation handling, config-reload subscription, and loader-settled legacy import at packages/settings/settings/src/index.ts:223-235.',
'Oracle imports `settings.yaml` by renaming it before section import at packages/settings/settings/src/index.ts:241-258, enumerates live plugin form descriptors and emits revision updates at lines 302-340, and writes through `configEditor.edit` with revision checks at lines 391-423.',
'Rust u041a implements only in-memory `SettingsDocument` merge/update/mutate behavior at rust/crates/settings/settings/src/units/u041a/mod.rs:447-656 plus a wire view at lines 658-672. Static inspection found no `SettingsForms`, `configure`, `describe`, `importLegacyDocument`, `documentPath`, or `prepareDocument` implementation in that unit.'
],
'userImpact':'Settings surfaces cannot enumerate live plugin configuration, preserve/import legacy settings, interact with the active profile document, or publish correct revision/document updates through the service contract; edits represented by the in-memory port are not sufficient for product settings behavior.',
'remediationScope':'settings-service-completion','estimatedLaneSize':'large','dependencies':['Cordis service lifecycle and effects seam','configEditor/profileContext/profile document seam','settings-controller integration contract']},
{
'id':'TS2RUST-FE4A6A311B-002','title':'Two divergent public Session surface/tool-history ports coexist in sibling units','severity':'critical','confidence':'high','area':'session-runtime',
'rustPaths':['rust/crates/core/session/src/units/u023a/mod.rs','rust/crates/core/session/src/units/u023a/surface.rs','rust/crates/core/session/src/units/u023a/tool_history.rs','rust/crates/core/session/src/units/u023b/mod.rs','rust/crates/core/session/src/units/u023b/surface.rs','rust/crates/core/session/src/units/u023b/tool_history.rs'],
'oraclePaths':['packages/core/session/src/index.ts','packages/core/session/src/surface.ts','packages/core/session/src/tool-history.ts','packages/core/session/src/types.ts'],
'evidence':[
'u023a claims the full runtime port including surface/tool-history/preparation at rust/crates/core/session/src/units/u023a/mod.rs:1-4 and publicly reexports its own `fold_surface`/`ToolHistoryProjection` at lines 30-35.',
'u023a/surface.rs explicitly says plugin-owned projection callbacks are outside the unit at lines 3-8 and exposes a standalone `fold_surface` at line 361.',
'u023b publicly exports a different surface API with `SessionMessageProjection`, shared projection registries, `SurfaceManager`, `derive_event_message`, and `fold_surface` at rust/crates/core/session/src/units/u023b/mod.rs:9-18; the trait is at u023b/surface.rs:43-61 and the richer fold starts at line 899.',
'u023a/tool_history.rs and u023b/tool_history.rs define same-named but structurally different `ToolHistoryProjection` types over different event/sequence representations (u023a lines 24-41; u023b lines 56-70).'
],
'userImpact':'Consumers can silently choose incompatible folds of the same durable session log. One path lacks plugin-owned message projection semantics, so image offload or future projection events can produce different model-visible history, tool availability, or validation failures depending on the import path.',
'remediationScope':'session-surface-unification','estimatedLaneSize':'large','dependencies':['choose canonical SessionEvent/EventEnvelope representation','plugin projection registry ownership','downstream consumer migration']},
{
'id':'TS2RUST-FE4A6A311B-003','title':'SessionPreparation unpublished-session lifetime is absent','severity':'high','confidence':'high','area':'session-runtime',
'rustPaths':['rust/crates/core/session/src/units/u023a/mod.rs'],
'oraclePaths':['packages/core/session/src/preparation.ts'],
'evidence':[
'Oracle `SessionPreparation` owns one exact unpublished `Session`, supports optional provider release state, and implements idempotent synchronous disposal at packages/core/session/src/preparation.ts:9-45.',
'Repository-wide static search in the audited Rust crates found no `SessionPreparation` or equivalent preparation type. Rust u023a instead exposes `LiveSession::new` and `SessionStore::register` directly at rust/crates/core/session/src/units/u023a/mod.rs:390-413 and 573-631 without an unpublished/release lifetime object.'
],
'userImpact':'Provider-owned state attached to an unpublished session can leak or be released at the wrong time during setup/rollback, especially when publication fails after provider resources were prepared.',
'remediationScope':'session-preparation-lifetime','estimatedLaneSize':'small','dependencies':['session store/publication lifecycle owner','provider preparation call sites']},
{
'id':'TS2RUST-FE4A6A311B-004','title':'DeepSeek opaque file/attachment identities are erased to plain String aliases','severity':'high','confidence':'high','area':'models-providers',
'rustPaths':['rust/crates/llm/llm-deepseek/src/units/u087b/types.rs','rust/crates/llm/llm-deepseek/src/units/u087b/upload_index.rs'],
'oraclePaths':['packages/llm/llm-deepseek/src/file-id.ts','packages/llm/llm-deepseek/src/upload-index.ts','packages/llm/llm-deepseek/src/types.ts'],
'evidence':[
'Oracle defines opaque branded `DeepSeekFileId` and `DeepSeekFileScope` at packages/llm/llm-deepseek/src/file-id.ts:5-27, and upload records carry branded scope/attachment/variant/file identities at packages/llm/llm-deepseek/src/upload-index.ts:12-23.',
'Rust uses `pub type DeepSeekFileId = String`, `DeepSeekFileScope = String`, `ImageVariantId = String`, `AttachmentId = String`, and `AnonymousUserId = String` at rust/crates/llm/llm-deepseek/src/units/u087b/types.rs:22-26.',
'Rust upload APIs then accept unbranded `&str` scope/variant values, for example `DeepSeekUploadIndex::get` at rust/crates/llm/llm-deepseek/src/units/u087b/upload_index.rs:258-266 and `remove` at lines 317-322.'
],
'userImpact':'Compile-time separation between provider file ids, endpoint/credential namespaces, normalized attachment ids, and image variant ids is lost. Integration code can interchange lookalike strings and address the wrong upload cache entry or remote generation without type assistance.',
'remediationScope':'deepseek-identity-newtypes','estimatedLaneSize':'medium','dependencies':['shared attachment identity newtypes','serde/wire validation policy for opaque ids']},
{
'id':'TS2RUST-FE4A6A311B-005','title':'Core session header/event contracts collapse precise oracle types into serde_json::Value','severity':'high','confidence':'medium','area':'session-runtime',
'rustPaths':['rust/crates/core/session/src/units/u023a/request_header.rs','rust/crates/core/session/src/units/u023b/types.rs'],
'oraclePaths':['packages/core/session/src/types.ts','packages/core/session/src/request-header.ts'],
'evidence':[
'Oracle `EpochHeader` is precise: `config: LlmCallConfig`, optional adapter defaults, and `tools?: ToolSchema[]` at packages/core/session/src/types.ts:256-263; `canonicalHeader` preserves that type at packages/core/session/src/request-header.ts:17-28.',
'Rust u023a request-header functions operate on untyped `serde_json::Value`: `canonical_header(header: &Value) -> Value` at rust/crates/core/session/src/units/u023a/request_header.rs:30-49 and `fold_request_header(... Option<Value>)` at lines 72-83.',
'Rust u023b repeats the erosion in durable vocabulary: `EpochHeader.config` is `Value`, adapter defaults are `Option<Value>`, and tools are `Option<Vec<Value>>` at rust/crates/core/session/src/units/u023b/types.rs:338-342; generic event payloads are `Value` at lines 503-505 and 528.',
'The hardened skeleton itself emitted 24 type-conversion notes for u023a, including 5 union-erasure and 8 unrepresented-type entries; see skeletons/u023a/type-conversion-notes.json.'
],
'userImpact':'Malformed request headers, tool schemas, and event payloads can cross typed native boundaries until late runtime validation, increasing the chance of corrupt durable session rows or provider requests and making downstream refactors unable to rely on Rust types.',
'remediationScope':'session-vocabulary-type-modeling','estimatedLaneSize':'large','dependencies':['dsh-llm call config/tool schema Rust models','session event discriminator design','persistence serde compatibility fixtures']},
{
'id':'TS2RUST-FE4A6A311B-006','title':'Session statistics pill derivation and rendering did not survive conversion','severity':'high','confidence':'high','area':'conversation-ui',
'rustPaths':['rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/ui-core/src/chat/format.rs'],
'oraclePaths':['packages/client/ui-chat/src/client/chat/StatsPills.tsx'],
'evidence':[
'Oracle exports `deriveStats` over legacy chat nodes at packages/client/ui-chat/src/client/chat/StatsPills.tsx:53-84, `formatDuration` at lines 91-99, `cacheHitPercent`/`billedInputTokens` at lines 108-120, and activity/usage pill renderers beginning around lines 181-345.',
'Rust has only an orphan `WindowStats` and `decode_speed` at rust/crates/client/ui-chat/src/units/u115a/view.rs:1896-1915. Static search across `rust/crates/client/ui-chat/src` found no `derive_stats` and no other use of `WindowStats`/`decode_speed`; only the primitive `format_cache_hit_percent` exists in ui-core.',
'Locale keys for `stats.dialog.*` were copied in multiple units, but copying strings is not render behavior.'
],
'userImpact':'The composer/session statistics affordance is absent or dead: users lose whole-log activity timing, TTFT/decode speed, token totals, cache-hit readings, and their dialogs even though localized copy exists.',
'remediationScope':'chat-stats-pills','estimatedLaneSize':'medium','dependencies':['chat projection token/timing inputs','native dialog/popover primitives','performance-usage presentation setting']},
{
'id':'TS2RUST-FE4A6A311B-007','title':'Turn navigator JSX behavior is reduced from a virtualized imperative rail to an unbounded static list','severity':'high','confidence':'high','area':'conversation-ui',
'rustPaths':['rust/crates/client/ui-chat/src/units/u115a/view.rs'],
'oraclePaths':['packages/client/ui-chat/src/client/chat/TurnNavigator.tsx'],
'evidence':[
'Oracle declares a fixed-pitch virtual turn rail and `TurnNavigatorHandle` with `activateTurn`/`scrollToTurn` at packages/client/ui-chat/src/client/chat/TurnNavigator.tsx:1-39; virtualizer setup begins at lines 110-120 and imperative scrolling is wired at lines 575-603.',
'The oracle tracks preview/focus/busy states, pointer interaction, fade insets, resize observation, reduced-motion behavior, and overscan/range extraction.',
'Rust `navigator` at rust/crates/client/ui-chat/src/units/u115a/view.rs:1460-1535 simply returns empty for fewer than two items and otherwise materializes every item in a fixed-width flex column. There is no virtualization, imperative scroll handle, busy/unloaded mark state, preview/focus behavior, resize/fade logic, or reduced-motion equivalent in this implementation.'
],
'userImpact':'Long conversations can render excessive rail nodes, fail to keep the active turn centered, and lose keyboard/pointer preview and loading feedback; visual and interaction parity with the oracle rail is not established.',
'remediationScope':'chat-turn-navigator-parity','estimatedLaneSize':'medium','dependencies':['GPUI scroll/virtualization primitive or lane-owned bounded virtualization','turn outline/unloaded anchor inputs','reduced-motion platform preference seam']},
{
'id':'TS2RUST-FE4A6A311B-008','title':'Win32 process conversion preserves selected helpers but not the exported FFI/process contract surface','severity':'medium','confidence':'medium','area':'terminal',
'rustPaths':['rust/crates/subprocess/win32-process/src/units/u114b/mod.rs','rust/crates/subprocess/win32-process/src/units/u114b/windows.rs'],
'oraclePaths':['packages/subprocess/win32-process/src/index.ts','packages/subprocess/win32-process/src/ffi.ts','packages/subprocess/win32-process/src/control-stdio.ts','packages/subprocess/win32-process/src/process.ts'],
'evidence':[
'Oracle public entry exports pointer/binding helpers (`allocPtrSlot`, `decodePtr`, `extendWin32ProcessBindings`, `loadWin32ProcessBindings`, error helpers), process/job operations (`waitForProcessExit`, `pollProcessExit`, `terminateJob`, `probeCurrentTokenJobSupport`), and exact types at packages/subprocess/win32-process/src/index.ts:1-31.',
'The u114b extraction contains 46 functions and 40 type declarations for the combined win32/terminal unit; declaration-oriented matching in the declared Rust scopes found 35 exported names uncovered (coverage-details.json).',
'Rust implements useful high-level `#cfg(windows)` types and helpers in rust/crates/subprocess/win32-process/src/units/u114b/mod.rs:1-130 and windows.rs, but does not expose the oracle FFI allocation/binding contract or the same named process-control functions. `TerminalSessionService` is also represented as `TerminalService` in rust/crates/terminal/terminal/src/units/u114b/registry.rs:221-240 rather than the oracle class name.'
],
'userImpact':'Behavior may exist for common spawn paths, but consumers/tests written against the oracle process-control surface cannot be ported mechanically, and unvalidated differences in handle/job lifecycle semantics can hide behind renamed high-level APIs.',
'remediationScope':'win32-process-contract-parity','estimatedLaneSize':'large','dependencies':['Windows validation host','windows-sys ownership/lifetime review','terminal backend integration tests']},
{
'id':'TS2RUST-FE4A6A311B-009','title':'Workspace registry is a standalone state machine rather than the oracle service composition','severity':'medium','confidence':'high','area':'workspace',
'rustPaths':['rust/crates/workspace/workspace/src/units/u036b/mod.rs'],
'oraclePaths':['packages/workspace/workspace/src/index.ts','packages/workspace/workspace/src/entity.ts'],
'evidence':[
'The Rust unit states it is deliberately independent of unfinished Cordis/storage migration units at rust/crates/workspace/workspace/src/units/u036b/mod.rs:6-8.',
'Oracle `WorkspaceRegistry` extends `Service`, statically injects `storageDomain` and `sessionPersistence`, opens the domain in service init, and requires stored persistence before bootstrap at packages/workspace/workspace/src/index.ts:702-767.',
'Rust exposes traits (`SessionCatalog`, `WorkspaceActivityProvider`, `WorkspacePersistence` at rust/crates/workspace/workspace/src/units/u036b/mod.rs:663-809) and manual constructors/open/start methods at lines 1413-1535, but no drop-in service lifecycle or Cordis event integration in this unit.'
],
'userImpact':'The domain state machine is comparatively complete, but application composition can accidentally boot without the mandatory persistence dependency or diverge from event ordering/lifecycle cleanup, risking incorrect bootstrap and archive behavior.',
'remediationScope':'workspace-service-integration','estimatedLaneSize':'medium','dependencies':['storage-domain service','session-persistence service','Cordis waterfall/parallel event bridge']},
{
'id':'TS2RUST-FE4A6A311B-010','title':'u115a oracle code is fragmented across neighboring units, obscuring export and JSX coverage','severity':'medium','confidence':'high','area':'conversation-ui',
'rustPaths':['rust/crates/client/ui-chat/src/units/u115a/mod.rs','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/ui-chat/src/units/u116b/assistant.rs','rust/crates/client/ui-core/src/chat/format.rs'],
'oraclePaths':['packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx','packages/client/ui-chat/src/client/chat/ChatView.tsx','packages/client/ui-chat/src/client/chat/StatsPills.tsx','packages/client/ui-chat/src/client/chat/TurnNavigator.tsx'],
'evidence':[
'The six u115a TSX oracle files contain 40 extracted JSX roots and 9 direct exported symbols; declaration-oriented matching in the declared target scope found none of those 9 export names and found 29 component-root names absent (coverage-details.json).',
'Some behavior is not absent but displaced: `local_path_media_url`, whose oracle is in u115a-owned AssistantMarkdown.tsx, is implemented in rust/crates/client/ui-chat/src/units/u116b/assistant.rs:108-114, while u115a format/projection/model/settings modules are often just reexports of `dsh_client_ui_core` (for example rust/crates/client/ui-chat/src/units/u115a/format.rs:1-3).',
'This does not prove all behavior is missing, but it means unit-level ownership and coverage evidence do not line up with the migration manifest.'
],
'userImpact':'Integrated-head validation and future remediation can double-implement or accidentally drop behavior because the manifest owner, reexport layer, shared ui-core implementation, and neighboring u116b implementation do not form one auditable component contract.',
'remediationScope':'chat-u115a-ownership-consolidation','estimatedLaneSize':'medium','dependencies':['migration manifest ownership decision','ui-core/u115a/u116b public API inventory','JSX map parity review']}
]

scopes=[
{'id':'settings-service-completion','title':'Complete the SettingsForms service contract','defects':['TS2RUST-FE4A6A311B-001'],'estimatedLaneSize':'large','scope':'Implement Cordis service lifecycle, live descriptor enumeration/redaction, legacy settings.yaml import, configEditor-backed writes, revision publication, and oracle behavioral fixtures inside the settings lane.'},
{'id':'session-surface-unification','title':'Unify Session surface/tool-history implementations','defects':['TS2RUST-FE4A6A311B-002'],'estimatedLaneSize':'large','scope':'Select one canonical surface/tool-history implementation, remove or quarantine the divergent duplicate, port projection registry semantics, and migrate consumers with parity fixtures.'},
{'id':'session-preparation-lifetime','title':'Implement preparation lifetime','defects':['TS2RUST-FE4A6A311B-003'],'estimatedLaneSize':'small','scope':'Add a Rust SessionPreparation owner with idempotent release/drop semantics and wire publication/rollback call sites.'},
{'id':'deepseek-identity-newtypes','title':'Model DeepSeek opaque identities as newtypes','defects':['TS2RUST-FE4A6A311B-004'],'estimatedLaneSize':'medium','scope':'Replace String aliases and &str boundaries with validated serde-transparent newtypes for file, scope, attachment, variant, and anonymous-user identities in the DeepSeek lane.'},
{'id':'session-vocabulary-type-modeling','title':'Restore typed session vocabulary','defects':['TS2RUST-FE4A6A311B-005'],'estimatedLaneSize':'large','scope':'Model EpochHeader, call config, tool schema references, event payload discriminators, and serde compatibility explicitly instead of public serde_json::Value hotspots.'},
{'id':'chat-stats-pills','title':'Port session statistics pills','defects':['TS2RUST-FE4A6A311B-006'],'estimatedLaneSize':'medium','scope':'Implement deriveStats, billed input/cache-hit calculations, activity/usage pill state, dialogs, formatting, and visual parity checks.'},
{'id':'chat-turn-navigator-parity','title':'Port virtual turn navigator behavior','defects':['TS2RUST-FE4A6A311B-007'],'estimatedLaneSize':'medium','scope':'Implement bounded/virtual rail rendering, active-turn following, imperative scroll/activation, preview/focus/busy/unloaded states, fade geometry, and reduced-motion behavior.'},
{'id':'win32-process-contract-parity','title':'Close Win32 process contract gaps','defects':['TS2RUST-FE4A6A311B-008'],'estimatedLaneSize':'large','scope':'Inventory oracle exports, decide static-windows-sys replacements or compatibility shims, complete process/job/handle control operations, and validate on Windows.'},
{'id':'workspace-service-integration','title':'Wire workspace registry into service composition','defects':['TS2RUST-FE4A6A311B-009'],'estimatedLaneSize':'medium','scope':'Bridge the complete state machine to storageDomain/sessionPersistence lifecycles and Cordis waterfall/parallel events without forking business rules.'},
{'id':'chat-u115a-ownership-consolidation','title':'Consolidate chat unit ownership and coverage inventory','defects':['TS2RUST-FE4A6A311B-010'],'estimatedLaneSize':'medium','scope':'Reconcile u115a/u116b/ui-core ownership, produce a definitive export/JSX mapping, and remove duplicate or misleading reexport layers.'}
]

statistics={
'units':['u023a','u036b','u041a','u087b','u114b','u115a'],
'areas':['settings','models-providers','session-runtime','terminal','workspace','conversation-ui'],
'oracleFiles':57,'rustFilesInDeclaredScopes':49,
'lexicalTargetScope':{'exports':250,'coveredExports':157,'uncoveredExports':93,'functionsOrCallables':183,'coveredFunctionsOrCallables':95,'uncoveredFunctionsOrCallables':88,'classes':30,'coveredClasses':25,'types':139,'coveredTypes':85,'jsxRoots':40,'jsxComponentRootsMissingHeuristic':29,'todoOrUnimplementedMarkers':0,'serdeValueLinesInScopes':37},
'typeConversionNotes':{'u023a':24,'u036b':12,'u041a':23,'u087b':54,'u114b':26,'u115a':39,'total':178},
'defects':{'total':len(defects),'critical':sum(d['severity']=='critical' for d in defects),'high':sum(d['severity']=='high' for d in defects),'medium':sum(d['severity']=='medium' for d in defects),'low':sum(d['severity']=='low' for d in defects)}
}
obj={
'schema':'dsh-ts2rust-conversion-quality-audit-v1',
'auditCommit':'fe4a6a311b4462f759e848d44f13435995e67ab2',
'lane':'ts2rust-conversion-quality',
'generatedBy':'Devin subagent: read-only integrated-head validation audit',
'statistics':statistics,
'defects':defects,
'remediationScopes':scopes,
'validationNotes':[
'No production files were edited and no cargo check/build/test or broad compilation was run. Evidence comes from the hardened ts2rust-extract.mjs/ts2rust-skeleton.mjs outputs, static declaration matching, ripgrep searches, and exact line inspection.',
'The lexical coverage counts are deliberately conservative target-scope declaration matches. They count oracle reexports and do not prove semantic absence because some behavior is displaced into ui-core or neighboring units; defects separate confirmed behavioral gaps from ownership/coverage ambiguity.',
'UI JSX counts are structural oracle counts, not a claim that GPUI must preserve React component names. The two high UI defects are based on concrete absent behavior found by static inspection.',
'Workspace coverage was comparatively strong at the state-machine level; its reported defect is lifecycle/composition integration rather than missing core ordering/archive logic.',
'Terminal coverage includes substantial native Windows implementation; its reported defect is export/contract incompleteness and validation risk, not a claim that no spawn behavior exists.'
]
}
(ART/'structured-output.json').write_text(json.dumps(obj,indent=2)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')

rows=list(__import__('csv').DictReader(open(ART/'coverage-summary.csv')))
md=[]
md.append('# TS2RUST conversion quality audit — integrated head fe4a6a311b\n')
md.append('## Method\n')
md.append('Read-only audit of rewrite checkout `/Users/devin/dsh-integrated-audit-fe4a6a311b` at exactly `fe4a6a311b4462f759e848d44f13435995e67ab2`, using the TypeScript oracle at `/Users/devin/repos/deepseek-harness`. I ran the hardened `rust/tools/ts2rust-extract.mjs` and `rust/tools/ts2rust-skeleton.mjs` without patching them for six representative manifest units: settings `u041a`, models/providers `u087b`, session/runtime `u023a`, terminal `u114b`, workspace `u036b`, and conversation UI `u115a`. I then compared oracle exports/classes/callables/JSX/type notes with declaration-oriented static inspection of the declared Rust unit scopes. No production files were edited; no cargo commands or broad compilation were run.\n')
md.append('Supporting evidence in this directory: `unit-index.json`, `ir/*.json`, `skeletons/*`, `coverage-summary.csv`, `coverage-details.json`, `type-note-summary.json`, `line-evidence.txt`, `defects.json`, and `structured-output.json`.\n')
md.append('## Coverage snapshot (lexical, target-scope)\n')
md.append('These counts are conservative declaration matches, not semantic parity. They include oracle reexports and do not credit behavior displaced into neighboring units or `ui-core`.\n')
md.append('| unit | area | oracle files | exports covered | callables covered | classes covered | types covered | JSX roots | type notes |\n|---|---|---:|---:|---:|---:|---:|---:|---:|\n')
tn=statistics['typeConversionNotes']
for r in rows:
 md.append(f"| {r['unit']} | {r['area']} | {r['oracleFileCount']} | {r['coveredExportCount']}/{r['exportCount']} | {r['coveredFunctionCount']}/{r['functionCount']} | {r['coveredClassCount']}/{r['classCount']} | {r['coveredTypeCount']}/{r['typeCount']} | {r['jsxRootCount']} | {tn[r['unit']]} |\n")
md.append('| **total** |  | **57** | **157/250** | **95/183** | **25/30** | **85/139** | **40** | **178** |\n')
md.append('\n## Confirmed findings\n')
for d in defects:
 md.append(f"### {d['id']} — {d['title']} ({d['severity']}, {d['confidence']} confidence)\n")
 md.append(f"- Area: `{d['area']}`; lane: `{d['remediationScope']}` ({d['estimatedLaneSize']}).\n")
 md.append(f"- Rust: {', '.join('`'+p+'`' for p in d['rustPaths'])}\n")
 md.append(f"- Oracle: {', '.join('`'+p+'`' for p in d['oraclePaths'])}\n")
 for ev in d['evidence']: md.append(f"- Evidence: {ev}\n")
 md.append(f"- User impact: {d['userImpact']}\n\n")
md.append('## Prioritized remediation lanes\n')
for i,s in enumerate(scopes,1):
 md.append(f"{i}. **{s['title']}** (`{s['id']}`, {s['estimatedLaneSize']}): {s['scope']} Defects: {', '.join(s['defects'])}.\n")
md.append('\n## Validation notes and limits\n')
for n in obj['validationNotes']: md.append(f"- {n}\n")
(ART/'README.md').write_text(''.join(md))
print('wrote',ART/'structured-output.json',ART/'README.md')
