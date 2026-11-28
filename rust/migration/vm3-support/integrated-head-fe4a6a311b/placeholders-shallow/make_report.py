#!/usr/bin/env python3
import json, os, re, glob, csv
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/placeholders-shallow')
R=Path('/Users/devin/dsh-integrated-audit-fe4a6a311b/rust')
O=Path('/Users/devin/repos/deepseek-harness')
scan=json.loads((OUT/'scan-summary.json').read_text())
# Native factory inventory evidence
factory_hits=[]
for base in ['crates','apps']:
 for p in sorted((R/base).rglob('*.rs')):
  s=p.read_text(errors='ignore')
  for i,l in enumerate(s.splitlines(),1):
   if 'register_default(' in l or '.register(' in l and 'registry' in l:
    if '/tests' in str(p) or '#[cfg(test)]' in s[:s.find(l) if l in s else 0]: pass
    factory_hits.append({'path':str(p.relative_to(R)),'line':i,'text':l.strip()})
# focused registrations known to supply Loader native factories
native_regs=[]
for rel in ['crates/boot/app-boot/src/units/u093a/presets.rs','crates/bundle/web-app/src/units/u099c/startup.rs','crates/bundle/acp-app/src/units/u103a/startup.rs','crates/bundle/sdk-app/src/units/u100b/startup.rs']:
 s=(R/rel).read_text(errors='ignore').splitlines()
 for i,l in enumerate(s,1):
  if 'register_default(' in l or 'registry.register(' in l:
   # capture following string literal within next 3 lines
   chunk='\n'.join(s[i-1:i+4])
   m=re.search(r'"(@deepseek-ai/[^"]+)"',chunk)
   package=m.group(1) if m else None
   const_defaults={'crates/bundle/web-app/src/units/u099c/startup.rs':'@deepseek-ai/dsh-web-app/startup','crates/bundle/acp-app/src/units/u103a/startup.rs':'@deepseek-ai/dsh-acp-app','crates/bundle/sdk-app/src/units/u100b/startup.rs':'@deepseek-ai/dsh-sdk-app'}
   if package is None: package=const_defaults.get(rel)
   native_regs.append({'path':rel,'line':i,'package':package,'text':l.strip()})
# oracle patch row counts
patch_files=['packages/bundle/base/cordis.patch.yml','packages/bundle/web-app/cordis.patch.yml']+[str(Path(x).relative_to(O)) for x in glob.glob(str(O/'packages/bundle/web-app/presets/*.patch.yml'))]
patch_rows=[]
for rel in patch_files:
 s=(O/rel).read_text(errors='ignore')
 names=re.findall(r'^\s+name:\s+["\']?([^"\'\n]+)',s,re.M)
 ids=re.findall(r'^\s+- id:\s+([^\s#]+)',s,re.M)
 for ix,(id_,name) in enumerate(zip(ids,names),1): patch_rows.append({'oraclePath':rel,'ordinal':ix,'id':id_.strip(),'name':name.strip().strip('"\'')})
native_evidence={
 'nativeFactoryRegistrations':native_regs,
 'nativeFactoryRegistrationCount':len({x['package'] for x in native_regs if x['package']}),
 'oraclePatchFiles':patch_files,
 'oraclePatchRowCount':len(patch_rows),
 'oraclePatchUniquePluginNames':len({x['name'] for x in patch_rows}),
 'oraclePatchUniqueEntryIds':len({x['id'] for x in patch_rows}),
 'oraclePatchRows':patch_rows,
 'interpretation':'Static count of rows in the base, web, and web preset patch layers. Rows may be disabled by deployment expressions; the count is composition breadth, not active-row count. Only the listed native Rust factories are registered at the Rust composition root; unresolved product rows fall to RuntimeLegacyResolver/NodeJsBridge.'
}
(OUT/'native-factory-and-oracle-composition.json').write_text(json.dumps(native_evidence,indent=2))
# cargo dependency evidence
dep_rows=[]
import tomllib
for p in sorted(R.rglob('Cargo.toml')):
 if not (('/crates/' in str(p)) or ('/apps/' in str(p))): continue
 try:d=tomllib.loads(p.read_text())
 except Exception:continue
 rel=str(p.relative_to(R))
 deps=[]
 for sec in ['dependencies','dev-dependencies','build-dependencies']:
  deps.extend((sec,k) for k in d.get(sec,{}))
 for target in ['dsh-core','dsh-core-tools','dsh-core-system-prompt','dsh-session-session-projection','dsh-client-store']:
  if any(k==target for _,k in deps): dep_rows.append({'manifest':rel,'target':target})
(OUT/'cargo-dependency-evidence.json').write_text(json.dumps({'rows':dep_rows,'counts':{t:sum(1 for x in dep_rows if x['target']==t) for t in ['dsh-core','dsh-core-tools','dsh-core-system-prompt','dsh-session-session-projection','dsh-client-store']},'notes':['dsh-core count includes the compatibility root crates/core, not crates/core/tools; dependency presence alone does not prove correct API use.']},indent=2))

def defect(id,title,severity,confidence,area,rustPaths,oraclePaths,evidence,userImpact,scope,size,deps):
 return {'id':id,'title':title,'severity':severity,'confidence':confidence,'area':area,'rustPaths':rustPaths,'oraclePaths':oraclePaths,'evidence':evidence,'userImpact':userImpact,'remediationScope':scope,'estimatedLaneSize':size,'dependencies':deps}
D=[]
D.append(defect('PS-001','Rust composition root still activates the product through the TypeScript/Node legacy bridge instead of native Rust plugin factories','critical','high','composition/boot',['apps/dsh/src/runtime_boot.rs','crates/boot/app-boot/src/units/u093a/mod.rs','crates/boot/app-boot/src/units/u093a/presets.rs','crates/bundle/web-app/src/units/u099c/startup.rs','crates/bundle/acp-app/src/units/u103a/startup.rs','crates/bundle/sdk-app/src/units/u100b/startup.rs'],['apps/cli/src/profile-boot.ts','packages/bundle/base/cordis.patch.yml','packages/bundle/web-app/cordis.patch.yml'],['apps/dsh/src/runtime_boot.rs:433-439 constructs Registry::default and installs RuntimeLegacyResolver for resolved product packages','crates/boot/app-boot/src/units/u093a/mod.rs:108-110 adds only preset declarations and web startup before activation','native-factory-and-oracle-composition.json records 6 distinct native factory package specifiers versus 224 unique plugin names / 231 entry ids in the static oracle patch layers','required startup rows named in crates/boot/app-boot/src/units/u093a/boot.rs:18-28 (agent-loop, tool executors, webserver, web-runtime, modules, connection, runners, ACP, SDK server) have no corresponding native factory registration at this composition root'],'The Rust binary can appear operational while behavior is still supplied by TypeScript packages under Node. Rust migrations are not exercised end to end, so parity evidence is misleading and runtime behavior, packaging, memory use, and failure modes remain oracle-dependent.','Inventory the standard/web composition rows; implement and register native factories in dependency order, with explicit legacy escape inventory and startup assertions that no first-party production row resolves through Node.', 'xlarge',['PS-002','PS-003','PS-004']))
D.append(defect('PS-002','crates/core exposes a shadow simplified tool wire vocabulary that conflicts with canonical LLM/tool contracts','critical','high','core wire contracts',['crates/core/src/lib.rs','crates/core/tools/src/units/u022a/mod.rs','crates/core/tools/src/units/u022b/contracts.rs','crates/fs/fs/src/units/u113a/tool_facade.rs'],['packages/llm/llm/src/types.ts','packages/core/tools/src/contracts.ts','packages/core/tools/src/schema.ts'],['crates/core/src/lib.rs:215-220 defines ToolSchema { name, description, input_schema }','packages/llm/llm/src/types.ts:517-529 defines canonical ToolSchema with optional deferLoading and `parameters`, not `input_schema`','crates/core/src/lib.rs:229-234 defines a simplified ToolResult output/is_error shape rather than the executor result contract in packages/core/tools/src/contracts.ts','cargo-dependency-evidence.json: 27 manifests depend on dsh-core while only 2 depend on dsh-core-tools','crates/fs/fs/src/units/u113a/tool_facade.rs reuses the shadow dsh-core ToolSchema and is itself consumed as a tool facade'],'Model-facing schemas can be serialized under the wrong field names and tool results can diverge from the durable/model contract. Downstream crates compile against a parallel truth rather than the canonical migration units.','Remove or narrow crates/core::tools, re-home canonical ToolSchema in the LLM vocabulary crate, and migrate every consumer to dsh-core-tools/dsh-llm types with wire snapshot checks.','large',['PS-003']))
D.append(defect('PS-003','Core-tool consumer plugins duplicate errors, schemas, contexts, and registration traits instead of binding to the implemented core-tools seam','critical','high','tool execution integration',['crates/todo/tool-todo/src/units/u026c/errors.rs','crates/todo/tool-todo/src/units/u026c/facade.rs','crates/todo/tool-todo/src/units/u026c/tool.rs','crates/todo/tool-todo/Cargo.toml','crates/deliverables/tool-present/src/units/u022b/errors.rs','crates/deliverables/tool-present/src/units/u022b/facades.rs','crates/interaction/tool-ask-user/src/units/u008c/facade.rs','crates/guard/timeout-policy/src/units/u042a/policy.rs','crates/core/tools/src/units/u022a/mod.rs','crates/core/tools/src/units/u022b/mod.rs'],['packages/core/tools/src/contracts.ts','packages/core/tools/src/schema.ts','packages/todo/tool-todo/src/index.ts','packages/deliverables/tool-present/src/index.ts','packages/interaction/tool-ask-user/src/index.ts','packages/guard/timeout-policy/src/index.ts'],['crates/todo/tool-todo/src/units/u026c/errors.rs:3-8 says dsh-core-tools is still a placeholder and locally reproduces ToolArgsError/ToolContextUnavailableError','crates/todo/tool-todo/src/units/u026c/facade.rs:133-140 applies only to local ToolsRegistryFacade/SessionProjectionsFacade traits','crates/todo/tool-todo/Cargo.toml has no dependency on dsh-core-tools or the projection crate','crates/deliverables/tool-present/src/units/u022b/facades.rs and interaction/tool-ask-user/u008c/facade.rs document neighboring tool services as not implemented','crates/guard/timeout-policy/src/units/u042a/policy.rs:55 still describes dsh-core-tools as not implemented even though crates/core/tools/src/units/u022a and u022b now contain substantive implementations'],'Typed tools may pass unit tests against recorder fakes while never registering in a real agent. Error identity, schema compilation, cancellation, timeout, approval, and result normalization can diverge per plugin.','Build one canonical tool registration adapter, delete/re-export duplicated error and context types, then port todo_write, present, ask_user, and timeout-policy consumers onto it with real-composition tests.','large',['PS-002']))
D.append(defect('PS-004','Session-projection contributors define fold fixtures but remain disconnected from the implemented projection registry','critical','high','session projections',['crates/session/session-stats/src/units/u028c/mod.rs','crates/session/session-stats/Cargo.toml','crates/todo/tool-todo/src/units/u026c/facade.rs','crates/session/session-turn-outline/src/units/u032b/mod.rs','crates/session/session-projection/src/units/u038a/mod.rs'],['packages/session/session-projection/src/index.ts','packages/session/session-projection/src/types.ts','packages/session/session-stats/src/index.ts','packages/session/session-stats/src/projection.ts','packages/todo/tool-todo/src/index.ts'],['crates/session/session-stats/src/units/u028c/mod.rs:14-24 and 134-141 say the registry is still a placeholder/not yet implemented','crates/session/session-projection/src/units/u038a/mod.rs is a substantive 1178-line registry implementation with separate tests','crates/session/session-stats/Cargo.toml does not depend on dsh-session-session-projection','todo apply at crates/todo/tool-todo/src/units/u026c/facade.rs:133-140 registers into a local SessionProjectionsFacade, not the real registry','crates/session/session-turn-outline/src/units/u032b/mod.rs:521 explicitly carries a facade for the missing session-projection registry'],'Session stats, todos, turn outline, and related UI facts can exist only in isolated unit tests. Live sessions and replay/export will miss projection state or use incompatible state versions and wire exclusion semantics.','Define the canonical Rust projection registration adapter and migrate todos, sessionStats, turnOutline, permission/user-interaction projections onto it; add durable replay and disposal tests.','large',['PS-001']))
D.append(defect('PS-005','System-prompt guidance plugins mirror constants and local registration traits after the system-prompt service has landed','high','high','system prompt composition',['crates/deliverables/deliverable-file-references/src/units/u026a/mod.rs','crates/deliverables/deliverable-file-references/Cargo.toml','crates/plan/plan-mode/src/units/u032b/controller.rs','crates/core/system-prompt/src/units/u042a/mod.rs','crates/core/system-prompt/src/units/u042a/render.rs'],['packages/core/system-prompt/src/index.ts','packages/core/system-prompt/src/admission.ts','packages/deliverables/deliverable-file-references/src/index.ts','packages/plan/plan-mode/src/index.ts'],['crates/deliverables/deliverable-file-references/src/units/u026a/mod.rs:8-16 says dsh-core-system-prompt u042a is still a placeholder and mirrors DELIVERABLE_FILE_REFERENCES_ORDER=9000.0','crates/core/system-prompt/src/units/u042a/mod.rs is now a substantive 488-line module with render support','deliverable-file-references/Cargo.toml has no dependency on dsh-core-system-prompt','plan-mode controller opens by describing Session, Agent, commands, tools, user questions, and projection readers as generated placeholders'],'Model-visible prompt sections can be absent, duplicated, ordered incorrectly, or fail to retire because plugins never register with the authoritative section service.','Create a canonical system-prompt registration adapter, move section-order constants to the owner, and wire static/dynamic prompt contributors through real Loader composition.','medium',['PS-001']))
D.append(defect('PS-006','Session checkpoint policy ports canonical types locally and has no real waterfall listener wiring','high','high','session durability',['crates/session/session-checkpoint-policy/src/units/u038a/mod.rs'],['packages/session/session-checkpoint-policy/src/index.ts','packages/core/tools/src/contracts.ts','packages/core/tools/src/pipeline.ts'],['crates/session/session-checkpoint-policy/src/units/u038a/mod.rs:24-31 states core tools/agent/session are generated placeholders and says integration must deduplicate types and wire combinators into cordis Waterfall chains','the same module ports LLM stream, tool execute, and pre-step checkpoint policy as generic combinators instead of installing the oracle listeners','canonical core agent/session/tool implementations now exist in crates/core/agent, crates/core/session, and crates/core/tools'],'Durability flushes can be skipped around model requests, tool side effects, and step boundaries. A crash can lose committed events even though the unit appears ported.','Replace local copied contracts with canonical types and implement the three waterfall listeners in real Cordis composition, including fail-closed flush and abort-before-dispatch tests.','medium',['PS-002','PS-003']))
D.append(defect('PS-007','Rust web launcher rejects oracle-supported TLS, public URL, trusted-host, and hostname deployments','high','high','web host',['apps/dsh/src/main.rs','crates/bundle/web-app/src/units/u099c/startup.rs','crates/host/src/lib.rs'],['packages/bundle/web-app/src/startup.ts','packages/bundle/web-app/src/index.ts','packages/bundle/web-app/README.md'],['apps/dsh/src/main.rs:62-73 fails when TLS, publicUrl/trustedHosts, or a non-IP host is supplied','packages/bundle/web-app/src/startup.ts:67-70 and README document all four deployment features as supported user-facing flags','the Rust startup parser already parses these values into WebStartup, making the later hard failure a transport gap rather than unsupported input validation'],'Reverse-proxy, HTTPS, and non-loopback remote workflows cannot run on the Rust host. Users receive a hard failure despite oracle-compatible CLI help and configuration.','Implement TLS listener configuration, authority admission, public URL propagation, and hostname resolution in the Rust Host/Connection stack with deployment tests.','large',['PS-001']))
D.append(defect('PS-008','Stats table unit is a small invented aggregation helper, not the assigned StatsTable user interface','high','high','experimental client UI',['crates/experimental/client-ui-stats/src/units/u055a/mod.rs'],['packages/experimental/client-ui-stats/src/client/StatsTable.tsx'],['migration manifest assigns exactly StatsTable.tsx (1908 oracle lines) to u055a','crates/experimental/client-ui-stats/src/units/u055a/mod.rs:1-101 contains only TokenTotals/SessionStats/StatsEvent folding and three formatting helpers','the oracle exports LOAD_OLDER_THRESHOLD, COLUMNS, view-state constructors, totals/turn rows, expansion/loading behavior, and the table UI; none of those names or rendering behavior appears in the Rust unit','unit inventory ratio is about 0.05 production Rust lines per manifest oracle line'],'The session statistics table is effectively absent: no rows, expansion, loading, timing, or user interaction behavior can render, regardless of how polished the helper tests look.','Port StatsTable behavior as a GPUI component/model using oracle states and copy, then connect it to the real sessionStats projection and cover interaction snapshots.','large',['PS-004']))
D.append(defect('PS-009','Voice input unit is a state/helper shell without capture device, preparation, transcription, dialog, waveform view, or plugin mounting behavior','high','high','experimental client UI',['crates/experimental/client-ui-voice-input/src/units/u077a/mod.rs'],['packages/experimental/client-ui-voice-input/src/client/VoiceInput.tsx','packages/experimental/client-ui-voice-input/src/client/MicrophonePicker.tsx','packages/experimental/client-ui-voice-input/src/client/PreparationCard.tsx','packages/experimental/client-ui-voice-input/src/client/VoiceSetupDialog.tsx','packages/experimental/client-ui-voice-input/src/client/Waveform.tsx','packages/experimental/client-ui-voice-input/src/client/audio.ts','packages/experimental/client-ui-voice-input/src/client/mount.ts'],['migration manifest assigns 17 oracle files / 1833 lines to u077a','crates/experimental/client-ui-voice-input/src/units/u077a/mod.rs:1-60 defines enums, a local VoiceInputState, text insertion, PCM conversion, and waveform peaks only','there is no microphone permission/device selection implementation, speech backend preparation, transcription call, setup dialog, GPUI view, or plugin mount in the unit','unit inventory ratio is about 0.06 production Rust lines per manifest oracle line'],'Voice input cannot be used. The shell gives an impression of modeled state while every user-visible capture and setup path is missing.','Port the audio/readiness/device state machines and GPUI UI in vertical slices, then integrate transcription and insertion with deterministic fake-device tests.','xlarge',[]))
D.append(defect('PS-010','apps/web is explicitly only a boot compatibility contract, not the assigned web application entry','medium','high','web application',['apps/web/src/units/u017b/mod.rs'],['apps/web/src/main.ts','apps/web/src/preview.ts','apps/web/vite.config.ts','apps/web/product-isolation.ts','apps/web/katex-fonts.ts'],['apps/web/src/units/u017b/mod.rs:1-5 states it implements only externally visible boot-state/error contract while replacing the browser client','migration manifest assigns 915 oracle lines across web entry, preview, isolation, Vite, assets, and stress harness files','the Rust unit contains constants, a small error type, transport facts, a script-loading gate, and preview path helper only'],'Any consumer expecting the web application entry or its packaging/dev behaviors receives a small compatibility shell. This may be acceptable only if apps/web is formally decommissioned; otherwise it is not parity.','Either mark apps/web out of product scope and exclude it from parity claims/workspace production surfaces, or implement the remaining boot/preview/packaging contract deliberately.','medium',['PS-001']))
D.append(defect('PS-011','Large generated locale/icon/metric assets are exact whole-file duplicates across production crates','medium','high','client shared assets',['crates/client/ui-core/src/locale/generated.rs','crates/ui-prelude/src/generated/locales.rs','crates/client/ui-deliverables/src/units/u167a/foundation/generated/icons.rs','crates/ui-prelude/src/generated/icons.rs','crates/client/ui-core/src/layout/metrics.rs','crates/client/ui-deliverables/src/units/u167a/foundation/metrics.rs'],['packages/client/ui-core/src/client/locales.ts','packages/client/ui-theme/src/client/assets.ts'],['duplicate-file-groups.json identifies byte-normalized exact duplicate groups','ui-core/src/locale/generated.rs and ui-prelude/src/generated/locales.rs are each 2,843,070 bytes','ui-deliverables foundation/generated/icons.rs and ui-prelude/generated/icons.rs are each 167,285 bytes','crates/client/ui-core/src/layout/metrics.rs is duplicated into ui-deliverables foundation/metrics.rs'],'Every translation or asset correction must be made twice, binary size is inflated, and copies can drift silently. Duplicate ownership also obscures which crate is canonical.','Make ui-prelude or ui-core the single owner of generated catalogs/assets and replace copies with re-exports or crate dependencies; regenerate from one source in CI.','medium',[]))
D.append(defect('PS-012','Workspace path/resource-address logic is duplicated verbatim inside ui-chat instead of using the util owner','medium','high','workspace/client utilities',['crates/client/ui-chat/src/units/u120a/workspace_path.rs','crates/util/workspace-path/src/units/u076c/mod.rs','crates/client/ui-chat/Cargo.toml'],['packages/util/workspace-path/src/index.ts'],['duplicate-file-groups.json identifies the two files as exact normalized copies','both files begin with the same Browser-safe Workspace path module and contain the same resolve/abbreviate/path-part/resource-address helpers','crates/client/ui-chat/Cargo.toml does not depend on dsh-util-workspace-path'],'Path resolution and resource-address behavior can drift, producing inconsistent file links and media/resource access between chat and other clients.','Depend on the util workspace-path crate or move the browser-safe implementation into client-ui-core, then delete the duplicate and run shared conformance tests.','small',[]))
D.append(defect('PS-013','Open-in-app duplicates the snapshot store locally despite an implemented client-store crate','high','high','client state stores',['crates/client/ui-open-in-app/src/units/u169a/store.rs','crates/client/store/src/units/u139b/mod.rs','crates/client/ui-open-in-app/Cargo.toml'],['packages/client/store/src/index.ts','packages/client/ui-open-in-app/src/client/controller.ts'],['crates/client/ui-open-in-app/src/units/u169a/store.rs:3-9 says crates/client/store u139b is still a placeholder and implements a narrow local SnapshotStore','crates/client/store/src/units/u139b/mod.rs is now a substantive 488-line snapshot-store engine with persistence, batching, and subscription contracts','ui-open-in-app/Cargo.toml does not use the client-store implementation'],'Open-in-app state lacks persistence/frame-coalescing semantics and may notify differently from the rest of the shell, causing missed or extra renders and inconsistent action state.','Adapt ui-open-in-app to the canonical store contract or document/own a deliberately different single-cell primitive outside the feature crate.','small',[]))
D.append(defect('PS-014','Two compiled chat locale modules are intentionally empty leftover compatibility files','low','high','client chat compatibility',['crates/client/ui-chat/src/units/u115a/locale_data.rs','crates/client/ui-chat/src/units/u115a/locales.rs','crates/client/ui-chat/src/units/u115a/mod.rs'],['packages/client/ui-chat/src/client/locales.ts'],['crates/client/ui-chat/src/units/u115a/locale_data.rs contains only `Moved to dsh-client-ui-core::chat; this module intentionally remains empty`','crates/client/ui-chat/src/units/u115a/locales.rs contains only a comment saying duplicate dictionaries are intentionally absent','crates/client/ui-chat/src/units/u115a/mod.rs still declares `mod locale_data` and `pub mod locales`'],'This is not a runtime behavior gap by itself, but it leaves placeholder-shaped module wiring in a production crate and makes the public compatibility surface ambiguous.','Remove the empty modules or replace them with explicit narrow re-exports from the canonical owner; keep declarative zero-runtime bundle modules separate from accidental empty implementation files.','small',[]))
# schema object
statistics={
 **scan,
 'correctedUnexpectedTrulyEmptyFiles':2,
 'intentionalZeroRuntimeDeclarativeUnitsObserved':4,
 'trulyEmptyScannerRawCount':8,
 'nativeFactoryPackageSpecifiers':native_evidence['nativeFactoryRegistrationCount'],
 'oracleCompositionUniquePluginNames':native_evidence['oraclePatchUniquePluginNames'],
 'oracleCompositionUniqueEntryIds':native_evidence['oraclePatchUniqueEntryIds'],
 'cargoManifestsDependingOnDshCore':27,
 'cargoManifestsDependingOnDshCoreTools':2,
 'notes':['Scanner classifications are static heuristics. module-wiring-only and facade-reexport-only include legitimate barrels; echo functions include legitimate no-op disposers, defaults, and trait declarations. Counts are inventory signals, not defect counts.','The raw truly-empty count includes declarative bundle modules and test-only files; manual review found 2 unexpected compiled comment-only production modules.']
}
obj={
 'schema':'dsh.integrated-head-placeholders-shallow.audit.v1',
 'auditCommit':'fe4a6a311b4462f759e848d44f13435995e67ab2',
 'lane':'placeholders-shallow',
 'generatedBy':'Devin read-only static audit lane (no cargo build/check/test)',
 'statistics':statistics,
 'defects':D,
 'remediationScopes':[{'id':f'RS-{i+1:02d}','title':d['title'],'defectIds':[d['id']],'estimatedLaneSize':d['estimatedLaneSize'],'dependencies':d['dependencies']} for i,d in enumerate(D)],
 'validationNotes':['Read-only inspection of /Users/devin/dsh-integrated-audit-fe4a6a311b at the requested integrated baseline; no production files edited.','No cargo check/build/test or broad compilation was run. Evidence derives from static Rust/TypeScript inspection, migration manifest mapping, Cargo manifests, exact normalized duplicate hashes, and oracle patch parsing.','rustPaths are relative to rust/ in the rewrite checkout. oraclePaths are relative to the TypeScript oracle checkout root.','The migration manifest is an ownership map, not proof of completion. Low LOC ratios were used only as a triage signal and manually compared against oracle file content before inclusion.','rust/tools/ts2rust-extract.mjs and rust/tools/ts2rust-skeleton.mjs were inspected as available hardened tools but not patched; no broad regeneration was needed for these curated findings.']
}
(OUT/'structured-output.json').write_text(json.dumps(obj,indent=2))
# defect csv
with (OUT/'defects.csv').open('w',newline='') as fp:
 w=csv.writer(fp);w.writerow(['id','severity','confidence','area','title','rustPaths','oraclePaths','estimatedLaneSize'])
 for d in D:w.writerow([d['id'],d['severity'],d['confidence'],d['area'],d['title'],';'.join(d['rustPaths']),';'.join(d['oraclePaths']),d['estimatedLaneSize']])
# README
crit=sum(d['severity']=='critical' for d in D); high=sum(d['severity']=='high' for d in D); med=sum(d['severity']=='medium' for d in D); low=sum(d['severity']=='low' for d in D)
readme=f'''# Integrated-head placeholder and shallow-implementation audit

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

The scan covered **{scan['rustFiles']} Rust files** and **{scan['rustUnits']} migration unit directories**. Raw static signals: **{scan['classifications'].get('truly-empty-comment-only',0)} comment-only files**, **{scan['classifications'].get('facade-reexport-only',0)} re-export-only files**, **{scan['classifications'].get('module-wiring-only',0)} module-wiring files**, **{scan['echoFunctionCount']} simple empty/default/echo function bodies**, **{scan['crossLaneFacadeFiles']} files explicitly marked as cross-lane facades**, **{scan['exactDuplicateFileGroups']} exact duplicate file groups**, and **{scan['duplicateFunctionGroups']} repeated nontrivial function-body groups**.

These are triage signals, not defect counts. Most module-only files are legitimate barrels; many empty functions are deliberate no-op disposers or trait defaults; several zero-row bundle modules faithfully mirror declarative TypeScript bundles. Manual review reduced unexpected compiled comment-only implementation modules to **2** (`ui-chat` locale leftovers). The raw scanner also over-recognizes test-only files because it is deliberately lexer-based rather than a Rust parser.

The strongest composition signal is not textual: the oracle base/web/preset patch layers contain **{native_evidence['oraclePatchUniquePluginNames']} unique plugin names / {native_evidence['oraclePatchUniqueEntryIds']} entry ids**, while the Rust composition root statically registers only **{native_evidence['nativeFactoryRegistrationCount']} native factory package specifiers** and resolves the rest through the legacy TypeScript/Node bridge.

## Defect summary

- Total curated defects: **{len(D)}**
- Critical: **{crit}**
- High: **{high}**
- Medium: **{med}**
- Low: **{low}**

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
'''
(OUT/'README.md').write_text(readme)
print(json.dumps({'defects':len(D),'critical':crit,'high':high,'medium':med,'low':low,'out':str(OUT)},indent=2))
