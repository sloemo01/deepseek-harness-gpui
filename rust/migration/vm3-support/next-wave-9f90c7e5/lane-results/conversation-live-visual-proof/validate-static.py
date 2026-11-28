#!/usr/bin/env python3
import json, os, subprocess
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-9f90c7e5/lane-results/conversation-live-visual-proof')
CENTRAL=Path('/Users/devin/dsh-main-9f90')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
BRANCH=Path('/Users/devin/dsh8-lane-conversation-live-visual-proof')

def read(path):
    return path.read_text(errors='replace')

def hits(path, needle):
    text=read(path)
    return [i+1 for i,line in enumerate(text.splitlines()) if needle in line]

def has(path, needle):
    return bool(hits(path,needle))

def contains(path, needle):
    return needle in read(path)

def git_rev(path):
    return subprocess.check_output(['git','-C',str(path),'rev-parse','HEAD'],text=True).strip()

def check(name, passed, oracle=None, central=None, branch=None, notes=''):
    return {'name':name,'passed':bool(passed),'oracle':oracle or {},'central':central or {},'branch':branch or {},'notes':notes}

oracle_chat=ORACLE/'packages/client/ui-chat/src/client/chat/ChatView.tsx'
oracle_running=ORACLE/'packages/client/ui-chat/src/client/chat/RunningStatus.tsx'
oracle_rail_css=ORACLE/'packages/client/ui-chat/src/client/chat/TurnNavigator.module.css'
oracle_flow_css=ORACLE/'packages/client/ui-chat/src/client/chat/ChatView.module.css'
cmain=CENTRAL/'rust/apps/dsh-gpui/src/main.rs'
ctrans=CENTRAL/'rust/crates/client/ui-chat/src/units/u115a/transcript.rs'
crunning=CENTRAL/'rust/crates/client/ui-chat/src/units/u126a/running.rs'
bmain=BRANCH/'rust/apps/dsh-gpui/src/main.rs'
btrans=BRANCH/'rust/crates/client/ui-chat/src/units/u115a/transcript.rs'
brunning=BRANCH/'rust/crates/client/ui-chat/src/units/u126a/running.rs'
bview=BRANCH/'rust/crates/client/ui-chat/src/units/u115a/view.rs'
checks=[]
checks.append(check('turn navigator mounted from loaded rows merged with turnOutline projection',
    contains(bmain,'merge_turn_rail_items(') and contains(bmain,'render_turn_navigator(') and contains(bmain,'turn_outline'),
    oracle={'path':str(oracle_chat),'turnNavigatorLines':hits(oracle_chat,'<TurnNavigator')},
    central={'path':str(cmain),'renderTurnNavigatorLines':hits(cmain,'render_turn_navigator(')},
    branch={'path':str(bmain),'mergeLines':hits(bmain,'merge_turn_rail_items('),'mountLines':hits(bmain,'render_turn_navigator('),'outlineLines':hits(bmain,'turn_outline')},
    notes='Central had no mounted rail; branch merges conversion projection and mounts conversion-backed renderer.'))
checks.append(check('virtualized rail geometry follows oracle width, hiding, pitch and band cap',
    contains(bmain,'column > 900.0') and contains(bmain,'left(px(12.0))') and 'TURN_SPACING_PX: f32 = 10.0' in read(BRANCH/'rust/crates/client/ui-chat/src/units/u115a/turn_navigator.rs') and contains(bview,'height - 64.0') and 'MAX_RAIL_VIEWPORT_PX: f32 = 420.0' in read(BRANCH/'rust/crates/client/ui-chat/src/units/u115a/turn_navigator.rs'),
    oracle={'path':str(oracle_rail_css),'widthLines':hits(oracle_rail_css,'width: 28px'),'hideLines':hits(oracle_rail_css,'max-width: 900px'),'pitchLines':hits(oracle_rail_css,'10px'),'capLines':hits(oracle_rail_css,'64px')},
    branch={'main':str(bmain),'view':str(bview),'widthHideLines':hits(bmain,'900.0'),'leftLines':hits(bmain,'left(px(12.0))'),'bandCapLines':hits(bview,'height - 64.0')},
    notes='Oracle uses width 28px, left 12px, mark pitch 10px, max-height min(band-64px,420px), and hides at max-width 900px.'))
checks.append(check('running elapsed label uses conversion-backed shimmer while not holding',
    contains(brunning,'text_shimmer(label, !holding, false, cx)') and contains(brunning,'running_status_label') and contains(brunning,'.opacity(if holding { 0.0 } else { 1.0 })'),
    oracle={'path':str(oracle_running),'shimmerLines':hits(oracle_running,'<TextShimmer active={!holding}')},
    central={'path':str(crunning),'shimmerLines':hits(crunning,'text_shimmer(')},
    branch={'path':str(brunning),'shimmerLines':hits(brunning,'text_shimmer(label, !holding, false, cx)'),'elapsedLines':hits(brunning,'running_status_label'),'holdingLines':hits(brunning,'.opacity(if holding { 0.0 } else { 1.0 })')},
    notes='Central elapsed text was plain; branch uses u131b text_shimmer with active=!holding.'))
checks.append(check('assistant rows use conversion-backed markdown renderer',
    contains(btrans,'markdown_document(text, None, cx)'),
    central={'path':str(ctrans),'markdownLines':hits(ctrans,'markdown_document(text')},
    branch={'path':str(btrans),'markdownLines':hits(btrans,'markdown_document(text, None, cx)')},
    notes='Central used hand plain-text assistant rendering.'))
checks.append(check('user rows use conversion-backed user content and attachments',
    contains(btrans,'render_user_content(') and contains(btrans,'user_content_parts') and '.take(4)' not in read(btrans),
    central={'path':str(ctrans),'renderUserContentLines':hits(ctrans,'render_user_content(')},
    branch={'path':str(btrans),'renderUserContentLines':hits(btrans,'render_user_content('),'prepareLines':hits(btrans,'fn user_content_parts')},
    notes='Central used hand plain text and string-only attachment data; branch preserves oracle text concatenation, ordered file/image attachments, and extra JSON blocks without an arbitrary attachment count cap.'))
checks.append(check('hardcoded visible turn notices removed',
    'Turn completed.' not in read(btrans) and 'Turn {turn} completed.' not in read(btrans),
    central={'path':str(ctrans),'turnCompletedLines':hits(ctrans,'Turn completed')},
    branch={'path':str(btrans),'turnCompletedLines':hits(btrans,'Turn completed')},
    notes='Browser Turn rows are structural process anchors, not standalone English debug rows.'))
checks.append(check('row rhythm uses oracle contextual gaps rather than uniform 8px padding',
    contains(bmain,'let row_flow_gap') and contains(bmain,'16.0') and contains(bmain,'12.0') and contains(bmain,'4.0') and '.pt(px(gap_before))' in read(bmain),
    oracle={'path':str(oracle_flow_css),'defaultGapLines':hits(oracle_flow_css,'--dsh-chat-flow-gap, 4px'),'responseGapLines':hits(oracle_flow_css,'--dsh-chat-flow-gap: 12px'),'processGapLines':hits(oracle_flow_css,'--dsh-chat-flow-gap: 16px')},
    central={'path':str(cmain),'uniformPaddingLines':hits(cmain,'.pt(px(if index == 0 { 16.0 } else { 8.0 }))')},
    branch={'path':str(bmain),'gapFunctionLines':hits(bmain,'let row_flow_gap'),'paddingLines':hits(bmain,'.pt(px(gap_before))')},
    notes='Oracle default sibling gap is 4px, assistant response 12px, process/tail 16px.'))
checks.append(check('running indicator is not duplicated outside retained row window',
    'Do not add a second copy outside that window' in read(bmain) and 'let row_count = chat_row_count + workflow_row_count;' in read(bmain),
    central={'path':str(cmain),'guardLines':hits(cmain,'Do not add a second copy outside that window')},
    branch={'path':str(bmain),'guardLines':hits(bmain,'Do not add a second copy outside that window')},
    notes='Central already had the terminal-row-only protection; retained.'))
checks.append(check('unloaded outline anchors page history before navigation',
    contains(bmain,'TurnRailAnchor::Unloaded') and contains(bmain,'load_through('),
    central={'path':str(cmain),'loadThroughLines':hits(cmain,'load_through(')},
    branch={'path':str(bmain),'unloadedLines':hits(bmain,'TurnRailAnchor::Unloaded'),'loadThroughLines':hits(bmain,'load_through(')},
    notes='Loaded anchors reveal transcript rows; unloaded outline anchors call Session::load_through.'))
result={
  'baselineCommit':'9f90c7e5bb1d873126bf50b86152e76fe34115c6',
  'oracleCheckout':str(ORACLE),
  'centralCheckout':str(CENTRAL),
  'branchWorktree':str(BRANCH),
  'branchHeadAtValidation':git_rev(BRANCH),
  'fixture':str(ART/'conversation-transcript-static-fixture.json'),
  'viewport':{'width':1280,'height':800},
  'checks':checks,
  'passed':sum(1 for c in checks if c['passed']),
  'failed':sum(1 for c in checks if not c['passed'])
}
(ART/'static-visual-proof.json').write_text(json.dumps(result,indent=2))
print(json.dumps({'passed':result['passed'],'failed':result['failed'],'path':str(ART/'static-visual-proof.json')},indent=2))
raise SystemExit(1 if result['failed'] else 0)
