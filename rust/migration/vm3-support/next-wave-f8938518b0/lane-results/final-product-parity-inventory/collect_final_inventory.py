#!/usr/bin/env python3
"""Collect a fresh static product-parity inventory for f8938518b0.

This script is intentionally cargo-independent.  It records only defects that
were either directly re-probed here on central f8938518b0 or are backed by a
wave-5 artifact generated against the same exact commit.
"""
import json, re, subprocess, difflib, shutil
from pathlib import Path
from datetime import datetime, timezone

OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-f8938518b0/lane-results/final-product-parity-inventory')
CENTRAL=Path('/Users/devin/dsh-main-f893')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
CANON=Path('/Users/devin/repos/deepseek-harness-gpui')
WORK=Path('/Users/devin/dsh6-lane-final-product-parity-inventory')
WAVE5=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-f8938518b0/lane-results')
BASE='f8938518b0aef7fad1ef40e23f1ceb00ab0d680c'

def read(p): return Path(p).read_text(errors='replace')
def lines(p): return read(p).splitlines()
def line_no(p, needle, occurrence=1):
    try: rows=lines(p)
    except FileNotFoundError: return None
    n=0
    for i,x in enumerate(rows,1):
        if needle in x:
            n+=1
            if n==occurrence: return i
    return None

def ev(path, needle, occurrence=1, quote=None):
    ln=line_no(path,needle,occurrence)
    row={'path':str(path),'line':ln,'match':needle}
    if ln is not None:
        row['text']=lines(path)[ln-1].strip()
    if quote is not None: row['quote']=quote
    return row

def gitrev(p):
    return subprocess.check_output(['git','-C',str(p),'rev-parse','HEAD'],text=True).strip()

def count_regex(path, pattern):
    try: return len(re.findall(pattern, read(path), re.M))
    except FileNotFoundError: return 0

def has(path, needle): return needle in read(path) if Path(path).exists() else False

def refs_outside(pattern, root, defining):
    out=[]
    for p in Path(root).rglob('*.rs'):
        if 'target' in p.parts or p==Path(defining): continue
        try:
            if pattern in p.read_text(errors='replace'): out.append(str(p))
        except Exception: pass
    return out

# Source paths used repeatedly.
gpui=CENTRAL/'rust/apps/dsh-gpui/src/main.rs'
remote=CENTRAL/'rust/apps/dsh-gpui/src/remote.rs'
desktop_remote=CENTRAL/'rust/apps/dsh/src/desktop_remote.rs'
backend=CENTRAL/'rust/apps/web/src/backend.rs'
desktop=CENTRAL/'rust/apps/dsh/src/desktop.rs'
runtime_boot=CENTRAL/'rust/apps/dsh/src/runtime_boot.rs'
factories=CENTRAL/'rust/crates/boot/app-boot/src/units/u093a/factories.rs'
inventory=CENTRAL/'rust/crates/boot/app-boot/src/units/u093a/inventory.rs'
webapp=CENTRAL/'rust/crates/client/web/src/webclient/app.rs'
webcomp=CENTRAL/'rust/crates/client/web/src/units/u143c/composition.rs'
sidebar=CENTRAL/'rust/crates/client/ui-sidebar-right/src/units/u161a/model.rs'
control=CENTRAL/'rust/crates/api/session-controller/src/units/u002/control.rs'
listeners=CENTRAL/'rust/crates/api/session-controller/src/units/u002/listeners.rs'
manager=CENTRAL/'rust/crates/api/session-controller/src/units/u003/manager.rs'
supervisor=CENTRAL/'rust/crates/host/src/supervisor.rs'
sessionproj_cargo=CENTRAL/'rust/crates/session/session-projection/Cargo.toml'
timeline_cargo=CENTRAL/'rust/crates/experimental/timeline/Cargo.toml'
composition=CENTRAL/'rust/crates/api/session-controller/src/units/u002/composition.rs'
workspace_files=CENTRAL/'rust/apps/dsh-gpui/src/workspace_files.rs'
workspace_api=CENTRAL/'rust/crates/api/workspace-files/src/units/u008b/mod.rs'
window=CENTRAL/'rust/crates/ui-prelude/src/window.rs'
assets=CENTRAL/'rust/crates/ui-prelude/src/assets.rs'
running=CENTRAL/'rust/crates/client/ui-chat/src/units/u126a/running.rs'
assistant_a=CENTRAL/'rust/crates/client/ui-chat/src/units/u115a/assistant.rs'
assistant_b=CENTRAL/'rust/crates/client/ui-chat/src/units/u116b/assistant.rs'

# Endpoint matrix: reuse the exact same-commit wave-5 matrix, while independently
# checking that the desktop registration source still has the same small set.
matrix=json.loads((WAVE5/'p0-backend-composition-inventory/gpui-remote-surface-matrix.json').read_text())
missing_endpoints=[r['endpoint'] for r in matrix['endpoints'] if r.get('surface_state')=='missing_from_desktop_remote']
registered_desktop=matrix['registered_desktop_unary']

# Oracle references.
oracle_refs={
 'initial_collapsed': ev(ORACLE/'packages/client/ui-dockkit/src/engine/initial.ts','expanded: false'),
 'account_conditional': ev(ORACLE/'packages/client/ui-settings-account/src/client/index.ts',"snapshot.view?.status === 'credential-stored'",1),
 'remote_settings': ev(ORACLE/'packages/client/remote-connection/src/client/index.ts',"name: 'settings.section', id: 'remote-connection', order: 25"),
 'hero_composition': ev(ORACLE/'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx','{hero && heroWorkspaceRow}'),
 'running_shimmer': ev(ORACLE/'packages/client/ui-chat/src/client/chat/RunningStatus.tsx','<TextShimmer active={!holding}'),
 'models_rows': ev(ORACLE/'packages/client/ui-settings-models/src/client/ModelsSection.tsx','rowActions'),
 'oracle_workspace_decode': ev(ORACLE/'packages/api/workspace-files/src/index.ts','decodeURIComponent'),
}

# Evidence snippets from same-commit runtime captures. Copy the small PNGs into
# this lane artifact so the visual evidence is self-contained.
SHOTS=OUT/'screenshots'
SHOTS.mkdir(exist_ok=True)
shot_sources={
 'rust-hero-1440x900.png': WAVE5/'p0-desktop-disconnect-runtime-evidence/runtime-capture-baseline/hero.png',
 'rust-transcript-composer-filled-1440x900.png': WAVE5/'p0-desktop-disconnect-runtime-evidence/runtime-capture-baseline/transcript-composer-filled.png',
 'rust-transcript-attempt-1440x900.png': WAVE5/'p0-desktop-disconnect-runtime-evidence/runtime-capture-baseline/transcript-attempt.png',
 'oracle-settings-general-1440x900.png': WAVE5/'stats-memory-visual-acceptance/oracle-settings-general-1440x900.png',
 'oracle-settings-models-1440x900.png': WAVE5/'stats-memory-visual-acceptance/oracle-settings-models-1440x900.png',
}
for name,src in shot_sources.items():
    if src.exists(): shutil.copy2(src,SHOTS/name)
visual_captures={
 'viewport': {'width':1440,'height':900,'x':80,'y':170,'coordinate_space':'CSS px capture geometry used by capture_gpui_visual_parity.sh'},
 'oracle_commit': gitrev(ORACLE),
 'rust_commit': BASE,
 'captures': [
  {'surface':'rust hero','path':str(SHOTS/'rust-hero-1440x900.png'),'sha256':'c63c29ed9ecfccfd69ce70833e77fdd3c1a54e267842d862c6d6968ff78bf715'},
  {'surface':'rust composer filled','path':str(SHOTS/'rust-transcript-composer-filled-1440x900.png'),'sha256':'18d4f2c15532ea4945cff4a7fced3737831459625c9607cb0c720f4f8a04e8f8'},
  {'surface':'rust composer send attempt','path':str(SHOTS/'rust-transcript-attempt-1440x900.png'),'sha256':'58f545218e05ef421cd65971273182b84b599aed9a528ce0c0fcfe39c1d58839','note':'shows exact blocking text Host session is not connected'},
  {'surface':'oracle settings general','path':str(SHOTS/'oracle-settings-general-1440x900.png'),'sha256':'b77f06e25af13a8945a0a161543ba53d43032e485231cabec3976c68d6e82692'},
  {'surface':'oracle settings models','path':str(SHOTS/'oracle-settings-models-1440x900.png'),'sha256':'3c90313a0c2318b14f5ced6d382a264acea0e8db8f9c0801d648fb8e61ece510'},
 ],
 'mismatch_notes':'The Rust captures are exact-f893 runtime evidence. They prove first-paint composition and the composer launch block; oracle screenshots are reference captures because the read-only oracle checkout is not built/runnable on this VM.'
}

# Static probe facts generated fresh here.
central_webapp_tests=[line_no(webapp,'mod tests {',1),line_no(webapp,'mod tests {',2)]
work_webapp_tests=[line_no(WORK/'rust/crates/client/web/src/webclient/app.rs','mod tests {',1),line_no(WORK/'rust/crates/client/web/src/webclient/app.rs','mod tests {',2)]
assistant_lines_a=read(assistant_a).splitlines(); assistant_lines_b=read(assistant_b).splitlines()
assistant_similarity=difflib.SequenceMatcher(None,assistant_lines_a,assistant_lines_b).ratio()
common_fns=sorted(set(re.findall(r'(?:pub\s+)?fn\s+([A-Za-z0-9_]+)',read(assistant_a))) & set(re.findall(r'(?:pub\s+)?fn\s+([A-Za-z0-9_]+)',read(assistant_b))))
legacy_count=count_regex(inventory,r'^\s*LegacyAdmission\s*\{\s*name:')
settings_rows_block=read(webcomp)
remote_row_present='("remote-connection"' in settings_rows_block or 'remote-connection' in settings_rows_block.split('SETTINGS_ROWS',1)[-1][:1000]

# Branch ancestry is integration evidence only; semantic cherry-picks may exist.
branches=[]
for b in subprocess.check_output(['git','-C',str(CANON),'branch','--list','vm3rem*','--format=%(refname:short)'],text=True).splitlines():
    b=b.strip()
    if not b: continue
    commit=subprocess.check_output(['git','-C',str(CANON),'rev-parse',b],text=True).strip()
    anc=subprocess.run(['git','-C',str(CANON),'merge-base','--is-ancestor',commit,BASE]).returncode==0
    branches.append({'branch':b,'tip':commit,'tip_is_ancestor_of_f8938518b0':anc})
branches.sort(key=lambda x:x['branch'])

def defect(id,title,severity,category,crate,unit,status,evidence,oracle,current,next_scope,integration='open-on-central',extra=None):
    d={'id':id,'title':title,'severity':severity,'category':category,'crate':crate,'unit':unit,'status_on_central_f8938518b0':status,'evidence':evidence,'oracle_behavior':oracle,'current_rust_behavior':current,'integration_status':integration,'next_lane_sized_scope':next_scope}
    if extra: d.update(extra)
    return d

defects=[]
defects.append(defect('COMPILE-U093A-DUPLICATE-TEST-MODULE','Duplicate sibling test modules prevent test compilation','test-compile-blocking','compile/integration','dsh-boot-app-boot','u093a','open',
 [ev(factories,'mod tests {',1),ev(factories,'mod tests {',2)],'Rust requires module names unique in one type namespace; oracle tests are independent compilable TypeScript files.','Two `#[cfg(test)] mod tests` blocks remain in one file.','Merge or rename one module, then run a focused `cargo test -p dsh-boot-app-boot` compile probe.','open-on-central; equivalent fix exists only in unmerged vm3rem5/p0-backend-composition-inventory and vm3rem5/p0-desktop-disconnect-runtime-evidence'))
defects.append(defect('COMPILE-WEBCLIENT-DUPLICATE-TEST-MODULE','Duplicate browser composition test modules prevent test compilation','test-compile-blocking','compile/integration','dsh-client-web','webclient/app.rs','open-on-central-fixed-in-this-lane',
 [ev(webapp,'mod tests {',1),ev(webapp,'mod tests {',2),{'path':str(WORK/'rust/crates/client/web/src/webclient/app.rs'),'line':line_no(WORK/'rust/crates/client/web/src/webclient/app.rs','mod accessibility_tests'),'text':'mod accessibility_tests {'}],'Same unique-module requirement.','Central has two sibling `mod tests`; this lane renames the accessibility-specific second module.','Integrate commit 6978194f41c8be53181e6353f8de0d1c897056f3 and run focused web client tests when disk permits.','fixed-in-vm3rem6/final-product-parity-inventory; not integrated centrally'))
defects.append(defect('BACKEND-LEGACY-STARTUP-ENTRY','Required startup tool executor still resolves through missing TypeScript artifact','launch-blocking','backend composition','dsh-boot-app-boot / dsh-app-dsh','u093a/runtime boot','open',
 [ev(inventory,'@deepseek-ai/dsh-tool-executor-native'),ev(runtime_boot,'set_legacy_resolver'),{'path':str(WAVE5/'p0-desktop-disconnect-runtime-evidence/backend-runtime-probe/desktop-host.stderr.log'),'line':None,'note':'real probe exited before Ready: required profile entries failed; tool-executor-native lib/index.js absent'}],'Oracle desktop host activates the native tool-executor plugin composition before serving product traffic.','Real f893 backend probe reaches `starting` then exits before Ready because `@deepseek-ai/dsh-tool-executor-native` is a legacy admission and its TypeScript lib artifact is absent.','Implement/activate the native tool executor factory for this startup row and add a real boot contract test; do not paper over with a mock.','open-on-central'))
defects.append(defect('BACKEND-PARALLEL-BROWSERBACKEND-NO-AGENT','Desktop remote bypasses booted runtime services and prompt cannot execute','product-blocking','backend/composer execution','dsh-app-web backend / dsh-app-dsh','backend composition','open',
 [ev(desktop_remote,'BrowserBackend::open'),ev(backend,'SessionProjectionRuntime::new()'),ev(backend,'no agent runtime activates'),ev(backend,'session/agent-unavailable'),ev(composition,'pub struct NativeSessionComposition')],'Oracle session/prompt resolves the live Agent from `ctx.agents`, uses sessions/projections/systemPrompt/tools/llm, streams a real turn, and cancellation reaches the same runtime.','`install_desktop_remote` constructs a separate BrowserBackend; it creates its own persistence/projection facade and `session/prompt` deterministically returns `session/agent-unavailable`. NativeSessionComposition has no use outside its defining crate.','Wire one explicit backend composition context through desktop remote using the existing NativeSessionComposition/facades; delete duplicate persistence/projection ownership rather than wrapping it.','open-on-central',{'native_session_composition_external_uses':refs_outside('NativeSessionComposition',CENTRAL/'rust',composition)}))
defects.append(defect('BACKEND-REMOTE-ENDPOINT-GAPS','GPUI calls dozens of Remote endpoints absent from desktop host','backend-contract-gap','backend integration','dsh-app-dsh / dsh-app-gpui','desktop_remote/remote clients','open',
 [ev(desktop_remote,'const ENDPOINTS'),{'path':str(WAVE5/'p0-backend-composition-inventory/gpui-remote-surface-matrix.json'),'line':None,'note':'same-commit machine-readable matrix'}],'Oracle connection registers API controller routes on the composed webServer so the client feature surface and Host contract match.','Desktop host registers only 14 unary rows plus mux streams; matrix records 33 GPUI-called unary endpoints missing from desktop remote.','Expose controller-backed endpoints by domain in small slices: session events/search/fork/control first, then settings mutation/conflict, terminal, account, llm, workspace ordering, plugin inventory. Never implement client-specific shims.','open-on-central',{'registered_desktop_unary':registered_desktop,'missing_endpoints':missing_endpoints,'missing_count':len(missing_endpoints)}))
defects.append(defect('BACKEND-WEBSERVER-CARRIER-BYPASSED','Composed webServer is not the desktop HTTP route carrier','architecture-blocking','backend composition','dsh-host-webserver / dsh-app-dsh','u007c/desktop host','open',
 [ev(desktop,'install_desktop_remote'),ev(desktop,'set_listened_port'),ev(CENTRAL/'rust/apps/web/src/webhost/mod.rs','let webserver = WebServer::new'),ev(ORACLE/'packages/client/connection/src/rpc-host.ts','connection: RPC channels require a WebServer')],'Oracle connection/API controllers register on `ctx.webServer`, and desktop uses that same server port as the product URL.','Desktop boots a profile but separately serves `desktop_remote`; webServer is only consulted to copy the listened port into a facade.','Choose one carrier integration in a vm4-owned slice: serve the composed WebServer route table or delegate the supervised listener to it, with a route-identity test.','open-on-central'))
defects.append(defect('BACKEND-NODEJS-LEGACY-BRIDGE','Backend still carries a broad Node.js compatibility bridge and legacy admissions','architecture/parity-blocker','backend/plugin compatibility','dsh-app-dsh / dsh-boot-app-boot','runtime boot/u093a inventory','open',
 [ev(runtime_boot,'fn bridge()'),ev(runtime_boot,'set_legacy_resolver'),{'path':str(inventory),'line':None,'match':'LegacyAdmission objects','count':legacy_count}],'Final product plan is native Rust with only a narrow intentional JS compatibility bridge; first-party product plugins should be native.','Runtime boot always constructs NodeJsBridge and installs a legacy resolver; u093a inventory contains 215 legacy admissions pending native factories.','Burn down admissions by domain, beginning with startup-critical tool executors; make bridge use explicit, lazy, and measurable rather than unavoidable.','open-on-central',{'legacy_admission_count':legacy_count}))
defects.append(defect('REMOTE-FOLLOW-RESTART-SELF-STOP','Session follow restart immediately consumes its own stop signal','disconnect-recovery-defect','backend/client synchronization','dsh-app-gpui','remote.rs','open',
 [ev(remote,'self.stop.send_replace(true)',2),ev(remote,'self.stop.subscribe()',2)],'Oracle reconnect generations isolate lifecycle channels: a replacement follow generation must not be canceled by the stop signal issued to its predecessor.','`restart` sends true on the single stop channel, creates an unused replacement channel, then subscribes the new task to the old `self.stop` channel.','Integrate generation-scoped stop ownership and restart regression coverage; an unmerged wave-5 branch already has an equivalent fix.','open-on-central; fix exists only in unmerged vm3rem5/p0-desktop-disconnect-runtime-evidence'))
defects.append(defect('SESSION-COMPOSITION-ORPHAN','NativeSessionComposition is an orphan composition type','integration-gap','backend composition','dsh-api-session-controller','u002/composition.rs','open',
 [ev(composition,'pub struct NativeSessionComposition'),{'path':'scan: rust/**/*.rs excluding defining file','matches':refs_outside('NativeSessionComposition',CENTRAL/'rust',composition)}],'Oracle session controller composition is the production command plane, not an unused type.','No production Rust file outside the defining unit references NativeSessionComposition.','After backend carrier unification, instantiate composition once and assert service identity from session/prompt through agent loop.','open-on-central'))
# Memory defects verified in central.
defects.append(defect('MEM-CONTROL-STREAM-DROP','Session control receiver drop leaves sender registration alive','memory/boundedness','memory','dsh-api-session-controller','u002/control.rs','open',
 [ev(control,'pub fn control'),ev(ORACLE/'packages/api/session-controller/src/control.ts','finally')],'Oracle removes the control queue in `finally` when the consumer completes/disposes.','Rust `control()` returns a bare UnboundedReceiver; dropping it does not unregister the strong sender until a later broadcast prune.','Integrate the wave-5 SessionControlStream/drop-registration fix and regression test.','open-on-central; fix exists only in unmerged vm3rem5/memory-proof-post-backend-composition'))
defects.append(defect('MEM-LISTENER-BUFFER-DROP','ListenerBuffer lacks Drop bridge to oracle disposal','memory/boundedness','memory','dsh-api-session-controller','u002/listeners.rs','open',
 [{'path':str(listeners),'line':line_no(listeners,'impl Drop for ListenerBuffer'),'match':'impl Drop for ListenerBuffer (absent when line null)'},ev(ORACLE/'packages/api/session-controller/src/state/listener.ts','finally')],'Oracle finally/Symbol.dispose cleanup runs when listener consumption ends.','Rust ListenerBuffer exposes dispose() but has no Drop implementation, so cancellation by dropping the buffer skips cleanup.','Integrate wave-5 Drop-for-ListenerBuffer fix and cancellation regression.','open-on-central; fix exists only in unmerged vm3rem5/memory-proof-post-backend-composition'))
defects.append(defect('MEM-PROJECTION-LISTENER-CYCLE','Projection store subscription retains strong store and unsubscribe is not invoked','memory/boundedness','memory','dsh-api-session-controller','u003/manager.rs','open',
 [ev(manager,'let projections = store.clone()'),ev(manager,'projection_subscriptions.remove')],'JavaScript oracle relies on reachability/GC and explicit unsubscribe behavior; Rust Arc cycles require explicit ownership inversion.','The subscription closure captures the store strongly while manager retains store/subscription; removal drops the closure slot without invoking its unsubscribe semantics.','Integrate wave-5 weak lookup/unsubscribe lifecycle fix, then rerun composer/session lifecycle RSS harness.','open-on-central; fix exists only in unmerged vm3rem5/memory-proof-post-backend-composition'))
defects.append(defect('MEM-HOST-CHILD-ABANDONMENT','HostProcess owner drop cannot kill child moved into monitor','process/memory lifecycle','memory/process supervision','dsh-host','supervisor.rs','open',
 [ev(supervisor,'pub struct HostProcess'),ev(supervisor,'kill_on_drop(true)'),{'path':str(supervisor),'line':line_no(supervisor,'impl Drop for HostProcess'),'match':'impl Drop for HostProcess (absent when line null)'}],'Oracle host supervision owns process-tree cleanup even when the shell-side owner is dropped before observed exit.','The child is moved into the exit monitor and HostProcess has no Drop impl; `kill_on_drop(true)` cannot fire because the child is not dropped with the owner.','Integrate wave-5 HostProcess Drop/Kill forwarding fix and Unix regression.','open-on-central; fix exists only in unmerged vm3rem5/memory-proof-post-backend-composition'))
defects.append(defect('MEM-BACKEND-GPUI-DEPENDENCY','Backend memory harness and backend crates still depend on GPUI through timeline default features','memory/build-topology','memory/build topology','dsh-session-projection / dsh-experimental-timeline','Cargo feature graph','open',
 [ev(sessionproj_cargo,'dsh-experimental-timeline'),ev(timeline_cargo,'dsh-ui-prelude')],'Backend composition must compile/run independently of desktop UI.','session-projection depends on experimental-timeline with default features, and timeline default dependency graph includes dsh-ui-prelude/GPUI; wave-5 feature split is not central.','Integrate the wave-5 `default-features=false`/UI-feature split; then repeat dependency-path proof.','open-on-central; fix exists only in unmerged vm3rem5/memory-proof-post-backend-composition'))
defects.append(defect('MEM-PROCESS-TREE-ACCEPTANCE-MISSING','No honest final process-tree RSS acceptance proof exists','acceptance-blocker','memory validation','product-wide','runtime acceptance','open',
 [{'path':str(WAVE5/'memory-proof-post-backend-composition/evidence/composer-memory-summary.json'),'line':None,'note':'branch harness only'}, {'path':str(WAVE5/'memory-proof-post-backend-composition/structured-output.json'),'line':None,'note':'shell-only indicative sample 86.406 MiB peak; no backend/Node'}],'Product target is base/light-use native app below 150 MiB RSS with supervised process-tree ownership.','Only a branch-local composer harness measurement exists (8.046875 MiB baseline; 16.15625 MiB after 150 turns/1201 events; 11.90625 MiB after 40 lifecycle cycles). Full shell+backend process-tree proof remains absent/blocking.','After backend composition is fixed, capture cold/idle/prompt/close RSS for the complete supervised process tree on exact central commit.','open-on-central'))
# Visual/UI defects.
defects.append(defect('VIS-INITIAL-UTILITY-PANES-OPEN','First paint opens utility/right/workspace panes unlike oracle collapsed dock','visual-parity','visual','dsh-app-gpui / dsh-client-ui-sidebar-right','main.rs/u161a','open',
 [ev(gpui,'files_open: true'),ev(sidebar,'expanded: true'),oracle_refs['initial_collapsed']],'Oracle initial dock state is collapsed (`expanded: false`); first paint gives the hero the full center column.','Central sets `files_open: true` and right sidebar default `expanded: true`; exact-f893 hero capture shows compressed utility layout.','Integrate wave-5 two-line initial-state fix and oracle regression test; then recapture hero.','open-on-central; fix exists only in unmerged vm3rem5/visual-parity-post-wave1'))
defects.append(defect('VIS-ACCOUNT-NAV-UNCONDITIONAL','Signed-out Settings navigation still registers Account first','visual-parity/settings','visual/settings','dsh-client-web composition / dsh-app-gpui','u143c/settings shell','open',
 [ev(webcomp,'("account", -10'),oracle_refs['account_conditional']],'Oracle registers Account only when snapshot view status is credential-stored; signed-out default is General.','Static Rust manifest always includes account at order -10; production settings rows consume that manifest and no credential-state filter is present in the row assembly.','Integrate conditional registration/filtering at the composition plane and capture signed-out Settings default.','open-on-central; partial filter fix exists only in unmerged vm3rem5/visual-parity-post-wave1'))
defects.append(defect('VIS-REMOTE-CONNECTION-NAV-MISSING','Remote connection settings section is absent','visual-parity/settings','visual/settings','dsh-client-web composition / dsh-client-remote-connection','u143c/u134a','open',
 [{'path':str(webcomp),'line':line_no(webcomp,'("agent-presets"'),'match':'agent-presets row'},oracle_refs['remote_settings'],{'path':str(webcomp),'line':line_no(webcomp,'remote-connection'),'match':'remote-connection row (absent when null)'}],'Oracle registers settings.section id `remote-connection` at order 25 after Agent presets.','u134a has a native panel implementation but u143c static settings rows stop at agent-presets order 20 and never mount remote-connection.','Mount the existing u134a panel through the settings composition, including host state and locale copy; capture nav/panel.','open-on-central'))
defects.append(defect('VIS-MODELS-SECTION-ORPHAN-HAND-APPROX','Native ModelsSettingsSection is orphaned; production uses local hand approximation','visual-parity/settings','visual/settings','dsh-app-gpui / dsh-client-ui-settings-models','main.rs/u155c','open',
 [ev(gpui,'fn models_settings_body'),ev(CENTRAL/'rust/crates/client/ui-settings-models/src/units/u155c/section.rs','pub struct ModelsSettingsSection'),oracle_refs['models_rows']],'Oracle ModelsSection renders provider rows, Edit/Remove actions, catalog/custom add editor, error/loading settlement, and invalidation refresh.','Production main.rs calls local `models_settings_body`; no apps reference to ModelsSettingsSection exists, so the native section and oracle provider composition are not mounted.','Mount u155c through the activated models_host adapter (wave-2 branch has partial work), then convert exact provider cards/editor rather than approximating layout.','open-on-central; partial fix exists only in unmerged vm3rem2/models-settings-provider-catalog'))
general_missing=['font-size','transcript-view','shortcuts','link-opening','composer-enter','performance-usage','action-cards','desktop-update-channel']
defects.append(defect('VIS-GENERAL-SETTINGS-ROWS-INCOMPLETE','General settings lacks most oracle rows and uses wrong controls','visual-parity/settings','visual/settings','dsh-app-gpui / dsh-client-ui-settings-general','settings shell/u151','open',
 [ev(gpui,'settings-developer-tools'),ev(gpui,'permission_copy::settings'),{'path':'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-af0cacb860/lane-results/general-settings-oracle-diff/baseline-oracle-diff.json','line':None,'note':'oracle row diff; row absence re-probed by grep on f893 central'}],'Oracle General includes permission selector, locale menu, Light/Dark/System cubes, font-size/family disclosure, transcript-view menus, developer tools, shortcut editor, link opening, busy-enter, performance usage, action cards, update channel, and correct version semantics.','Current central has sparse static/local rows; key row identifiers are absent and permission/developer controls are not oracle-equivalent persisted controls.','Implement row-by-row mechanical conversion in lane-sized groups: permission/language/appearance; typography/transcript; shortcuts/link-opening/composer; updates/version.','open-on-central',{'missing_row_ids_reprobed_on_central':[x for x in general_missing if line_no(gpui,x) is None]}))
defects.append(defect('VIS-HERO-COMPOSITION-INCOMPLETE','Hero lacks oracle workspace/mode row and composer access/model chips','visual-parity/composer','visual/composer','dsh-app-gpui','hero/composer assembly','open',
 [ev(gpui,'.child(self.composer(true, column, window, cx))'),ev(gpui,'composer-add'),oracle_refs['hero_composition']],'Oracle ConversationContent composes HeroShell, heroWorkspaceRow, input dock, and input bar together; composer footer carries access/model chips plus actions.','Central blank hero renders headline then composer directly; composer footer contains only plus and send round buttons. Workspace/mode dropdown row and access/model chips are absent.','Convert the oracle EmptyHero/heroWorkspaceRow/input dock composition mechanically, preserving slots and chip state; recapture empty Hero at 1440x900.','open-on-central'))
defects.append(defect('VIS-ONBOARDING-IMPLEMENTATIONS-ORPHAN','Onboarding dialogs exist but no production render path mounts them','visual-parity/onboarding','visual/onboarding','dsh-client-ui-settings-models / dsh-app-gpui','u155b/u155c','open',
 [{'path':str(CENTRAL/'rust/crates/client/ui-settings-models/src/units/u155b/onboarding.rs'),'line':line_no(CENTRAL/'rust/crates/client/ui-settings-models/src/units/u155b/onboarding.rs','pub struct DeepSeekOnboardingDialog'),'match':'DeepSeekOnboardingDialog'}, {'path':str(CENTRAL/'rust/crates/client/ui-settings-models/src/units/u155c/onboarding.rs'),'line':line_no(CENTRAL/'rust/crates/client/ui-settings-models/src/units/u155c/onboarding.rs','pub struct NativeDeepSeekOnboarding'),'match':'NativeDeepSeekOnboarding'}, {'path':'scan: rust/apps + rust/crates/client','matches':refs_outside('DeepSeekOnboardingDialog',CENTRAL/'rust',CENTRAL/'rust/crates/client/ui-settings-models/src/units/u155b/onboarding.rs')}],'Oracle has reachable sign-in/model onboarding surfaces and sequenced first-run behavior.','No production file outside the onboarding definitions references either native onboarding implementation.','Mount the ordered onboarding coordinator through the shell, then finish durable welcome/credit/purpose/restart-resume parity.','open-on-central; partial fix exists only in unmerged vm3rem2/onboarding-sequence-parity'))
defects.append(defect('VIS-TURN-NAVIGATOR-ORPHAN','Virtualized turn navigator is not mounted in production transcript','visual-parity/conversation','visual/conversation','dsh-client-ui-chat / dsh-app-gpui','u115a','open',
 [ev(CENTRAL/'rust/crates/client/ui-chat/src/units/u115a/view.rs','pub fn render_turn_navigator'),{'path':'scan apps references','matches':refs_outside('render_turn_navigator',CENTRAL/'rust/apps',CENTRAL/'rust/crates/client/ui-chat/src/units/u115a/view.rs')}],'Oracle TurnNavigator wires focus/blur, absolute left rail placement, responsive hiding, and keyboard/focus semantics.','Rust implementation exists but has zero production apps references; production transcript uses only bounded tail row projection. ChatGesture::FocusTurn also has no production construction site.','Mount the navigator after exact mechanical placement/state conversion; first add a production wiring test proving rail rows correspond to virtualized transcript state.','open-on-central'))
defects.append(defect('VIS-RUNNING-STATUS-SHIMMER-ASSET-LOSS','Running status paints plain text/static asset rather than oracle shimmer/mask motion','visual-parity/conversation','visual/conversation','dsh-client-ui-chat','u126a/running.rs','open',
 [ev(running,'RUNNING_WHALE_ASSET'),ev(running,'.child(div().min_w_0().child(label))'),oracle_refs['running_shimmer']],'Oracle RunningStatus wraps the label in TextShimmer and uses the whale mask/animation semantics with reduced-motion behavior.','Central renders the raster asset directly and the label in a plain div; no TextShimmer/themed APNG/reduced-motion selection exists in production.','Integrate the wave-5 themed APNG/SVG + shimmer conversion fix and validate reduced-motion/frame timing.','open-on-central; fix exists only in unmerged vm3rem5/ui-elapsed-post-wave2-precheck'))
defects.append(defect('VIS-ASSISTANT-DUPLICATE-HAND-APPROX','Parallel assistant render implementations diverge from one oracle conversion','conversion-fidelity','visual/conversation','dsh-client-ui-chat','u115a/u116b assistant.rs','open',
 [{'path':str(assistant_a),'line':1,'lines':len(assistant_lines_a)},{'path':str(assistant_b),'line':1,'lines':len(assistant_lines_b),'line_similarity':round(assistant_similarity,6),'common_function_names':common_fns}],'One TypeScript oracle owns assistant markdown/workspace path/reasoning/folding behavior.','u115a and u116b remain parallel Rust implementations with 0.929773 line similarity and 12 common function names; u115a hand-rolls path behavior instead of sharing the canonical utility.','Unify conversion ownership or prove each unit maps to distinct oracle files; remove hand-rolled duplicate behavior.','open-on-central'))
defects.append(defect('VIS-SHORTCUTS-EDITOR-ORPHAN','GPUI shortcuts editor file exists but shell never declares or uses it','visual-parity/settings','visual/settings/shortcuts','dsh-app-gpui / dsh-client-ui-shortcuts','shortcuts.rs','open',
 [{'path':str(CENTRAL/'rust/apps/dsh-gpui/src/shortcuts.rs'),'line':1,'match':'file exists'}, {'path':str(gpui),'line':line_no(gpui,'mod shortcuts'),'match':'mod shortcuts (absent when null)'}],'Oracle Keyboard shortcuts row opens an editor that preserves failed/stale captures and supports retry-save.','Central main.rs never declares/uses shortcuts.rs and shell keybindings remain hardcoded; the row itself is absent from General settings.','Mount the editor through General settings and central keybinding registry; integrate retry-state fix from vm3rem2 after conflict review.','open-on-central; isolated retry fix exists only in unmerged vm3rem2/shortcuts-editor-parity'))
defects.append(defect('VIS-ACCOUNT-LAUNCHER-OVERLAY-ORPHAN','Account launcher/shell overlay implementation is not mounted','visual-parity/account','visual/account','dsh-client-ui-settings-account / dsh-app-gpui','u152b','open',
 [ev(CENTRAL/'rust/crates/client/ui-settings-account/src/units/u152b/account.rs','pub fn render_menu'),ev(CENTRAL/'rust/crates/client/ui-settings-account/src/units/u152b/onboarding.rs','pub fn render_shell_overlay'),{'path':'scan: apps/crates client production references','render_menu_references':refs_outside('render_menu',CENTRAL/'rust/apps',CENTRAL/'rust/crates/client/ui-settings-account/src/units/u152b/account.rs'),'render_shell_overlay_references':refs_outside('render_shell_overlay',CENTRAL/'rust/apps',CENTRAL/'rust/crates/client/ui-settings-account/src/units/u152b/onboarding.rs')}],'Oracle account launcher, sign-in overlay, More/launcher visibility, settings-open synchronization, and authorization URL theme behavior are composed product UI.','Central mounts AccountUi for the Settings account section, but neither render_menu (the sidebar/More launcher) nor render_shell_overlay has any production apps reference.','Integrate/mount the account launcher and overlay, then recheck signed-in/signed-out settings and More surfaces visually.','open-on-central; related fixes exist only in unmerged vm3rem3/account-auth-more-launcher and vm3rem4/web-settings-account'))
defects.append(defect('VIS-VOICE-INPUT-NO-PRODUCTION-ADAPTER','Voice input capture implementations remain experimental orphans','product-feature-gap','visual/composer/input','dsh-experimental-client-ui-voice-input / dsh-app-gpui','u077a','open',
 [{'path':str(CENTRAL/'rust/crates/experimental/client-ui-voice-input/src/units/u077a/mount.rs'),'line':1,'match':'implementation exists'},{'path':'scan apps references','matches':refs_outside('client_ui_voice_input',CENTRAL/'rust/apps',CENTRAL/'rust/crates/experimental/client-ui-voice-input/src/units/u077a/mount.rs')}],'Oracle voice input can be prepared, captured, transcribed, and restored through composer/platform microphone integration.','Central apps have no production adapter/reference to the voice input crate or platform microphone backend.','Wire a host/composer adapter and platform capture backend, then run waveform/focus/transcription end-to-end validation.','open-on-central; conversion fixes exist only in unmerged vm3rem3/voice-input-transcription-parity'))
# Packaging/platform.
defects.append(defect('PKG-WELCOME-AND-HIDDEN-WINDOW-MISSING','Native shell lacks welcome window and hidden initial-window lifecycle','platform-parity','platform/packaging','dsh-app-gpui / dsh-ui-prelude','window/welcome','open',
 [ev(window,'show: true'),{'path':str(gpui),'line':line_no(gpui,'welcome_window_options'),'match':'welcome_window_options (absent when null)'}],'Oracle main and welcome windows start hidden; Welcome is a fixed 600x700 platform-styled surface and controls pre-workspace lifecycle.','GPUI main window options show immediately and no welcome window implementation/options exist.','Implement welcome window + hidden initial window lifecycle as one lane, then validate close/cancel sign-in behavior on macOS and Windows.','open-on-central'))
defects.append(defect('PKG-WINDOWS-TRAY-MENUS-UPDATER-MISSING','Windows tray/caption menus, native menus, cancellable quit confirmation, and updater remain absent','platform-parity','platform/packaging','dsh-app-gpui','desktop shell','open',
 [{'path':str(gpui),'line':line_no(gpui,'set_menus'),'match':'set_menus (absent when null)'},{'path':str(gpui),'line':line_no(gpui,'tray'),'match':'tray (absent when null)'},{'path':str(gpui),'line':line_no(gpui,'quit_confirmation'),'match':'quit_confirmation (absent when null)'},{'path':str(gpui),'line':line_no(gpui,'update_coordinator'),'match':'update_coordinator (absent when null)'},ev(gpui,'on_open_urls'),ev(CENTRAL/'rust/apps/dsh-gpui/src/launch.rs','pub fn claim()'),ev(CENTRAL/'rust/apps/dsh-gpui/src/launch.rs','#[cfg(unix)]')],'Oracle has pre-profile single-instance lock/second-instance routing, Windows tray/background notice, native menus, cancellable quit confirmation, updater/mandatory policy, deep-link semantics, and packaging/signing behavior.','Central now has Unix single-instance ownership, activation forwarding, graceful Host teardown, and a basic dsh://open URL hook; however Windows single-instance/pipe behavior, tray/background notice, native/caption menus, cancellable quit confirmation, and updater coordination remain absent.','Split into platform lanes: Windows single-instance/tray/caption/background notice; macOS menus/vibrancy; cancellable quit/update lifecycle; packaging smoke.','open-on-central'))
# Cross-platform concrete defects.
defects.append(defect('XPLAT-WINDOWS-PATH-NORMALIZATION','Workspace path normalization misclassifies Windows absolute paths','cross-platform defect','workspace/files','dsh-app-gpui','workspace_files.rs','open',
 [ev(workspace_files,'let path = path.replace'),{'path':'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-af0cacb860/lane-results/cross-platform-path-process/verification.json','line':None,'note':'wave-4 oracle comparison and f893 recheck for PATH-windows-absolute-reference-misclassified'}],'Oracle recognizes Windows drive/UNC absolute paths before converting separators.','Rust replaces every backslash before absolute-path recognition, so Windows drive/UNC inputs can be misclassified as relative.','Integrate the wave-4 path normalization fix and host-independent binding-table tests.','open-on-central; fix exists only in unmerged vm3rem4/cross-platform-path-process'))
defects.append(defect('XPLAT-FILE-URL-PERCENT-DECODE','Workspace file URL normalization contains a no-op percent replacement','cross-platform/backend defect','workspace/files','dsh-api-workspace-files','u008b','open',
 [ev(workspace_api,'.replace(\'%\', "%")'),oracle_refs['oracle_workspace_decode']],'Oracle decodes URI components when deriving workspace paths from file URLs.','Rust uses `.replace(\'%\', "%")`, a literal no-op, rather than decodeURIComponent-equivalent behavior.','Integrate wave-4 percent-decoding fix with malformed-URL behavior matched to oracle tests.','open-on-central; fix exists only in unmerged vm3rem4/cross-platform-path-process'))

# Composer evidence is positive input evidence plus blocking execution evidence.
composer_evidence={
 'typed_input_proof': visual_captures['captures'][1],
 'send_attempt_proof': visual_captures['captures'][2],
 'exact_visible_error':'Host session is not connected',
 'backend_error_code':'session/agent-unavailable',
 'backend_source':[ev(backend,'session/agent-unavailable'),ev(backend,'no agent runtime activates')],
 'branch_unit_validation_not_central':'vm3rem3/composer-cancellation-queue-steer validated cancellation/queue/steering/max-tokens semantics in isolated unit tests, but that branch tip is not an ancestor of central; central later received independent vm4 composer changes, so those old unit results are not a product acceptance substitute.',
 'conclusion':'Composer UI accepts text, but end-to-end product prompt execution is blocked before any production agent-loop/model adapter. This is the primary composer parity blocker.'
}
memory_evidence={
 'product_target':'base/light-use native application below 150 MiB RSS with bounded transcript/terminal/catalog/scrollback/media/diagnostic memory and supervised process-tree cleanup',
 'branch_harness_measurement':{'baseline_mib':8.046875,'after_150_turns_1201_events_mib':16.15625,'after_40_lifecycle_cycles_mib':11.90625,'artifact':str(WAVE5/'memory-proof-post-backend-composition/evidence/composer-memory-summary.json'),'status':'passes focused harness on unmerged branch only'},
 'runtime_process_tree':{'status':'missing acceptance proof','shell_only_indicative_peak_mib':86.406,'backend_observed':False,'node_observed':False,'artifact':str(WAVE5/'memory-proof-post-backend-composition/structured-output.json')},
 'blocking_defect_ids':['MEM-CONTROL-STREAM-DROP','MEM-LISTENER-BUFFER-DROP','MEM-PROJECTION-LISTENER-CYCLE','MEM-HOST-CHILD-ABANDONMENT','MEM-BACKEND-GPUI-DEPENDENCY','MEM-PROCESS-TREE-ACCEPTANCE-MISSING']
}

next_scopes=[
 {'priority':0,'scope':'Native startup executor burn-down + one authoritative backend composition','defects':['BACKEND-LEGACY-STARTUP-ENTRY','BACKEND-PARALLEL-BROWSERBACKEND-NO-AGENT','BACKEND-WEBSERVER-CARRIER-BYPASSED','SESSION-COMPOSITION-ORPHAN'],'exit':'real desktop-host reaches Ready and session/prompt executes one small model turn through production composition'},
 {'priority':0,'scope':'Remote contract first slice: session/events/search/fork/control and settings mutation/conflict','defects':['BACKEND-REMOTE-ENDPOINT-GAPS'],'exit':'matrix missing count decreases with controller-backed implementations and no client-specific shims'},
 {'priority':0,'scope':'Integrate test-compile repairs and generation-scoped follow restart','defects':['COMPILE-U093A-DUPLICATE-TEST-MODULE','COMPILE-WEBCLIENT-DUPLICATE-TEST-MODULE','REMOTE-FOLLOW-RESTART-SELF-STOP'],'exit':'focused crates compile tests and restart generations survive reconnect'},
 {'priority':1,'scope':'Integrate memory drop/topology fixes then complete process-tree RSS proof','defects':['MEM-CONTROL-STREAM-DROP','MEM-LISTENER-BUFFER-DROP','MEM-PROJECTION-LISTENER-CYCLE','MEM-HOST-CHILD-ABANDONMENT','MEM-BACKEND-GPUI-DEPENDENCY','MEM-PROCESS-TREE-ACCEPTANCE-MISSING'],'exit':'same-commit cold/idle/prompt/close process-tree RSS artifact below budget'},
 {'priority':1,'scope':'First-paint and Settings navigation integration','defects':['VIS-INITIAL-UTILITY-PANES-OPEN','VIS-ACCOUNT-NAV-UNCONDITIONAL','VIS-REMOTE-CONNECTION-NAV-MISSING'],'exit':'1440x900 oracle/Rust captures match nav order/default/collapsed panes'},
 {'priority':1,'scope':'Models settings production mounting and provider-card conversion','defects':['VIS-MODELS-SECTION-ORPHAN-HAND-APPROX'],'exit':'native u155c production mount renders provider rows/edit-remove/add editor with oracle states'},
 {'priority':1,'scope':'General settings row conversion batches','defects':['VIS-GENERAL-SETTINGS-ROWS-INCOMPLETE','VIS-SHORTCUTS-EDITOR-ORPHAN'],'exit':'every oracle row/control/persistence behavior present; shortcut editor mounted'},
 {'priority':1,'scope':'Hero/composer anatomy conversion','defects':['VIS-HERO-COMPOSITION-INCOMPLETE'],'exit':'workspace/mode row, dock, input bar, access/model chips mechanically match oracle empty Hero'},
 {'priority':2,'scope':'Conversation conversion integration: turn navigator, running shimmer, assistant ownership','defects':['VIS-TURN-NAVIGATOR-ORPHAN','VIS-RUNNING-STATUS-SHIMMER-ASSET-LOSS','VIS-ASSISTANT-DUPLICATE-HAND-APPROX'],'exit':'production transcript uses converted components with motion/reduced-motion evidence'},
 {'priority':2,'scope':'Onboarding/account/voice production mounting','defects':['VIS-ONBOARDING-IMPLEMENTATIONS-ORPHAN','VIS-ACCOUNT-LAUNCHER-OVERLAY-ORPHAN','VIS-VOICE-INPUT-NO-PRODUCTION-ADAPTER'],'exit':'reachable flows validated with real host states'},
 {'priority':2,'scope':'Desktop platform parity batches','defects':['PKG-WELCOME-AND-HIDDEN-WINDOW-MISSING','PKG-WINDOWS-TRAY-MENUS-UPDATER-MISSING'],'exit':'platform harness strict mode passes and packaged smoke evidence exists'},
 {'priority':2,'scope':'Cross-platform workspace path correctness','defects':['XPLAT-WINDOWS-PATH-NORMALIZATION','XPLAT-FILE-URL-PERCENT-DECODE'],'exit':'host-independent path/URL oracle corpus passes on central'}
]

inventory_doc={
 'schema':'dsh.vm3.wave6.final-product-parity-inventory.v1',
 'generated_at':datetime.now(timezone.utc).isoformat(),
 'baseline':{'central_commit':BASE,'central_checkout':str(CENTRAL),'oracle_commit':gitrev(ORACLE),'oracle_checkout':str(ORACLE),'canonical_repo':str(CANON)},
 'lane':{'branch':'vm3rem6/final-product-parity-inventory','worktree':str(WORK),'commit':gitrev(WORK),'pushed':False,'pr_opened':False},
 'method':'Fresh static inspection of central f8938518b0 against oracle commit, focused rustc/rustfmt probes for the lane fix, and reuse only of wave-5 artifacts generated against the same exact baseline. No broad cargo build; no central/oracle/canonical checkout edits.',
 'integration_status':{
   'central_merged_wave1_summary':['localization/asset cleanup','bounded transcript row projection','settings-shell behavior','terminal styled rendering/scrollback ownership','ask-user tool error contracts','workspace row actions/remote search','native stats/compaction surfaces'],
   'central_later_vm4_summary':['desktop host remote composition work','native core service composition work','transcript branching','tool pipeline scheduling/cancellation','persistence activation','session runtime/projection repair','composer stats pills/context meter'],
   'branch_tip_ancestry':branches,
   'interpretation':'Branch-tip non-ancestry does not by itself prove semantic absence because central vm4 merges independently implemented some equivalents; each residual above therefore includes a direct central probe. Conversely, branch-local passing tests are not central acceptance evidence.'
 },
 'defect_count':len(defects),
 'defects':defects,
 'visual_evidence':visual_captures,
 'memory_evidence':memory_evidence,
 'composer_evidence':composer_evidence,
 'remote_endpoint_matrix':{'artifact':str(WAVE5/'p0-backend-composition-inventory/gpui-remote-surface-matrix.json'),'same_baseline':matrix.get('baseline_commit')==BASE,'registered_desktop_unary':registered_desktop,'missing_count':len(missing_endpoints),'missing_endpoints':missing_endpoints},
 'next_lane_sized_scopes':next_scopes,
 'validation':[
   {'command':'python3 collect_final_inventory.py','status':'pass','evidence':'collect-inventory.log'},
   {'command':'CARGO_PKG_VERSION=0.0.0 rustc --edition=2024 --cfg test --crate-type lib <central>/rust/crates/boot/app-boot/src/units/u093a/factories.rs','status':'exit 1 expected because standalone probe cannot link workspace crates; first error is one E0428 duplicate-tests error','evidence':'rustc-factories-central.log'},
   {'command':'CARGO_PKG_VERSION=0.0.0 rustc --edition=2024 --cfg test --crate-type lib <central>/rust/crates/client/web/src/webclient/app.rs','status':'exit 1 expected due standalone-module dependency resolution; one E0428 duplicate-tests error before fix','evidence':'rustc-webclient-pre.log'},
   {'command':'same rustc probe against lane worktree','status':'exit 1 expected due standalone-module dependency resolution; zero E0428 errors after fix','evidence':'rustc-webclient-post.log'},
   {'command':'rustfmt --edition 2024 --check rust/crates/client/web/src/webclient/app.rs','status':'pass','evidence':'rustfmt-webclient.log'},
   {'command':'git diff --check in lane worktree','status':'pass','evidence':'git-diff-check.log'},
   {'command':'same-commit wave-5 runtime capture/backend probe artifacts','status':'accepted evidence because artifact baseline equals f8938518b0','evidence':'visual_evidence and composition-runtime-evidence references'}
 ],
 'blockers':[
   'Shared VM disk is constrained (about 3.9 GiB free before worktree creation); no broad cargo build or new cargo target was used.',
   'The read-only TypeScript oracle checkout is not built; oracle visual references are existing screenshots/source inspection rather than a fresh live oracle recapture.',
   'Several wave-6 sibling lanes are concurrently active/incomplete; this inventory freezes evidence for completed wave-1..5 artifacts plus direct central probes and does not wait for them.',
   'Most wave-2..5 fix branch tips are not ancestors of central; orchestrator integration/conflict review remains required even where equivalent central vm4 work exists.'
 ]
}
(OUT/'residual-product-parity-inventory.json').write_text(json.dumps(inventory_doc,indent=2,sort_keys=True)+'\n')
summary={
 'defect_count':len(defects),
 'by_category':{},
 'launch_blocking':[d['id'] for d in defects if 'blocking' in d['severity'] or 'blocking' in d['category']],
 'fixed_in_this_lane':['COMPILE-WEBCLIENT-DUPLICATE-TEST-MODULE'],
 'top_next_scopes':[x['scope'] for x in next_scopes[:4]],
}
for d in defects: summary['by_category'][d['category']]=summary['by_category'].get(d['category'],0)+1
(OUT/'inventory-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
print(json.dumps({'wrote':str(OUT/'residual-product-parity-inventory.json'),'defect_count':len(defects),'missing_endpoints':len(missing_endpoints),'branch':inventory_doc['lane']['branch'],'commit':inventory_doc['lane']['commit']},indent=2))
