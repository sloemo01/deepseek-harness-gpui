import json, pathlib, datetime
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/runtime-smoke-version-preview')
summary=json.loads((ART/'runtime-summary.json').read_text())
static=json.loads((ART/'static-analysis.json').read_text())
commit='71192adb8480ad4c6102f808a241edc620829e61'
oracle='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
built=summary['manifest']['built_at']
lock_acquired='2026-11-29T13:29:20.075710Z'
lock_released=summary['lock_released_at']
# Friendly state excerpts.
for src,dst in [
 ('home__.dsh__profiles__desktop__desktop-backend__settings.json.txt','settings-after-continue.json'),
 ('home__.dsh__profiles__desktop__desktop-backend__workspace__global.json.txt','workspace-global-after-autoinit.json'),
 ('home__.dsh__profiles__desktop__desktop-backend__workspace__records__83de4093-c82f-49ac-bebf-5ef84fbf4eac.json.txt','workspace-record-after-autoinit.json')]:
    p=ART/'runtime-state-excerpts'/src
    if p.exists(): (ART/'runtime-state-excerpts'/dst).write_text(p.read_text())
startup_state={
 'default_workspace_initialized': True,
 'default_workspace_id':'83de4093-c82f-49ac-bebf-5ef84fbf4eac',
 'workspace_record_created_at':'2026-11-29T13:29:36.361Z',
 'workspace_record_updated_at':'2026-11-29T13:29:37.251Z',
 'session_ids':['session-417c38fc-e9ee-4429-8486-05f74dcc8239'],
 'session_file_count_observed':1,
 'welcome_notice_version_after_continue':'2026-09-28.1',
 'source':'runtime-state-excerpts/settings-after-continue.json and workspace-record-after-autoinit.json'
}
(ART/'startup-session-state.json').write_text(json.dumps(startup_state,indent=2,sort_keys=True)+'\n')
button=summary['gui']['primary_button_detection_after_scroll']
(ART/'modal-button-detection.json').write_text(json.dumps(button,indent=2,sort_keys=True)+'\n')
timings={
 'binary_built_at':built,
 'binary_mtime_dsh':summary['binaries']['dsh']['expected_mtime'],
 'binary_mtime_dsh_gpui':summary['binaries']['dsh-gpui']['expected_mtime'],
 'lock_acquired_at':lock_acquired,
 'cli_probe_at':summary['cli_version']['ran_at'],
 'gui_launched_at':summary['gui']['launched_at'],
 'first_window_screenshot_at':'2026-11-29T13:29:20.642223Z',
 'backend_ready_detected_at':summary['gui']['backend_wait_ended_at'],
 'settled_modal_screenshot_at':'2026-11-29T13:29:38.242027Z',
 'escape_screenshot_at':'2026-11-29T13:29:40.317547Z',
 'backdrop_screenshot_at':'2026-11-29T13:29:41.405766Z',
 'tab_screenshot_at':'2026-11-29T13:29:42.154233Z',
 'enter_screenshot_at':'2026-11-29T13:29:44.105387Z',
 'scrolled_modal_screenshot_at':'2026-11-29T13:29:46.160707Z',
 'continue_click_at':'2026-11-29T13:29:46.736220Z',
 'post_continue_screenshot_at':'2026-11-29T13:29:48.609173Z',
 'final_screenshot_at':'2026-11-29T13:29:50.138364Z',
 'finished_at':summary['finished_at'],
 'lock_released_at':lock_released,
 'runtime_state_removed':summary['runtime_state_removed']
}
(ART/'runtime-timings.json').write_text(json.dumps(timings,indent=2,sort_keys=True)+'\n')
defects=[
 {
  'id':'RSVP-001','severity':'high','fleet45_overlap':'residual',
  'title':'Preview notice initially clips the second paragraph and Continue button at the oracle default 1280x820 geometry',
  'expected':'Oracle renders both newline-separated welcomeBody paragraphs and the primary Continue button inside width min(600px,100%); at 1280x820 the complete notice is initially visible without scrolling.',
  'actual':'Directly re-reached at fleet56. The settled modal screenshot at 2026-11-29T13:29:38.242027Z shows the Preview Notice title and first paragraph only; the second paragraph and Continue are below the visible card. After explicit mouse-wheel scrolling, the 2026-11-29T13:29:46.160707Z screenshot shows the second paragraph and Continue. Exact source still uses a 600px dialog with an internal overflow-y-scroll child rather than the oracle flex layout that initially fits the full notice.',
  'reproduction':['Use the exact manifest-verified dsh-gpui binary and a fresh isolated unacknowledged profile with freshly materialized payload.','Launch from the exact central-baea checkout and wait for backend Ready plus the Preview Notice.','At the initial settled 1280x820 window, inspect the modal before scrolling: the second paragraph and Continue are clipped. Scroll inside the modal: they become visible.'],
  'evidence':['screenshots/04-settled-preview-modal.png','screenshots/04w-03s-waiting-preview-modal.png','screenshots/09-after-modal-scroll.png','modal-button-detection.json','runtime-capture-analysis.json','excerpts/rust-welcome-view-110-330.txt','excerpts/oracle-WelcomeNotice.tsx.txt','static-analysis.json'],
  'rust_refs':['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293','rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325'],
  'oracle_refs':['packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75','packages/client/ui-settings-models/src/client/locales.ts:168-171','packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-14']
 },
 {
  'id':'RSVP-002','severity':'high','fleet45_overlap':'residual',
  'title':'Blocking preview modal does not implement the oracle keyboard-focus/inert-underlay contract',
  'expected':'Oracle OnboardingModal marks the application root inert while mounted and useModalLayer owns Escape/Tab traversal, keeping keyboard interaction inside the blocking dialog until Continue is activated.',
  'actual':'Directly revalidated. Escape and backdrop click did not dismiss the modal (05/06 are byte-identical to 04), which is the desired implicit-dismissal behavior. Tab also produced no visible modal change (07 byte-identical). Pressing Enter at 2026-11-29T13:29:42.236324Z did not activate Continue; instead the next capture at 13:29:44.105387Z shows the underlying left rail collapsed while the modal remains open. Keyboard input therefore reached/changed shell state beneath the blocking modal. Exact static inspection corroborates the architectural mismatch: main.rs has zero WelcomeNotice.is_visible uses, shortcut_modal omits the welcome notice, and welcome_view.rs handles keys locally rather than implementing the oracle root-inert/modal-layer contract.',
  'reproduction':['Open the unacknowledged Preview Notice as in RSVP-001.','Press Escape and click outside the dialog; the modal correctly remains.','Press Tab, then Enter. Observe that Continue is not activated and the underlying left rail collapses while the modal remains.'],
  'evidence':['screenshots/04-settled-preview-modal.png','screenshots/05-after-escape.png','screenshots/06-after-backdrop-click.png','screenshots/07-after-tab.png','screenshots/08-after-enter.png','runtime-capture-analysis.json','logs/runtime-actions.jsonl','excerpts/rust-main-shortcut-modal.txt','excerpts/rust-welcome-view-110-330.txt','excerpts/oracle-OnboardingModal.tsx.txt','excerpts/oracle-useModalLayer.ts.txt','static-analysis.json'],
  'rust_refs':['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101','rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:150-190','rust/apps/dsh-gpui/src/main.rs:9343-9348'],
  'oracle_refs':['packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50','packages/client/ui-primitives/src/useModalLayer.ts:73-95','packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:59-75']
 },
 {
  'id':'RSVP-003','severity':'medium','fleet45_overlap':'residual',
  'title':'Reduced-motion users still get the preview notice opacity animation because the shell hardcodes reduce_motion=false',
  'expected':'Oracle ui-primitives Modal.module.css:55-57 removes mask/dialog animation under prefers-reduced-motion: reduce. The Rust unit integration contract requires the system reduced-motion setting.',
  'actual':'Exact candidate rust/apps/dsh-gpui/src/main.rs:8653 constructs WelcomeOverlay with reduce_motion: false unconditionally; welcome_view.rs:300-314 therefore always takes the opacity animation path. This is a mechanical exact-source mismatch independent of the runtime modal now mounting.',
  'reproduction':['Enable the operating-system Reduce Motion preference.','Launch an unacknowledged first-run profile and open the Preview Notice.','Observe or inspect the enter opacity animation; exact source guarantees the non-reduced path because reduce_motion is hardcoded false.'],
  'evidence':['rust-refs.txt','excerpts/rust-main-welcome-mount.txt','excerpts/rust-welcome-view-110-330.txt','excerpts/oracle-Modal-reduced-motion.css.txt','static-analysis.json'],
  'rust_refs':['rust/apps/dsh-gpui/src/main.rs:8653','rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:300-314','rust/crates/client/ui-settings-models/src/units/u155c/README.md:10'],
  'oracle_refs':['packages/client/ui-primitives/src/Modal.module.css:55-57']
 }
]
(ART/'defects.json').write_text(json.dumps(defects,indent=2,sort_keys=True)+'\n')
matrix=[
 {'check':'manifest candidate exact','result':'pass','evidence':'candidate_match=True built_at=2026-11-29T13:05:31.842708+00:00'},
 {'check':'binary sha256/size freshness','result':'pass','evidence':'both exact hashes/sizes match; dsh 961d514e…, dsh-gpui 965e8525…; see runtime-summary.json binaries'},
 {'check':'runtime serialization lock discipline','result':'pass','evidence':'logs/runtime-actions.jsonl lock_acquired 2026-11-29T13:29:20.076090Z; lock_released_at 2026-11-29T13:29:54.013317Z'},
 {'check':'dsh --version exact oracle output','result':'pass','evidence':'exit=0 stdout exactly 0.2.3-alpha.2\\n stderr empty at 2026-11-29T13:29:20.120725Z'},
 {'check':'dsh -V exact oracle output','result':'pass','evidence':'exit=0 stdout exactly 0.2.3-alpha.2\\n stderr empty'},
 {'check':'profile-shorthand launcher-position --version','result':'pass','evidence':'argv custom --version exits 0 with exact launcher version'},
 {'check':'--version does not load project .env','result':'pass','evidence':'project cwd containing conflicting .env still exits 0 with exact launcher version'},
 {'check':'GPUI launch/no crash/backend ready','result':'pass','evidence':'launched 2026-11-29T13:29:20.150062Z; backend Ready 2026-11-29T13:29:35.167158Z; panic=False; alive until controlled termination'},
 {'check':'window geometry','result':'pass','evidence':'1280x820 at x=160 y=190; window-2489 captures'},
 {'check':'clean boot/first observable paint','result':'pass','evidence':'screenshots/00a-03 paint the shell/hero without black frames or panic; final boot reaches default workspace/session'},
 {'check':'startup session installation / preview modal presence','result':'pass','evidence':'RSVP-005 fixed: workspace record lists session-417c38fc-e9ee-4429-8486-05f74dcc8239 and Preview Notice detected at 2026-11-29T13:29:38.750932Z'},
 {'check':'preview modal atomicity/compositing','result':'pass','evidence':'one mask+dialog composited together; settled capture mask_fraction=0.5832831554878048, no duplicate/torn dialog observed'},
 {'check':'preview copy exactness in source and visible content','result':'pass','evidence':'static-analysis.json exact_literal_match for title/body/continue/error; screenshots show matching title, paragraphs, and Continue after scroll'},
 {'check':'preview modal initial content completeness','result':'fail','evidence':'RSVP-001: initial settled modal clips second paragraph and Continue; scrolling exposes them'},
 {'check':'implicit dismissal blocked (Escape/backdrop)','result':'pass','evidence':'04/05/06 sha256 identical after Escape and backdrop click; RSVP-004 remains fixed'},
 {'check':'keyboard containment/inert underlay','result':'fail','evidence':'RSVP-002: Enter collapses underlying left rail while modal remains instead of activating Continue'},
 {'check':'positive acknowledgement/dismissal path','result':'pass','evidence':'scroll exposes Continue; click at 2026-11-29T13:29:46.736220Z dismisses modal, settings welcomeNoticeVersion becomes 2026-09-28.1, composer accepts probe text'},
 {'check':'reduced-motion modal behavior','result':'fail','evidence':'RSVP-003 exact static residual: reduce_motion:false hardcoded at rust/apps/dsh-gpui/src/main.rs:8653'},
 {'check':'runtime cleanup','result':'pass','evidence':'runtime_state_removed=True; controlled final exit -15 after evidence collection'}
]
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
result={
 'lane':'runtime-smoke-version-preview','status':'fail','artifact_dir':str(ART),'candidate_commit':commit,'central_commit':commit,'oracle_commit':oracle,'binary_built_at':built,'defect_count':len(defects),'defects':defects,
 'fleet45_disposition':{'RSVP-001':'residual (now directly re-reached at runtime)','RSVP-002':'residual (now directly revalidated at runtime)','RSVP-003':'residual','RSVP-004':'fixed','RSVP-005':'fixed (new in fleet55; fixed at fleet56 exact runtime)','fixed_defects':['RSVP-004','RSVP-005'],'new_defects':[]},
 'pass_fail_matrix':'pass-fail-matrix.json','runtime':timings,
 'summary':'FAIL: exact candidate boots/paints cleanly, creates the startup session, mounts the Preview Notice, and all dsh version probes match the oracle exactly. Fleet55 RSVP-005 is fixed and implicit dismissal remains fixed. Three residual defects remain: initial clipping of the second paragraph/Continue (RSVP-001), keyboard input reaching the underlying shell instead of oracle-style modal containment (RSVP-002), and hardcoded reduced_motion=false (RSVP-003).'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
commands='''# Exact commands/scripts used by this lane (artifact-relative paths unless absolute)
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/runtime-smoke-version-preview
cp /Users/devin/dsh-fleet56-runtime/build-manifest.json build-manifest-copy.json
python3 static_validate.py > static-validate.stdout.json 2> static-validate.stderr.log
# static_validate.py uses exact-source reads:
git -C /Users/devin/repos/deepseek-harness-gpui show 71192adb8480ad4c6102f808a241edc620829e61:<path>
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse 71192adb8480ad4c6102f808a241edc620829e61:<path>
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
python3 run_validation.py > run-validation.stdout.log 2> run-validation.stderr.log
# run_validation.py verifies sha256/size of /Users/devin/dsh-fleet56-runtime/dsh{,-gpui}, atomically acquires mkdir lock /tmp/dsh56-runtime-lock, probes:
/Users/devin/dsh-fleet56-runtime/dsh --version
/Users/devin/dsh-fleet56-runtime/dsh -V
/Users/devin/dsh-fleet56-runtime/dsh custom --version
(cd isolated-version-project && /Users/devin/dsh-fleet56-runtime/dsh --version)
# Authoritative GUI run: launch /Users/devin/dsh-fleet56-runtime/dsh-gpui from /Users/devin/dsh-central-baea (HEAD exactly 71192adb8480ad4c6102f808a241edc620829e61) with fresh isolated HOME/profile/instance state and no shared legacy-plugin-payload cache; the payload materializes fresh inside the lane temp and is removed afterward.
python3 analyze_runtime.py > analyze-runtime.stdout.json 2> analyze-runtime.stderr.log
python3 finalize.py
'''
(ART/'commands.txt').write_text(commands)
(ART/'commands-written-at.txt').write_text(datetime.datetime.now(datetime.UTC).isoformat()+'\n')
md=f'''# runtime-smoke-version-preview — central7119 / 71192adb

## Verdict

FAIL. Exact candidate `{commit}` boots and paints cleanly, creates the startup session, mounts the Preview Notice, and every `dsh` version probe exactly matches the TypeScript/React oracle (`0.2.3-alpha.2\\n`, exit 0, empty stderr). Fleet55's critical RSVP-005 non-mounting defect is fixed in this authoritative fresh-payload run, and RSVP-004 implicit dismissal remains fixed. Three residual defects remain: RSVP-001 initial content clipping, RSVP-002 keyboard/underlay containment, and RSVP-003 reduced-motion hardcoding.

Machine-readable verdicts: `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-timings.json`, `runtime-capture-analysis.json`, `startup-session-state.json`.

## Exact runtime provenance and timestamps

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`, candidate `{commit}`, built `{built}`.
- `/Users/devin/dsh-fleet56-runtime/dsh`: sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size 60550000, mtime `{summary['binaries']['dsh']['expected_mtime']}`; exact match.
- `/Users/devin/dsh-fleet56-runtime/dsh-gpui`: sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size 60595824, mtime `{summary['binaries']['dsh-gpui']['expected_mtime']}`; exact match.
- Runtime worktree `/Users/devin/dsh-central-baea` HEAD exactly `{commit}` (`central-baea-checkout-verification.txt`).
- Lock `/tmp/dsh56-runtime-lock` acquired by pid 86544 at `2026-11-29T13:29:20.075710Z`; released at `{lock_released}`.
- CLI probes at `2026-11-29T13:29:20.120725Z`-`13:29:20.148420Z`.
- GUI launched at `2026-11-29T13:29:20.150062Z` as pid 87232, cwd `/Users/devin/dsh-central-baea`, fresh isolated HOME/profile/instance state. The legacy plugin payload was materialized fresh inside lane temp, not reused from the shared cache.
- First window capture `13:29:20.642223Z`; backend Ready `13:29:35.167158Z`; Preview Notice detected `13:29:38.750932Z`; final screenshot `13:29:50.138364Z`; cleanup finished `13:29:54.013867Z`; `/tmp/dsh56-runtime-smoke-version-preview` absent afterward.
- `dsh-gpui.stderr.log` contains only `backend Starting` / `backend Ready`; no panic. Controlled final exit was -15 after evidence collection.

## Version oracle behavior

`dsh --version`, `dsh -V`, `dsh custom --version`, and `dsh --version` in a project containing a conflicting `.env` all exited 0 with stdout exactly `0.2.3-alpha.2\\n` and empty stderr. This matches oracle `apps/cli/src/args.ts` Commander `-V, --version`, `apps/cli/src/bin.ts` printing `getDshRuntimeVersion()`, and `packages/boot/app-boot/package.json` version `0.2.3-alpha.2`. Rust exact source implements the launcher boundary at `rust/apps/dsh/src/config.rs:272` and print path at `rust/apps/dsh/src/main.rs:50`.

## Boot, startup session, and Preview Notice

Early window captures `screenshots/00a` through `03` are stable and non-black; the shell paints without crashing. After backend initialization, the workspace state records default workspace `83de4093-c82f-49ac-bebf-5ef84fbf4eac` and session `session-417c38fc-e9ee-4429-8486-05f74dcc8239` (`startup-session-state.json`). The modal then composited as one mask+dialog and was detected in `screenshots/04w-03s-waiting-preview-modal.png` / `04-settled-preview-modal.png` (mask fraction 0.5832831554878048). This directly fixes fleet55 RSVP-005 for the authoritative exact-payload run.

Visible copy matches the exact oracle literals: title `Preview Notice`, both body paragraphs (the second after scrolling), and `Continue`. Static copy comparison in `static-analysis.json` reports exact literal matches for title/body/continue/error.

## Defects revalidated

### RSVP-001 — residual — initial clipping

`screenshots/04-settled-preview-modal.png` at 1280x820 initially shows only the title and first paragraph; the second paragraph and Continue are clipped. `screenshots/09-after-modal-scroll.png` shows the second paragraph and Continue after mouse-wheel scrolling. Oracle layout expects the complete notice initially visible. Residual, now directly runtime-reached rather than latent.

### RSVP-002 — residual — keyboard/inert-underlay mismatch

Escape and backdrop click correctly do not dismiss the modal: screenshots 04, 05, and 06 are byte-identical. Tab also leaves the visible capture byte-identical. Pressing Enter at `13:29:42.236324Z` does not activate Continue; `screenshots/08-after-enter.png` instead shows the underlying left rail collapsed while the modal remains. This is direct runtime proof that keyboard interaction reaches shell state beneath the blocking modal, contrary to oracle root-inert/modal-layer behavior. Exact static source corroborates zero shell `WelcomeNotice.is_visible()` uses and no welcome entry in `shortcut_modal`.

### RSVP-003 — residual — reduced motion

Exact candidate `rust/apps/dsh-gpui/src/main.rs:8653` still hardcodes `reduce_motion: false`; `welcome_view.rs:300-314` therefore always uses opacity animation. Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables animation under `prefers-reduced-motion: reduce`.

### Fixed dispositions

- RSVP-004 remains fixed: implicit Escape/backdrop dismissal is blocked.
- RSVP-005 is fixed at fleet56 in the authoritative run: startup session creation completes and the Preview Notice mounts.

## Positive dismissal

After scrolling, the primary button detector found one candidate at crop coordinates x802-897/y452-487 (center 849,469). Clicking it at `13:29:46.736220Z` dismissed the modal by `13:29:48.609173Z`. Settings then recorded `welcomeNoticeVersion: "2026-09-28.1"` revision 1. `screenshots/11-after-composer-probe.png` shows the composer accepting `preview dismissal probe` after dismissal.

## Harness corrections / non-authoritative attempts

- `seeded-attempt1-settings-seeded/` is quarantined: the inherited fleet55 harness preseeded settings/workspace files, but central7119 profile-settings isolation makes those files live product state, so it was not a true first boot.
- `invalid-attempt-empty-cwd-shared-payload-cache/` is quarantined: it reused the shared legacy-plugin-payload cache whose key/mtime does not prove exact candidate payload freshness. Its no-modal outcome is not product evidence.
- During harness retries, one same-lane orphaned lock/process tree was identified and cleaned before the authoritative run; no other lane's lock was stolen. The authoritative lock owner and timing above are the evidence of record.

## Oracle/static reference indexes

See `rust-refs.txt`, `oracle-refs.txt`, `static-analysis.json`, and `excerpts/`. Exact oracle commit: `{oracle}`.
'''
(ART/'evidence.md').write_text(md)
print('wrote final artifacts defect_count',len(defects))
