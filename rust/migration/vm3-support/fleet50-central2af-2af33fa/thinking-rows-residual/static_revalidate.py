#!/usr/bin/env python3
"""Exact-commit static revalidation for fleet50 thinking/running rows."""
import hashlib, json, subprocess
from datetime import datetime, timezone
from pathlib import Path

OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/thinking-rows-residual')
REPO=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
CANDIDATE='2af33fae601a4cfcadca2582fa313f4737286564'
FLEET48='95f4830e7a686e3877023d3e25579d64674e42f2'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
ORACLE_COMMIT=subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip()

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path,binary=False):
    p=subprocess.run(['git','-C',str(REPO),'show',f'{commit}:{path}'],capture_output=True)
    if p.returncode: raise RuntimeError(f'git show failed {commit}:{path}: {p.stderr.decode(errors="replace")}')
    return p.stdout if binary else p.stdout.decode('utf-8')
def find_line(text,needle):
    for i,l in enumerate(text.splitlines(),1):
        if needle in l: return i
    return None
def lines_with(text,needle): return [i+1 for i,l in enumerate(text.splitlines()) if needle in l]
def slice_between(text,start,end):
    a=text.index(start); b=text.index(end,a); return text[a:b]
def line_of_slice(slice_text,whole,marker):
    pos=whole.index(marker); return whole[:pos].count('\n')+1
def bools(text,tokens): return {t:(t in text) for t in tokens}

paths=[
 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs',
 'rust/crates/client/ui-primitives/src/units/u131b/controls.rs',
 'rust/crates/client/ui-chat/src/units/u126a/running.rs',
 'rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',
 'rust/crates/client/ui-core/src/chat/format.rs',
 'rust/apps/dsh-gpui/src/main.rs',
 'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png',
]
comparison={'generated_at':utc(),'candidate_commit':CANDIDATE,'fleet48_commit':FLEET48,'fleet45_commit':FLEET45,'files':{}}
for path in paths:
    entry={'bytes':0}
    for label,commit in [('fleet45',FLEET45),('fleet48',FLEET48),('candidate',CANDIDATE)]:
        data=git_show(commit,path,path.endswith('.png'))
        if not isinstance(data,bytes): data=data.encode()
        entry[label+'_sha256']=hashlib.sha256(data).hexdigest()
        if label=='candidate': entry['bytes']=len(data)
    entry['identical_to_fleet48']=entry['fleet48_sha256']==entry['candidate_sha256']
    entry['identical_to_fleet45']=entry['fleet45_sha256']==entry['candidate_sha256']
    comparison['files'][path]=entry

transcript=git_show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
reasoning=git_show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs')
controls=git_show(CANDIDATE,'rust/crates/client/ui-primitives/src/units/u131b/controls.rs')
running=git_show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u126a/running.rs')
turn_process=git_show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs')
main=git_show(CANDIDATE,'rust/apps/dsh-gpui/src/main.rs')
main48=git_show(FLEET48,'rust/apps/dsh-gpui/src/main.rs')

pipeline=slice_between(main,'let width = conv::chat_content_width(column);','retain_rows_tail_within(')
interaction=slice_between(main,'let process_key = match &transcript_rows[index] {','if let Row::TurnTail {')
settings=slice_between(main,'fn sync_chat_preference_rows(&mut self, cx: &mut Context<Self>) {','fn persist_setting(')
section_equal={
 'flat_pipeline_exact_text_equal_fleet48': slice_between(main48,'let width = conv::chat_content_width(column);','retain_rows_tail_within(')==pipeline,
 'process_interaction_exact_text_equal_fleet48': slice_between(main48,'let process_key = match &transcript_rows[index] {','if let Row::TurnTail {')==interaction,
 'chat_preference_settings_exact_text_equal_fleet48': slice_between(main48,'fn sync_chat_preference_rows(&mut self, cx: &mut Context<Self>) {','fn persist_setting(')==settings,
}

# Extract reasoning enum/projection exact blocks conservatively.
row_start=transcript.index('    Reasoning {\n        seq: u64,')
row_end=transcript.index('    Process {',row_start)
row_block=transcript[row_start:row_end]
proj_start=transcript.index('                    BrowserAssistantBlock::Reasoning { text } if !text.trim().is_empty() => {')
proj_end=transcript.index('                    _ => {}',proj_start)
proj_block=transcript[proj_start:proj_end]
shimmer_start=controls.index('pub fn text_shimmer(')
shimmer_end=controls.index('\n#[cfg(test)]',shimmer_start)
text_shimmer=controls[shimmer_start:shimmer_end]
run_start=running.index('pub fn render_running_status(')
run_end=running.index('\n#[cfg(test)]',run_start)
run_fn=running[run_start:run_end]
reasoning_render_start=reasoning.index('pub fn render_reasoning_row(')
reasoning_render_end=reasoning.index('\n#[cfg(test)]',reasoning_render_start)
reasoning_render=reasoning[reasoning_render_start:reasoning_render_end]

checks=[]
def check(id,status,evidence,lines=None,**extra): checks.append({'id':id,'status':status,'evidence':evidence,'lines':lines or {},**extra})

check('P1.pure_reasoning_model_present','pass','latest_completed_paragraph_first_line and signature-aware reasoning_row_model remain present; mechanical corpus passed separately',{'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[find_line(reasoning,'pub fn latest_completed_paragraph_first_line'),find_line(reasoning,'pub fn reasoning_row_model')]})
check('P2.closed_footer_numeric_shaping_present','pass','closed-turn duration fragments still use code font with tnum shaping',{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'pub fn duration_label_styled_text'),find_line(transcript,'("tnum".into(), 1)')]})
check('D1.row_reasoning_running_field_absent','fail','Row::Reasoning contains only seq/text/language; no running bit',{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'    Reasoning {')]},running_token_in_reasoning_variant=('running' in row_block),exact_variant=row_block)
check('D1.browser_projection_drops_status','fail','BrowserAssistantBlock::Reasoning projection does not consult row.status while adjacent text rows do',{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'BrowserAssistantBlock::Reasoning')]},row_status_present_in_reasoning_projection=('row.status' in proj_block),exact_projection=proj_block)
check('D1.renderer_hardcodes_running_false','fail','production flat reasoning_row_model call hard-codes running=false',{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'reasoning_row_model(text, false, open, true)')]})
check('D2.no_oracle_disclosure_chevron_states','fail','candidate always uses think-outline; no oracle idle/hover chevron-down nor open chevron-up state',{'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[find_line(reasoning,'icon("think-outline")')]},chevron_down_occurrences=lines_with(reasoning,'chevron-down'),chevron_up_occurrences=lines_with(reasoning,'chevron-up'))
check('D2.running_shimmer_now_absent','fail','candidate no longer calls text_shimmer from reasoning rows; running summaries only recolor and still cannot be running in production because D1',{'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[find_line(reasoning,'alias_label_shimmer')]},text_shimmer_occurrences=lines_with(reasoning,'text_shimmer'),oracle_requirement='ReasoningRow.tsx:70-74,95-102; DisclosureRow.tsx:114-117')
check('D2.streaming_preview_clipping_not_oracle_fade','fail','running preview still uses text_ellipsis clipping rather than oracle streaming fade mask with clip overflow',{'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[find_line(reasoning,'.text_ellipsis()')]},oracle_requirement='ReasoningRow.module.css:59-66')
check('D2.expanded_body_metrics_not_delta_aware','fail','expanded body remains fixed pl 22, text 13, line-height 20 rather than oracle delta-aware secondary/body geometry',{'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[find_line(reasoning,'.pl(px(22.0))'),find_line(reasoning,'.text_size(px(13.0))'),find_line(reasoning,'.line_height(px(20.0))')]},oracle_requirement='ReasoningRow.module.css:41-50,73-76')
check('D2_D9.shared_shimmer_primitive_not_oracle_and_dead','fail','the only text_shimmer implementation remains opacity-pulse rather than opposed translated masks, and exact-commit grep shows no caller at all',{'rust/crates/client/ui-primitives/src/units/u131b/controls.rs':[find_line(controls,'pub fn text_shimmer'),find_line(controls,'|element, delta| element.opacity(delta)')]},translate_occurrences=lines_with(text_shimmer,'translate'),steps_48_present=('steps(48' in text_shimmer),oracle_requirement='TextShimmer.module.css:34-77')
check('D3.no_nested_disclosure_reset_generation','fail','process_open_rows stores reasoning:<seq> manually toggled state and no disclosureReset equivalent exists',{'rust/apps/dsh-gpui/src/main.rs':[line_of_slice(interaction,main,'let process_key = match &transcript_rows[index] {')]},disclosure_reset_occurrences=lines_with(main,'disclosureReset')+lines_with(main,'disclosure_reset'))
check('D4.no_terminal_reason_always_open_exception','fail','production process-row retain closure still has no Aborted/Interrupted/Error or always_open exception',{'rust/apps/dsh-gpui/src/main.rs':[line_of_slice(pipeline,main,'base_rows.retain(|row| {'),line_of_slice(pipeline,main,'let default_open = latest_completed_turn_start == Some(*control);')]},terminal_tokens_present_in_pipeline=bools(pipeline,['Aborted','Interrupted','Error','always_open','end_reason']))
check('D4.footer_suppression_uses_localized_label_strings','fail','production Row::TurnStatus suppression still compares localized labels rather than typed end reason',{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'let replacement_status = label =='),find_line(transcript,'let disclosure = if replacement_status')]})
check('D5.running_label_shimmer_and_tabular_numeric_absent','fail','running label is plain text; no TextShimmer and no tabular numeric shaping',{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[find_line(running,'pub fn running_status_label'),find_line(running,'.child(div().min_w_0().child(label))')]},tnum_occurrences_in_running_rs=lines_with(running,'tnum')+lines_with(running,'tabular'),text_shimmer_occurrences=lines_with(running,'text_shimmer'),oracle_requirement='RunningStatus.tsx:41-45; ChatView.module.css:276-279')
check('D5.running_divider_unconditional','fail','running divider child is painted unconditionally; oracle opacity depends on preceding visible row kind',{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[find_line(running,'.absolute()'),find_line(running,'.bg(p.alias_border_l1)')]},divider_conditional_preceding_row_logic_present=('preced' in run_fn or 'visible row' in run_fn),oracle_requirement='ChatView.module.css:237-264')
check('D6.no_paused_input_or_connection_freeze','fail','running status API and GPUI row construction have no paused input; Utc::now is injected each render/clock tick',{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[find_line(running,'pub fn render_running_status(')],'rust/apps/dsh-gpui/src/main.rs':[find_line(main,'now_ms: chrono::Utc::now().timestamp_millis()'),find_line(main,'LIVE_RUN_CLOCK_INTERVAL_MS')]},paused_in_signature=('paused' in run_fn),oracle_requirement='RunningStatus.tsx:10-32; ChatFlow.tsx:32-46,94-98')
check('D7.whale_apng_passed_to_single_frame_png_path','fail','candidate passes APNG directly to gpui::img; gpui 0.2.2 expands frames only for GIF/WebP and PNG falls through to one frame',{'rust/crates/client/ui-chat/src/units/u126a/running.rs':[find_line(running,'pub fn render_running_whale_tail'),find_line(running,'.child(img(RUNNING_WHALE_ASSET).size(px(size)))')]},gpui_dependency='rust/Cargo.toml:454 gpui = "0.2.2"; see gpui-img-frames-excerpt.txt')
check('D8.presentation_policy_not_consumed_by_pipeline','fail','transcriptView/collapseTiming/foldedReplies are mirrored into settings rows but absent from the exact flat transcript filter/open-state pipeline',{'rust/apps/dsh-gpui/src/main.rs':{'settings_sync':[find_line(main,'fn sync_chat_preference_rows'),find_line(main,'fn persist_setting')],'pipeline_start':[line_of_slice(pipeline,main,'let width = conv::chat_content_width(column);')]}},pipeline_preference_tokens=bools(pipeline+interaction,['transcriptView','collapseTiming','foldedReplies','answerStep','presentationPolicy','groupPart','interleavedInput']),oracle_requirement='presentation-policy.ts:7-23,25-86; ChatNodeSeat.tsx:61-117')
check('D9.footer_chrome_transition_absent','fail','footer rotation and hover color remain immediate GPUI state/style changes; no 100ms transition equivalent',{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'Transformation::rotate'),find_line(transcript,'.hover(|style| style.text_color(c.alias_label_secondary))')]},transition_tokens_near_footer=bools('\n'.join(transcript.splitlines()[2035:2112]),['100ms','Duration::from_millis(100)','transition']),oracle_requirement='TurnProcessNodeView.module.css:15-18,30-40,57-61')

# APNG identity and chunk proof without copying bytes.
def chunk_flags(data): return {x.decode():(x in data) for x in [b'acTL',b'fcTL',b'fdAT']}
oracle_asset=(ORACLE/'packages/client/ui-chat/src/client/assets/running-whale@2x.png').read_bytes()
rust_asset=git_show(CANDIDATE,'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png',True)
apng={'generated_at':utc(),'candidate_commit':CANDIDATE,'oracle':{'path':'packages/client/ui-chat/src/client/assets/running-whale@2x.png','sha256':hashlib.sha256(oracle_asset).hexdigest(),'size_bytes':len(oracle_asset),**chunk_flags(oracle_asset)},'rust_candidate':{'path':'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png','sha256':hashlib.sha256(rust_asset).hexdigest(),'size_bytes':len(rust_asset),**chunk_flags(rust_asset)},'byte_identical':oracle_asset==rust_asset,'note':'hashes computed by streaming/git show and oracle file read; binary asset bytes not copied into artifact'}
(OUT/'apng-asset-comparison.json').write_text(json.dumps(apng,indent=2,sort_keys=True)+'\n')

# Runtime manifest freshness probe; absent means runtime blocked, never fallback to old fleets.
manifest_path=Path('/Users/devin/dsh-fleet50-runtime/build-manifest.json')
verification={'generated_at':utc(),'manifest_path':str(manifest_path),'manifest_exists':manifest_path.exists(),'verified':False}
if manifest_path.exists():
    try:
        manifest=json.loads(manifest_path.read_text())
        verification['manifest']=manifest
        verification['candidate_commit_exact']=manifest.get('candidate_commit')==CANDIDATE
        verification['binaries']={}
        for name in ['dsh','dsh-gpui']:
            p=manifest_path.parent/name
            if not p.exists():
                verification['binaries'][name]={'path':str(p),'verified':False,'error':'missing'}
                continue
            data=p.read_bytes(); st=p.stat(); exp=manifest.get('binaries',{}).get(name,{})
            digest=hashlib.sha256(data).hexdigest()
            verification['binaries'][name]={'path':str(p),'sha256':digest,'expected_sha256':exp.get('sha256'),'size_bytes':len(data),'expected_size_bytes':exp.get('size'),'mtime_epoch':st.st_mtime,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'manifest_mtime':exp.get('mtime'),'verified':digest==exp.get('sha256') and len(data)==exp.get('size')}
        verification['verified']=bool(verification['candidate_commit_exact'] and verification['binaries'] and all(x.get('verified') for x in verification['binaries'].values()))
    except Exception as exc:
        verification['error']=str(exc)
else:
    verification['error']='manifest absent at probe time; fleet48 or older binaries were not used'
(OUT/'binary-verification.json').write_text(json.dumps(verification,indent=2,sort_keys=True)+'\n')

structural={'generated_at':utc(),'candidate_commit':CANDIDATE,'fleet48_commit':FLEET48,'fleet45_commit':FLEET45,'oracle_commit':ORACLE_COMMIT,'method':'exact candidate source through git show; oracle source read at recorded oracle HEAD; no mutable candidate checkout authority','checks':checks,'fleet48_fleet45_relevant_file_comparison':comparison['files'],'main_relevant_section_exact_equality':section_equal,'runtime_binary_verification':verification,'interpretation':'Production flat pipeline/process interaction/settings sections are byte-exact with fleet48. Reasoning/running rendering changed only to remove shimmer calls, which changes the manifestation but does not satisfy the oracle. All nine fleet45 behavioral findings therefore remain residual.'}
(OUT/'static-structural-checks.json').write_text(json.dumps(structural,indent=2,sort_keys=True)+'\n')
(OUT/'relevant-source-hash-comparison.json').write_text(json.dumps(comparison,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':len(checks),'failing_checks':sum(c['status']=='fail' for c in checks),'passing_checks':sum(c['status']=='pass' for c in checks),'main_sections_equal_fleet48':section_equal,'binary_verified':verification.get('verified'),'manifest_exists':verification['manifest_exists']},indent=2,sort_keys=True))
