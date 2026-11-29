#!/usr/bin/env python3
"""Exact-commit static revalidation for fleet48 thinking/running rows."""
import hashlib, json, os, re, subprocess
from datetime import datetime, timezone
from pathlib import Path

OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/thinking-rows-residual')
REPO=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
CANDIDATE='95f4830e7a686e3877023d3e25579d64674e42f2'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
ORACLE_COMMIT='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path,binary=False):
    p=subprocess.run(['git','-C',str(REPO),'show',f'{commit}:{path}'],capture_output=True)
    if p.returncode: raise RuntimeError(f'git show failed {commit}:{path}: {p.stderr.decode(errors="replace")}')
    return p.stdout if binary else p.stdout.decode('utf-8')
def sha_text(s): return hashlib.sha256(s.encode()).hexdigest()
def lines_of(text): return text.splitlines()
def find_line(text,needle,start=0):
    lines=text.splitlines()
    for i in range(start,len(lines)):
        if needle in lines[i]: return i+1
    return None
def slice_between(text,start_marker,end_marker):
    a=text.index(start_marker); b=text.index(end_marker,a)
    return text[a:b]
def bools(text, tokens): return {t:(t in text) for t in tokens}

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
comparison={'generated_at':utc(),'candidate_commit':CANDIDATE,'fleet45_commit':FLEET45,'files':{},'all_relevant_non_main_files_byte_identical':True}
for path in paths:
    if path.endswith('.png'):
        a=git_show(FLEET45,path,True); b=git_show(CANDIDATE,path,True)
    else:
        a=git_show(FLEET45,path).encode(); b=git_show(CANDIDATE,path).encode()
    entry={'fleet45_sha256':hashlib.sha256(a).hexdigest(),'candidate_sha256':hashlib.sha256(b).hexdigest(),'byte_identical':a==b,'bytes':len(b)}
    comparison['files'][path]=entry
    if path != 'rust/apps/dsh-gpui/src/main.rs' and a!=b: comparison['all_relevant_non_main_files_byte_identical']=False

transcript=git_show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
reasoning=git_show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs')
controls=git_show(CANDIDATE,'rust/crates/client/ui-primitives/src/units/u131b/controls.rs')
running=git_show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u126a/running.rs')
main=git_show(CANDIDATE,'rust/apps/dsh-gpui/src/main.rs')
main45=git_show(FLEET45,'rust/apps/dsh-gpui/src/main.rs')

# Extract the production flat transcript pipeline and row interaction closure by stable markers.
def extract_pipeline(src):
    start='let width = conv::chat_content_width(column);'
    end='retain_rows_tail_within('
    return slice_between(src,start,end)
def extract_interaction(src):
    start='let process_key = match &transcript_rows[index] {'
    end='if let Row::TurnTail {'
    return slice_between(src,start,end)
def extract_settings(src):
    start='fn sync_chat_preference_rows(&mut self, cx: &mut Context<Self>) {'
    end='fn persist_setting('
    return slice_between(src,start,end)
pipeline=extract_pipeline(main); interaction=extract_interaction(main); settings=extract_settings(main)
section_equal={
 'flat_pipeline_exact_text_equal_fleet45': extract_pipeline(main45)==pipeline,
 'process_interaction_exact_text_equal_fleet45': extract_interaction(main45)==interaction,
 'chat_preference_settings_exact_text_equal_fleet45': extract_settings(main45)==settings,
}

row_reasoning=re.search(r'(?m)^    Reasoning \{\n(?:.*\n)*?    \},',transcript)
row_block=row_reasoning.group(0) if row_reasoning else ''
proj=re.search(r'BrowserAssistantBlock::Reasoning \{ text \} if !text\.trim\(\)\.is_empty\(\) => \{\n(?:.*\n)*?                    \}',transcript)
proj_block=proj.group(0) if proj else ''
text_shimmer=slice_between(controls,'pub fn text_shimmer(','#[cfg(test)]')
run_fn=slice_between(running,'pub fn render_running_status(','/// Exact running row presentation')
run_motion=slice_between(running,'pub fn render_running_status_with_motion(','#[cfg(test)]')

def line_range_for_block(text,block):
    if not block: return []
    pos=text.index(block); start=text[:pos].count('\n')+1; return [start,start+block.count('\n')]
def line_of_slice(text,src,marker):
    pos=src.index(marker); return src[:pos].count('\n')+1

checks=[]
def check(id,status,evidence,lines=None,**extra):
    checks.append({'id':id,'status':status,'evidence':evidence,'lines':lines or {},**extra})

check('D1.row_reasoning_running_field_absent','fail','Row::Reasoning contains only seq/text/language; no running bit',{
 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':line_range_for_block(transcript,row_block),'running_token_in_reasoning_variant':('running' in row_block)})
check('D1.browser_projection_drops_status','fail','BrowserAssistantBlock::Reasoning projection does not consult row.status',{
 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':line_range_for_block(transcript,proj_block),'row_status_present_in_reasoning_projection':('row.status' in proj_block)})
ln=find_line(transcript,'reasoning_row_model(text, false, open, true)')
check('D1.renderer_hardcodes_running_false','fail','reasoning_row_model(text, false, open, true) is hard-coded',{'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[ln]})
check('D2.collapsed_rows_use_static_think_icon','fail','collapsed Think rows select think-outline rather than oracle idle/hover chevron-down pair',{
 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[find_line(reasoning,'"think-outline"')], 'chevron_down_occurrences':[i+1 for i,l in enumerate(reasoning.splitlines()) if 'chevron-down' in l]})
check('D2.expanded_body_metrics_not_delta_aware','fail','expanded body remains pl 22, text 13, line-height 20 without font-delta arithmetic',{
 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs':[find_line(reasoning,'.pl(px(22.0))'),find_line(reasoning,'.text_size(px(13.0))'),find_line(reasoning,'.line_height(px(20.0))')], 'delta_in_expanded_body_block':('delta' in reasoning[reasoning.index('\n    if model.expanded {'):reasoning.index('root.into_any_element()', reasoning.index('\n    if model.expanded {'))])})
check('D2_D9.shimmer_is_opacity_pulse','fail','text_shimmer overlays duplicate text and animates opacity(delta); no translated opposed sweep/highlight masks',{
 'rust/crates/client/ui-primitives/src/units/u131b/controls.rs':[find_line(controls,'|element, delta| element.opacity(delta)')], 'translate_occurrences':[i+1 for i,l in enumerate(text_shimmer.splitlines()) if 'translate' in l], 'mask_implementation':'alpha tint only; no opposed translated masks'})
check('D3.no_nested_disclosure_reset_generation','fail','process_open_rows stores reasoning:<seq> manually toggled state and no disclosureReset equivalent exists',{
 'rust/apps/dsh-gpui/src/main.rs':[line_of_slice(interaction,main,'let process_key = match &transcript_rows[index] {')], 'disclosure_reset_occurrences':[i+1 for i,l in enumerate(main.splitlines()) if 'disclosureReset' in l or 'disclosure_reset' in l]})
check('D4.no_terminal_reason_always_open_exception','fail','the process-row retain closure has no Aborted/Interrupted/Error or always_open exception',{
 'rust/apps/dsh-gpui/src/main.rs':[line_of_slice(pipeline,main,'base_rows.retain(|row| {'),line_of_slice(pipeline,main,'let default_open = latest_completed_turn_start == Some(*control);')], 'terminal_tokens_present_in_pipeline':bools(pipeline,['Aborted','Interrupted','Error','always_open','end_reason'])})
check('D4.footer_suppression_uses_localized_label_strings','fail','replacement_status compares localized labels rather than typed end reason',{
 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'let replacement_status = label =='),find_line(transcript,'let disclosure = if replacement_status')]})
check('D8.presentation_policy_not_consumed_by_pipeline','fail','transcriptView/collapseTiming/foldedReplies are mirrored into settings rows but absent from the flat transcript filter/open-state pipeline',{
 'rust/apps/dsh-gpui/src/main.rs':{'settings_sync':[find_line(main,'fn sync_chat_preference_rows'),find_line(main,'fn persist_setting')],'pipeline_start':[line_of_slice(pipeline,main,'let width = conv::chat_content_width(column);')]},'pipeline_preference_tokens':bools(pipeline+interaction,['transcriptView','collapseTiming','foldedReplies','answerStep','presentationPolicy','groupPart','interleavedInput'])})
check('D5.running_label_lacks_tabular_numeric_shaping','fail','running label concatenates duration fragments into a plain string passed to text_shimmer; tnum shaping exists only in closed footer styled text',{
 'rust/crates/client/ui-chat/src/units/u126a/running.rs':[find_line(running,'pub fn running_status_label'),find_line(running,'.child(text_shimmer(label, true, reduced_motion, cx))')], 'tnum_occurrences_in_running_rs':[i+1 for i,l in enumerate(running.splitlines()) if 'tnum' in l or 'tabular' in l]})
check('D5.running_divider_unconditional','fail','running divider child is painted unconditionally; oracle opacity depends on preceding visible row kind',{
 'rust/crates/client/ui-chat/src/units/u126a/running.rs':[find_line(running,'.absolute()'),find_line(running,'.bg(p.alias_border_l1)')], 'divider_conditional_preceding_row_logic_present':('preced' in run_motion or 'visible row' in run_motion)})
check('D6.no_paused_input_or_connection_freeze','fail','running status API and GPUI row construction have no paused input; Utc::now is injected each render/clock tick',{
 'rust/crates/client/ui-chat/src/units/u126a/running.rs':line_range_for_block(running,run_fn), 'paused_in_signature':('paused' in run_fn), 'rust/apps/dsh-gpui/src/main.rs':{'utc_now_injection':[find_line(main,'now_ms: chrono::Utc::now().timestamp_millis()')], 'clock_interval_use':[find_line(main,'LIVE_RUN_CLOCK_INTERVAL_MS')]}})
check('D7.whale_apng_passed_to_single_frame_png_path','fail','candidate passes APNG directly to gpui::img; gpui 0.2.2 expands frames only for GIF/WebP and PNG falls through to one frame',{
 'rust/crates/client/ui-chat/src/units/u126a/running.rs':[find_line(running,'pub fn render_running_whale_tail'),find_line(running,'.child(img(RUNNING_WHALE_ASSET).size(px(size)))')], 'external_gpui':'gpui-0.2.2 src/elements/img.rs:634-689; see gpui-img-frames-excerpt.txt'})
check('D9.footer_chrome_transition_absent','fail','footer rotation and hover color are immediate GPUI state/style changes; no 100ms transition equivalent',{
 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs':[find_line(transcript,'Transformation::rotate'),find_line(transcript,'.hover(|style| style.text_color(c.alias_label_secondary))')], 'transition_tokens_near_footer':bools('\n'.join(transcript.splitlines()[2045:2112]),['100ms','Duration::from_millis(100)','transition'])})

structural={'generated_at':utc(),'candidate_commit':CANDIDATE,'fleet45_commit':FLEET45,'oracle_commit':ORACLE_COMMIT,'method':'exact candidate source through git show; snippets in candidate-key-sections.txt/oracle-key-sections.txt; no mutable checkout authority','checks':checks,'fleet45_relevant_file_comparison':comparison['files'],'main_relevant_section_exact_equality':section_equal,'interpretation':'All nine fleet45 behavioral findings remain residual if these fail checks remain present; main.rs changes are outside this lane pipeline.'}
(OUT/'static-structural-checks.json').write_text(json.dumps(structural,indent=2,sort_keys=True)+'\n')
(OUT/'relevant-source-hash-comparison.json').write_text(json.dumps(comparison,indent=2,sort_keys=True)+'\n')

# APNG identity and chunk proof without copying bytes.
def chunk_flags(data): return {x.decode():(x in data) for x in [b'acTL',b'fcTL',b'fdAT']}
oracle_asset=(ORACLE/'packages/client/ui-chat/src/client/assets/running-whale@2x.png').read_bytes()
rust_asset=git_show(CANDIDATE,'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png',True)
apng={'generated_at':utc(),'candidate_commit':CANDIDATE,'oracle':{'path':'packages/client/ui-chat/src/client/assets/running-whale@2x.png','sha256':hashlib.sha256(oracle_asset).hexdigest(),'size_bytes':len(oracle_asset),**chunk_flags(oracle_asset)},'rust_candidate':{'path':'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png','sha256':hashlib.sha256(rust_asset).hexdigest(),'size_bytes':len(rust_asset),**chunk_flags(rust_asset)},'byte_identical':oracle_asset==rust_asset,'note':'hashes computed by streaming/git show and oracle file read; binary asset bytes not copied into artifact'}
(OUT/'apng-asset-comparison.json').write_text(json.dumps(apng,indent=2,sort_keys=True)+'\n')

# Exact binary freshness verification.
manifest_path=Path('/Users/devin/dsh-fleet48-runtime/build-manifest.json')
verification={'generated_at':utc(),'manifest_path':str(manifest_path)}
try:
    manifest=json.loads(manifest_path.read_text())
    verification['manifest']=manifest
    verification['candidate_commit_exact']=manifest.get('candidate_commit')==CANDIDATE
    verification['binaries']={}
    for name in ['dsh','dsh-gpui']:
        p=Path('/Users/devin/dsh-fleet48-runtime')/name
        data=p.read_bytes(); st=p.stat(); exp=manifest['binaries'][name]
        verification['binaries'][name]={'path':str(p),'sha256':hashlib.sha256(data).hexdigest(),'expected_sha256':exp['sha256'],'size_bytes':len(data),'expected_size_bytes':exp['size'],'mtime_epoch':st.st_mtime,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'manifest_mtime':exp.get('mtime'),'verified':hashlib.sha256(data).hexdigest()==exp['sha256'] and len(data)==exp['size']}
    verification['verified']=verification['candidate_commit_exact'] and all(x['verified'] for x in verification['binaries'].values())
except Exception as exc:
    verification['verified']=False; verification['error']=str(exc)
(OUT/'binary-verification.json').write_text(json.dumps(verification,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':len(checks),'failing_checks':sum(c['status']=='fail' for c in checks),'all_non_main_identical':comparison['all_relevant_non_main_files_byte_identical'],'main_sections_equal':section_equal,'binary_verified':verification.get('verified')},indent=2,sort_keys=True))
