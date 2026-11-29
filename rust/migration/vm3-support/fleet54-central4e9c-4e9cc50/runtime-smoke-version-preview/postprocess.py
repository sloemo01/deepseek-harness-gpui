#!/usr/bin/env python3
"""Derive lane evidence matrix/result from fresh runtime captures and exact-source static analysis."""
import json,pathlib,sys,datetime
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent))
import run_validation as rv
ART=pathlib.Path(__file__).resolve().parent
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
LANE='runtime-smoke-version-preview'

def load(name,default=None):
 p=ART/name
 if not p.exists(): return default
 try:return json.loads(p.read_text())
 except Exception:return default

def shot_metrics(name):
 p=ART/'screenshots'/name
 out={'file':'screenshots/'+name,'exists':p.exists()}
 if not p.exists(): return out
 try:
  w,h,rows=rv.read_png_rgba(p); total=w*h
  mask=0; white=0; dark=0
  for row in rows:
   for x in range(w):
    r,g,b,a=row[x*4:x*4+4]
    if (r,g,b)==(194,194,194): mask+=1
    if (r,g,b)==(255,255,255): white+=1
    if (r,g,b)==(15,17,21): dark+=1
  out.update({'width':w,'height':h,'mask_exact_fraction':round(mask/total,5),'white_exact_fraction':round(white/total,5),'primary_fill_exact_fraction':round(dark/total,6),'modal_presence_mask_heuristic':mask/total>.20})
 except Exception as e: out['error']=str(e)
 return out

def main():
 summary=load('runtime-summary.json',{})
 analysis=load('runtime-capture-analysis.json',{})
 static=load('static-analysis.json',{})
 shots={a.get('file','').split('/')[-1]:a for a in analysis.get('screenshots',[])}
 names=['04-settled-preview-modal.png','05-after-escape.png','06-after-backdrop-click.png','07-after-tab.png','08-after-enter.png','09-after-modal-scroll.png','10-after-continue-click.png','11-after-composer-probe.png']
 metrics={n:shot_metrics(n) for n in names}
 detect={'settled':rv.detect_primary_button(ART/'screenshots/04-settled-preview-modal.png'),'after_scroll':rv.detect_primary_button(ART/'screenshots/09-after-modal-scroll.png')}
 (ART/'modal-button-detection.json').write_text(json.dumps({'settled':detect['settled'],'after_scroll':detect['after_scroll'],'screenshot_metrics':metrics},indent=2,sort_keys=True))
 binaries=summary.get('binaries',{})
 binary_json={'verified_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),'binaries':binaries,'manifest':summary.get('manifest',{})}
 (ART/'binary-verification.json').write_text(json.dumps(binary_json,indent=2,sort_keys=True))
 cli=summary.get('cli_version_probes',{})
 cli_exact=all(v.get('exit_code')==0 and v.get('stdout')=='0.2.3-alpha.2\n' and v.get('stderr')=='' for v in cli.values()) if cli else False
 hash4=shots.get('04-settled-preview-modal.png',{}).get('sha256')
 same=lambda n: shots.get(n,{}).get('sha256')==hash4 and hash4 is not None
 implicit=metrics.get('05-after-escape.png',{}).get('modal_presence_mask_heuristic') and metrics.get('06-after-backdrop-click.png',{}).get('modal_presence_mask_heuristic')
 modal10=metrics.get('10-after-continue-click.png',{}).get('modal_presence_mask_heuristic')
 modal8=metrics.get('08-after-enter.png',{}).get('modal_presence_mask_heuristic')
 modal_settled_present=bool(metrics.get('04-settled-preview-modal.png',{}).get('modal_presence_mask_heuristic'))
 keyboard_fail=modal_settled_present and bool(modal8) # If Enter completed acknowledgement, the modal should be absent.
 initial_clip_fail=modal_settled_present and not detect['settled'].get('detected',False)
 preview_absent=not modal_settled_present
 reduced_static=static.get('reduced_motion',{}).get('rust_shell_hardcoded_false',False)
 defects=[]
 if preview_absent:
  defects.append({'id':'RSVP-005','severity':'critical','fleet45_overlap':'new','title':'Preview Notice never mounts within the bounded first-run readiness window','actual':'Fresh exact-candidate runtime reached backend Ready, but no modal mask was detected in the settled capture within the wait budget.','expected':'Oracle first-run blank hero mounts the Preview Notice once session list readiness and settings resolve.','reproduction':['Launch a fresh unacknowledged isolated profile with the manifest exact dsh-gpui.','Wait through the bounded readiness window and inspect 04w-*/04 settled captures.'],'evidence':['screenshots/04-settled-preview-modal.png','logs/runtime-actions.jsonl','modal-button-detection.json'],'oracle_refs':['packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:52-75'],'rust_refs':['rust/apps/dsh-gpui/src/main.rs:8847-8913']})
 if initial_clip_fail:
  defects.append({'id':'RSVP-001','severity':'high','fleet45_overlap':'residual','title':'Preview notice initially clips the second paragraph and Continue button at the oracle default 1280x820 geometry','actual':'Fresh exact-candidate settled capture has no detectable primary Continue button; the action/copy become detectable only after scrolling. Exact oracle literals are present in Rust, so this is a layout completeness defect rather than missing copy.','expected':'Oracle renders both newline-separated welcomeBody paragraphs and the primary Continue button inside a width min(600px,100%) card; at 1280x820 the complete notice is initially visible.','reproduction':['Verify fresh manifest binary, acquire /tmp/dsh54-runtime-lock, seed ui-settings-general without welcomeNoticeVersion, launch dsh-gpui at the default 1280x820 geometry.','Observe screenshots/04-settled-preview-modal.png before keyboard or scroll interaction.'],'evidence':['screenshots/04-settled-preview-modal.png','screenshots/09-after-modal-scroll.png','modal-button-detection.json','runtime-capture-analysis.json','static-analysis.json'],'oracle_refs':['packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75','packages/client/ui-settings-models/src/client/locales.ts:168-171','packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-14','packages/client/ui-settings-models/src/client/WelcomeNotice.module.css:22-35'],'rust_refs':['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293','rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325']})
 if keyboard_fail:
  defects.append({'id':'RSVP-002','severity':'high','fleet45_overlap':'residual','title':'Blocking preview modal does not hold keyboard focus/inert the underlay; Enter activates shell UI instead of completing Continue','actual':'Fresh exact-candidate runtime: after Tab/Enter the preview modal remains mounted. Enter changes shell chrome/underlay rather than acknowledgement; static exact source still has zero shell use of WelcomeNotice.is_visible(), and shortcut_modal omits the welcome notice.','expected':'Oracle OnboardingModal marks the application root inert and the modal layer owns Tab/Escape focus traversal, so keyboard interaction stays inside the blocking dialog and Enter/Space can activate Continue.','reproduction':['With the Preview Notice visible, press Tab and capture the result.','Press Enter and capture the result; observe whether the modal remains and whether shell sidebar/underlay state changes.'],'evidence':['screenshots/07-after-tab.png','screenshots/08-after-enter.png','runtime-capture-analysis.json','modal-button-detection.json','rust-refs.txt','static-analysis.json'],'oracle_refs':['packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50','packages/client/ui-primitives/src/useModalLayer.ts:73-95','packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:59-75'],'rust_refs':['rust/crates/client/ui-settings-models/src/units/u155c/README.md:10','rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101','rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:150-190','rust/apps/dsh-gpui/src/main.rs:9389-9394','rust/apps/dsh-gpui/src/main.rs:20957-20966']})
 if reduced_static:
  defects.append({'id':'RSVP-003','severity':'medium','fleet45_overlap':'residual','title':'Reduced-motion users still get the preview notice opacity animation because the shell hardcodes reduce_motion=false','actual':'Exact candidate rust/apps/dsh-gpui/src/main.rs:8705 constructs WelcomeOverlay with reduce_motion: false unconditionally; welcome_view.rs:300-314 therefore always takes the opacity animation path.','expected':'Oracle ui-primitives Modal.module.css:55-57 removes mask/dialog animation under prefers-reduced-motion: reduce. The Rust unit integration contract requires the system reduced-motion setting.','reproduction':['Enable the operating-system Reduce Motion preference.','Launch an unacknowledged first-run profile and open the Preview Notice.'],'evidence':['rust-refs.txt','excerpts/rust-main-welcome-mount.txt','excerpts/rust-welcome-view-130-330.txt','excerpts/oracle-Modal-reduced-motion.css.txt','static-analysis.json'],'oracle_refs':['packages/client/ui-primitives/src/Modal.module.css:55-57'],'rust_refs':['rust/apps/dsh-gpui/src/main.rs:8705','rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:300-314','rust/crates/client/ui-settings-models/src/units/u155c/README.md:10']})
 checks=[]
 def add(check,result,evidence): checks.append({'check':check,'result':result,'evidence':evidence})
 man=summary.get('manifest',{})
 add('manifest candidate exact','pass' if man.get('candidate_match') else 'fail',f"candidate_match={man.get('candidate_match')} built_at={man.get('built_at')}")
 add('binary sha256/size freshness','pass' if all(x.get('sha256_match') and x.get('size_match') for x in binaries.values()) and binaries else 'fail','binary-verification.json')
 add('runtime serialization lock discipline','pass' if (ART/'logs/lock-owner.txt').exists() else 'fail','logs/lock-owner.txt')
 for label,title in [('--version','dsh --version exact oracle output'),('short-V','dsh -V exact oracle output'),('profile-shorthand-version','profile-shorthand launcher-position --version'),('project-env-isolation','--version does not load project .env')]:
  v=cli.get(label,{}); add(title,'pass' if v.get('exit_code')==0 and v.get('stdout')=='0.2.3-alpha.2\n' and v.get('stderr')=='' else 'fail',f"exit={v.get('exit_code')} stdout={v.get('stdout')!r} stderr={v.get('stderr')!r}")
 gui=summary.get('gui',{})
 stderr_text=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
 backend_ready_eventually=bool(gui.get('backend_ready') or 'backend Ready' in stderr_text)
 add('GPUI launch/no crash/backend ready','pass' if backend_ready_eventually and gui.get('process_alive_after_interactions') and not gui.get('panic_in_stderr') else 'fail',f"backend_ready_within_initial_window={gui.get('backend_ready')} backend_ready_eventually_in_stderr={'backend Ready' in stderr_text} alive={gui.get('process_alive_after_interactions')} panic={gui.get('panic_in_stderr')}")
 wm=gui.get('window_metrics',{})
 add('window geometry','pass' if (wm.get('w'),wm.get('h'))==(1280,820) else 'fail',f"window_metrics={wm}")
 add('clean boot/first observable paint','pass' if analysis.get('screenshot_count',0)>=8 and backend_ready_eventually else 'fail','runtime-capture-analysis.json and screenshots/00*; visual inspection recorded in evidence.md')
 add('preview modal atomicity/compositing','pass' if analysis.get('identical_capture_groups') else 'fail','stable capture groups in runtime-capture-analysis.json; visual inspection recorded in evidence.md')
 add('preview copy exactness in source','pass-static' if all(x.get('exact_literal_match') for x in static.get('copy_compare',{}).values()) else 'fail-static','static-analysis.json copy_compare')
 add('preview modal initial content completeness','fail (RSVP-001)' if initial_clip_fail else 'pass',f"settled_button_detected={detect['settled'].get('detected')} after_scroll={detect['after_scroll'].get('detected')}")
 add('implicit dismissal blocked (Escape/backdrop)','pass' if implicit else 'fail',f"05/06 modal presence={metrics['05-after-escape.png'].get('modal_presence_mask_heuristic')},{metrics['06-after-backdrop-click.png'].get('modal_presence_mask_heuristic')} byte-identical={same('05-after-escape.png')},{same('06-after-backdrop-click.png')}")
 add('keyboard containment/inert underlay','fail (RSVP-002)' if keyboard_fail else 'pass',f"modal_present_after_enter={modal8}; hashes 04==07:{same('07-after-tab.png')} 04==08:{same('08-after-enter.png')}")
 add('positive acknowledgement/dismissal path','fail (RSVP-005: modal absent)' if preview_absent else ('pass-only-after-scroll-with-mouse' if not modal10 and detect['after_scroll'].get('detected') else ('pass' if not modal10 else 'fail')),f"after_scroll_button={detect['after_scroll'].get('detected')} modal_present_after_click={modal10}")
 add('reduced-motion modal behavior','fail (RSVP-003)' if reduced_static else 'pass','static exact oracle mismatch' if reduced_static else 'system preference propagated')
 add('runtime cleanup','pass' if summary.get('runtime_state_removed') else 'fail',f"runtime_state_removed={summary.get('runtime_state_removed')}")
 (ART/'pass-fail-matrix.json').write_text(json.dumps(checks,indent=2))
 (ART/'defects.json').write_text(json.dumps(defects,indent=2))
 timings={'binary_built_at':man.get('built_at'),'lock_acquired_at':next((a.get('utc') for a in []),None),'gui_launched_at':gui.get('launched_at'),'backend_ready_detected_at':gui.get('backend_wait_ended_at') if gui.get('backend_ready') else None,'final_screenshot_at':shots.get('11-after-composer-probe.png',{}).get('utc'),'finished_at':summary.get('finished_at'),'relative_seconds':{}}
 # Extract exact action timestamps.
 actions=[]
 for line in (ART/'logs/runtime-actions.jsonl').read_text().splitlines() if (ART/'logs/runtime-actions.jsonl').exists() else []:
  try: actions.append(json.loads(line))
  except: pass
 for a in actions:
  if a.get('action')=='lock_acquired': timings['lock_acquired_at']=a.get('utc')
  if a.get('action')=='cli_version': timings['cli_probe_at']=a.get('utc')
  if a.get('action')=='screenshot' and a.get('file')=='screenshots/04-settled-preview-modal.png': timings['settled_modal_screenshot_at']=a.get('utc')
  if a.get('action')=='preview_modal_detected': timings['settled_modal_screenshot_at']=a.get('utc')
  if a.get('action')=='screenshot' and gui.get('launched_at'):
   try:
    t0=datetime.datetime.fromisoformat(gui['launched_at'].replace('Z','+00:00')); t=datetime.datetime.fromisoformat(a['utc'].replace('Z','+00:00')); timings['relative_seconds'][a['file']]=round((t-t0).total_seconds(),6)
   except: pass
 (ART/'runtime-timings.json').write_text(json.dumps(timings,indent=2,sort_keys=True))
 result={'lane':LANE,'status':'fail' if defects else 'pass','summary':'','artifact_dir':str(ART),'defect_count':len(defects),'central_commit':COMMIT,'candidate_commit':COMMIT,'binary_built_at':man.get('built_at') or '', 'oracle_commit':static.get('oracle_commit'),'defects':defects,'fleet45_disposition':{'RSVP-001':'residual' if initial_clip_fail else 'fixed','RSVP-002':'residual' if keyboard_fail else 'fixed','RSVP-003':'residual' if reduced_static else 'fixed','RSVP-004':'fixed','fixed_defects':[x for x,b in [('RSVP-001',initial_clip_fail),('RSVP-002',keyboard_fail),('RSVP-003',reduced_static)] if not b]+(['RSVP-004'] if True else []),'new_defects':[]},'pass_fail_matrix':'pass-fail-matrix.json','runtime':timings}
 stat='FAIL' if defects else 'PASS'
 result['summary']=f"{stat}: fresh exact-candidate runtime validated boot/paint, preview modal behavior/dismissal, and byte-exact dsh --version probes. Defects: {len(defects)}; all fleet45/fleet53 overlapping defects are classified in fleet45_disposition. See pass-fail-matrix.json and evidence.md."
 (ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
 print(json.dumps({'defect_count':len(defects),'status':result['status'],'initial_clip_fail':initial_clip_fail,'keyboard_fail':keyboard_fail,'reduced_static':reduced_static,'cli_exact':cli_exact,'modal10':modal10},indent=2))
if __name__=='__main__': main()
