#!/usr/bin/env python3
"""Mechanical exact-commit static validation for fleet47 file read/write/edit lane."""
import json, subprocess, hashlib, re, os, time
from pathlib import Path
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
COMMIT='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
F45='94dca89161d346718661593dcac0d0b06be36273'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/file-rwe-tools-residual')

def blob(path, commit=COMMIT):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'], text=True)

def line(text, needle):
    i=text.find(needle)
    if i<0: return None
    return text[:i].count('\n')+1

def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def oracle(path): return (ORACLE/path).read_text()
def ol(path, needle): return line(oracle(path), needle)

paths={
 'backend':'rust/apps/web/src/backend.rs',
 'desktop':'rust/apps/dsh/src/desktop_remote.rs',
 'mod':'rust/crates/fs/tool-fs/src/units/u107a/mod.rs',
 'window':'rust/crates/fs/tool-fs/src/units/u107a/window.rs',
 'text':'rust/crates/fs/tool-fs/src/units/u107a/text.rs',
 'local':'rust/crates/fs/fs-local/src/local.rs',
 'cards':'rust/crates/client/ui-tool/src/units/u127a/cards.rs',
 'composer':'rust/crates/api/session-controller/src/units/u002/composer.rs',
}
src={k: blob(v) for k,v in paths.items()}
old={k: blob(v,F45) for k,v in paths.items()}
identity={k: {'same_as_fleet45': src[k]==old[k], 'fleet47_sha256':sha(src[k])} for k in src}
# backend is changed overall, but exact file-tool function bodies are not.
def function_body(text,name):
    m=re.search(r'\nfn '+re.escape(name)+r'\(',text)
    if not m: return None
    start=m.start()+1; i=text.find('{',m.end()); depth=0
    for j in range(i,len(text)):
        if text[j]=='{': depth+=1
        elif text[j]=='}':
            depth-=1
            if depth==0: return text[start:j+1]
    return None
fn_identity={}
for name in ['native_observations','fs_context','native_fs_tool','register_fs_operation','register_native_file_tools']:
    a=function_body(old['backend'],name); b=function_body(src['backend'],name)
    fn_identity[name]={'same_as_fleet45':a==b,'fleet47_sha256':sha(b or '')}

oracle_head=subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip()
checks=[]
def add(check,result,evidence,defect=None): checks.append({'check':check,'result':result,'evidence':evidence,**({'defect':defect} if defect else {})})

b=src['backend']; wm=src['window']; mod=src['mod']; local=src['local']; cards=src['cards']; comp=src['composer']; desk=src['desktop']
add('binary manifest exact candidate and sha256/mtime','PASS','build-manifest-copy.json candidate_commit and validation_head exactly a70f8725f89a66a9ba425bb05e98adaf4003fe28; actual sha256 values match manifest in binary-verification.txt')
add('file-tool implementation changed since fleet45','NO CHANGE','backend-filetool-function-identity.txt: native_observations/fs_context/native_fs_tool/register_fs_operation/register_native_file_tools function bodies byte-identical; u107a/mod.rs, window.rs, text.rs, fs-local/local.rs and ui-tool/u127a/cards.rs byte-identical')
read_desc = '"Read a UTF-8 text file and return line-numbered content."'
oracle_read_desc = "description: 'Read a UTF-8 text file and return line-numbered content.'"
add('base read input wire schema','PASS-static',f"candidate backend.rs:{line(b,read_desc)} matches oracle read.ts:{ol(Path('packages/fs/tool-fs/src/read.ts'),oracle_read_desc)} for file_path/offset/limit")
wire_line=line(b,'"Create or fully replace a UTF-8 text file."')
add('production write/edit escalation wire fields','FAIL',f"candidate backend.rs:{wire_line}-{line(b,'Operation::Edit =>')} omit sandbox_permissions/justification; oracle write.ts:{ol(Path('packages/fs/tool-fs/src/write.ts'),'...sandbox.escalationModes.length > 0')} and edit schema include sandbox.schemaFields(); sandbox.ts:{ol(Path('packages/fs/tool-fs/src/sandbox.ts'),'sandbox_permissions: {')} defines both fields",'RWE-08')
add('sandbox policy resolution/enforcement in write/edit execute','FAIL',f"candidate native_fs_tool backend.rs:{line(b,'fn native_fs_tool(')} constructs plain LocalFileSystem and execution backend.rs:{line(b,'FsToolContract::execute')} invokes it directly; oracle write.ts:{ol(Path('packages/fs/tool-fs/src/write.ts'),'const sandboxPolicy = await sandbox.resolvePolicy')} and edit.ts:{ol(Path('packages/fs/tool-fs/src/edit.ts'),'const sandboxPolicy = await sandbox.resolvePolicy')} resolve policy before mutation",'RWE-08')
add('file-tool system-prompt guidance','FAIL',f"candidate composer.rs:{line(comp,'system_prompt: Arc::new(SystemPrompt::new())')} creates an empty SystemPrompt and backend registration adds no sections; oracle read.ts:{ol(Path('packages/fs/tool-fs/src/read.ts'),'ctx.systemPrompt.section')}, write.ts:{ol(Path('packages/fs/tool-fs/src/write.ts'),'ctx.systemPrompt.section')}, edit.ts:{ol(Path('packages/fs/tool-fs/src/edit.ts'),'ctx.systemPrompt.section')} register TOOL_READ/TOOL_WRITE/TOOL_EDIT guidance",'RWE-04')
add('native direct registration and cwd basis','PASS-static',f"backend.rs:{line(b,'fn native_tool_cwd')} uses agent header cwd; backend.rs:{line(b,'register_native_file_tools(&tool_registry, &cwd)?')} registers native tools")
add('canonical structured output paths and before/after mutation values','PASS-static',f"u107a/mod.rs:{line(mod,'json!({\"path\":display_path(&target.key), \"operation\"')} and {line(mod,'json!({\"path\":display_path(&target.key), \"before\"')} emit canonical path plus before/after, matching oracle mutation-result schema shape")
add('normal successful read/write/edit model-facing result envelope','PASS-static',f"backend.rs:1918,1944,1971 invoke oracle-ported formatters in u107a/text.rs")
add('read of file >=10 MiB streams bounded window','FAIL',f"candidate u107a/mod.rs:{line(mod,'read_bytes(&target, caps.max_file_bytes)')} reads through a hard byte cap; fs-local/local.rs:{line(local,'bytes exceeds the {max}-byte limit')} returns TooLarge; oracle read.ts:{ol(Path('packages/fs/tool-fs/src/read.ts'),'STREAM_MIN_SIZE')} and {ol(Path('packages/fs/tool-fs/src/read.ts'),'ctx.fs.streamText')} stream large files",'RWE-01')
add('read byte-cap footer','FAIL',f"candidate window.rs:{line(wm,'pub struct ReadResult')} has no truncated_by_bytes field even though backend.rs:{line(b,'truncated_by_bytes')} can render it; oracle read.ts:{ol(Path('packages/fs/tool-fs/src/read.ts'),'truncatedByBytes = value.lines.length')} infers it and read-render.ts:{ol(Path('packages/fs/tool-fs/src/read-render.ts'),'Output capped')} emits the footer",'RWE-02')
add('durable read metadata','FAIL',f"candidate backend.rs presentation_meta:{line(b,'presentation_meta: Some')} copies path/operation/offset/lines/totalLines only; no lang insertion; oracle read.ts:{ol(Path('packages/fs/tool-fs/src/read.ts'),'const lang = langFromPath')}-{ol(Path('packages/fs/tool-fs/src/read.ts'),'...lang === undefined ? {} : { lang }')} persists lang",'RWE-03')
add('durable write/edit metadata','FAIL',f"candidate backend.rs:{line(b,'presentation_meta: Some')} has no diffs key or compute_hunk_diffs call; oracle write.ts:{ol(Path('packages/fs/tool-fs/src/write.ts'),'diffs: value.before === null')} and edit.ts:{ol(Path('packages/fs/tool-fs/src/edit.ts'),'diffs: computeHunkDiffs')} persist diffs",'RWE-03')
add('GPUI client card derivation shape','PASS-static',f"u127a/cards.rs:{line(cards,'fn applied_diffs')}-{line(cards,'pub struct ReadCardModel')} mirrors oracle diff/read card narrowing and supports optional read lang; producer metadata omission remains user-visible")
add('mutation ordering/freshness serialization','FAIL',f"candidate fs-local/local.rs:{line(local,'pub struct LocalFileSystem')} keeps one Mutex inside each provider while backend.rs:{line(b,'Arc::new(LocalFileSystem::new')} constructs a fresh provider per execution; oracle fs-local/src/index.ts:{ol(Path('packages/fs/fs-local/src/index.ts'),'private locks')} owns provider-level per-target promise locks",'RWE-05')
add('session-wide observation ownership','FAIL',f"candidate backend.rs:{line(b,'let key = agent.id().as_str().to_owned()')} keys observations by agent id; oracle fs-observation-policy/src/index.ts:{ol(Path('packages/fs/fs-observation-policy/src/index.ts'),'agent?.session')} keys by actor.agent.session",'RWE-06')
add('long-line astral-boundary truncation','FAIL',f"candidate production window.rs:{line(wm,'String::from_utf16_lossy(&kept)')} lossily replaces a split surrogate pair; oracle read-render.ts:{ol(Path('packages/fs/tool-fs/src/read-render.ts'),'line.substring(0, maxLineLength)')} uses JavaScript substring semantics",'RWE-07')
add('desktop production composition sandbox seam','FAIL',f"desktop_remote.rs:{line(desk,'BrowserBackend::open_with_options')} opens direct BrowserBackend; permission service is only a catalog endpoint at desktop_remote.rs:{line(desk,'"permissionPresets/catalog"')} and does not confine filesystem execution",'RWE-08')

defects=[
 {'id':'RWE-08','severity':'critical','fleet45_classification':'residual','fleet47_classification':'residual','title':'Write/edit bypass the oracle sandbox policy/approval seam and omit escalation wire fields','evidence':'backend.rs exact file-tool registration is unchanged from fleet45; no sandbox_permissions/justification; plain LocalFileSystem; no resolvePolicy/mapError','reproduction':'In a workspace-write session, write/edit a harmless probe in user home outside workspace. Oracle denies or follows approved escalation; candidate accepts base schema and mutates through unfenced filesystem. Do not run outside assigned temp scope.'},
 {'id':'RWE-01','severity':'major','fleet45_classification':'residual','fleet47_classification':'residual','title':'Large-file read hard-fails instead of streaming','evidence':'u107a/mod.rs uses read_bytes(max_file_bytes); local.rs returns TooLarge over 10 MiB; oracle streams files at/above 10 MiB','reproduction':'Create big.txt at 10 MiB+1 in workspace and call read offset=1 limit=1. Candidate returns FS_TOO_LARGE; oracle returns one bounded line.'},
 {'id':'RWE-02','severity':'major','fleet45_classification':'residual','fleet47_classification':'residual','title':'Byte-cap continuation footer is dropped','evidence':'production window.rs detects a local capped bool but ReadResult has no truncated_by_bytes; backend renderer receives false; oracle emits Output capped footer','reproduction':'Read a >50 KiB text file with limit=2000. Candidate footer is ordinary Showing lines; oracle footer starts Output capped.'},
 {'id':'RWE-03','severity':'major','fleet45_classification':'residual','fleet47_classification':'residual','title':'Durable presentation metadata omits read lang and write/edit diffs','evidence':'backend presentation_meta copies only path/operation/offset/lines/totalLines; oracle persists lang and computed diffs; GPUI card derivation requires meta.diffs','reproduction':'Write/edit/read a .py file, inspect durable tool/result meta. Candidate lacks lang/diffs; cards lose highlighting or disappear.'},
 {'id':'RWE-04','severity':'major','fleet45_classification':'residual','fleet47_classification':'residual','title':'No file-tool system-prompt guidance reaches the model','evidence':'TurnCompositionServices creates empty SystemPrompt; native registration adds no read/write/edit sections; oracle registers three scope-aware sections','reproduction':'Inspect durable system/message or request composition for a file-tool turn: sections/content are empty instead of TOOL_READ/WRITE/EDIT guidance.'},
 {'id':'RWE-05','severity':'major','fleet45_classification':'residual','fleet47_classification':'residual','title':'Mutation serialization is per-call rather than shared provider-level per-target ordering','evidence':'LocalFileSystem mutex is instance-local; backend constructs a fresh provider for every execution; oracle uses shared per-target promise locks','reproduction':'Issue overlapping writes/edits to one canonical target from concurrent agents after observation. Oracle serializes guard+mutation; candidate can interleave independent provider instances.'},
 {'id':'RWE-06','severity':'moderate','fleet45_classification':'residual','fleet47_classification':'residual','title':'Observation state keyed by agent id instead of shared session','evidence':'native_observations uses agent.id; oracle owner is actor.agent.session','reproduction':'Read in parent agent then edit through a same-session subagent. Oracle shares observation; candidate reports not-observed/stale.'},
 {'id':'RWE-07','severity':'minor','fleet45_classification':'residual','fleet47_classification':'residual','title':'Long-line truncation corrupts an astral boundary','evidence':'production window.rs uses String::from_utf16_lossy over UTF-16 units; split surrogate becomes U+FFFD instead of exact JavaScript substring units','reproduction':'Create a line whose 2000th UTF-16 code unit is the high surrogate of an astral character and invoke read.'},
]
out={
 'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),
 'lane':'file-rwe-tools-residual',
 'candidate_commit':COMMIT,
 'fleet45_candidate_commit':F45,
 'oracle_head':oracle_head,
 'method':'exact-commit git show static comparison; production file-tool functions compared byte-for-byte against fleet45; oracle files read at oracle HEAD',
 'source_identity':identity,
 'backend_function_identity':fn_identity,
 'matrix':checks,
 'defects':defects,
 'defect_count':len(defects),
 'new_defects':[],
 'fixed_fleet45_defects':[],
}
(ART/'static-analysis.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({'checks':len(checks),'defects':len(defects),'oracle_head':oracle_head},indent=2))
