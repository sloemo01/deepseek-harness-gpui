#!/usr/bin/env python3
"""Mechanical exact-source oracle/candidate comparison for composer-submit-draft-paste."""
import datetime, json, pathlib, subprocess
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/composer-submit-draft-paste')

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def gitshow(path):
    return subprocess.run(['git','show',f'{COMMIT}:{path}'],cwd=RUST,text=True,capture_output=True,check=True).stdout
def oracle(path): return (ORACLE/path).read_text()
def line(text, needle):
    for n,s in enumerate(text.splitlines(),1):
        if needle in s: return n
    return None
def fact(text, needle, preferred=None):
    matches=[n for n,s in enumerate(text.splitlines(),1) if needle in s]
    selected=None
    if matches:
        selected=min(matches, key=lambda n: (abs(n-preferred) if preferred is not None else n, n))
    return {'present': bool(matches), 'line': selected, 'all_matching_lines': matches, 'pattern': needle}

c={
 'main': gitshow('rust/apps/dsh-gpui/src/main.rs'),
 'input_bar': gitshow('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs'),
 'composer': gitshow('rust/crates/ui-prelude/src/composer_view.rs'),
 'draft': gitshow('rust/crates/client/ui-core/src/composer/draft_state.rs'),
 'session': gitshow('rust/crates/api/session-controller/src/units/u003/session.rs'),
}
o={
 'machine': oracle('packages/client/ui-conversation/src/client/input/machine.ts'),
 'inputbar': oracle('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx'),
 'contenteditable': oracle('packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx'),
 'viewbinding': oracle('packages/client/ui-conversation/src/client/input/editor/view-binding.ts'),
 'runtime': oracle('packages/client/ui-conversation/src/client/input/editor/runtime.ts'),
 'keymap': oracle('packages/client/ui-conversation/src/client/input/editor/keymap.ts'),
 'facade': oracle('packages/client/ui-conversation/src/client/input/facade.ts'),
 'stores': oracle('packages/client/ui-conversation/src/client/stores.ts'),
 'views': oracle('packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx'),
}
rows=[]
def row(behavior, oracle_facts, candidate_facts, verdict, defect):
    rows.append({'behavior':behavior,'oracle_facts':oracle_facts,'candidate_facts':candidate_facts,'verdict':verdict,'defect':defect})

row('in-flight draft immutable/read-only',[
 {'ref':'machine.ts:139','fact':fact(o['machine'],"if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []")},
 {'ref':'InputBar.tsx:162-171,493','fact':fact(o['inputbar'],'editable={editable}')},
 {'ref':'ComposerContentEditable.tsx:34-42','fact':fact(o['contenteditable'],'editor.setEditable(editable)')},
],[
 {'ref':'input_bar.rs:159-166,545-550,619-621','fact':fact(c['input_bar'],'input.set_can_submit(move |_| submit_gate.get());')},
 {'ref':'composer_view.rs:21-34,171-205','fact':{'present': ('editable' in c['composer'] or 'readonly' in c['composer'].lower()), 'line': None, 'pattern':'editable/readonly state in ComposerInput'}},
 {'ref':'composer_view.rs:171-205','fact':fact(c['composer'],'changed = self.draft.delete(horizontal(key == "backspace"));')},
],'fail', 'D1')
row('in-flight paste refused',[
 {'ref':'view-binding.ts:165-168','fact':fact(o['viewbinding'],'if (gate.current.machineBusy || gate.current.locked) return',166)},
],[
 {'ref':'composer_view.rs:203-206','fact':fact(c['composer'],'if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())')},
 {'ref':'composer_view.rs','fact':{'present': ('machine_busy' in c['composer'] or 'locked' in c['composer']), 'line': None, 'pattern':'machine_busy/locked paste gate'}},
],'fail','D1')
row('paste strips reference placeholders',[
 {'ref':'runtime.ts:47,252-254','fact':fact(o['runtime'],'REFERENCE_PLACEHOLDER_RE')},
 {'ref':'runtime.ts:252-254','fact':fact(o['runtime'],'const clean = text.replace(REFERENCE_PLACEHOLDER_RE, \'\')',253)},
],[
 {'ref':'composer_view.rs:203-206','fact':fact(c['composer'],'changed = self.draft.insert(&text);')},
 {'ref':'draft_state.rs:173-178','fact':fact(c['draft'],'let text = text.replace("\\r\\n", "\\n").replace(\'\\r\', "\\n");',176)},
 {'ref':'draft_state.rs','fact':{'present': ('fffc' in c['draft'].lower() or 'e100' in c['draft'].lower()), 'line': None, 'pattern':'U+FFFC/U+E100 sanitizer'}},
],'fail','D3')
row('mixed image/file+text paste preserves both',[
 {'ref':'keymap.ts:342-358','fact':fact(o['keymap'],'const { files, directories } = clipboardFiles(clipboardData)')},
 {'ref':'keymap.ts:347-356','fact':fact(o['keymap'],'handlers.intakeFiles(files, directories.size === 0 ? undefined : directories)')},
],[
 {'ref':'composer_view.rs:15-19,203-206','fact':fact(c['composer'],'and_then(|item| item.text())',204)},
 {'ref':'input_bar.rs:477-496','fact':{'present': ('PasteFiles' in c['input_bar'] or 'PasteImages' in c['input_bar']), 'line': None, 'pattern':'PasteFiles/PasteImages event'}},
],'fail','D5')
row('accepted ordinary submission clears committed draft while preserving pure suffix',[
 {'ref':'machine.ts:205-216','fact':fact(o['machine'],"const effects: InputEffect[] = ev.ok ? [{ type: 'commit-draft', retainSuffixOf: null }] : []")},
 {'ref':'facade.ts:801-814','fact':fact(o['facade'],'clearCommittedDraft')},
],[
 {'ref':'main.rs:13515-13523','fact':fact(c['main'],'if admitted && this.composer_draft_text(cx) == draft_text')},
],'fail','D2')
row('command transaction uses submitting phase, attachments, and clears only after success',[
 {'ref':'machine.ts:138-145','fact':fact(o['machine'],"this.phase = 'submitting'")},
 {'ref':'machine.ts:185-203','fact':fact(o['machine'],"const effects: InputEffect[] = [{ type: 'commit-draft', retainSuffixOf: flight.attempt.draftSnapshot }]")},
 {'ref':'facade.ts:911-950','fact':fact(o['facade'],'claim.submit(args, this.deps.actx, attachments)')},
],[
 {'ref':'main.rs:12134-12154','fact':fact(c['main'],'session.command(line).await')},
 {'ref':'main.rs:12134-12154','fact':{'present':'InputPhase' in c['main'][c['main'].find('fn execute_command_line'):c['main'].find('fn handle_command_menu_key')], 'line':None, 'pattern':'InputPhase in execute_command_line'}},
 {'ref':'main.rs:12141-before-12147','fact':{'present': c['main'].find('input.set_draft(Draft::new(""), cx);', c['main'].find('fn execute_command_line')) < c['main'].find('session.command(line).await', c['main'].find('fn execute_command_line')), 'line':12141, 'pattern':'clear before await'}},
],'fail','D4')
row('per-session drafts survive switch/reload',[
 {'ref':'stores.ts:22-35,43-55','fact':fact(o['stores'],'persist: CONVERSATION_STORE_KEY')},
 {'ref':'DefaultConversationViews.tsx:25-30','fact':fact(o['views'],'bindDraftPersistence(actions.setDraft)')},
 {'ref':'facade.ts:346-349,726-731,974-978','fact':fact(o['facade'],'this.persistDraft?.(draft)')},
],[
 {'ref':'main.rs:18889-18890','fact':fact(c['main'],'draft_rev: 0')},
 {'ref':'main.rs','fact':{'present': ('u125a' in c['main'] or 'create_conversation_store' in c['main'] or 'read_conversation_draft' in c['main']), 'line':None, 'pattern':'u125a/create_conversation_store/read_conversation_draft integration'}},
],'fail','D6')

out={'generated_utc':utc(),'candidate_commit':COMMIT,'oracle_head':subprocess.run(['git','rev-parse','HEAD'],cwd=ORACLE,text=True,capture_output=True,check=True).stdout.strip(),'rows':rows}
(ART/'oracle-candidate-mechanical-comparison.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
print(json.dumps({'rows':len(rows),'artifact':str(ART/'oracle-candidate-mechanical-comparison.json')}))
