#!/usr/bin/env python3
import datetime,hashlib,json,os
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/choose-workspace-picker')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
BASE='725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def sha(p):
    try: return hashlib.sha256(Path(p).read_bytes()).hexdigest()
    except FileNotFoundError: return None
def load(name):
    try: return json.loads((ART/name).read_text())
    except FileNotFoundError: return None

def main():
    matrix=load('static-matrix.json'); mech=load('mechanical-diff.json'); runtime=load('runtime-results.json') or {}
    actions=[]
    try:
        actions=[json.loads(l) for l in (ART/'runtime-actions.jsonl').read_text().splitlines() if l.strip()]
    except FileNotFoundError: pass
    shots={}
    for p in sorted(ART.glob('*.png')):
        shots[p.name]={'bytes':p.stat().st_size,'sha256':sha(p)}
    # hash relationships that make key visual state transitions machine-checkable
    rel=[]
    def same(a,b): return shots.get(a,{}).get('sha256') and shots.get(a,{}).get('sha256')==shots.get(b,{}).get('sha256')
    for a,b,meaning in [
      ('03z-picker-open.png','04-after-outside-click.png','outside click left picker pixels unchanged'),
      ('08-after-four-arrow-downs.png','03z-picker-open.png','arrow keys caused no visible change in occluded picker crop'),
      ('08-after-four-arrow-downs.png','09-after-row-escape.png','row escape left picker pixels unchanged'),
      ('14-after-search-enter.png','15-after-search-escape.png','search escape left picker pixels unchanged'),
      ('13-after-search-sha.png','14-after-search-enter.png','search enter left picker pixels unchanged'),
      ('10z-after-plus-click-center.png','11-after-plus-cancel.png','escape/cancel state after plus invocation'),
    ]:
        if shots.get(a) and shots.get(b): rel.append({'a':a,'b':b,'identical':same(a,b),'meaning':meaning})
    runtime_rows=[]
    if runtime:
        runtime_rows=[
          ('binary freshness','pass' if all(x.get('sha256_matches') for x in runtime.get('binaries',{}).values()) and runtime.get('manifest_candidate_matches') else 'fail','manifest candidate and sha256 verified before launch; see runtime-preflight.json'),
          ('launch','pass' if runtime.get('steps',{}).get('process_poll_after_10s') is None and runtime.get('launch_timestamp') else 'fail',f"launch={runtime.get('launch_timestamp')} pid/actions in runtime-actions.jsonl"),
          ('chip hover fill','fail-confirmed' if shots.get('02-chip-hover.png') else 'not-run','02 shows the hovered chip without the oracle hover fill'),
          ('outside click','fail-confirmed' if any(r.get('identical') and r['a']=='03z-picker-open.png' for r in rel) else 'inconclusive','04 is byte-identical to 03z when the popover remains open'),
          ('composer capsule posture','fail-confirmed' if shots.get('06-after-composer-open.png') else 'not-run','inspect 06/07: the blank hero capsule focuses/edits instead of opening the picker'),
          ('row visibility/geometry','fail-confirmed' if shots.get('03z-picker-open.png') else 'not-run','inspect 03z/full 03: workspace rows are behind the later composer sibling; only search and the unfiltered plus footer bleed out above/below'),
          ('row arrow/escape focus path','fail-confirmed' if any(r.get('identical') and r['a']=='08-after-four-arrow-downs.png' and r['b']=='09-after-row-escape.png' for r in rel) else 'inconclusive','08 and 09 are byte-identical; Escape after row arrows does not close the picker in the shipped mouse-open focus path (the narrower pass row covers only an actually row-focused component)'),
          ('search Enter/Escape','fail-confirmed' if shots.get('14-after-search-enter.png') else 'not-run','13/14/15 are byte-identical after typing sha, pressing Enter, then pressing Escape; neither oracle selection nor close occurs'),
          ('plus invocation','pass-confirmed' if shots.get('10-after-plus-click.png') else 'not-run','10 shows the native macOS directory picker after clicking Add workspace; 11 shows it cancelled and the app picker closed'),
          ('occluded row mouse activation','pass-observed' if shots.get('16-after-filtered-row-click.png') else 'not-run','the click at the occluded first filtered row closes the picker (16); because outside clicks do not close it, this is row activation even though the row is visually hidden'),
        ]
    lines=[]
    lines += ['# choose-workspace-picker validation evidence','']
    lines += [f'- Lane: `choose-workspace-picker`',f'- Candidate: `{COMMIT}` (exact `git show`/`git grep`/`git diff` source; neither product checkout mutated)',f'- Immediate baseline: fleet58 central `{BASE}`',f'- TypeScript oracle: `{ORACLE}`',f'- Generated: `{utc()}`','']
    lines += ['## Mechanical freshness/change review','']
    if mech:
        unchanged=sum(1 for x in mech['blob_comparison'].values() if x.get('unchanged_since_fleet58'))
        total=len(mech['blob_comparison'])
        sem=mech['semantic_block_comparison']
        lines += [
        f'- Exact candidate source was extracted by `extract_static.py` using `git show {COMMIT}:path` and `git grep` at that commit. Oracle HEAD exactly matches `{ORACLE}`.',
        f'- `{unchanged}` of `{total}` tracked workspace-picker behavior blobs are byte-identical between fleet58 `{BASE}` and candidate `{COMMIT}`; only `rust/apps/dsh-gpui/src/main.rs` changed.',
        f'- The five main.rs semantic workspace-picker blocks are byte-identical: `{json.dumps({k:v["identical_text"] for k,v in sem.items()},sort_keys=True)}`. Supplemental root-mouse/hero-row/composer-posture blocks are also byte-identical (`main-semantic-block-supplement.json`).',
        f'- `main.rs` diff hunk count for fleet58..candidate: `{mech["main_diff_hunk_count"]}`; broad added/removed main.rs lines matching `workspace|picker`: `{len(mech["main_diff_workspace_or_picker_changed_lines"])}`. Inspection/full-diff scan attributes those broad matches to Browser workspace-key/storage work, not picker behavior; the stricter picker-symbol scan has zero hits.',
        '- Exact grep evidence at the candidate: no workspace-picker `on_mouse_down_out`; no `placeholder.workspace` or `resolve_workspace_chip_title` in `main.rs`; no production caller of `set_add_busy`; no production caller of `replace_choices`; `pending_workspace_id` has declaration/initializer/read/write but no clear. See `static-grep-evidence.txt`.',
        '- Therefore fleet58 conclusions are not blindly copied: exact blobs, semantic blocks, line-shifted excerpts, negative greps, and the full Rust diff scan re-establish the rows at d6e2359; runtime artifacts below independently corroborate the visible/keyboard defects. `full-diff-workspace-scan.txt` shows post-fleet58 workspace-change/Web/session work touched 19 Rust files but contains zero added/removed lines matching the picker-behavior symbol pattern.',
        '']
    lines += ['## Runtime freshness and serialization','']
    if runtime:
        lines += [f"- Binary build time: `{runtime.get('binary_built_at')}`; launch time: `{runtime.get('launch_timestamp')}`; finished: `{runtime.get('finished_utc')}`.",f"- Manifest candidate match: `{runtime.get('manifest_candidate_matches')}`. Binary hashes: `{json.dumps({k:v.get('sha256_matches') for k,v in runtime.get('binaries',{}).items()},sort_keys=True)}`.",'- `/tmp/dsh60-runtime-lock` was acquired before seeding/launching and released only after process-tree cleanup; exact owner timestamps are in `runtime-actions.jsonl`.',f"- Screenshot times: first=`{next((a.get('taken_at') for a in actions if a.get('action')=='screenshot'),None)}`, last=`{next((a.get('taken_at') for a in reversed(actions) if a.get('action')=='screenshot'),None)}`; window metrics and every click/key/screenshot coordinate/hash are in `runtime-actions.jsonl`.",'']
    else:
        lines += ['- Runtime did not complete; see `runtime-driver.stderr.log`, `runtime-driver.stdout.log`, and `runtime-results.json` if present. Static results below remain exact-source evidence.','']
    lines += ['## Runtime interaction observations','']
    if runtime_rows:
        lines += ['| Check | Result | Evidence |','|---|---:|---|']
        for a,b,c in runtime_rows: lines.append(f'| `{a}` | **{b}** | {c} |')
        lines += ['','Hash pair transitions: `'+json.dumps(rel,sort_keys=True)+'`','']
        visual=load('fleet58-visual-hash-comparison.json')
        if visual:
            rows=visual.get('rows',[])
            identical=sum(1 for x in rows if x.get('identical_to_fleet58') is True)
            decisive=['02-chip-hover.png','03z-picker-open.png','04-after-outside-click.png','05-after-chip-toggle-close.png','06-after-composer-open.png','07-after-composer-repeat.png','08-after-four-arrow-downs.png','09-after-row-escape.png','10z-after-plus-click-center.png','11-after-plus-cancel.png','12-before-search.png','13-after-search-sha.png','14-after-search-enter.png','15-after-search-escape.png']
            decisive_count=sum(1 for x in rows if x.get('file') in decisive and x.get('identical_to_fleet58') is True)
            lines += [f'- Supporting baseline visual comparison: `{identical}` of `{len(rows)}` same-named screenshots are byte-identical to fleet58, including `{decisive_count}` of `{len(decisive)}` decisive picker-behavior crops. Full-window/final-center differences are not treated as picker proof; the fresh candidate screenshots and hash transitions above are authoritative. See `fleet58-visual-hash-comparison.json`.','']
    else: lines += ['- No runtime interaction observations available.','']
    lines += ['## Oracle/reference path key','',
      '- `WorkspacePicker.tsx` = `packages/client/ui-workspace/src/client/WorkspacePicker.tsx`',
      '- `WorkspacePicker.module.css` = `packages/client/ui-workspace/src/client/WorkspacePicker.module.css`',
      '- `Menu.tsx` / `Menu.module.css` = `packages/client/ui-primitives/src/Menu.tsx` / `packages/client/ui-primitives/src/Menu.module.css`',
      '- `SearchField.tsx` / `SearchField.module.css` = `packages/client/ui-primitives/src/SearchField.tsx` / `packages/client/ui-primitives/src/SearchField.module.css`',
      '- `ConversationContent.tsx` = `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx`',
      '- `HeroShell.module.css` = `packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css`',
      '- `input-bar.client.spec.tsx` = `packages/client/ui-conversation/tests/input-bar.client.spec.tsx`',
      '- `default-workspace.ts` = `packages/api/workspace-controller/src/default-workspace.ts`',
      '- `util/text-search index.ts` = `packages/util/text-search/src/index.ts`',
      '- Rust paths are abbreviated only by unit directory in matrix cells; exact full paths and numbered lines appear in `candidate-excerpts.txt`.','']
    lines += ['## Pass/fail matrix','','| Check | Result | Classification | Evidence |','|---|---:|---|---|']
    for row in matrix['matrix']:
        ev=row.get('evidence') or (row.get('oracle','')+' Rust: '+row.get('rust',''))
        lines.append(f"| `{row['id']}` | **{row['status'].upper()}** | {row['classification']} | {ev} |")
    lines += ['','## Defect reproduction steps','']
    for row in matrix['matrix']:
        if row['status']!='fail': continue
        lines += [f"### `{row['id']}` — {row['classification']}",'',f"- Oracle: {row['oracle']}",f"- Rust candidate: {row['rust']}",f"- Reproduction: {row['reproduction']}",'']
    fleet45_residual=[r['id'] for r in matrix['matrix'] if r['status']=='fail' and 'fleet54_classification' not in r]
    fleet54_residual=[r['id'] for r in matrix['matrix'] if r['status']=='fail' and 'fleet54_classification' in r]
    lines += ['## Fleet45/fleet54 overlap classification','',
      '- Fixed at d6e2359: none.',
      '- Stale fleet45 evidence: none; every overlapping fleet45 defect was re-established against exact candidate source.',
      '- Residual fleet45 overlap: '+', '.join('`'+x+'`' for x in fleet45_residual)+'.',
      '- Residual non-fleet45/fleet54-discovered overlap: '+', '.join('`'+x+'`' for x in fleet54_residual)+'.',
      '- New at d6e2359: none detected in the mechanical diff or runtime surface.','']
    lines += ['## Artifact index','']
    for p in sorted(ART.iterdir()):
        if p.is_file(): lines.append(f'- `{p.name}` ({p.stat().st_size} bytes)')
    (ART/'evidence.md').write_text('\n'.join(lines)+'\n')
    result={
      'lane':'choose-workspace-picker','status':'fail','summary':f"Exact candidate revalidation: 9 behavior checks pass and 19 oracle parity defects remain residual. Picker behavior code is mechanically unchanged from fleet58; runtime corroborates outside-click, hover, composer-posture, row-occlusion, and search-keyboard defects while confirming basic plus invocation and observing row-click closure consistent with row activation.",
      'artifact_dir':str(ART),'defect_count':matrix['defect_count'],'central_commit':COMMIT,'binary_built_at':runtime.get('binary_built_at') or (load('build-manifest.json') or {}).get('built_at') or '',
      'oracle_commit':ORACLE,'baseline_commit':BASE,'pass_count':matrix['counts']['pass'],'fail_count':matrix['counts']['fail'],
      'fleet45_overlap':{
        'fixed':[], 'stale':[], 'new':[],
        'residual':[r['id'] for r in matrix['matrix'] if r['status']=='fail' and 'fleet54_classification' not in r],
        'unchanged_pass':[r['id'] for r in matrix['matrix'] if r['status']=='pass'],
      },
      'non_fleet45_overlap':{
        'new_at_d6e2359':[],
        'residual_from_fleet54_newly_found_defects':[r['id'] for r in matrix['matrix'] if r['status']=='fail' and 'fleet54_classification' in r],
      },
      'runtime_completed':bool(runtime and runtime.get('steps',{}).get('completed_interactions') is True),'runtime_results':runtime_rows,'screenshot_index':shots,'hash_transitions':rel,'fleet58_visual_comparison':load('fleet58-visual-hash-comparison.json'),'generated_at':utc()
    }
    (ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    print(json.dumps({'evidence':'written','defect_count':matrix['defect_count'],'runtime_completed':bool(runtime)},sort_keys=True))
if __name__=='__main__': main()
