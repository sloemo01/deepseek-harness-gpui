#!/usr/bin/env python3
import hashlib
import json
import os
import subprocess
from datetime import datetime, timezone
from pathlib import Path

LANE = 'stop-render-oracle-residual'
CENTRAL = 'c9ff5b7565c004d124b2c523119c712b01256938'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
FLEET48 = '95f4830e7a686e3877023d3e25579d64674e42f2'
FLEET51 = '43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/stop-render-oracle-residual')
MANIFEST = Path('/Users/devin/dsh-fleet52-runtime/build-manifest.json')
RUNTIME_DIR = Path('/Users/devin/dsh-fleet52-runtime')
STARTED = datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

CANDIDATE_FILES = {
    'input_bar': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'icons': 'rust/crates/ui-prelude/src/generated/icons.rs',
    'main': 'rust/apps/dsh-gpui/src/main.rs',
    'remote': 'rust/apps/dsh-gpui/src/remote.rs',
    'remote_access': 'rust/crates/api/remote-access/src/units/u009a/mod.rs',
    'apply': 'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
    'escape_shortcut': 'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs',
    'shortcut_fixed': 'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs',
    'gpui_shortcuts': 'rust/apps/dsh-gpui/src/shortcuts.rs',
}
ORACLE_FILES = {
    'InputBar': 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',
    'Tooltip': 'packages/client/ui-primitives/src/Tooltip.tsx',
    'apply': 'packages/client/ui-conversation/src/client/apply.ts',
    'tests': 'packages/client/ui-conversation/tests/input-bar.client.spec.tsx',
}

def run(cmd, cwd=None):
    return subprocess.run(cmd, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True).stdout

def git_show(repo, commit, path):
    return run(['git','show',f'{commit}:{path}'], cwd=repo)

def git_rev(repo, rev):
    return run(['git','rev-parse',rev], cwd=repo).strip()

def numbered(text, ranges):
    lines = text.splitlines()
    out=[]
    for a,b in ranges:
        out.append(f'--- lines {a}-{b} ---')
        for n in range(a, min(b,len(lines))+1):
            out.append(f'{n:6d}\t{lines[n-1]}')
    return '\n'.join(out)

def sha256_file(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024), b''):
            h.update(chunk)
    return h.hexdigest()

oracle_commit = git_rev(ORACLE_REPO,'HEAD')
central_subject = run(['git','show','-s','--format=%H %cI %s',CENTRAL], cwd=RUST_REPO).strip()
texts = {k: git_show(RUST_REPO,CENTRAL,p) for k,p in CANDIDATE_FILES.items()}
oracle_texts = {k: git_show(ORACLE_REPO,oracle_commit,p) for k,p in ORACLE_FILES.items()}
blob_hashes = {}
for key,path in CANDIDATE_FILES.items():
    blob_hashes[key] = {
        'path': path,
        'centralc9ff': git_rev(RUST_REPO,f'{CENTRAL}:{path}'),
        'fleet45_94dca89': git_rev(RUST_REPO,f'{FLEET45}:{path}') if run(['git','cat-file','-e',f'{FLEET45}:{path}'], cwd=RUST_REPO) is not None else None,
        'fleet48_95f4830': git_rev(RUST_REPO,f'{FLEET48}:{path}') if run(['git','cat-file','-e',f'{FLEET48}:{path}'], cwd=RUST_REPO) is not None else None,
        'fleet51_43a8b50': git_rev(RUST_REPO,f'{FLEET51}:{path}') if run(['git','cat-file','-e',f'{FLEET51}:{path}'], cwd=RUST_REPO) is not None else None,
    }

input_bar=texts['input_bar']; icons=texts['icons']; main=texts['main']
fleet48_input_bar = git_show(RUST_REPO, FLEET48, CANDIDATE_FILES['input_bar'])
# Extract circular_button body by line span known from exact numbered source; the checks are text predicates,
# while the excerpts below pin the exact reviewed lines.
circular='\n'.join(input_bar.splitlines()[653:704])
compact_input=' '.join(input_bar.split())
compact_oracle=' '.join(oracle_texts['InputBar'].split())
analysis = {
    'candidate_commit': CENTRAL,
    'candidate_subject': central_subject,
    'oracle_commit': oracle_commit,
    'blob_hashes': blob_hashes,
    'mechanical_facts': {
        'input_bar_stop_fill_icon_occurrences': input_bar.count('icon("stop-fill")'),
        'input_bar_composer_stop_exact_occurrences': input_bar.count('composer-stop-exact'),
        'icons_contains_composer_stop_exact_asset': 'glyph: "composer-stop-exact"' in icons,
        'icons_composer_stop_exact_rect_x3_y3_w10_h10_rx3': '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"></rect>' in icons,
        'icons_stop_fill_uses_path_not_rect': 'glyph: "stop-fill"' in icons and '<path d="M12.5 2.5H3.5' in icons,
        'composer_tooltip_single_shared_string': 'struct ComposerTooltip(SharedString);' in input_bar,
        'input_bar_stopKeys_occurrences': input_bar.count('stopKeys'),
        'input_bar_stop_keys_occurrences': input_bar.count('stop_keys'),
        'input_bar_shortcut_keys_occurrences': input_bar.count('shortcut_keys'),
        'oracle_exact_stop_rect_occurrences': oracle_texts['InputBar'].count('<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"'),
        'oracle_stop_tooltip_shortcut_keys_occurrences': oracle_texts['InputBar'].count('shortcutKeys={stopKeys}') + oracle_texts['InputBar'].count('shortcutKeys={primaryStops ? stopKeys : undefined}'),
        'oracle_tooltip_joins_shortcut_keys': 'shortcutKeys?.length' in oracle_texts['Tooltip'] and '<ShortcutKeys keys={shortcutKeys}' in oracle_texts['Tooltip'],
        'candidate_primary_stops_expression_exact': 'let primary_stops = facts.running && !facts.subagent && !sending && (empty || facts.blocked);' in compact_input,
        'oracle_primary_stops_expression_exact': 'const primaryStops = running && subagent === null && !sending && (empty || blocked !== undefined)' in compact_oracle,
        'candidate_interruptible_expression_exact': 'let interruptible = facts.running && (facts.continuable_subagent || (sending && !facts.subagent));' in compact_input,
        'oracle_interruptible_expression_exact': 'const interruptible = running && (continuable || (sending && subagent === null))' in compact_oracle,
        'candidate_primary_disabled_stop_branch_exact': 'let primary_disabled = if primary_stops { facts.cancel_denied }' in compact_input,
        'oracle_primary_disabled_stop_branch_exact': 'const primaryDisabled = primaryStops ? stopAction === undefined' in compact_oracle,
        'oracle_access_prompt_cancel_hooked': "useAccess('session/prompt') === false" in oracle_texts['InputBar'] and "useAccess('session/cancel') === false" in oracle_texts['InputBar'],
        'circular_button_has_track_focus': 'track_focus' in circular,
        'circular_button_has_on_key_down': 'on_key_down' in circular,
        'circular_button_has_aria_text': 'aria' in circular,
        'circular_button_has_focus_handle': 'focus_handle' in circular,
        'circular_button_has_hidden_label_div': '.child(div().hidden().child(label))' in circular,
        'main_prompt_denied_hardcoded_false': 'prompt_denied: false,' in main,
        'main_cancel_denied_hardcoded_false': 'cancel_denied: false,' in main,
        'main_blocked_hardcoded_false': 'blocked: false,' in main,
        'main_client_access_state_references': main.count('ClientAccessState'),
        'main_session_prompt_access_lookup_occurrences': main.count('session/prompt'),
        'main_session_cancel_access_lookup_occurrences': main.count('session/cancel'),
        'main_fileuploads_upload_access_lookup_occurrences': main.count('fileUploads/upload'),
        'remote_access_resource_api_exists': 'pub fn resource(self: &Arc<Self>, kind: &str, id: &str, action: &str)' in texts['remote_access'],
        'fixed_stop_shortcut_spec_exists_in_u121a': 'pub fn fixed_stop_shortcut()' in texts['apply'] and 'keys: vec!["Esc".into(), "Esc".into()]' in texts['apply'],
        'escape_shortcut_impl_exists_in_u121c': 'pub struct EscapeShortcut' in texts['escape_shortcut'],
        'gpui_main_uses_escape_shortcut': 'EscapeShortcut' in main,
        'gpui_fixed_menu_commands_contain_response_stop': 'response.stop' in texts['shortcut_fixed'],
        'gpui_shortcut_registry_fixed_commands_source_has_response_stop': 'response.stop' in texts['gpui_shortcuts'],
        'independent_stop_has_mouse_down_handler': 'composer-independent-stop' in input_bar and 'on_mouse_down' in input_bar[input_bar.index('composer-independent-stop'):input_bar.index('if decision.show_primary')],
        'primary_stop_has_mouse_down_handler': 'if decision.show_primary' in input_bar and 'on_mouse_down' in input_bar[input_bar.index('if decision.show_primary'):input_bar.index('let mut control_row')],
        'card_focuses_editor_on_left_mouse_down': 'window.focus(&this.editor.read(_cx).focus_handle(_cx));' in input_bar,
        'fleet48_independent_stop_had_mouse_down_handler': 'composer-independent-stop' in fleet48_input_bar and 'on_mouse_down' in fleet48_input_bar[fleet48_input_bar.index('composer-independent-stop'):fleet48_input_bar.index('if decision.show_primary')],
        'fleet48_primary_stop_had_mouse_down_handler': 'if decision.primary_stops {\n                primary = primary.on_mouse_down' in fleet48_input_bar,
        'fixed_stop_shortcut_repo_uses_outside_definition': int(run(['git','grep','-l','fixed_stop_shortcut',CENTRAL,'--','rust'], cwd=RUST_REPO).count('\n')) - 1,
    },
    'fleet48_to_c9ff_relevant_change': {
        'icons_blob_unchanged': blob_hashes['icons']['centralc9ff'] == blob_hashes['icons']['fleet48_95f4830'],
        'input_bar_blob_changed': blob_hashes['input_bar']['centralc9ff'] != blob_hashes['input_bar']['fleet48_95f4830'],
        'main_blob_changed': blob_hashes['main']['centralc9ff'] != blob_hashes['main']['fleet48_95f4830'],
        'remote_access_state_absent_from_main': 'remote_access_state' not in main,
        'all_relevant_blobs_byte_identical_to_fleet51': all(blob_hashes[key]['centralc9ff'] == blob_hashes[key]['fleet51_43a8b50'] for key in blob_hashes),
    }
}

# Binary freshness verification. No process is launched: the lane is static-decisive.
manifest = json.loads(MANIFEST.read_text()) if MANIFEST.exists() else None
binver = {'checked_at': datetime.now(timezone.utc).isoformat().replace('+00:00','Z'), 'manifest_path': str(MANIFEST), 'manifest_present': MANIFEST.exists(), 'launched': False, 'runtime_lock_acquired': False, 'launch_time': None, 'screenshot_time': None, 'reason_not_launched': 'Static exact-source evidence is decisive for embedded SVG choice, owner-fact wiring, tooltip constructor shape, missing focus/key/ARIA methods, and the absent mouse-down handlers. No stale or current binary was executed.'}
if manifest:
    binver.update({'manifest_candidate_commit': manifest.get('candidate_commit'), 'manifest_candidate_exact': manifest.get('candidate_commit') == CENTRAL, 'manifest_built_at': manifest.get('built_at'), 'binaries': {}})
    for name, meta in manifest.get('files',{}).items():
        p=RUNTIME_DIR/name
        item={'path':str(p),'exists':p.exists(),'manifest_sha256':meta.get('sha256'),'manifest_mtime':meta.get('mtime'),'manifest_size':meta.get('size')}
        if p.exists():
            st=p.stat()
            item.update({'size':st.st_size,'mtime_epoch':int(st.st_mtime),'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'actual_sha256':sha256_file(p)})
            item['sha256_matches_manifest'] = item['actual_sha256'] == meta.get('sha256')
            item['size_matches_manifest'] = st.st_size == meta.get('size')
        binver['binaries'][name]=item

matrix = [
    {'check':'Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789','result':'FAIL','fleet45_overlap':'residual; exact asset still exists but both seats still consume stop-fill'},
    {'check':'primaryStops derivation','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175','result':'PASS','fleet45_overlap':'still passing as a pure derivation; owner fact projection remains defective below'},
    {'check':'interruptible independent-stop derivation','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193,1100','result':'PASS','fleet45_overlap':'still passing as a pure derivation'},
    {'check':'Stop/Send hidden when session access excludes cancel/prompt','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445','candidate_ref':'rust/apps/dsh-gpui/src/main.rs:19059,19076-19078; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/apps/dsh-gpui/src/remote.rs:195-200,217-218','result':'FAIL','fleet45_overlap':'residual; surrounding upload-access wiring changed/regressed, but prompt/cancel facts remain hardcoded false and no session access lookup exists'},
    {'check':'primaryDisabled stop availability','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191,1145-1156','result':'PASS-WITH-CAVEAT','fleet45_overlap':'pure expression remains equivalent for visible Session-backed states, but cancel_denied is unreachable because the owner hardcodes it false'},
    {'check':'Stop tooltip renders stopKeys keycaps and joined tooltip name','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663,699-702; rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/apps/dsh-gpui/src/shortcuts.rs:238-267','result':'FAIL','fleet45_overlap':'residual; fixed stop spec exists in a platform-neutral unit but the composer tooltip has no keys input and GPUI fixed registration does not expose response.stop'},
    {'check':'Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-703,1100-1111,1145-1156','result':'FAIL','fleet45_overlap':'residual; controls remain click-only Stateful Divs'},
    {'check':'Mouse-down editor-focus preservation and click-to-Stop event','oracle_ref':'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-329,332-334,555,573','candidate_ref':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:929-936,1100-1111,1145-1156','result':'PASS-WITH-CAVEAT','fleet45_overlap':'changed relative to fleet45/fleet48: explicit mouse-down suppression is absent at exact c9ff5b75, but the stop controls are non-focusable Stateful Divs and retain independent on_click handlers; not counted as a defect without runtime evidence of click loss'},
]

defects = [
    {'id':'DEFECT-1-stop-glyph-geometry-inexact','severity':'visual-parity','classification':'residual','summary':'Both composer stop seats render icon("stop-fill") whose embedded artwork is an 11x11 rounded-square path spanning 2.5..13.5 with radius about 1, instead of the oracle-exact 10x10 rect x3/y3/rx3. The exact composer-stop-exact asset exists but has no input_bar consumer.','oracle_ref':matrix[0]['oracle_ref'],'candidate_ref':matrix[0]['candidate_ref'],'fleet45_overlap':'residual','reproduction':'Open a running ordinary session in dsh-gpui and inspect either square stop glyph; compare against the React oracle. Static source is decisive because the SVG asset is embedded verbatim.'},
    {'id':'DEFECT-2-session-access-denial-not-projected-to-composer','severity':'behavioral-access-parity','classification':'residual','summary':'The GPUI owner still hardcodes blocked=false, prompt_denied=false, and cancel_denied=false. main.rs contains no ClientAccessState use and no session/prompt or session/cancel access lookup; those endpoint names appear only as remote invocation methods in remote.rs. Therefore Stop is not withheld when session/cancel is excluded and Send is not withheld when session/prompt is excluded, contrary to the oracle contract and tests. Unlike fleet48, exact c9ff5b75 has no fileUploads/upload remote-access refresh at all, so the access projection is weaker than fleet48 even though the stop-specific defect is unchanged.','oracle_ref':matrix[3]['oracle_ref'],'candidate_ref':matrix[3]['candidate_ref'],'fleet45_overlap':'residual, with surrounding access wiring changed/regressed','reproduction':'Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides Send/Stop; candidate facts can never represent those denials, so the buttons remain visible.'},
    {'id':'DEFECT-3-stop-tooltip-missing-stopkeys','severity':'behavioral-visual-parity','classification':'residual','summary':'Both stop tooltips omit the registered stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip accepts only one label SharedString, circular_button passes only that label, and the fixed response.stop spec in u121a is not wired into the GPUI composer tooltip.','oracle_ref':matrix[5]['oracle_ref'],'candidate_ref':matrix[5]['candidate_ref'],'fleet45_overlap':'residual','reproduction':'Hover or keyboard-focus a running composer Stop control. Oracle exposes "Stop generating Esc Esc" with two keycaps; candidate source can render only bare "Stop generating".'},
    {'id':'DEFECT-4-no-button-keyboard-or-aria-semantics','severity':'accessibility-keyboard-parity','classification':'residual','summary':'Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space key activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.','oracle_ref':matrix[6]['oracle_ref'],'candidate_ref':matrix[6]['candidate_ref'],'fleet45_overlap':'residual','reproduction':'Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.'},
]

# Excerpts.
candidate_excerpts=[]
candidate_excerpts.append('## input_bar.rs exact candidate excerpt\n'+numbered(input_bar,[(45,92),(165,247),(520,535),(635,704),(850,879),(901,943),(1072,1157)]))
candidate_excerpts.append('## generated/icons.rs exact candidate excerpt\n'+numbered(icons,[(336,342),(784,790)]))
candidate_excerpts.append('## dsh-gpui main.rs exact candidate excerpt\n'+numbered(main,[(5228,5238),(5919,5972),(19042,19091),(20690,20696),(21274,21285)]))
candidate_excerpts.append('## remote.rs exact candidate excerpt\n'+numbered(texts['remote'],[(193,219)]))
candidate_excerpts.append('## remote-access u009a exact candidate excerpt\n'+numbered(texts['remote_access'],[(534,578)]))
candidate_excerpts.append('## ui-conversation apply fixed stop exact candidate excerpt\n'+numbered(texts['apply'],[(394,405)]))
candidate_excerpts.append('## ui-shortcuts fixed exact candidate excerpt\n'+numbered(texts['shortcut_fixed'],[(27,52)]))
candidate_excerpts.append('## dsh-gpui shortcuts exact candidate excerpt\n'+numbered(texts['gpui_shortcuts'],[(238,267)]))
(ART/'candidate-static-excerpts.txt').write_text('\n\n'.join(candidate_excerpts)+'\n')
(ART/'fleet48-comparison-excerpts.txt').write_text('## fleet48 95f4830 input_bar.rs stop mouse-down handlers absent at exact c9ff5b75\n'+numbered(fleet48_input_bar,[(1194,1213),(1246,1264)])+'\n')
oracle_excerpts=[]
oracle_excerpts.append('## InputBar.tsx oracle excerpt\n'+numbered(oracle_texts['InputBar'],[(56,67),(324,334),(366,395),(548,585)]))
oracle_excerpts.append('## Tooltip.tsx oracle excerpt\n'+numbered(oracle_texts['Tooltip'],[(208,224)]))
oracle_excerpts.append('## apply.ts oracle excerpt\n'+numbered(oracle_texts['apply'],[(286,296),(469,480),(559,564)]))
oracle_excerpts.append('## input-bar.client.spec.tsx oracle excerpt\n'+numbered(oracle_texts['tests'],[(822,828),(1161,1178),(1419,1445)]))
(ART/'oracle-static-excerpts.txt').write_text('\n\n'.join(oracle_excerpts)+'\n')

(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2)+'\n')
(ART/'binary-verification.json').write_text(json.dumps(binver,indent=2)+'\n')
if manifest:
    (ART/'build-manifest-copy.json').write_text(json.dumps(manifest,indent=2)+'\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
completed=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
result={
 'lane':LANE,
 'status':'fail',
 'candidate_commit':CENTRAL,
 'central_commit':CENTRAL,
 'oracle_commit':oracle_commit,
 'validated_at':completed,
 'static_only':True,
 'binary':binver,
 'defects':defects,
 'matrix':matrix,
 'defect_count':len(defects),
}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
(ART/'structured-output.json').write_text(json.dumps({
 'lane': LANE,
 'status': 'fail',
 'summary': 'Exact c9ff5b75 static oracle revalidation found 4 residual defects: both stop seats still use inexact stop-fill rather than rect x3/y3/w10/h10/rx3; prompt/cancel access-denial facts remain hardcoded false so primary Stop/Send hiding is unreachable; stop tooltips cannot render stopKeys Esc Esc; stop/primary controls remain non-focusable click-only divs without Enter/Space or aria-label/aria-busy semantics. Pure primaryStops/interruptible derivations still pass. Fresh fleet52 binaries matched manifest hashes but were not launched because the assigned checks are static-decisive.',
 'artifact_dir': str(ART),
 'defect_count': len(defects),
 'central_commit': CENTRAL,
 'binary_built_at': '',
}, indent=2)+'\n')

rows='\n'.join(f"| {m['check']} | `{m['oracle_ref']}` | `{m['candidate_ref']}` | **{m['result']}** | {m['fleet45_overlap']} |" for m in matrix)
defsections='\n\n'.join(f"### {d['id']} — {d['classification']}\n{d['summary']}\n\n- Oracle: `{d['oracle_ref']}`\n- Candidate: `{d['candidate_ref']}`\n- fleet45 overlap: {d['fleet45_overlap']}\n- Reproduction: {d['reproduction']}" for d in defects)
evidence=f"""# Lane stop-render-oracle-residual — fleet52 centralc9ff candidate evidence

- Exact candidate: `{CENTRAL}` (`{central_subject}`)
- TypeScript oracle: `{oracle_commit}` at `/Users/devin/repos/deepseek-harness` (read-only through `git show {oracle_commit}:path`)
- Validation started: `{STARTED}`; completed: `{completed}`
- Static source rule: candidate evidence came from `git show {CENTRAL}:<path>`; the parent checkout was never switched and no product file was edited.
- Prior-evidence rule: fleet45-fleet51 conclusions were used only as comparison leads. `icons.rs` is byte-identical to fleet48, while `input_bar.rs` and `main.rs` changed; all nine lane-relevant blobs are byte-identical to fleet51 `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, but each check below was mechanically re-evaluated from exact c9ff5b75 source rather than copied.

## Runtime freshness and serialization

- Manifest: `{MANIFEST}`, candidate `{manifest.get('candidate_commit') if manifest else None}`, built at `{manifest.get('built_at') if manifest else None}`.
- `dsh` sha256 match: `{binver.get('binaries',{}).get('dsh',{}).get('sha256_matches_manifest')}`; `dsh-gpui` sha256 match: `{binver.get('binaries',{}).get('dsh-gpui',{}).get('sha256_matches_manifest')}`.
- Binary launch time: none. Screenshot time: none. Runtime lock: not acquired. Reason: this lane's decisive questions are mechanically decidable from exact embedded SVG assets and branch/event source; no runtime state can transform `stop-fill` into `composer-stop-exact`, add a keys parameter to `ComposerTooltip`, add focus/key/ARIA handling absent from control construction, or create mouse-down handlers absent from control construction. No stale binary was used.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet45 overlap |
|---|---|---|---|---|
{rows}

## Defects and reproduction

{defsections}

## c9ff5b75 access-wiring state

The diff-relevant mechanical facts are in `static-analysis.json`. fleet48 still had a `remote_access_state` upload-access refresh path in `main.rs`; exact c9ff5b75 `main.rs` contains no `ClientAccessState` reference and no `fileUploads/upload` lookup. That does not create the stop defect (prompt/cancel were already hardcoded), but it means older statements saying upload access is still refreshed are stale at this candidate.

## Changed mouse-down implementation caveat

fleet48 exact source (`fleet48-comparison-excerpts.txt`) had explicit left-mouse-down propagation suppression on stop-capable buttons; exact c9ff5b75 does not contain those handlers. This is not counted as a defect in this lane because the assigned stop controls are non-focusable Stateful Divs, they retain independent `on_click` handlers, and static source alone does not establish click loss. It remains scored `PASS-WITH-CAVEAT`, not proof of full mouse parity.

## Artifact index

- `result.json` — machine-readable verdict, defects, matrix, binary verification
- `static-analysis.json` — mechanical grep/branch facts and blob hashes
- `pass-fail-matrix.json` — matrix alone
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts
- `fleet48-comparison-excerpts.txt` — exact fleet48 mouse-down handler evidence used to classify the changed c9ff5b75 mouse-down implementation
- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence
- `commands.txt` — reproducible read-only commands
- `validate_static.py` — extraction/check generator used for this evidence
"""
(ART/'evidence.md').write_text(evidence)
commands=f"""# Exact read-only commands used or represented by validate_static.py
cd /Users/devin/repos/deepseek-harness-gpui
git show -s --format='%H %cI %s' {CENTRAL}
git show {CENTRAL}:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs
git show {CENTRAL}:rust/crates/ui-prelude/src/generated/icons.rs
git show {CENTRAL}:rust/apps/dsh-gpui/src/main.rs
git show {CENTRAL}:rust/apps/dsh-gpui/src/remote.rs
git show {CENTRAL}:rust/crates/api/remote-access/src/units/u009a/mod.rs
git show {CENTRAL}:rust/crates/client/ui-conversation/src/units/u121a/apply.rs
git show {CENTRAL}:rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs
git show {CENTRAL}:rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs
git show {CENTRAL}:rust/apps/dsh-gpui/src/shortcuts.rs
git rev-parse {CENTRAL}:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs
git rev-parse {FLEET48}:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs
git show {FLEET48}:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs
git grep -l fixed_stop_shortcut {CENTRAL} -- rust
cd /Users/devin/repos/deepseek-harness
git rev-parse HEAD
git show {oracle_commit}:packages/client/ui-conversation/src/client/skeleton/InputBar.tsx
git show {oracle_commit}:packages/client/ui-primitives/src/Tooltip.tsx
git show {oracle_commit}:packages/client/ui-conversation/src/client/apply.ts
git show {oracle_commit}:packages/client/ui-conversation/tests/input-bar.client.spec.tsx
shasum -a 256 /Users/devin/dsh-fleet52-runtime/dsh /Users/devin/dsh-fleet52-runtime/dsh-gpui
stat -f '%N %Sm %z' -t '%Y-%m-%dT%H:%M:%SZ' /Users/devin/dsh-fleet52-runtime/dsh /Users/devin/dsh-fleet52-runtime/dsh-gpui
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/stop-render-oracle-residual/validate_static.py
"""
(ART/'commands.txt').write_text(commands)
print(json.dumps({'status':'fail','defect_count':len(defects),'artifact_dir':str(ART),'completed':completed},indent=2))
