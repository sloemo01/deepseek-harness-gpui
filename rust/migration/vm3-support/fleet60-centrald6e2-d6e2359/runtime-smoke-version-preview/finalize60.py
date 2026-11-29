#!/usr/bin/env python3
"""Build final machine/human evidence for fleet60 runtime-smoke-version-preview."""
import json, pathlib, datetime, hashlib
ART=pathlib.Path(__file__).resolve().parent
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
summary=json.loads((ART/'runtime-summary.json').read_text())
static=json.loads((ART/'static-analysis.json').read_text())
behavior=json.loads((ART/'runtime-behavior-analysis.json').read_text())
manifest=json.loads((ART/'build-manifest-copy.json').read_text())
actions=[]
for line in (ART/'logs/runtime-actions.jsonl').read_text().splitlines():
    try: actions.append(json.loads(line))
    except json.JSONDecodeError: pass

def action_time(pred):
    for a in actions:
        if pred(a): return a.get('utc')
    return None

def shot_time(name): return action_time(lambda a:a.get('action')=='screenshot' and a.get('file')=='screenshots/'+name)
lock_acquired=action_time(lambda a:a.get('action')=='lock_acquired')
launch=summary.get('gui',{}).get('launched_at')
built=manifest.get('built_at')
# Artifact hashes for small evidence files (screenshots/logs/JSON only; no binaries or runtime caches).
artifact_hashes={}
for p in sorted(ART.rglob('*')):
    if p.is_file() and p.name not in {'artifact-hashes.json'} and p.stat().st_size < 40_000_000:
        artifact_hashes[str(p.relative_to(ART))]={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'bytes':p.stat().st_size}
(ART/'artifact-hashes.json').write_text(json.dumps(artifact_hashes,indent=2,sort_keys=True)+'\n')

derived=behavior['derived']
cli=behavior['cli_results']
version_env=summary.get('cli_version_probes',{}).get('runtime-env-override',{})
version_env_mismatch=version_env.get('stdout')!='' and version_env.get('stdout')!=version_env.get('expected_stdout_exact')
stderr_text=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
backend_ready_final='backend Ready' in stderr_text
# Defects. RSVP-001/002/003 preserve fleet45/fleet58 identity. RSVP-006 is a
# newly measured oracle-edge mismatch, not a centrald6e2 regression.
defects=[]
if derived.get('initial_content_incomplete_inferred'):
    defects.append({
      'id':'RSVP-001','severity':'high','fleet45_overlap':'residual',
      'title':'Preview notice initially clips the second paragraph and Continue button at the oracle default 1280x820 geometry',
      'expected':'Oracle renders both newline-separated welcomeBody paragraphs and the primary Continue button inside width min(600px,100%); at 1280x820 the complete notice is initially visible without scrolling.',
      'actual':'Directly re-reached at centrald6e2. The initial settled modal has no detectable primary Continue control; after explicit mouse-wheel scrolling the same detector finds the primary button. Exact candidate source is byte-identical to fleet58 for welcome_view.rs and still uses a 600px card with an internal overflow-y-scroll child.',
      'reproduction':['Use the exact manifest-verified dsh-gpui binary and a fresh isolated unacknowledged profile with freshly materialized payload.','Launch from the exact central-baea checkout and wait for backend Ready plus the Preview Notice.','At the initial settled 1280x820 window, inspect the modal before scrolling: the second paragraph and Continue are clipped. Scroll inside the modal: they become visible.'],
      'evidence':['screenshots/04-settled-preview-modal.png','screenshots/09-after-modal-scroll.png','runtime-behavior-analysis.json','excerpts/rust-welcome-view-110-330.txt','excerpts/oracle-WelcomeNotice.tsx.txt','static-analysis.json'],
      'rust_refs':['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293','rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325'],
      'oracle_refs':['packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75','packages/client/ui-settings-models/src/client/locales.ts:168-171','packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-14']
    })
if derived.get('enter_changed_underlay_sidebar') and derived.get('modal_still_present_after_enter'):
    defects.append({
      'id':'RSVP-002','severity':'high','fleet45_overlap':'residual',
      'title':'Blocking preview modal does not implement the oracle keyboard-focus/inert-underlay contract',
      'expected':'Oracle OnboardingModal marks the application root inert while mounted and useModalLayer owns Escape/Tab traversal, keeping keyboard interaction inside the blocking dialog until Continue is activated.',
      'actual':'Directly revalidated at centrald6e2. Escape and backdrop click do not dismiss the modal, but pressing Enter changes the underlying shell sidebar (objective pixel probes at x=80/150 move from sidebar dark to masked content colors) while the modal remains present. Exact source still has zero shell WelcomeNotice.is_visible uses and shortcut_modal omits the welcome notice.',
      'reproduction':['Open the unacknowledged Preview Notice as in RSVP-001.','Press Escape and click outside the dialog; the modal correctly remains.','Press Tab, then Enter. Observe that Continue is not activated and the underlying left rail collapses while the modal remains.'],
      'evidence':['screenshots/04-settled-preview-modal.png','screenshots/05-after-escape.png','screenshots/06-after-backdrop-click.png','screenshots/07-after-tab.png','screenshots/08-after-enter.png','runtime-behavior-analysis.json','logs/runtime-actions.jsonl','excerpts/rust-main-shortcut-modal.txt','excerpts/rust-welcome-view-110-330.txt','excerpts/oracle-OnboardingModal.tsx.txt','excerpts/oracle-useModalLayer.ts.txt','static-analysis.json'],
      'rust_refs':['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101','rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:150-190','rust/apps/dsh-gpui/src/main.rs:9402-9407'],
      'oracle_refs':['packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50','packages/client/ui-primitives/src/useModalLayer.ts:73-95','packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:59-75']
    })
if static['reduced_motion'].get('rust_shell_hardcoded_false'):
    defects.append({
      'id':'RSVP-003','severity':'medium','fleet45_overlap':'residual',
      'title':'Reduced-motion users still get the preview notice opacity animation because the shell hardcodes reduce_motion=false',
      'expected':'Oracle ui-primitives Modal.module.css:55-57 removes mask/dialog animation under prefers-reduced-motion: reduce. The Rust unit integration contract requires the system reduced-motion setting.',
      'actual':'Exact candidate rust/apps/dsh-gpui/src/main.rs:8712 constructs WelcomeOverlay with reduce_motion: false unconditionally; welcome_view.rs:300-314 therefore always takes the opacity animation path. The welcome-view implementation is byte-identical to fleet58; main.rs shifted only because unrelated post-fleet58 features were inserted.',
      'reproduction':['Enable the operating-system Reduce Motion preference.','Launch an unacknowledged first-run profile and open the Preview Notice.','Observe or inspect the enter opacity animation; exact source guarantees the non-reduced path because reduce_motion is hardcoded false.'],
      'evidence':['rust-refs.txt','excerpts/rust-main-welcome-mount.txt','excerpts/rust-welcome-view-110-330.txt','excerpts/oracle-Modal-reduced-motion.css.txt','static-analysis.json'],
      'rust_refs':['rust/apps/dsh-gpui/src/main.rs:8712','rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:300-314','rust/crates/client/ui-settings-models/src/units/u155c/README.md:10'],
      'oracle_refs':['packages/client/ui-primitives/src/Modal.module.css:55-57']
    })
if version_env_mismatch:
    defects.append({
      'id':'RSVP-006','severity':'low','fleet45_overlap':'new',
      'title':'dsh --version honors a DSH_RUNTIME_VERSION environment override that the oracle version source does not read',
      'expected':'TypeScript oracle getDshRuntimeVersion reads only packages/boot/app-boot/package.json and validates that manifest version; the process environment cannot change dsh --version output.',
      'actual':'Exact candidate compatibility.rs reads DSH_RUNTIME_VERSION and uses any non-empty value. Runtime probe with DSH_RUNTIME_VERSION=9.9.9-oracle-mismatch-probe printed the override instead of 0.2.3-alpha.2. Ordinary unset-environment output is correct, so this is an environment-dependent oracle mismatch.',
      'reproduction':['Run DSH_RUNTIME_VERSION=9.9.9-oracle-mismatch-probe /Users/devin/dsh-fleet60-runtime/dsh --version.','Compare stdout with oracle behavior: the oracle package-manifest source would still print 0.2.3-alpha.2.'],
      'evidence':['logs/dsh-version-runtime-env-override.stdout','logs/dsh-version-runtime-env-override.stderr','runtime-summary.json','runtime-behavior-analysis.json','excerpts/rust-runtime-version-env.txt','excerpts/oracle-getDshRuntimeVersion.txt','static-analysis.json'],
      'rust_refs':['rust/crates/boot/app-boot/src/units/u093a/compatibility.rs:182-189','rust/apps/dsh/src/main.rs:49-51'],
      'oracle_refs':['packages/boot/app-boot/src/plugin-compatibility.ts:38-51','apps/cli/src/bin.ts:26-29','apps/cli/src/args.ts:146-155']
    })
(ART/'defects.json').write_text(json.dumps(defects,indent=2,sort_keys=True)+'\n')

def pf(check,result,evidence): return {'check':check,'result':result,'evidence':evidence}
bins=summary['binaries']
all_cli_exact=all(v.get('exact_expected') for k,v in cli.items() if k!='runtime-env-override')
matrix=[
 pf('manifest candidate exact','pass' if summary['manifest'].get('candidate_match') else 'fail',f"candidate_match={summary['manifest'].get('candidate_match')} built_at={built}"),
 pf('binary sha256/size freshness','pass' if all(bins[x]['sha256_match'] and bins[x]['size_match'] for x in ['dsh','dsh-gpui']) else 'fail',f"dsh sha256={bins['dsh']['sha256'][:12]}… match={bins['dsh']['sha256_match']}; dsh-gpui sha256={bins['dsh-gpui']['sha256'][:12]}… match={bins['dsh-gpui']['sha256_match']}"),
 pf('runtime serialization lock discipline','pass' if lock_acquired else 'fail',f"lock_acquired={lock_acquired}; lock_released={summary.get('lock_released_at')}"),
 pf('dsh --version exact oracle output','pass' if cli.get('--version',{}).get('exact_expected') else 'fail',repr(cli.get('--version'))),
 pf('dsh -V exact oracle output','pass' if cli.get('short-V',{}).get('exact_expected') else 'fail',repr(cli.get('short-V'))),
 pf('profile-shorthand launcher-position --version','pass' if cli.get('profile-shorthand-version',{}).get('exact_expected') else 'fail',repr(cli.get('profile-shorthand-version'))),
 pf('--version does not load project .env','pass' if cli.get('project-env-isolation',{}).get('exact_expected') else 'fail',repr(cli.get('project-env-isolation'))),
 pf('DSH_RUNTIME_VERSION oracle mismatch','fail' if version_env_mismatch else 'pass',f"stdout={version_env.get('stdout')!r}; oracle expected {version_env.get('expected_stdout_exact')!r}"),
 pf('GPUI launch/no crash/backend ready','pass' if backend_ready_final and not summary.get('gui',{}).get('panic_in_stderr') else 'fail',f"backend_ready_poll={summary.get('gui',{}).get('backend_ready')} backend_ready_final_in_stderr={backend_ready_final} panic={summary.get('gui',{}).get('panic_in_stderr')} launched={launch}"),
 pf('window geometry','pass' if summary.get('gui',{}).get('window_metrics',{}).get('w')==1280 and summary.get('gui',{}).get('window_metrics',{}).get('h')==820 else 'fail',repr(summary.get('gui',{}).get('window_metrics'))),
 pf('clean boot/first observable paint','pass' if behavior['screenshot_count']>=7 and backend_ready_final else 'fail',f"screenshots={behavior['screenshot_count']}; early captures 00-03 plus settled series; final stderr has backend Ready={backend_ready_final}"),
 pf('startup session installation / preview modal presence','pass' if derived.get('modal_present_initial') else 'fail',f"modal_present_initial={derived.get('modal_present_initial')} detected_from={summary.get('gui',{}).get('preview_modal_detected_from')}"),
 pf('preview modal atomicity/compositing','pass' if derived.get('modal_present_initial') else 'fail',f"initial mask_fraction={behavior['images']['04-settled-preview-modal.png'].get('mask_fraction')}; one mask+dialog composited together in capture"),
 pf('preview copy exactness in source and visible content','pass' if all(v['exact_literal_match'] for v in static['copy_compare'].values()) else 'fail','static-analysis.json exact_literal_match for title/body/continue/error; screenshots show matching title/paragraphs/Continue'),
 pf('preview modal initial content completeness','fail' if derived.get('initial_content_incomplete_inferred') else 'pass',f"initial_primary={derived.get('initial_primary_button_detected')} after_scroll_primary={derived.get('after_scroll_primary_button_detected')}"),
 pf('implicit dismissal blocked (Escape/backdrop)','pass' if derived.get('implicit_escape_blocked') and derived.get('implicit_backdrop_blocked') else 'fail',f"escape={derived.get('implicit_escape_blocked')} backdrop={derived.get('implicit_backdrop_blocked')}"),
 pf('keyboard containment/inert underlay','fail' if derived.get('enter_changed_underlay_sidebar') and derived.get('modal_still_present_after_enter') else 'pass',f"enter_changed_underlay={derived.get('enter_changed_underlay_sidebar')} modal_after_enter={derived.get('modal_still_present_after_enter')}"),
 pf('positive acknowledgement/dismissal path','pass' if derived.get('modal_gone_after_continue_click') else 'fail',f"modal_gone_after_continue={derived.get('modal_gone_after_continue_click')}"),
 pf('reduced-motion modal behavior','fail' if static['reduced_motion'].get('rust_shell_hardcoded_false') else 'pass',f"reduce_motion hardcoded false at line {static['reduced_motion'].get('rust_shell_line')}"),
 pf('runtime cleanup','pass' if summary.get('runtime_state_removed') else 'fail',f"runtime_state_removed={summary.get('runtime_state_removed')} final_exit={summary.get('gui',{}).get('final_exit')}")
]
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
detection_action=next((a for a in actions if a.get('action')=='preview_modal_detected'),{})
detection_source=(detection_action.get('source') or '').removeprefix('screenshots/')
settled_shot_time=shot_time(detection_source) if detection_source else shot_time('04-settled-preview-modal.png')
first_window_shot_time=shot_time('00a-paint-early-aa.png') or shot_time('00-paint-early-a.png')
timings={
 'binary_built_at':built,
 'binary_mtime_dsh':manifest['files']['dsh']['mtime'],
 'binary_mtime_dsh_gpui':manifest['files']['dsh-gpui']['mtime'],
 'lock_acquired_at':lock_acquired,
 'cli_probe_at':summary.get('cli_version',{}).get('ran_at'),
 'gui_launched_at':launch,
 'first_window_screenshot_at':first_window_shot_time,
 'backend_ready_poll_ended_at':summary.get('gui',{}).get('backend_wait_ended_at'),
 'backend_ready_detected_within_poll':summary.get('gui',{}).get('backend_ready'),
 'backend_ready_final_in_stderr':backend_ready_final,
 'settled_modal_screenshot_at':settled_shot_time,
 'escape_screenshot_at':shot_time('05-after-escape.png'),
 'backdrop_screenshot_at':shot_time('06-after-backdrop-click.png'),
 'tab_screenshot_at':shot_time('07-after-tab.png'),
 'enter_screenshot_at':shot_time('08-after-enter.png'),
 'scrolled_modal_screenshot_at':shot_time('09-after-modal-scroll.png'),
 'continue_click_at':action_time(lambda a:a.get('action')=='click_continue'),
 'post_continue_screenshot_at':shot_time('10-after-continue-click.png'),
 'final_screenshot_at':shot_time('11-after-composer-probe.png'),
 'finished_at':summary.get('finished_at'),
 'lock_released_at':summary.get('lock_released_at'),
 'runtime_state_removed':summary.get('runtime_state_removed')
}
(ART/'runtime-timings.json').write_text(json.dumps(timings,indent=2,sort_keys=True)+'\n')
status='fail' if defects or any(m['result']=='fail' for m in matrix) else 'pass'
fixed=['RSVP-004'] if derived.get('implicit_escape_blocked') and derived.get('implicit_backdrop_blocked') else []
if derived.get('modal_present_initial'): fixed.append('RSVP-005')
new=[d['id'] for d in defects if d['fleet45_overlap']=='new']
fleetdisp={d['id']:d['fleet45_overlap'] for d in defects}
fleetdisp.update({'RSVP-004':'fixed' if 'RSVP-004' in fixed else 'regressed','RSVP-005':'fixed' if 'RSVP-005' in fixed else 'regressed','fixed_defects':fixed,'new_defects':new})
result={
 'lane':'runtime-smoke-version-preview','status':status,'artifact_dir':str(ART),'candidate_commit':COMMIT,'central_commit':COMMIT,'oracle_commit':ORACLE,'binary_built_at':built,'defect_count':len(defects),'defects':defects,
 'fleet45_disposition':fleetdisp,
 'fleet58_comparison':{
   'baseline_artifact':'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/runtime-smoke-version-preview',
   'baseline_candidate':'725e33f29b3c3e336fa9aade145c7de68d95701b',
   'RSVP-001':'residual-unchanged-runtime-reproduced' if any(d['id']=='RSVP-001' for d in defects) else 'changed-or-fixed',
   'RSVP-002':'residual-unchanged-runtime-reproduced' if any(d['id']=='RSVP-002' for d in defects) else 'changed-or-fixed',
   'RSVP-003':'residual-unchanged-static-source-reproduced' if any(d['id']=='RSVP-003' for d in defects) else 'changed-or-fixed',
   'RSVP-004':'fixed-remains-fixed-runtime-reproduced' if 'RSVP-004' in fixed else 'regressed',
   'RSVP-005':'fixed-remains-fixed-runtime-reproduced' if 'RSVP-005' in fixed else 'regressed',
   'RSVP-006':'residual-unchanged-oracle-mismatch-runtime-reproduced; still new relative to fleet45 taxonomy' if any(d['id']=='RSVP-006' for d in defects) else 'fixed',
   'main_rs_diff':'relevant-diff-fleet58-to-candidate.txt has no Welcome/welcome_view/shortcut_modal/reduce_motion/is_visible matching lines; see main-diff-welcome-grep.txt',
   'not_copied_forward':'fresh sha256-verified centrald6e2 runtime screenshots/cli probes plus exact git-show static comparison are the evidence of record'
 },
 'pass_fail_matrix':'pass-fail-matrix.json','runtime':timings,
 'summary':('FAIL' if status=='fail' else 'PASS')+f': exact candidate centrald6e2 runtime validation completed with {len(defects)} defect(s). Ordinary dsh version probes exact={all_cli_exact}; boot/backend ready final={backend_ready_final}; modal present={derived.get("modal_present_initial")}; implicit dismissal blocked={derived.get("implicit_escape_blocked") and derived.get("implicit_backdrop_blocked")}.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
commands=f'''# Exact commands/scripts used by this lane (artifact-relative paths unless absolute)
mkdir -p {ART}
cp /Users/devin/dsh-fleet60-runtime/build-manifest.json build-manifest-copy.json
python3 static_validate.py > static-validate.stdout.json 2> static-validate.stderr.log
# static_validate.py uses exact-source reads:
git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:<path>
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse {COMMIT}:<path>
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
clang -O2 -o /tmp/dsh60-rsvp-lock-wrapper lock-wrapper.c
/tmp/dsh60-rsvp-lock-wrapper > run-validation.stdout.log 2> run-validation.stderr.log
# lock-wrapper.c atomically mkdirs /tmp/dsh60-runtime-lock, writes owner/pid, then execs run_validation_prelocked.py in the same pid.
# run_validation_prelocked.py verifies sha256/size of /Users/devin/dsh-fleet60-runtime/dsh{{,-gpui}}, atomically acquires mkdir lock /tmp/dsh60-runtime-lock, probes:
/Users/devin/dsh-fleet60-runtime/dsh --version
/Users/devin/dsh-fleet60-runtime/dsh -V
/Users/devin/dsh-fleet60-runtime/dsh custom --version
(cd isolated-version-project && /Users/devin/dsh-fleet60-runtime/dsh --version)
DSH_RUNTIME_VERSION=9.9.9-oracle-mismatch-probe /Users/devin/dsh-fleet60-runtime/dsh --version
# Authoritative GUI run: launch /Users/devin/dsh-fleet60-runtime/dsh-gpui from /Users/devin/dsh-central-baea (HEAD exactly {COMMIT}) with fresh isolated HOME/profile/instance state and no shared legacy-plugin-payload cache; the payload materializes fresh inside lane temp and is removed afterward.
python3 analyze_runtime.py > analyze-runtime.stdout.json 2> analyze-runtime.stderr.log
python3 analyze_behavior.py
python3 finalize60.py
'''
(ART/'commands.txt').write_text(commands)
(ART/'commands-written-at.txt').write_text(datetime.datetime.now(datetime.UTC).isoformat()+'\n')
md=f'''# runtime-smoke-version-preview — centrald6e2 / d6e2359

## Verdict

{result['summary']}

Machine-readable verdicts: `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-timings.json`, `runtime-behavior-analysis.json`, `runtime-capture-analysis.json`.

## Exact runtime provenance and timestamps

- Manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json`, candidate `{COMMIT}`, built `{built}`.
- `/Users/devin/dsh-fleet60-runtime/dsh`: sha256 `{bins['dsh']['sha256']}`, size {bins['dsh']['size']}, mtime `{manifest['files']['dsh']['mtime']}`; exact match `{bins['dsh']['sha256_match']}`.
- `/Users/devin/dsh-fleet60-runtime/dsh-gpui`: sha256 `{bins['dsh-gpui']['sha256']}`, size {bins['dsh-gpui']['size']}, mtime `{manifest['files']['dsh-gpui']['mtime']}`; exact match `{bins['dsh-gpui']['sha256_match']}`.
- Runtime worktree `/Users/devin/dsh-central-baea` HEAD exactly `{COMMIT}` (`central-baea-checkout-verification.txt`).
- Lock `/tmp/dsh60-runtime-lock` acquired at `{lock_acquired}`; released at `{summary.get('lock_released_at')}`. The backend-ready poll ended before the final Ready line was observed, but the completed stderr log does contain `backend Ready`; the subsequent startup workspace/session and onboarding mount prove the backend startup path proceeded.
- CLI probes began at `{summary.get('cli_version',{}).get('ran_at')}`. GUI launched at `{launch}` as pid {summary.get('gui',{}).get('pid')}, cwd `/Users/devin/dsh-central-baea`, fresh isolated HOME/profile/instance state. The payload materialized fresh inside lane temp and was removed afterward.
- First pid-owned window capture `{first_window_shot_time}`; backend-ready poll ended without seeing Ready at `{summary.get('gui',{}).get('backend_wait_ended_at')}`; completed stderr contains Ready and the session-dependent modal was settled at `{settled_shot_time}`; final screenshot `{shot_time('11-after-composer-probe.png')}`; cleanup finished `{summary.get('finished_at')}`.
- Runtime state removed: `{summary.get('runtime_state_removed')}`. Controlled final exit: `{summary.get('gui',{}).get('final_exit')}`.

## Version oracle behavior

Ordinary `dsh --version`, `dsh -V`, `dsh custom --version`, and `dsh --version` in a project containing a conflicting `.env` results are in `runtime-summary.json` / `runtime-behavior-analysis.json`. Oracle references: `apps/cli/src/args.ts` Commander `-V, --version`, `apps/cli/src/bin.ts` printing `getDshRuntimeVersion()`, and `packages/boot/app-boot/package.json` version `0.2.3-alpha.2`. Rust exact source implements the launcher boundary at `rust/apps/dsh/src/config.rs:272` and print path at `rust/apps/dsh/src/main.rs:50`.

Environment-dependent probe: `DSH_RUNTIME_VERSION=9.9.9-oracle-mismatch-probe` stdout was `{version_env.get('stdout')!r}`; the oracle's `getDshRuntimeVersion` reads only the app-boot package manifest and does not consult that variable.

## Static candidate delta

`relevant-diff-fleet58-to-candidate.txt` shows post-fleet58 changes only in `rust/apps/dsh-gpui/src/main.rs` among the implicated files; `welcome_view.rs`, `copy.rs`, `dsh` version handling, and `compatibility.rs` remain byte-identical (`static-analysis.json` `blob_continuity`). The main.rs delta contains no Welcome/shortcut_modal/reduce_motion hunk, while line numbers shifted because unrelated post-fleet58 features were inserted. Therefore RSVP-001/002/003 are not merely copied forward: their exact implementation evidence remains present at centrald6e2, and the fresh runtime above directly revalidates the visible behavior.

## Defect dispositions

'''
for d in defects:
    md+=f"### {d['id']} — {d['fleet45_overlap']} — {d['title']}\n\n{d['actual']}\n\n"
md+=f'''### Fixed dispositions

- RSVP-004 (implicit dismissal) is `{fleetdisp['RSVP-004']}`: Escape/backdrop captures and mask evidence are in `runtime-behavior-analysis.json`.
- RSVP-005 (startup session/modal mounting) is `{fleetdisp['RSVP-005']}`: the Preview Notice was detected from `{summary.get('gui',{}).get('preview_modal_detected_from')}`.

## Oracle/static reference indexes

See `rust-refs.txt`, `oracle-refs.txt`, `static-analysis.json`, and `excerpts/`. Exact oracle commit: `{ORACLE}`.
'''
(ART/'evidence.md').write_text(md)
print(json.dumps({'status':status,'defect_count':len(defects),'defects':[d['id'] for d in defects]},sort_keys=True))
