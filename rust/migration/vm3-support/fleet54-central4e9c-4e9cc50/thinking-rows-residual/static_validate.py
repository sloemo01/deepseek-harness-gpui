#!/usr/bin/env python3
"""Exact-commit static validation helpers for fleet54 thinking-rows-residual.
Reads candidate bytes only through git show at 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057.
"""
import hashlib, json, os, pathlib, subprocess
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/thinking-rows-residual')
GPUI = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
CAND = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
FLEET53 = '6839679c8d6163bd9a392e397c242a1b385b661f'
PREV = '94dca89161d346718661593dcac0d0b06be36273'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit, path):
    p = subprocess.run(['git','-C',GPUI,'show',f'{commit}:{path}'], capture_output=True)
    if p.returncode: return None
    return p.stdout
def text(commit, path):
    b=git_show(commit,path)
    return None if b is None else b.decode('utf-8',errors='replace')
def sha(b): return hashlib.sha256(b).hexdigest()
def excerpt(src, start, end):
    lines=src.splitlines()
    return '\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(start,min(end,len(lines))+1))
def oracle_text(path): return (ORACLE/path).read_text(errors='replace')
def oracle_excerpt(path, ranges):
    src=oracle_text(path)
    return '\n\n'.join(f'-- lines {a}-{b}\n'+excerpt(src,a,b) for a,b in ranges)

candidate_ranges = {
 'rust/crates/client/ui-chat/src/browser.rs': [(199,306)],
 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs': [(80,103),(539,561),(917,964),(1619,1640),(1928,1990),(2047,2129)],
 'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs': [(1,222)],
 'rust/crates/client/ui-chat/src/units/u126a/running.rs': [(1,97)],
 'rust/crates/client/ui-primitives/src/units/u131b/controls.rs': [(524,557)],
 'rust/apps/dsh-gpui/src/main.rs': [(1049,1084),(1230,1327),(7600,7736),(19367,19395),(19776,19830),(20043,20086)],
 'rust/crates/client/ui-core/src/chat/format.rs': [(125,153),(186,229)],
}
oracle_ranges = {
 'packages/client/ui-chat/src/client/chat/ReasoningRow.tsx': [(12,33),(49,112)],
 'packages/client/ui-chat/src/client/chat/ReasoningRow.module.css': [(1,77)],
 'packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx': [(97,108)],
 'packages/client/ui-primitives/src/DisclosureRow.tsx': [(74,117)],
 'packages/client/ui-primitives/src/DisclosureRow.module.css': [(30,115)],
 'packages/client/ui-primitives/src/TextShimmer.tsx': [(37,55)],
 'packages/client/ui-primitives/src/TextShimmer.module.css': [(34,77)],
 'packages/client/ui-chat/src/client/chat/RunningStatus.tsx': [(25,45)],
 'packages/client/ui-chat/src/client/chat/ChatFlow.tsx': [(91,99)],
 'packages/client/ui-chat/src/client/chat/ChatView.module.css': [(218,317)],
 'packages/client/ui-chat/src/client/chat/RunningWhaleTail.tsx': [(1,18)],
 'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx': [(18,59)],
 'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css': [(1,61)],
 'packages/client/ui-chat/src/client/chat/message-chrome.ts': [(47,64)],
 'packages/client/ui-chat/src/client/presentation-policy.ts': [(1,109)],
 'packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx': [(55,131)],
 'packages/client/ui-chat/src/client/stores.ts': [(28,44)],
 'packages/client/ui-chat/src/client/contract/turn-process.ts': [(49,58)],
}

sources={p:text(CAND,p) for p in candidate_ranges}
missing=[p for p,s in sources.items() if s is None]
if missing: raise SystemExit('missing candidate files: '+repr(missing))
with (OUT/'candidate-source-excerpts.txt').open('w') as f:
    f.write(f'candidate {CAND} exact git-show excerpts; generated {utc()}\n')
    for p,ranges in candidate_ranges.items():
        f.write(f'\n===== {p}\n')
        src=sources[p]
        for a,b in ranges: f.write(f'-- lines {a}-{b}\n{excerpt(src,a,b)}\n')
with (OUT/'oracle-source-excerpts.txt').open('w') as f:
    oc=subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip()
    f.write(f'TypeScript oracle commit {oc} exact working-tree excerpts; generated {utc()}\n')
    for p,ranges in oracle_ranges.items(): f.write(f'\n===== {p}\n{oracle_excerpt(pathlib.Path(p),ranges)}\n')

transcript=sources['rust/crates/client/ui-chat/src/units/u115a/transcript.rs']
reasoning=sources['rust/crates/client/ui-chat/src/units/u116b/reasoning.rs']
running=sources['rust/crates/client/ui-chat/src/units/u126a/running.rs']
controls=sources['rust/crates/client/ui-primitives/src/units/u131b/controls.rs']
main=sources['rust/apps/dsh-gpui/src/main.rs']
browser=sources['rust/crates/client/ui-chat/src/browser.rs']
assistant=text(CAND,'rust/crates/client/ui-chat/src/units/u115a/assistant.rs')

def count_src(path, needle):
    src=text(CAND,path) or ''
    return src.count(needle)
checks={
 'D1_row_reasoning_has_no_running_field': 'Reasoning {' in transcript and 'pub enum Row' in transcript and 'running' not in transcript.split('Reasoning {',1)[1].split('}',1)[0].lower(),
 'D1_browser_reasoning_block_has_no_status_or_running': 'Reasoning {\n        text: String,\n    }' in browser,
 'D1_projection_emits_reasoning_without_row_status': 'BrowserAssistantBlock::Reasoning' in transcript and 'language: lang.to_owned()' in transcript,
 'D1_production_hardcodes_running_false': 'reasoning_row_model(text, false, open, true)' in transcript,
 'D1_running_capable_helper_has_no_gpui_shell_caller': count_src('rust/apps/dsh-gpui/src/main.rs','render_assistant_markdown') == 0,
 'D2_reasoning_renderer_has_no_text_shimmer_call': 'text_shimmer' not in reasoning,
 'D2_summary_still_text_ellipsis_when_running': '.text_ellipsis()' in reasoning and '.when(model.running' in reasoning,
 'D2_static_think_icon_no_hover_chevron': 'icon("think-outline")' in reasoning and 'chevron' not in reasoning.lower(),
 'D2_fixed_expanded_body_geometry': '.pl(px(22.0))' in reasoning and '.text_size(px(13.0))' in reasoning and '.line_height(px(20.0))' in reasoning,
 'D3_no_disclosure_reset_symbol_in_shell': 'disclosure_reset' not in main and 'disclosureReset' not in main,
 'D3_nested_reasoning_key_is_plain_seq': 'Row::Reasoning { seq, .. } => Some(format!("reasoning:{seq}"))' in main,
 'D4_terminal_always_open_present': 'let always_open = matches!' in main and 'NativeTurnEndReason::Error | NativeTurnEndReason::Aborted | NativeTurnEndReason::Interrupted' in main and 'let turn_open = always_open' in main,
 'D5_running_renderer_has_no_text_shimmer': 'text_shimmer' not in running,
 'D5_running_renderer_plain_label': '.child(div().min_w_0().child(label))' in running,
 'D5_no_tabular_numeric_feature_in_running_renderer': 'tnum' not in running and 'FontFeatures' not in running,
 'D5_divider_is_unconditional_static_alias': '.bg(p.alias_border_l1)' in running and running.count('opacity(0.0)') == 1 and 'nth-last-child' not in running,
 'D6_no_paused_parameter_or_freeze': 'paused' not in running and 'Utc::now().timestamp_millis()' in main,
 'D6_clock_predicate_only_session_running': 'if session_running && !self.running_clock_active.get()' in main,
 'D7_whale_rest_path_unused_outside_declaration': count_src('rust/crates/client/ui-chat/src/units/u126a/running.rs','RUNNING_WHALE_REST_PATH') == 1,
 'D7_direct_static_img_asset': '.child(img(RUNNING_WHALE_ASSET).size(px(size)))' in running,
 'D8_no_presentation_policy_in_gpui_shell': 'presentation_policy_for' not in main and 'ChatPresentationPolicy' not in main,
 'D8_settings_are_only_synced_to_settings_row': 'self.transcript_settings.update' in main and 'view.folded_replies = folded_replies' in main,
 'D8_flat_pipeline_policy_free_filter': 'base_rows = completed_process_rows' in main and 'chat_locale' in main,
 'D9_shimmer_primitive_is_opacity_pulse': '.with_animation(' in controls and 'element.opacity(delta)' in controls,
 'D9_turn_chevron_has_no_animation_transition': '.with_transformation' in transcript and 'transition' not in transcript[transcript.find('Row::TurnStatus'):transcript.find('Row::TurnStatus')+5000],
}
(OUT/'static-structural-checks.json').write_text(json.dumps({'generated_at':utc(),'candidate_commit':CAND,'checks':checks,'all_expected_defect_shapes_present':all(v for k,v in checks.items() if not k.startswith('D4_')),'notes':'Boolean true means the exact source shape supporting the matrix row was found; D4 true is the fixed always-open shape.'},indent=2,sort_keys=True)+'\n')

files=['rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u116b/reasoning.rs','rust/crates/client/ui-chat/src/units/u126a/running.rs','rust/crates/client/ui-chat/src/units/u115a/assistant.rs','rust/crates/client/ui-primitives/src/units/u131b/controls.rs','rust/crates/client/ui-core/src/chat/format.rs','rust/crates/client/ui-chat/src/browser.rs','rust/apps/dsh-gpui/src/main.rs']
hashes={}
for p in files:
    hashes[p]={}
    for label,commit in [('fleet45_central028',PREV),('candidate',CAND)]:
        b=git_show(commit,p)
        hashes[p][label]=None if b is None else {'sha256':sha(b),'bytes':len(b)}
    hashes[p]['changed_from_fleet45']= (hashes[p]['fleet45_central028'] or {}).get('sha256') != (hashes[p]['candidate'] or {}).get('sha256')
    b52=git_show(FLEET53,p)
    hashes[p]['fleet53_central6839']=None if b52 is None else {'sha256':sha(b52),'bytes':len(b52)}
    hashes[p]['byte_identical_to_fleet53']= b52 == git_show(CAND,p)
(OUT/'relevant-source-hash-comparison.json').write_text(json.dumps({'generated_at':utc(),'files':hashes},indent=2,sort_keys=True)+'\n')

# APNG asset comparison and chunk facts.
oracle_asset=(ORACLE/'packages/client/ui-chat/src/client/assets/running-whale@2x.png').read_bytes()
rust_asset=git_show(CAND,'rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png')
import struct
def apng(b):
    pos=8; frames=0; actl=None
    while pos+8<=len(b):
        n=struct.unpack('>I',b[pos:pos+4])[0]; typ=b[pos+4:pos+8]
        dat=b[pos+8:pos+8+n]
        if typ==b'acTL': actl=struct.unpack('>II',dat[:8])
        if typ==b'fcTL': frames+=1
        pos += n+12
    return {'frames':frames,'acTL':actl}
asset={'generated_at':utc(),'oracle_sha256':sha(oracle_asset),'candidate_sha256':sha(rust_asset),'byte_identical':oracle_asset==rust_asset,'bytes':len(oracle_asset),'apng':apng(oracle_asset)}
(OUT/'apng-asset-comparison.json').write_text(json.dumps(asset,indent=2,sort_keys=True)+'\n')

# Runtime binary verification (no launch here).
manifest_path=pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json')
verification={'generated_at':utc(),'manifest':str(manifest_path)}
try:
    manifest=json.loads(manifest_path.read_text())
    verification['manifest_candidate_commit']=manifest.get('candidate_commit')
    verification['manifest_built_at']=manifest.get('built_at')
    verification['files']={}
    for name,meta in manifest.get('files',{}).items():
        path=pathlib.Path(manifest.get('target_dir','/tmp'))/'release'/name
        if not path.exists(): path=pathlib.Path('/Users/devin/dsh-fleet54-runtime')/name
        data=path.read_bytes(); st=path.stat()
        verification['files'][name]={'path':str(path),'sha256':sha(data),'expected_sha256':meta.get('sha256'),'size':len(data),'expected_size':meta.get('size'),'mtime_epoch':st.st_mtime,'manifest_mtime':meta.get('mtime'),'verified':sha(data)==meta.get('sha256') and len(data)==meta.get('size')}
    verification['verified']=manifest.get('candidate_commit')==CAND and all(x['verified'] for x in verification['files'].values())
except Exception as e:
    verification['verified']=False; verification['error']=str(e)
(OUT/'binary-verification.json').write_text(json.dumps(verification,indent=2,sort_keys=True)+'\n')
print(json.dumps({'static_checks':len(checks),'binary_verified':verification.get('verified'),'asset_identical':asset['byte_identical'],'apng_frames':asset['apng']['frames']},sort_keys=True))
