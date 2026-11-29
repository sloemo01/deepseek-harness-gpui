#!/usr/bin/env python3
"""Read-only mechanical validation for fleet53 lane stop-render-oracle-residual."""
import hashlib
import json
import os
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

LANE = 'stop-render-oracle-residual'
COMMIT = '6839679c8d6163bd9a392e397c242a1b385b661f'
ORACLE_COMMIT = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/stop-render-oracle-residual')
MANIFEST = Path('/Users/devin/dsh-fleet53-runtime/build-manifest.json')
NOW = datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
commands = []

def run(cmd, cwd=None, check=True):
    commands.append({'cmd': ' '.join(cmd), 'cwd': cwd or os.getcwd(), 'at': datetime.now(timezone.utc).isoformat().replace('+00:00','Z')})
    p = subprocess.run(cmd, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if check and p.returncode:
        raise RuntimeError(f"command failed {cmd}: {p.stderr}")
    return p

def git_show(repo, rev, path):
    return run(['git','show',f'{rev}:{path}'], cwd=repo).stdout

def blob(repo, rev, path):
    return run(['git','rev-parse',f'{rev}:{path}'], cwd=repo).stdout.strip()

def lines_with(text, needle):
    return [i for i,l in enumerate(text.splitlines(),1) if needle in l]

def excerpt(text, ranges, title):
    lines=text.splitlines()
    out=[f'## {title}']
    for a,b in ranges:
        out.append(f'-- lines {a}-{b}')
        for i in range(a,min(b,len(lines))+1):
            out.append(f'{i:5d}\t{lines[i-1]}')
    return '\n'.join(out)+'\n'

def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024), b''):
            h.update(chunk)
    return h.hexdigest()

def grep_count(rev, pattern, paths):
    p=run(['git','grep','-n','-E',pattern,rev,'--']+paths, cwd=RUST_REPO, check=False)
    return {'count': len([l for l in p.stdout.splitlines() if l.strip()]), 'stdout': p.stdout, 'stderr': p.stderr, 'exit': p.returncode}

input_path='rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs'
icons_path='rust/crates/ui-prelude/src/generated/icons.rs'
main_path='rust/apps/dsh-gpui/src/main.rs'
access_path='rust/crates/api/remote-access/src/units/u009a/mod.rs'
apply_rs_path='rust/crates/client/ui-conversation/src/units/u121a/apply.rs'
shortcut_rs_path='rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs'
shortcut_mod_path='rust/crates/client/ui-conversation/src/units/u121c/mod.rs'
fixed_rs_path='rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs'

cand_input=git_show(RUST_REPO,COMMIT,input_path)
cand_icons=git_show(RUST_REPO,COMMIT,icons_path)
cand_main=git_show(RUST_REPO,COMMIT,main_path)
cand_access=git_show(RUST_REPO,COMMIT,access_path)
cand_apply=git_show(RUST_REPO,COMMIT,apply_rs_path)
cand_shortcut=git_show(RUST_REPO,COMMIT,shortcut_rs_path)
cand_shortcut_mod=git_show(RUST_REPO,COMMIT,shortcut_mod_path)
cand_fixed=git_show(RUST_REPO,COMMIT,fixed_rs_path)

oracle_input=git_show(ORACLE_REPO,ORACLE_COMMIT,'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx')
oracle_apply=git_show(ORACLE_REPO,ORACLE_COMMIT,'packages/client/ui-conversation/src/client/apply.ts')
oracle_tooltip=git_show(ORACLE_REPO,ORACLE_COMMIT,'packages/client/ui-primitives/src/Tooltip.tsx')
oracle_tests=git_show(ORACLE_REPO,ORACLE_COMMIT,'packages/client/ui-conversation/tests/input-bar.client.spec.tsx')

# Binary freshness.
manifest=json.loads(MANIFEST.read_text()) if MANIFEST.exists() else None
binaries={}
if manifest:
    for name in ('dsh','dsh-gpui'):
        path=Path(manifest.get('target_dir','/tmp/dshcentralrel-target'))/'release'/name
        rec={'path':str(path),'exists':path.exists()}
        if path.exists():
            st=path.stat()
            rec.update({
                'size':st.st_size,
                'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
                'actual_sha256':sha256(path),
                'manifest_sha256':manifest['files'][name]['sha256'],
                'sha256_matches_manifest':sha256(path)==manifest['files'][name]['sha256'],
                'manifest_size':manifest['files'][name]['size'],
                'size_matches_manifest':st.st_size==manifest['files'][name]['size'],
                'manifest_mtime':manifest['files'][name]['mtime'],
            })
        binaries[name]=rec

# Mechanical facts.
facts={
 'candidate_commit_object_type': run(['git','cat-file','-t',COMMIT],cwd=RUST_REPO).stdout.strip(),
 'oracle_commit_object_type': run(['git','cat-file','-t',ORACLE_COMMIT],cwd=ORACLE_REPO).stdout.strip(),
 'blob_hashes': {
   'input_bar.rs': {'candidate':blob(RUST_REPO,COMMIT,input_path),'fleet45':blob(RUST_REPO,'94dca89161d346718661593dcac0d0b06be36273',input_path),'fleet48':blob(RUST_REPO,'95f4830e7a686e3877023d3e25579d64674e42f2',input_path)},
   'icons.rs': {'candidate':blob(RUST_REPO,COMMIT,icons_path),'fleet45':blob(RUST_REPO,'94dca89161d346718661593dcac0d0b06be36273',icons_path),'fleet48':blob(RUST_REPO,'95f4830e7a686e3877023d3e25579d64674e42f2',icons_path)},
   'main.rs': {'candidate':blob(RUST_REPO,COMMIT,main_path),'fleet45':blob(RUST_REPO,'94dca89161d346718661593dcac0d0b06be36273',main_path),'fleet48':blob(RUST_REPO,'95f4830e7a686e3877023d3e25579d64674e42f2',main_path)},
 },
 'input_bar': {
   'stop_fill_icon_occurrences': cand_input.count('icon("stop-fill")'),
   'stop_fill_lines': lines_with(cand_input,'icon("stop-fill")'),
   'composer_stop_exact_occurrences': cand_input.count('composer-stop-exact'),
   'composer_tooltip_struct_lines': lines_with(cand_input,'struct ComposerTooltip'),
   'tooltip_keylike_terms': [s for s in ('stopKeys','stop_keys','ShortcutKeys','keycap','shortcutKeys') if s in cand_input],
   'button_focus_terms': [s for s in ('track_focus','FocusHandle','on_key_down','aria_label','aria-busy','aria_busy') if s in cand_input],
   'primary_stops_line': lines_with(cand_input,'let primary_stops ='),
   'primary_disabled_line': lines_with(cand_input,'let primary_disabled ='),
   'interruptible_line': lines_with(cand_input,'let interruptible ='),
   'show_primary_line': lines_with(cand_input,'show_primary:'),
   'independent_stop_click_lines': lines_with(cand_input,'cx.emit(InputBarEvent::Stop)'),
   'on_mouse_down_occurrences': cand_input.count('.on_mouse_down('),
   'input_escape_variant_occurrences': cand_input.count('InputBarEvent::Escape')+cand_input.count('ComposerInputEvent::Escape'),
 },
 'icons': {
   'stop_fill_exact_rect': '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"></rect>' in re.search(r'glyph: "stop-fill".*?\n    \},\n    IconArtwork',cand_icons,re.S).group(0) if re.search(r'glyph: "stop-fill".*?\n    \},\n    IconArtwork',cand_icons,re.S) else False,
   'stop_fill_lines': lines_with(cand_icons,'glyph: "stop-fill"'),
   'composer_stop_exact_lines': lines_with(cand_icons,'glyph: "composer-stop-exact"'),
   'composer_stop_exact_svg_exact': '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"></rect>' in cand_icons,
 },
 'main': {
   'prompt_denied_false_lines': lines_with(cand_main,'prompt_denied: false'),
   'cancel_denied_false_lines': lines_with(cand_main,'cancel_denied: false'),
   'remote_access_mentions': [x for x in ('ClientAccessState','AccessSource','fileUploads/upload','remote_access_state') if x in cand_main],
   'input_escape_event_lines': lines_with(cand_main,'InputBarEvent::Escape'),
   'escape_key_down_lines': lines_with(cand_main,'fn escape_key_down'),
   'stop_sequence_mentions': [x for x in ('stop_sequence','StopSequence','StopTarget') if x in cand_main],
 },
 'shortcut_support': {
   'fixed_stop_shortcut_definition_lines': lines_with(cand_apply,'pub fn fixed_stop_shortcut'),
   'fixed_stop_shortcut_esc_keys': 'keys: vec!["Esc".into(), "Esc".into()]' in cand_apply,
   'escape_shortcut_definition_lines': lines_with(cand_shortcut,'pub struct EscapeShortcut'),
   'u121c_mod_exports_shortcut': 'pub mod shortcut' in cand_shortcut_mod or 'pub use shortcut' in cand_shortcut_mod,
   'fixed_commands_contains_response_stop': 'response.stop' in cand_fixed,
 },
 'negative_grep': {
   'composer_stop_exact_consumers': grep_count(COMMIT,'icon\\("composer-stop-exact"',['rust']),
   'fixed_stop_shortcut_references': grep_count(COMMIT,'fixed_stop_shortcut',['rust']),
   'escape_shortcut_references': grep_count(COMMIT,'EscapeShortcut',['rust/apps/dsh-gpui','rust/crates/client/ui-conversation/src']),
   'input_escape_event_references': grep_count(COMMIT,'InputBarEvent::Escape|ComposerInputEvent::Escape',['rust/apps/dsh-gpui','rust/crates/client/ui-conversation/src']),
   'main_access_projection': grep_count(COMMIT,'ClientAccessState|AccessSource|fileUploads/upload|session/prompt.*access|session/cancel.*access',['rust/apps/dsh-gpui/src/main.rs']),
 },
 'oracle': {
   'stop_rect_lines': lines_with(oracle_input,'<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor" />'),
   'prompt_access_lines': lines_with(oracle_input,"useAccess('session/prompt')"),
   'cancel_access_lines': lines_with(oracle_input,"useAccess('session/cancel')"),
   'shortcut_keys_lines': lines_with(oracle_input,'shortcutKeys={'),
   'aria_label_lines': lines_with(oracle_input,'aria-label='),
   'aria_busy_lines': lines_with(oracle_input,'aria-busy='),
   'on_mouse_down_keep_focus_lines': lines_with(oracle_input,'onMouseDown={keepFocus}'),
   'apply_response_stop_lines': lines_with(oracle_apply,"id: 'response.stop'"),
   'tooltip_joined_aria_lines': lines_with(oracle_tooltip,'aria-label={shortcutKeys'),
   'tests_access_hiding_lines': lines_with(oracle_tests,'excludes session/prompt')+lines_with(oracle_tests,'excludes session/cancel'),
 }
}

matrix=[
 {'check':'Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789','fleet45_overlap':'residual'},
 {'check':'primaryStops derivation','result':'PASS','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175','fleet45_overlap':'still passing'},
 {'check':'interruptible independent-stop derivation','result':'PASS','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193','fleet45_overlap':'still passing'},
 {'check':'Stop/Send hidden when session access excludes cancel/prompt','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445','candidate_ref':'rust/apps/dsh-gpui/src/main.rs:19076-19078; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100,1114','fleet45_overlap':'residual, with integration now absent entirely rather than upload-only'},
 {'check':'primaryDisabled stop availability','result':'PASS-WITH-CAVEAT','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191','fleet45_overlap':'same caveat: expression shape is equivalent only because facts are owner supplied; owner access projection is defective'},
 {'check':'Stop tooltip renders stopKeys keycaps and joined tooltip accessible name','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663-704','fleet45_overlap':'residual'},
 {'check':'Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1157','fleet45_overlap':'residual'},
 {'check':'Escape/Esc Esc stop shortcut is registered and reaches cancellation','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/apply.ts:286-295','candidate_ref':'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9727-9736','fleet45_overlap':'new central regression: fleet48 forwarded ComposerInputEvent::Escape into stop-sequence handling; candidate has no Escape event variant/handler and the u121c shortcut implementation is not even exported'},
 {'check':'Mouse-down editor-focus preservation and click-to-Stop event','result':'FAIL','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:928-937,1100-1111,1145-1156','fleet45_overlap':'new central regression: fleet45/fleet48 passed; candidate removed child on_mouse_down propagation suppression while the card focuses the editor on any non-workspace-trigger mouse down'},
]

defects=[
 {'id':'DEFECT-1-stop-glyph-geometry-inexact','severity':'visual-parity','classification':'residual','summary':'Both composer stop seats still render icon("stop-fill") artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. composer-stop-exact contains the exact SVG but has no production consumer.','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789','reproduction':'Open a running ordinary session in dsh-gpui and inspect either square stop glyph. Static embedded SVG source is decisive.'},
 {'id':'DEFECT-2-session-access-denial-not-projected-to-composer','severity':'behavioral-access-parity','classification':'residual','summary':'The GPUI owner hardcodes prompt_denied=false and cancel_denied=false. No ClientAccessState/AccessSource/fileUploads upload/session access projection appears in main.rs, so resource-scoped session/prompt and session/cancel denials can never hide Send/Stop as required.','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445','candidate_ref':'rust/apps/dsh-gpui/src/main.rs:19076-19078; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100,1114','reproduction':'Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides the corresponding control; candidate facts are always false, so controls remain visible.'},
 {'id':'DEFECT-3-stop-tooltip-missing-stopkeys','severity':'behavioral-visual-parity','classification':'residual','summary':'Both stop tooltips omit stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip stores only one SharedString label and no InputBarFacts stop-key field exists.','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663-704','reproduction':'Hover or focus a running composer Stop control. Oracle exposes Stop generating plus Esc Esc keycaps/joined tooltip name; candidate can render only the bare label.'},
 {'id':'DEFECT-4-no-button-keyboard-or-aria-semantics','severity':'accessibility-keyboard-parity','classification':'residual','summary':'Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1157','reproduction':'Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.'},
 {'id':'DEFECT-5-escape-stop-shortcut-disconnected-central-regression','severity':'keyboard-behavioral-parity','classification':'new central regression','summary':'The candidate has no ComposerInputEvent::Escape/InputBarEvent::Escape path and main.rs escape_key_down only closes drawer surfaces. fixed_stop_shortcut() exists but is never referenced; the newer EscapeShortcut implementation is in u121c/shortcut.rs yet u121c/mod.rs exports only contracts, so it is not even reachable as a module. Therefore response.stop/Esc Esc is neither registered nor functionally routed.','oracle_ref':'packages/client/ui-conversation/src/client/apply.ts:286-295','candidate_ref':'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:75-132; rust/apps/dsh-gpui/src/main.rs:9727-9736','reproduction':'Focus the composer during a running turn and press Esc Esc within the stop interval. Oracle fixed input reaches cancellation; at candidate source there is no event path that can do so.'},
 {'id':'DEFECT-6-stop-mousedown-focus-preservation-regressed','severity':'behavioral-visual-parity','classification':'new central regression','summary':'fleet45/fleet48 child stop buttons suppressed propagation on mouse down; candidate removed those handlers. The composer card still focuses the editor on any non-workspace-trigger left mouse down without the oracle\'s closest-control/defaultPrevented exclusion, so Stop/Send presses no longer implement the oracle keepFocus behavior.','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:928-937,1100-1111,1145-1156','reproduction':'With text focused in a running composer, press Stop. Oracle preventDefault/keepFocus preserves draft focus and excludes controls from card focus grabbing; candidate card-level mouse-down focuses the editor and the child no longer stops propagation.'},
]

result={
 'lane':LANE,
 'status':'fail',
 'candidate_commit':COMMIT,
 'central_commit':COMMIT,
 'oracle_commit':ORACLE_COMMIT,
 'validated_at':NOW,
 'static_only':True,
 'binary':{
   'checked_at':NOW,
   'manifest_path':str(MANIFEST),
   'manifest_present':manifest is not None,
   'manifest_candidate_commit':manifest.get('candidate_commit') if manifest else None,
   'manifest_candidate_exact':bool(manifest and manifest.get('candidate_commit')==COMMIT),
   'manifest_built_at':manifest.get('built_at') if manifest else None,
   'binaries':binaries,
   'launched':False,
   'launch_time':None,
   'screenshot_time':None,
   'runtime_lock_acquired':False,
   'reason_not_launched':'Static-only validation: every lane question is mechanically decidable from exact embedded SVG assets, branch/event construction, exported modules, and grep-negative integration evidence. Runtime cannot transform stop-fill into composer-stop-exact, add keycaps to a one-field ComposerTooltip, synthesize focus/ARIA handlers, or connect unreferenced EscapeShortcut/fixed_stop_shortcut code. No process was launched, so the runtime lock was not needed.'
 },
 'facts':facts,
 'matrix':matrix,
 'defects':defects,
 'passes':[
   'primaryStops derivation mechanically matches oracle (input_bar.rs:175 vs InputBar.tsx:376)',
   'interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:192-193 vs InputBar.tsx:383)',
   'show_primary boolean shape mirrors oracle, but owner facts are hardwired false',
   'click-to-InputBarEvent::Stop remains wired for both enabled stop seats'
 ],
 'fleet45_reclassifications':{
   'fleet45-DEFECT-1-stop-glyph-geometry-inexact':'residual',
   'fleet45-DEFECT-2-session-access-denial-not-projected-to-composer':'residual; integration shape regressed further (no access projection in main.rs)',
   'fleet45-DEFECT-3-stop-tooltip-missing-stopkeys':'residual',
   'fleet45-DEFECT-4-no-button-keyboard-or-aria-semantics':'residual',
   'fleet45 pass mouse-down editor-focus preservation':'fixed-to-failed/new regression at central 6839679c',
   'fleet48 Escape forwarding path':'removed/new regression at central 6839679c'
 },
 'defect_count':len(defects)
}

ART.mkdir(parents=True,exist_ok=True)
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
(ART/'static-analysis.json').write_text(json.dumps({'generated_at':NOW,'facts':facts},indent=2)+'\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
(ART/'binary-verification.json').write_text(json.dumps(result['binary'],indent=2)+'\n')
if manifest:
    (ART/'build-manifest-copy.json').write_text(json.dumps(manifest,indent=2)+'\n')
(ART/'commands.txt').write_text('\n'.join(c['cmd'] for c in commands)+'\n')
(ART/'commands.json').write_text(json.dumps(commands,indent=2)+'\n')

candidate_excerpts=''.join([
 excerpt(cand_input,[(150,245),(500,536),(635,704),(725,765),(900,943),(1098,1158)],input_path),
 excerpt(cand_icons,[(336,342),(784,790)],icons_path),
 excerpt(cand_main,[(9727,9737),(19055,19091)],main_path),
 excerpt(cand_access,[(556,562)],access_path),
 excerpt(cand_apply,[(394,406)],apply_rs_path),
 excerpt(cand_shortcut_mod,[(1,6)],shortcut_mod_path),
 excerpt(cand_shortcut,[(75,132)],shortcut_rs_path),
 excerpt(cand_fixed,[(27,52)],fixed_rs_path),
])
(ART/'candidate-static-excerpts.txt').write_text(candidate_excerpts)
oracle_excerpts=''.join([
 excerpt(oracle_input,[(56,67),(324,344),(366,384),(548,579)],'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx'),
 excerpt(oracle_apply,[(286,296),(469,480),(559,560)],'packages/client/ui-conversation/src/client/apply.ts'),
 excerpt(oracle_tooltip,[(217,224)],'packages/client/ui-primitives/src/Tooltip.tsx'),
 excerpt(oracle_tests,[(1161,1178),(1419,1445)],'packages/client/ui-conversation/tests/input-bar.client.spec.tsx'),
])
(ART/'oracle-static-excerpts.txt').write_text(oracle_excerpts)

md=[]
md.append('# Lane stop-render-oracle-residual — fleet53 central6839 candidate evidence\n')
md.append(f'- Exact candidate: `{COMMIT}` (read through `git show`; no branch switch or product edit)')
md.append(f'- TypeScript oracle: `{ORACLE_COMMIT}` at `{ORACLE_REPO}` (read through `git show`)')
md.append(f'- Validation generated: `{NOW}`; mode: static-only')
md.append(f'- Manifest: `{MANIFEST}`, candidate `{result["binary"]["manifest_candidate_commit"]}`, built at `{result["binary"]["manifest_built_at"]}`')
for name,rec in binaries.items():
    md.append(f'- `{name}` sha256 match: `{rec.get("sha256_matches_manifest")}`, actual `{rec.get("actual_sha256")}`, size `{rec.get("size")}`, mtime UTC `{rec.get("mtime_utc")}`')
md.append('- Binary launch time: none; screenshot time: none; runtime lock: not acquired. Static source is decisive for all checks; no GUI process was launched.\n')
md.append('## Pass/fail matrix\n')
md.append('| Check | Oracle reference | Candidate reference | Result | fleet45/48 overlap |')
md.append('|---|---|---|---|---|')
for row in matrix:
    md.append(f"| {row['check']} | `{row['oracle_ref']}` | `{row['candidate_ref']}` | **{row['result']}** | {row['fleet45_overlap']} |")
md.append('\n## Defects and reproduction\n')
for d in defects:
    md.append(f"### {d['id']} — {d['classification']}\n{d['summary']}\n\n- Oracle: `{d['oracle_ref']}`\n- Candidate: `{d['candidate_ref']}`\n- Reproduction: {d['reproduction']}\n")
md.append('## Mechanical negative evidence\n')
negative_notes={
  'composer_stop_exact_consumers':'zero means no production consumer anywhere under rust/',
  'fixed_stop_shortcut_references':'the single hit is the definition itself; there are zero call sites',
  'escape_shortcut_references':'all hits are the struct/impl/test inside the unexported u121c/shortcut.rs file; there are zero app or exported-module integration hits',
  'input_escape_event_references':'zero means no composer Escape event variant or owner handling remains',
  'main_access_projection':'zero means main.rs has no ClientAccessState/AccessSource/fileUploads/session-access projection at all',
}
for key,val in facts['negative_grep'].items():
    md.append(f'- `{key}`: count `{val["count"]}` — {negative_notes.get(key, "see static-analysis.json")}; exact grep stdout is in `static-analysis.json`.')
md.append('\n## Artifact index\n- `result.json` — machine-readable verdict, defects, matrix, binary verification\n- `static-analysis.json` — exact grep/string facts and blob hashes\n- `pass-fail-matrix.json` — matrix alone\n- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts\n- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence\n- `commands.txt` / `commands.json` — read-only commands used\n- `validate_static.py` — generator for this evidence\n')
(ART/'evidence.md').write_text('\n'.join(md))
print(json.dumps({'status':'ok','defect_count':len(defects),'artifact_dir':str(ART),'validated_at':NOW}))
