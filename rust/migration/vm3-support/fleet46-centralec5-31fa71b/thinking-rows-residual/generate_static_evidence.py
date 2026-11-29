#!/usr/bin/env python3
"""Generate exact-commit static oracle comparison evidence for fleet46 lane thinking-rows-residual."""
import hashlib, json, os, pathlib, re, subprocess
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/thinking-rows-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
CANDIDATE = '31fa71b4669701467269b310d760e99e69779a77'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
ORACLE_COMMIT = subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'], text=True).strip()
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet46-runtime/build-manifest.json')
BINARIES = {'dsh-gpui': pathlib.Path('/Users/devin/dsh-fleet46-runtime/dsh-gpui'), 'dsh': pathlib.Path('/Users/devin/dsh-fleet46-runtime/dsh')}

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def gitshow(commit, path, binary=False):
    data = subprocess.check_output(['git','-C',RUST,'show',f'{commit}:{path}'])
    return data if binary else data.decode('utf-8')
def lines(text): return text.splitlines()
def numbered_excerpt(text, start, end):
    ls = lines(text)
    return '\n'.join(f'{i:6d}\t{ls[i-1]}' for i in range(start, min(end, len(ls))+1))
def line_hits(text, needle, limit=30):
    return [i for i,l in enumerate(text.splitlines(),1) if needle in l][:limit]
def sha(data): return hashlib.sha256(data).hexdigest()

OUT.mkdir(parents=True, exist_ok=True)
generated = utc()

# Binary freshness evidence. This does not launch anything and does not copy bytes.
manifest = json.loads(MANIFEST.read_text())
binary_rows = {}
for name,path in BINARIES.items():
    data = path.read_bytes()
    st = path.stat()
    exp = manifest['binaries'][name]
    binary_rows[name] = {
        'path': str(path), 'sha256': sha(data), 'expected_sha256': exp['sha256'],
        'size_bytes': len(data), 'expected_size_bytes': exp['size'],
        'mtime_utc': datetime.fromtimestamp(st.st_mtime, timezone.utc).isoformat().replace('+00:00','Z'),
        'manifest_mtime': exp.get('mtime'),
        'verified': sha(data) == exp['sha256'] and len(data) == exp['size'],
    }
binary_verification = {
    'checked_at': generated,
    'manifest': str(MANIFEST),
    'manifest_built_at': manifest.get('built_at'),
    'manifest_candidate_commit': manifest.get('candidate_commit'),
    'expected_candidate_commit': CANDIDATE,
    'candidate_commit_matches': manifest.get('candidate_commit') == CANDIDATE,
    'central_commit_label': manifest.get('central_commit'),
    'binaries': binary_rows,
}
(OUT/'binary-verification.json').write_text(json.dumps(binary_verification, indent=2, sort_keys=True)+'\n')

# Exact source hashes and fleet45 comparison.
paths = [
 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs',
 'rust/crates/client/ui-chat/src/units/u126a/running.rs',
 'rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',
 'rust/crates/client/ui-primitives/src/units/u131b/controls.rs',
 'rust/crates/client/ui-core/src/chat/format.rs',
 'rust/apps/dsh-gpui/src/main.rs',
 'rust/crates/client/ui-chat/src/leptos.rs',
 'rust/crates/client/ui-chat/src/lib.rs',
 'rust/crates/client/ui-chat/src/browser_detail.rs',
]
hash_comparison = {'fleet45_commit': FLEET45, 'candidate_commit': CANDIDATE, 'files': {}}
for p in paths:
    try:
        old = gitshow(FLEET45,p,True)
    except subprocess.CalledProcessError:
        old = None
    try:
        new = gitshow(CANDIDATE,p,True)
    except subprocess.CalledProcessError:
        new = None
    hash_comparison['files'][p] = {
        'fleet45_present': old is not None, 'candidate_present': new is not None,
        'fleet45_sha256': sha(old) if old is not None else None,
        'candidate_sha256': sha(new) if new is not None else None,
        'fleet45_bytes': len(old) if old is not None else 0,
        'candidate_bytes': len(new) if new is not None else 0,
        'byte_identical': old == new if old is not None and new is not None else False,
    }
main_old = gitshow(FLEET45,'rust/apps/dsh-gpui/src/main.rs')
main_new = gitshow(CANDIDATE,'rust/apps/dsh-gpui/src/main.rs')
seg_start = 'let latest_completed_turn_start = turn_statuses'
seg_end = 'process_interaction = Some(ProcessRowInteraction { open, toggle });'
def segment(src):
    a = src.index(seg_start); b = src.index(seg_end, a) + len(seg_end)
    return src[a:b]
so, sn = segment(main_old), segment(main_new)
hash_comparison['main_transcript_state_pipeline_segment'] = {
    'start_token': seg_start, 'end_token': seg_end,
    'fleet45_sha256': sha(so.encode()), 'candidate_sha256': sha(sn.encode()),
    'byte_identical': so == sn, 'bytes': len(sn.encode()),
    'interpretation': 'the process filtering, nested open-state, presentation-policy-free, and running-row injection segment is byte-identical despite line shifts from unrelated additive main.rs changes',
}
(OUT/'relevant-source-hash-comparison.json').write_text(json.dumps(hash_comparison, indent=2, sort_keys=True)+'\n')

# Diff restricted to relevant UI crates.
diff = subprocess.check_output(['git','-C',RUST,'diff','--unified=20',FLEET45,CANDIDATE,'--','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-chat','rust/crates/client/ui-primitives','rust/crates/client/ui-core'], text=True)
(OUT/'fleet45-to-candidate-relevant.diff').write_text(diff)
interesting = []
for line in diff.splitlines():
    if line.startswith('@@') or any(tok in line for tok in ['transcriptView','collapseTiming','foldedReplies','process_open_rows','RunningStatus','Row::Reasoning','disclosureReset','Utc::now','running.rs','transcript.rs','reasoning.rs','controls.rs','turn_process_view.rs']):
        interesting.append(line)
(OUT/'fleet45-to-candidate-relevant-token-scan.txt').write_text('\n'.join(interesting)+'\n')

# Exact candidate excerpts.
transcript = gitshow(CANDIDATE,paths[0])
reasoning = gitshow(CANDIDATE,paths[1])
running = gitshow(CANDIDATE,paths[2])
turnprocess = gitshow(CANDIDATE,paths[3])
controls = gitshow(CANDIDATE,paths[4])
format_rs = gitshow(CANDIDATE,paths[5])
main = main_new
cand_sections = [
 ('rust/crates/client/ui-chat/src/units/u115a/transcript.rs:80-110 Row enum', transcript,80,110),
 ('rust/crates/client/ui-chat/src/units/u115a/transcript.rs:543-563 browser reasoning projection', transcript,543,563),
 ('rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1619-1640 reasoning renderer hard-code', transcript,1619,1640),
 ('rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2036-2112 terminal footer chrome', transcript,2036,2112),
 ('rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:1-105 pure preparation', reasoning,1,105),
 ('rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:136-235 row rendering', reasoning,136,235),
 ('rust/crates/client/ui-chat/src/units/u126a/running.rs:1-103 running row', running,1,103),
 ('rust/crates/client/ui-primitives/src/units/u131b/controls.rs:524-557 text shimmer', controls,524,557),
 ('rust/apps/dsh-gpui/src/main.rs:6376-6390 legacy running clock', main,6376,6390),
 ('rust/apps/dsh-gpui/src/main.rs:7476-7497 and 7601-7624 settings mirror excerpts', main,7476,7497),
 ('rust/apps/dsh-gpui/src/main.rs:19398-19429 latched running clock', main,19398,19429),
 ('rust/apps/dsh-gpui/src/main.rs:19803-19887 process filtering and running injection', main,19803,19887),
 ('rust/apps/dsh-gpui/src/main.rs:20105-20145 manual process open state', main,20105,20145),
]
with (OUT/'candidate-source-excerpts.txt').open('w') as f:
    f.write(f'Exact candidate {CANDIDATE}; obtained with git show, generated {generated}\n')
    for title,text,a,b in cand_sections:
        f.write(f'\n===== {title} =====\n{numbered_excerpt(text,a,b)}\n')
    f.write('\n===== rust/apps/dsh-gpui/src/main.rs:7601-7624 settings mirror continuation =====\n'+numbered_excerpt(main,7601,7624)+'\n')

# Oracle excerpts from exact oracle HEAD.
oracle_specs = [
 ('packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:1-110',1,110),
 ('packages/client/ui-chat/src/client/chat/ReasoningRow.module.css:1-80',1,80),
 ('packages/client/ui-primitives/src/DisclosureRow.tsx:1-124',1,124),
 ('packages/client/ui-primitives/src/DisclosureRow.module.css:1-116',1,116),
 ('packages/client/ui-chat/src/client/reasoning-text.ts:1-40',1,40),
 ('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:55-135',55,135),
 ('packages/client/ui-chat/src/client/contract/turn-process.ts:1-75',1,75),
 ('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:1-75',1,75),
 ('packages/client/ui-chat/src/client/chat/RunningStatus.tsx:1-55',1,55),
 ('packages/client/ui-chat/src/client/chat/ChatFlow.tsx:25-100',25,100),
 ('packages/client/ui-chat/src/client/chat/ChatView.module.css:230-320',230,320),
 ('packages/client/ui-chat/src/client/presentation-policy.ts:1-100',1,100),
 ('packages/client/ui-chat/src/client/stores.ts:1-60',1,60),
 ('packages/client/ui-primitives/src/TextShimmer.module.css:1-90',1,90),
 ('packages/client/ui-chat/src/client/chat/RunningWhaleTail.tsx:1-40',1,40),
 ('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css:1-75',1,75),
]
with (OUT/'oracle-source-excerpts.txt').open('w') as f:
    f.write(f'Exact TypeScript/React oracle {ORACLE_COMMIT}; generated {generated}\n')
    for title,a,b in oracle_specs:
        path = title.split(':')[0]
        text = (ORACLE/path).read_text()
        f.write(f'\n===== {title} =====\n{numbered_excerpt(text,a,b)}\n')

# APNG evidence by streaming bytes; binary asset itself is not copied.
def chunks_present(data):
    return {'has_acTL': b'acTL' in data, 'has_fcTL': b'fcTL' in data, 'has_fdAT': b'fdAT' in data}
oracle_asset = (ORACLE/'packages/client/ui-chat/src/client/assets/running-whale@2x.png').read_bytes()
rust_asset = gitshow(CANDIDATE,'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png',True)
apng = {
 'candidate_commit': CANDIDATE,
 'oracle': {'path':'packages/client/ui-chat/src/client/assets/running-whale@2x.png','sha256':sha(oracle_asset),'size_bytes':len(oracle_asset),**chunks_present(oracle_asset)},
 'rust_candidate': {'path':'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png','sha256':sha(rust_asset),'size_bytes':len(rust_asset),**chunks_present(rust_asset)},
 'byte_identical': oracle_asset == rust_asset,
 'gpui_lock_version': '0.2.2',
 'note': 'hashes computed by streaming exact bytes; no binary payload copied into artifact. gpui image decoder excerpt is in gpui-img-frames-excerpt.txt.'
}
(OUT/'apng-asset-comparison.json').write_text(json.dumps(apng,indent=2,sort_keys=True)+'\n')

# Focused structural checks.
retain_start = main.index('base_rows.retain(|row|')
retain_end = main.index('let mut transcript_rows = merge_turn_tail_rows', retain_start)
retain_block = main[retain_start:retain_end]
pipeline_start = main.index('let browser_rows = browser_rows_tail_within')
pipeline_end = main.index('let workflow_rows:', pipeline_start)
pipeline_block = main[pipeline_start:pipeline_end]
body_start = reasoning.index('                .pt(px(4.0))')
body_end = reasoning.index('                .child(body)', body_start)
reasoning_body_block = reasoning[body_start:body_end]
checks = [
 {'id':'D1.row_reasoning_running_field_absent','status':'fail','evidence':'Row::Reasoning contains only seq/text/language; no running bit','lines':{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[92,96],'running_token_in_variant': 'running' in transcript[transcript.index('    Reasoning {'):transcript.index('    Process {')]}},
 {'id':'D1.browser_projection_drops_status','status':'fail','evidence':'BrowserAssistantBlock::Reasoning projection does not consult row.status','lines':{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[555,560],'row_status_in_reasoning_projection': 'row.status' in transcript[transcript.index('BrowserAssistantBlock::Reasoning'):transcript.index('_ => {}',transcript.index('BrowserAssistantBlock::Reasoning'))]}},
 {'id':'D1.renderer_hardcodes_running_false','status':'fail','evidence':'reasoning_row_model(text, false, open, true) is hard-coded','lines':{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':line_hits(transcript,'reasoning_row_model(text, false, open, true)')}},
 {'id':'D2.collapsed_rows_use_static_think_icon','status':'fail','evidence':'collapsed Think rows select think-outline rather than oracle idle/hover chevron-down pair','lines':{'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[170,174],'chevron_down_occurrences':line_hits(reasoning,'chevron-down')}},
 {'id':'D2.expanded_body_metrics_not_delta_aware','status':'fail','evidence':'expanded body remains pl 22, text 13, line-height 20 without font-delta arithmetic','lines':{'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[222,230],'delta_in_body':'delta' in reasoning_body_block}},
 {'id':'D2_D9.shimmer_is_opacity_pulse','status':'fail','evidence':'text_shimmer overlays duplicate text and animates opacity(delta); no translated opposed sweep/highlight masks','lines':{'rust/crates/client/ui-primitives/src/units/u131b/controls.rs':line_hits(controls,'element.opacity(delta)'),'translate_occurrences':line_hits(controls,'translate')}},
 {'id':'D3.no_nested_disclosure_reset_generation','status':'fail','evidence':'process_open_rows stores reasoning:<seq> manually toggled state and no disclosureReset equivalent exists','lines':{'rust/apps/dsh-gpui/src/main.rs':line_hits(main,'process_open_rows'),'disclosure_reset_occurrences':line_hits(main,'disclosureReset')+line_hits(main,'disclosure_reset')}},
 {'id':'D4.no_terminal_reason_always_open_exception','status':'fail','evidence':'the process-row retain closure has no typed terminal-reason or always-open exception','lines':{'rust/apps/dsh-gpui/src/main.rs':[19842,19868],'terminal_tokens_present':{tok:(tok in retain_block) for tok in ['Aborted','Interrupted','Error','always_open','end_reason']}}},
 {'id':'D4.footer_suppression_uses_localized_label_strings','status':'fail','evidence':'replacement_status compares localized labels rather than typed end reason','lines':{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[2046,2048]}},
 {'id':'D5.running_label_lacks_tabular_numeric_shaping','status':'fail','evidence':'running label concatenates duration fragments into a plain string passed to text_shimmer; tnum shaping exists only in closed footer styled text','lines':{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[17,25,100],'tnum_occurrences':line_hits(running,'tnum')}},
 {'id':'D5.running_divider_unconditional','status':'fail','evidence':'running divider child is painted unconditionally; oracle opacity depends on preceding visible row kind','lines':{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[83,90]}},
 {'id':'D6.no_paused_input_or_connection_freeze','status':'fail','evidence':'running status API and GPUI row construction have no paused input; Utc::now is injected each render/clock tick','lines':{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[45,65],'paused_in_signature':'paused' in running[running.index('pub fn render_running_status_with_motion'):running.index(') -> AnyElement',running.index('pub fn render_running_status_with_motion'))],'rust/apps/dsh-gpui/src/main.rs':{'clock':[19400,19429],'utc_now_injection':line_hits(main,'now_ms: chrono::Utc::now().timestamp_millis()')}}},
 {'id':'D7.whale_apng_passed_to_single_frame_png_path','status':'fail','evidence':'candidate passes APNG directly to gpui::img; gpui 0.2.2 expands frames only for GIF/WebP and PNG falls through to one frame','lines':{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[28,39],'external_gpui':'src/elements/img.rs:634-689','cargo_lock_gpui':'0.2.2'}},
 {'id':'D8.presentation_policy_not_consumed_by_pipeline','status':'fail','evidence':'transcriptView/collapseTiming/foldedReplies are absent from the flat transcript filter/open-state pipeline; settings only mirror rows','lines':{'rust/apps/dsh-gpui/src/main.rs':{'settings_rows':[7476,7497,7601,7624],'pipeline':[19803,20145]},'pipeline_preference_tokens':{tok:(tok in pipeline_block) for tok in ['transcriptView','collapseTiming','foldedReplies','answerStep','presentationPolicy']}}},
 {'id':'D9.footer_chrome_transition_absent','status':'fail','evidence':'footer rotation/hover change is immediate: no animation/transition equivalent in TurnStatus chrome','lines':{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[2063,2110],'transition_or_animation_occurrences':line_hits(transcript[transcript.index('Row::TurnStatus'):transcript.index('Row::Context',transcript.index('Row::TurnStatus'))],'animation')+line_hits(transcript[transcript.index('Row::TurnStatus'):transcript.index('Row::Context',transcript.index('Row::TurnStatus'))],'transition')}},
]
structural = {'candidate_commit':CANDIDATE,'fleet45_commit':FLEET45,'oracle_commit':ORACLE_COMMIT,'method':'exact candidate source through git show; oracle HEAD is same oracle commit used by fleet45; pattern checks corroborate full excerpts','checks':checks,'generated_at':generated}
(OUT/'static-structural-checks.json').write_text(json.dumps(structural,indent=2,sort_keys=True)+'\n')

# Matrix. Exact mechanical evidence shows implementation defects unchanged; runtime is reported separately.
defects = [
 {'id':'D1','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'streaming Think row running state propagation','defect':'Flat Row::Reasoning still has no running bit; browser projection drops row.status; renderer hard-codes reasoning_row_model(text, false, open, true). Streaming Think rows cannot enter the oracle running state in production.','reproduction':'Run a reasoning-capable streaming turn. Oracle enters a running Think treatment with latest-completed-paragraph summary/shimmer. GPUI always passes running=false even while the assistant row is running.','oracle':'packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:12-33; ChatNodeSeat.tsx:61-117','rust':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:92-96,555-560,1629','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; static-structural-checks.json'},
 {'id':'D2','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'Think row chrome, shimmer, clipping, typography, and streaming paragraph transition','defect':'Think row still uses a static think-outline collapsed icon rather than hover chevron chrome; preview/body clipping and typography do not implement oracle geometry; shimmer is opacity pulse rather than translated opposed masks.','reproduction':'Stream multiple reasoning paragraphs and compare collapsed/expanded Think rows. Oracle uses hover disclosure chevrons, clipped fade geometry, delta-aware typography, and masked sweep; GPUI uses static/ellipsis rows and opacity pulsing.','oracle':'packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:12-45,60-104; ReasoningRow.module.css:41-76; ui-primitives/src/DisclosureRow.tsx:74-84; DisclosureRow.module.css:30-40,80-102; TextShimmer.module.css:34-77','rust':'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:151-235; rust/crates/client/ui-primitives/src/units/u131b/controls.rs:524-557','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; static-structural-checks.json'},
 {'id':'D3','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'nested Think disclosure reset when a Turn folds','defect':'A manually expanded Think row keeps reasoning:<seq> in process_open_rows while its parent turn is folded. Reopening restores it expanded; no disclosureReset generation equivalent exists.','reproduction':'Expand Think inside a completed process, collapse the parent Turn, then reopen it. Oracle resets nested disclosure when hidden/collapsed; GPUI reopens the nested row expanded.','oracle':'packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:122-130; ReasoningRow.tsx:43-45','rust':'rust/apps/dsh-gpui/src/main.rs:19842-19868 and 20105-20145','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; relevant-source-hash-comparison.json'},
 {'id':'D4','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'stopped/failed Turn process always-open invariant','defect':'Process rows are still filtered only by latest/manual fold state, with no terminal-reason always-open exception. Stopped/failed footer suppression is derived by localized label strings, so older terminal-error turns can hide process rows without a reopen control.','reproduction':'Create two stopped or failed turns with reasoning/tool rows. Oracle keeps both open and non-collapsible. GPUI folds the older one and suppresses its disclosure control.','oracle':'packages/client/ui-chat/src/client/contract/turn-process.ts:49-58; TurnProcessNodeView.tsx:14-20,45-59; ChatNodeSeat.tsx:61-71','rust':'rust/apps/dsh-gpui/src/main.rs:19812-19868; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2046-2110','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; static-structural-checks.json'},
 {'id':'D5','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'running status shimmer, numeric stability, and divider visibility','defect':'Running label still uses non-oracle opacity-pulse shimmer; elapsed numerals lack tabular shaping; horizontal divider is unconditional rather than dependent on preceding visible row kind.','reproduction':'Start any turn. Compare Deep diving row frame-by-frame and numeric layout. Oracle masks a sweep, uses stable numerals, and conditions divider opacity; GPUI pulses opacity, uses plain concatenated text, and always paints the divider.','oracle':'packages/client/ui-chat/src/client/chat/RunningStatus.tsx:41-45; ChatView.module.css:237-264,276-279','rust':'rust/crates/client/ui-chat/src/units/u126a/running.rs:17-25,72-102; controls.rs:524-557','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; static-structural-checks.json'},
 {'id':'D6','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'running elapsed freeze while disconnected/paused','defect':'No paused input or connection-state propagation exists. GPUI continues injecting wall-clock Utc::now on render/clock ticks even when the client cannot observe the session.','reproduction':'Start a turn, disconnect backend/network, and watch elapsed. Oracle freezes at last observable duration; GPUI continues advancing.','oracle':'packages/client/ui-chat/src/client/chat/RunningStatus.tsx:10-32; ChatFlow.tsx:32-46,94-98','rust':'rust/crates/client/ui-chat/src/units/u126a/running.rs:45-65; rust/apps/dsh-gpui/src/main.rs:19400-19429,19881-19886','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; static-structural-checks.json'},
 {'id':'D7','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'running whale animation','defect':'Whale APNG bytes are byte-identical, but candidate passes PNG directly to gpui::img. gpui 0.2.2 decodes PNG through generic one-frame path and only GIF/WebP receive multi-frame expansion, so whale remains static.','reproduction':'Start any turn and observe the whale for one oracle animation cycle; it does not swim/tail-animate in GPUI.','oracle':'packages/client/ui-chat/src/client/chat/RunningWhaleTail.tsx:6-18; ChatView.module.css:281-317','rust':'rust/crates/client/ui-chat/src/units/u126a/running.rs:28-39; external gpui-0.2.2 src/elements/img.rs:634-689','evidence':'apng-asset-comparison.json; gpui-img-frames-excerpt.txt; candidate-source-excerpts.txt'},
 {'id':'D8','status':'fail','fleet45_overlap':'residual','severity':'major','surface':'Turn collapse presentation policy and generation-aware open state','defect':'TranscriptView, collapseTiming, and foldedReplies are read only to update settings rows. Flat transcript pipeline does not consume verbose/no-fold, folded-reply, collapse timing, answerStep generation, interleaved-input, or group-part policy; folding remains local latest/manual state.','reproduction':'Set Work details to Verbose or change folded-replies/collapse timing, then reload a multi-step completed turn. Oracle follows policy; GPUI transcript behavior is unchanged.','oracle':'packages/client/ui-chat/src/client/presentation-policy.ts:7-86; stores.ts:28-44; ChatNodeSeat.tsx:61-117','rust':'rust/apps/dsh-gpui/src/main.rs:7476-7497,7601-7624,19803-20145','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; relevant-source-hash-comparison.json'},
 {'id':'D9','status':'fail','fleet45_overlap':'residual','severity':'minor','surface':'completed Turn footer micro-transition and primitive shimmer implementation','defect':'Footer chevron rotation/hover color remain instantaneous with no 100ms transition equivalent. Shared text_shimmer remains opacity animation over duplicate label, not opposed translated sweep/highlight masks in 48 steps.','reproduction':'Toggle a completed turn and compare chevron/color motion frame-by-frame; inspect active shimmer. Oracle has 100ms chrome transition and moving masked sweep; GPUI swaps state and pulses overlay opacity.','oracle':'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css:15-18,30-40,57-61; TextShimmer.module.css:34-77','rust':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2063-2110; rust/crates/client/ui-primitives/src/units/u131b/controls.rs:524-557','evidence':'candidate-source-excerpts.txt; oracle-source-excerpts.txt; static-structural-checks.json'},
]
passes = [
 {'id':'P1','status':'pass','fleet45_overlap':'still passing','surface':'pure reasoning text/summary preparation','evidence':'mechanical-pure-helper-results.json: 5,911 paragraph cases plus signature corpus, zero mismatches','oracle':'ReasoningRow.tsx:12-33; reasoning-text.ts:8-24','rust':'u116b/reasoning.rs:14-94; ui-core/chat/format.rs reasoning_text'},
 {'id':'P2','status':'pass','fleet45_overlap':'still passing','surface':'elapsed duration fragments and closed-turn label decision','evidence':'mechanical-pure-helper-results.json duration/footer checks','oracle':'message-chrome.ts:54-64; TurnProcessNodeView.tsx:18-30','rust':'u126a/turn_process_view.rs:119-174'},
 {'id':'P3','status':'pass','fleet45_overlap':'still passing','surface':'running whale source asset bytes','evidence':'apng-asset-comparison.json byte_identical=true; integration defect D7 remains because GPUI decodes one PNG frame'},
 {'id':'P4','status':'pass','fleet45_overlap':'still passing/partial parity only','surface':'closed Turn footer numeric fragment shaping','evidence':'candidate transcript.rs:917-964 uses code font with tnum for numeric duration fragments; this does not cover running elapsed (D5)'},
 {'id':'P5','status':'pass','fleet45_overlap':'new candidate verified','surface':'fresh binary manifest and hashes','evidence':'binary-verification.json exact candidate commit and sha256/size match for dsh and dsh-gpui'},
]
matrix = {'lane':'thinking-rows-residual','candidate_commit':CANDIDATE,'fleet45_commit':FLEET45,'oracle_commit':ORACLE_COMMIT,'generated_at':generated,'defects':defects,'passes':passes,'defect_count':len(defects),'residual_count':len(defects),'fixed_count':0,'stale_count':0,'new_count':0,'pass_count':len(passes)}
(OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')

commands = f'''# Commands/logical evidence operations for this lane (all read-only except artifact writes)
mkdir -p {OUT}
git -C {RUST} cat-file -t {CANDIDATE}
git -C {RUST} diff --name-status {FLEET45} {CANDIDATE} -- rust/crates/client/ui-chat rust/crates/client/ui-primitives rust/crates/client/ui-core rust/apps/dsh-gpui/src/main.rs
git -C {RUST} show {CANDIDATE}:<path>   # exact candidate source for every candidate excerpt/hash
shasum -a 256 /Users/devin/dsh-fleet46-runtime/dsh-gpui /Users/devin/dsh-fleet46-runtime/dsh
stat -f '%N %m %z %Sm' /Users/devin/dsh-fleet46-runtime/dsh-gpui /Users/devin/dsh-fleet46-runtime/dsh
python3 {OUT}/mechanical_compare.py
python3 {OUT}/generate_static_evidence.py
# Runtime probe script is run-runtime.py only after /tmp/dsh46-runtime-lock is free; see runtime-summary.json/runtime-actions.jsonl when present.
Generated at {generated}; oracle HEAD {ORACLE_COMMIT}.
'''
(OUT/'commands.txt').write_text(commands)
(OUT/'validation-started-at.txt').write_text(generated+'\n')
print(json.dumps({'generated_at':generated,'oracle_commit':ORACLE_COMMIT,'defects':len(defects),'binary_verified':all(x['verified'] for x in binary_rows.values()) and manifest.get('candidate_commit')==CANDIDATE},indent=2))
