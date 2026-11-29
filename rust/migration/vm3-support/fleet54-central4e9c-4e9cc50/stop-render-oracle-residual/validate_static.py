#!/usr/bin/env python3
"""Read-only mechanical validation for fleet54 stop-render-oracle-residual."""
import hashlib, json, os, re, subprocess
from datetime import datetime, timezone
from pathlib import Path

LANE='stop-render-oracle-residual'
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
FLEET53='6839679c8d6163bd9a392e397c242a1b385b661f'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST='/Users/devin/repos/deepseek-harness-gpui'
TS='/Users/devin/repos/deepseek-harness'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/stop-render-oracle-residual')
MANIFEST=Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json')
NOW=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
commands=[]
def run(cmd,cwd=None,check=True):
    commands.append({'cmd':' '.join(cmd),'cwd':cwd or os.getcwd(),'at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z')})
    p=subprocess.run(cmd,cwd=cwd,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    if check and p.returncode: raise RuntimeError(f'{cmd}: {p.stderr}')
    return p
def show(repo,rev,path): return run(['git','show',f'{rev}:{path}'],repo).stdout
def lines(text,needle): return [i for i,l in enumerate(text.splitlines(),1) if needle in l]
def blob(repo,rev,path): return run(['git','rev-parse',f'{rev}:{path}'],repo).stdout.strip()
def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def grep(pattern,paths):
    p=run(['git','grep','-n','-E',pattern,COMMIT,'--']+paths,RUST,False)
    return {'count':len([x for x in p.stdout.splitlines() if x.strip()]),'stdout':p.stdout,'stderr':p.stderr,'exit':p.returncode}
def excerpt(text,ranges,title):
    ls=text.splitlines(); out=[f'## {title}']
    for a,b in ranges:
        out.append(f'-- lines {a}-{b}')
        for n in range(a,min(b,len(ls))+1): out.append(f'{n:5d}\t{ls[n-1]}')
    return '\n'.join(out)+'\n'

input_path='rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs'
icons_path='rust/crates/ui-prelude/src/generated/icons.rs'
main_path='rust/apps/dsh-gpui/src/main.rs'
apply_path='rust/crates/client/ui-conversation/src/units/u121a/apply.rs'
shortcut_path='rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs'
shortcut_mod_path='rust/crates/client/ui-conversation/src/units/u121c/mod.rs'
fixed_path='rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs'
ci=show(RUST,COMMIT,input_path); ic=show(RUST,COMMIT,icons_path); main=show(RUST,COMMIT,main_path)
ca=show(RUST,COMMIT,apply_path); cs=show(RUST,COMMIT,shortcut_path); csm=show(RUST,COMMIT,shortcut_mod_path); cf=show(RUST,COMMIT,fixed_path)
oi=show(TS,ORACLE,'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx')
oa=show(TS,ORACLE,'packages/client/ui-conversation/src/client/apply.ts')
ot=show(TS,ORACLE,'packages/client/ui-primitives/src/Tooltip.tsx')
otest=show(TS,ORACLE,'packages/client/ui-conversation/tests/input-bar.client.spec.tsx')

manifest=json.loads(MANIFEST.read_text()) if MANIFEST.exists() else None
binaries={}
if manifest:
  for name in ('dsh','dsh-gpui'):
    path=Path(manifest.get('target_dir','/tmp/dshcentralrel-target'))/'release'/name
    rec={'path':str(path),'exists':path.exists()}
    if path.exists():
      st=path.stat(); digest=sha256(path)
      rec.update({'size':st.st_size,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'actual_sha256':digest,'manifest_sha256':manifest['files'][name]['sha256'],'sha256_matches_manifest':digest==manifest['files'][name]['sha256'],'manifest_size':manifest['files'][name]['size'],'size_matches_manifest':st.st_size==manifest['files'][name]['size'],'manifest_mtime':manifest['files'][name]['mtime']})
    binaries[name]=rec

# isolate circular_button body for accessibility facts
m=re.search(r'    fn circular_button\([\s\S]*?\n    fn render_slot\(',ci)
button_body=m.group(0) if m else ''
input_escape=re.findall(r'InputBarEvent::Escape|ComposerInputEvent::Escape',ci+main)
facts={
 'candidate_commit_object_type':run(['git','cat-file','-t',COMMIT],RUST).stdout.strip(),
 'oracle_commit_object_type':run(['git','cat-file','-t',ORACLE],TS).stdout.strip(),
 'blob_hashes':{p:{'candidate':blob(RUST,COMMIT,p),'fleet53':blob(RUST,FLEET53,p),'unchanged_from_fleet53':blob(RUST,COMMIT,p)==blob(RUST,FLEET53,p)} for p in (input_path,icons_path,main_path,apply_path,shortcut_path,shortcut_mod_path,fixed_path)},
 'input_bar':{
   'stop_fill_icon_occurrences':ci.count('icon("stop-fill")'),'stop_fill_lines':lines(ci,'icon("stop-fill")'),
   'composer_stop_exact_occurrences':ci.count('composer-stop-exact'),
   'composer_tooltip_struct_lines':lines(ci,'struct ComposerTooltip'),
   'composer_tooltip_keylike_terms':[x for x in ('shortcut','keycap','Esc','stopKeys','aria-label') if x in (ci[ci.find('struct ComposerTooltip'):ci.find('type EntityInput')] if 'struct ComposerTooltip' in ci else '')],
   'circular_button_focus_terms':[x for x in ('track_focus','FocusHandle','on_key_down','tab_stop','accessibility','aria') if x in button_body],
   'primary_stops_line':lines(ci,'let primary_stops ='), 'primary_disabled_line':lines(ci,'let primary_disabled ='),
   'interruptible_line':lines(ci,'let interruptible ='), 'show_primary_line':lines(ci,'show_primary:'),
   'independent_stop_click_lines':lines(ci,'cx.emit(InputBarEvent::Stop)'),
   'on_mouse_down_occurrences':ci.count('.on_mouse_down('), 'input_escape_variant_occurrences':len(input_escape),
 },
 'icons':{'stop_fill_exact_rect':bool(re.search(r'glyph: "stop-fill"[\s\S]*?<rect x="3" y="3" width="10" height="10" rx="3"',ic)),'stop_fill_lines':lines(ic,'glyph: "stop-fill"'),'composer_stop_exact_lines':lines(ic,'glyph: "composer-stop-exact"'),'composer_stop_exact_svg_exact':'<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"></rect>' in ic},
 'main':{'prompt_denied_false_lines':lines(main,'prompt_denied: false'),'cancel_denied_false_lines':lines(main,'cancel_denied: false'),'escape_key_down_lines':lines(main,'fn escape_key_down'),'remote_access_mentions':[x for x in ('ClientAccessState','AccessSource','fileUploads/upload','session/prompt','session/cancel') if x in main]},
 'shortcut_support':{'fixed_stop_shortcut_definition_lines':lines(ca,'pub fn fixed_stop_shortcut'),'fixed_stop_shortcut_esc_keys':'keys: vec!["Esc".into(), "Esc".into()]' in ca,'escape_shortcut_definition_lines':lines(cs,'pub struct EscapeShortcut'),'u121c_mod_exports_shortcut':'pub mod shortcut' in csm or 'pub use shortcut' in csm,'fixed_commands_contains_response_stop':'response.stop' in cf},
 'negative_grep':{
   'composer_stop_exact_consumers':grep(r'icon\("composer-stop-exact"',['rust']),
   'fixed_stop_shortcut_references':grep('fixed_stop_shortcut',['rust']),
   'escape_shortcut_references':grep('EscapeShortcut',['rust/apps/dsh-gpui','rust/crates/client/ui-conversation/src']),
   'input_escape_event_references':grep(r'InputBarEvent::Escape|ComposerInputEvent::Escape',['rust/apps/dsh-gpui','rust/crates/client/ui-conversation/src']),
   'main_access_projection':grep(r'ClientAccessState|AccessSource|fileUploads/upload|session/prompt.*access|session/cancel.*access',[main_path]),
 },
 'oracle':{'stop_rect_lines':lines(oi,'<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor" />'),'prompt_access_lines':lines(oi,"useAccess('session/prompt')"),'cancel_access_lines':lines(oi,"useAccess('session/cancel')"),'shortcut_keys_lines':lines(oi,'shortcutKeys={'),'aria_label_lines':lines(oi,'aria-label='),'aria_busy_lines':lines(oi,'aria-busy='),'on_mouse_down_keep_focus_lines':lines(oi,'onMouseDown={keepFocus}'),'apply_response_stop_lines':lines(oa,"id: 'response.stop'"),'tooltip_joined_aria_lines':lines(ot,'aria-label={shortcutKeys'),'tests_access_hiding_lines':lines(otest,'excludes session/prompt')+lines(otest,'excludes session/cancel')}
}

matrix=[
 {'check':'Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789','fleet_overlap':'residual'},
 {'check':'primaryStops derivation','result':'PASS','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175','fleet_overlap':'still passing'},
 {'check':'interruptible independent-stop derivation','result':'PASS','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193','fleet_overlap':'still passing'},
 {'check':'Stop/Send hidden when session access excludes cancel/prompt','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445','candidate_ref':'rust/apps/dsh-gpui/src/main.rs:18959-18960; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100,1114','fleet_overlap':'residual'},
 {'check':'primaryDisabled stop availability','result':'PASS-WITH-CAVEAT','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191','fleet_overlap':'same caveat: expression shape is equivalent only because facts are owner supplied; owner access projection is defective'},
 {'check':'Stop tooltip renders stopKeys keycaps and joined tooltip accessible name','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663-704','fleet_overlap':'residual'},
 {'check':'Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1157','fleet_overlap':'residual'},
 {'check':'Escape/Esc Esc stop shortcut is registered and reaches cancellation','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/apply.ts:286-295','candidate_ref':'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9610-9621','fleet_overlap':'residual central regression first identified at fleet53'},
 {'check':'Mouse-down editor-focus preservation and click-to-Stop event','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:928-937,1100-1111,1145-1156','fleet_overlap':'residual central regression first identified at fleet53'}]

defects=[
 {'id':'DEFECT-1-stop-glyph-geometry-inexact','severity':'visual-parity','classification':'residual','summary':'Both composer stop seats still render icon("stop-fill") artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. composer-stop-exact contains the exact SVG but has no production consumer.','oracle_ref':matrix[0]['oracle_ref'],'candidate_ref':matrix[0]['candidate_ref'],'reproduction':'Open a running ordinary session in dsh-gpui and inspect either square stop glyph. Static embedded SVG source is decisive.'},
 {'id':'DEFECT-2-session-access-denial-not-projected-to-composer','severity':'behavioral-access-parity','classification':'residual','summary':'The GPUI owner still hardcodes prompt_denied=false and cancel_denied=false. No ClientAccessState/AccessSource/fileUploads upload/session access projection appears in main.rs, so resource-scoped session/prompt and session/cancel denials can never hide Send/Stop as required.','oracle_ref':matrix[3]['oracle_ref'],'candidate_ref':matrix[3]['candidate_ref'],'reproduction':'Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides the corresponding control; candidate facts are always false, so controls remain visible.'},
 {'id':'DEFECT-3-stop-tooltip-missing-stopkeys','severity':'behavioral-visual-parity','classification':'residual','summary':'Both stop tooltips omit stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip stores only one SharedString label and no InputBarFacts stop-key field exists.','oracle_ref':matrix[5]['oracle_ref'],'candidate_ref':matrix[5]['candidate_ref'],'reproduction':'Hover or focus a running composer Stop control. Oracle exposes Stop generating plus Esc Esc keycaps/joined tooltip name; candidate can render only the bare label.'},
 {'id':'DEFECT-4-no-button-keyboard-or-aria-semantics','severity':'accessibility-keyboard-parity','classification':'residual','summary':'Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.','oracle_ref':matrix[6]['oracle_ref'],'candidate_ref':matrix[6]['candidate_ref'],'reproduction':'Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.'},
 {'id':'DEFECT-5-escape-stop-shortcut-disconnected-central-regression','severity':'keyboard-behavioral-parity','classification':'residual central regression','summary':'The candidate still has no ComposerInputEvent::Escape/InputBarEvent::Escape path and main.rs escape_key_down only closes drawer surfaces. fixed_stop_shortcut() exists but is never referenced; the newer EscapeShortcut implementation is in u121c/shortcut.rs yet u121c/mod.rs exports only contracts, so it is not even reachable as a module. Therefore response.stop/Esc Esc is neither registered nor functionally routed.','oracle_ref':matrix[7]['oracle_ref'],'candidate_ref':matrix[7]['candidate_ref'],'reproduction':'Focus the composer during a running turn and press Esc Esc within the stop interval. Oracle fixed input reaches cancellation; at candidate source there is no event path that can do so.'},
 {'id':'DEFECT-6-stop-mousedown-focus-preservation-regressed','severity':'behavioral-visual-parity','classification':'residual central regression','summary':'Child stop buttons still do not suppress propagation on mouse down. The composer card focuses the editor on any non-workspace-trigger left mouse down without the oracle closest-control/defaultPrevented exclusion, so Stop/Send presses do not implement the oracle keepFocus behavior.','oracle_ref':matrix[8]['oracle_ref'],'candidate_ref':matrix[8]['candidate_ref'],'reproduction':'With text focused in a running composer, press Stop. Oracle preventDefault/keepFocus preserves draft focus and excludes controls from card focus grabbing; candidate card-level mouse-down focuses the editor and the child no longer stops propagation.'}]

binary={'checked_at':NOW,'manifest_path':str(MANIFEST),'manifest_present':manifest is not None,'manifest_candidate_commit':manifest.get('candidate_commit') if manifest else None,'manifest_candidate_exact':bool(manifest and manifest.get('candidate_commit')==COMMIT),'manifest_built_at':manifest.get('built_at') if manifest else None,'binaries':binaries,'launched':False,'launch_time':None,'screenshot_time':None,'runtime_lock_acquired':False,'reason_not_launched':'Static-only validation: every lane question is mechanically decidable from exact embedded SVG assets, pure branch construction, exported modules, and grep-negative integration evidence. Runtime cannot transform stop-fill into composer-stop-exact, add keycaps to a one-field ComposerTooltip, synthesize focus/ARIA handlers, or connect unreferenced EscapeShortcut/fixed_stop_shortcut code. No process was launched, so the runtime lock was not needed.'}
result={'lane':LANE,'status':'fail','candidate_commit':COMMIT,'central_commit':COMMIT,'oracle_commit':ORACLE,'validated_at':NOW,'static_only':True,'binary':binary,'facts':facts,'matrix':matrix,'defects':defects,'passes':['primaryStops derivation mechanically matches oracle (input_bar.rs:175 vs InputBar.tsx:376)','interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:192-193 vs InputBar.tsx:383)','show_primary boolean shape mirrors oracle, but owner facts are hardwired false','click-to-InputBarEvent::Stop remains wired for both enabled stop seats'],'fleet45_reclassifications':{'fleet45-DEFECT-1-stop-glyph-geometry-inexact':'residual','fleet45-DEFECT-2-session-access-denial-not-projected-to-composer':'residual','fleet45-DEFECT-3-stop-tooltip-missing-stopkeys':'residual','fleet45-DEFECT-4-no-button-keyboard-or-aria-semantics':'residual','fleet45 pass mouse-down editor-focus preservation':'residual central regression (still failing after fleet53)','fleet48 Escape forwarding path':'residual central regression (still absent after fleet53)'},'defect_count':len(defects)}

ART.mkdir(parents=True,exist_ok=True)
for name,obj in [('result.json',result),('static-analysis.json',{'generated_at':NOW,'facts':facts}),('pass-fail-matrix.json',matrix),('binary-verification.json',binary)]:
    (ART/name).write_text(json.dumps(obj,indent=2)+'\n')
if manifest: (ART/'build-manifest-copy.json').write_text(json.dumps(manifest,indent=2)+'\n')
(ART/'commands.txt').write_text('\n'.join(c['cmd'] for c in commands)+'\n')
(ART/'commands.json').write_text(json.dumps(commands,indent=2)+'\n')
ce=''.join([
 excerpt(ci,[(153,241),(520,535),(640,704),(928,937),(1096,1160)],input_path),
 excerpt(ic,[(337,341),(785,789)],icons_path),
 excerpt(main,[(18925,18968),(9610,9621)],main_path),
 excerpt(ca,[(394,405)],apply_path), excerpt(csm,[(1,5)],shortcut_mod_path), excerpt(cs,[(75,132)],shortcut_path)])
oe=''.join([
 excerpt(oi,[(55,67),(324,344),(366,407),(548,582)],'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx'),
 excerpt(oa,[(286,295)],'packages/client/ui-conversation/src/client/apply.ts'),
 excerpt(ot,[(217,224)],'packages/client/ui-primitives/src/Tooltip.tsx'),
 excerpt(otest,[(1419,1445)],'packages/client/ui-conversation/tests/input-bar.client.spec.tsx')])
(ART/'candidate-static-excerpts.txt').write_text(ce)
(ART/'oracle-static-excerpts.txt').write_text(oe)

rows=['| Check | Oracle reference | Candidate reference | Result | fleet overlap |','|---|---|---|---|---|']
for r in matrix: rows.append(f"| {r['check']} | `{r['oracle_ref']}` | `{r['candidate_ref']}` | **{r['result']}** | {r['fleet_overlap']} |")
md=[f'# Lane {LANE} — fleet54 central4e9c candidate evidence','',f'- Exact candidate: `{COMMIT}` (read through `git show`; no branch switch or product edit)',f'- TypeScript oracle: `{ORACLE}` at `/Users/devin/repos/deepseek-harness` (read through `git show`)',f'- Validation generated: `{NOW}`; mode: static-only',f"- Manifest: `{MANIFEST}`, candidate `{binary['manifest_candidate_commit']}`, exact `{binary['manifest_candidate_exact']}`, built at `{binary['manifest_built_at']}`"]
for n in ('dsh','dsh-gpui'):
 b=binaries.get(n,{}); md.append(f'- `{n}` sha256 match: `{b.get("sha256_matches_manifest")}`, actual `{b.get("actual_sha256")}`, size `{b.get("size")}`, mtime UTC `{b.get("mtime_utc")}`')
md += ['- Binary launch time: none; screenshot time: none; runtime lock: not acquired. Static source is decisive for all checks; no GUI process was launched.','','## Pass/fail matrix','']+rows+['','## Defects and reproduction']
for d in defects:
 md += ['',f"### {d['id']} — {d['classification']}",d['summary'],'',f"- Oracle: `{d['oracle_ref']}`",f"- Candidate: `{d['candidate_ref']}`",f"- Reproduction: {d['reproduction']}"]
md += ['','## Mechanical negative evidence','',f"- `composer_stop_exact_consumers`: count `{facts['negative_grep']['composer_stop_exact_consumers']['count']}`; no production consumer of the exact icon.",f"- `fixed_stop_shortcut_references`: count `{facts['negative_grep']['fixed_stop_shortcut_references']['count']}`; the single hit is the definition itself.",f"- `escape_shortcut_references`: count `{facts['negative_grep']['escape_shortcut_references']['count']}`; all hits are inside the unexported shortcut.rs implementation/test.",f"- `input_escape_event_references`: count `{facts['negative_grep']['input_escape_event_references']['count']}`.",f"- `main_access_projection`: count `{facts['negative_grep']['main_access_projection']['count']}`.",'', '## Artifact index','- `result.json` — machine-readable verdict, defects, matrix, binary verification','- `static-analysis.json` — exact grep/string facts and blob hashes','- `pass-fail-matrix.json` — matrix alone','- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts','- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence','- `commands.txt` / `commands.json` — read-only commands used','- `validate_static.py` — generator for this evidence','']
(ART/'evidence.md').write_text('\n'.join(md))
lane={'lane':LANE,'status':'fail','summary':'6 residual oracle-parity defects: inexact stop SVG, missing access projection, missing stopKeys tooltip, missing button keyboard/ARIA semantics, disconnected Esc Esc stop shortcut, and regressed mouse-down focus preservation. Primary stop/interruptible pure derivations still match the oracle.','artifact_dir':str(ART),'defect_count':len(defects),'central_commit':COMMIT,'binary_built_at':binary['manifest_built_at'] or ''}
(ART/'lane-output.json').write_text(json.dumps(lane,indent=2)+'\n')
print(json.dumps(lane,indent=2))
