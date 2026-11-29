#!/usr/bin/env python3
"""Generate fleet48 exact-candidate attachment paste/drop evidence without modifying repos."""
import datetime, hashlib, json, os, subprocess
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/attachment-paste-drop-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
CANDIDATE = '95f4830e7a686e3877023d3e25579d64674e42f2'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
GPUI = Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2')

def run(args, cwd=None, check=True):
    p = subprocess.run(args, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if check and p.returncode:
        raise RuntimeError(f'{args}: {p.stderr}')
    return p.stdout

def git_show(commit, path):
    return run(['git','-C',RUST,'show',f'{commit}:{path}'])

def extract_rust(path, ranges):
    lines = git_show(CANDIDATE, path).splitlines()
    out = [f'### {path}']
    for a,b in ranges:
        out.append(f'--- lines {a}-{b}')
        for n in range(a, min(b, len(lines))+1):
            out.append(f'{n}: {lines[n-1]}')
    return '\n'.join(out)

def extract_file(root, path, ranges):
    lines = Path(root, path).read_text().splitlines()
    out = [f'### {path}']
    for a,b in ranges:
        out.append(f'--- lines {a}-{b}')
        for n in range(a, min(b, len(lines))+1):
            out.append(f'{n}: {lines[n-1]}')
    return '\n'.join(out)

def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()

now = datetime.datetime.now(datetime.timezone.utc).isoformat()
rust_head = run(['git','-C',RUST,'rev-parse','HEAD']).strip()
oracle_head = run(['git','-C',ORACLE,'rev-parse','HEAD']).strip()
candidate_log = run(['git','-C',RUST,'log','-1','--format=%H%n%ci%n%s',CANDIDATE]).strip()
oracle_status = run(['git','-C',ORACLE,'status','--short']).strip()
rust_status = run(['git','-C',RUST,'status','--short']).strip()

rust_sections = [
('rust/crates/ui-prelude/src/composer_view.rs', [(294,315)]),
('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', [(596,613),(659,661),(1032,1037)]),
('rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs', [(1,27),(67,99),(106,131),(142,193)]),
('rust/crates/client/ui-conversation/src/units/u121a/apply.rs', [(563,630)]),
('rust/crates/client/ui-conversation/src/units/u121b/keymap.rs', [(327,356)]),
('rust/crates/client/ui-attachment/src/units/u146a/mod.rs', [(184,245),(428,501)]),
('rust/crates/client/ui-attachment/src/units/u146a/view.rs', [(230,264),(605,638),(640,712),(768,824),(1235,1243),(1284,1312),(1367,1378)]),
('rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs', [(97,164),(388,402),(404,502),(504,530)]),
('rust/crates/boot/app-boot/src/units/u093a/factories.rs', [(304,324)]),
('rust/apps/web/src/command_plane.rs', [(834,842)]),
('rust/apps/dsh-gpui/src/main.rs', [(1924,1951),(5018,5026),(5237,5255),(12278,12331),(12333,12375),(12638,12642),(13667,13690),(18795,18924),(19286,19313)]),
('rust/Cargo.toml', [(452,455)]),
]
(ART/'rust-excerpts.txt').write_text('\n\n'.join(extract_rust(p,r) for p,r in rust_sections)+'\n')

oracle_sections = [
('packages/client/ui-conversation/src/client/input/file-intake.ts', [(21,34),(41,99)]),
('packages/client/ui-conversation/src/client/input/editor/keymap.ts', [(342,358)]),
('packages/client/ui-conversation/src/client/apply.ts', [(496,538)]),
('packages/client/ui-attachment/src/client/drop-events.ts', [(32,94)]),
('packages/client/ui-attachment/src/client/ComposerAttachments.tsx', [(45,61),(87,109)]),
('packages/client/ui-attachment/src/AttachmentRail.tsx', [(100,122)]),
('packages/attachment/attachment-local/src/file-store.ts', [(47,85),(93,107),(115,140)]),
('packages/attachment/attachment-local/src/store.ts', [(349,378)]),
]
(ART/'oracle-excerpts.txt').write_text('\n\n'.join(extract_file(ORACLE,p,r) for p,r in oracle_sections)+'\n')

gpui_sections = [
('src/platform.rs', [(1502,1515)]),
('src/platform/mac/platform.rs', [(1102,1136)]),
('src/elements/div.rs', [(536,553),(2817,2828)]),
]
(ART/'gpui-dependency-excerpts.txt').write_text('\n\n'.join(extract_file(GPUI,p,r) for p,r in gpui_sections)+'\n')

# Focused use evidence: absence in production GPUI application is as important as presence of pure ports.
use_lines=[]
patterns=['classify_file_intake','register_file_intake','handle_paste','drag_enter(','drag_leave(','drop_items','render_file_drag_overlay','ComposerFileIntake::default','PasteFiles','ExternalFiles']
for pat in patterns:
    use_lines.append(f'## `{pat}` in rust/apps/dsh-gpui at exact candidate')
    p=subprocess.run(['git','-C',RUST,'grep','-n',pat,CANDIDATE,'--','rust/apps/dsh-gpui'],text=True,stdout=subprocess.PIPE)
    use_lines.append(p.stdout.strip() if p.stdout.strip() else '(no matches)')
    use_lines.append('')
for pat in ['classify_file_intake','handle_paste','drag_enter','drag_leave','drop_items','register_file_intake']:
    use_lines.append(f'## `{pat}` all rust tree at exact candidate')
    p=subprocess.run(['git','-C',RUST,'grep','-n',pat,CANDIDATE,'--','rust/crates','rust/apps'],text=True,stdout=subprocess.PIPE)
    use_lines.append(p.stdout.strip() if p.stdout.strip() else '(no matches)')
    use_lines.append('')
(ART/'usage-grep.txt').write_text('\n'.join(use_lines))

# Revision comparison facts.
compare_files=[
'rust/crates/ui-prelude/src/composer_view.rs',
'rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs',
'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
'rust/crates/client/ui-conversation/src/units/u121b/keymap.rs',
'rust/crates/client/ui-attachment/src/units/u146a/mod.rs',
'rust/crates/client/ui-attachment/src/units/u146a/view.rs',
'rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs',
'rust/apps/dsh-gpui/src/main.rs',
'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
'rust/apps/web/src/command_plane.rs',
'rust/Cargo.toml',
]
facts=[]
facts.append(f'generated_at_utc: {now}')
facts.append(f'candidate: {CANDIDATE}')
facts.append(f'candidate_log:\n{candidate_log}')
facts.append(f'fleet45_baseline: {FLEET45}')
facts.append(f'rust_parent_head_observed_not_used_as_evidence: {rust_head}')
facts.append(f'oracle_head: {oracle_head}')
facts.append(f'rust_status_short: {rust_status or "(clean)"}')
facts.append(f'oracle_status_short: {oracle_status or "(clean)"}')
facts.append('\nfile byte comparisons fleet45 -> candidate:')
for f in compare_files:
    try:
        a=sha_text(git_show(FLEET45,f)); b=sha_text(git_show(CANDIDATE,f))
        facts.append(f'{"SAME" if a==b else "DIFF"} {f} fleet45={a} candidate={b}')
    except Exception as e:
        facts.append(f'ERROR {f}: {e}')
facts.append('\nrelevant unified-zero diff term scan:')
for f,terms in {
'rust/apps/dsh-gpui/src/main.rs':['composer_draft_files_from_paths','add_composer_draft_files','PasteFiles','ExternalFiles','pick_composer_files','composer_attachment_slot','composer_attachment_view','RailAttachment','composer_upload','submittedAttachments','create_drafts','path.is_file','on_drop'],
'rust/crates/client/ui-attachment/src/units/u146a/view.rs':['drag_enter','drag_leave','drop_items','overlay(','tooltip','refusal','delta_y','stop_propagation','rail_wheel','interactive('],
}.items():
    diff=run(['git','-C',RUST,'diff','--unified=0',FLEET45,CANDIDATE,'--',f])
    hits=[]
    for line in diff.splitlines():
        if line.startswith(('+','-')) and not line.startswith(('+++','---')) and any(t in line for t in terms):
            hits.append(line)
    facts.append(f'{f}:')
    facts.extend(hits if hits else ['  (no changed lines matching relevant terms)'])
facts.append('\ninterpretation: main.rs changed substantially for unrelated workspace/file-navigation/session-panel work. The only zero-context attachment-term hit is removal of the workspace-import .on_drop, not the composer card .on_drop (which lives in byte-identical input_bar.rs). view.rs changed gallery/file failure presentation; no changed line matched refusal pinning, document drag/drop methods, or rail wheel logic.')
(ART/'revision-facts.txt').write_text('\n'.join(facts)+'\n')

# Save complete focused diff scan for audit.
scan=[]
for f in ['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-attachment/src/units/u146a/view.rs']:
    scan.append(f'### diff --stat and relevant hunks for {f}')
    scan.append(run(['git','-C',RUST,'diff','--stat',FLEET45,CANDIDATE,'--',f]))
    scan.append(run(['git','-C',RUST,'diff','--unified=8',FLEET45,CANDIDATE,'--',f]))
(ART/'candidate-vs-fleet45-relevant-diff.txt').write_text('\n'.join(scan))

# Runtime lock observation append.
lock=Path('/tmp/dsh48-runtime-lock')
obs={'observed_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'path':str(lock),'present':lock.exists()}
if lock.exists():
    try:
        obs['owner']=(lock/'owner').read_text() if (lock/'owner').exists() else ''
        obs['pid']=(lock/'pid').read_text() if (lock/'pid').exists() else ''
    except Exception as e: obs['error']=str(e)
(ART/'runtime-lock.log').write_text(json.dumps(obs,indent=2)+'\nStatic validation did not launch a process and never attempted mkdir while the lock was owned by another lane.\n')

commands='''# Commands/evidence generation trail (representative exact commands)
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/attachment-paste-drop-residual
cat /Users/devin/dsh-fleet48-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet48-runtime/dsh /Users/devin/dsh-fleet48-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t 95f4830e7a686e3877023d3e25579d64674e42f2
git -C /Users/devin/repos/deepseek-harness-gpui log -1 --format='%H%n%ci%n%s' 95f4830e7a686e3877023d3e25579d64674e42f2
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat 94dca89161d346718661593dcac0d0b06be36273 95f4830e7a686e3877023d3e25579d64674e42f2 -- <relevant files>
git -C /Users/devin/repos/deepseek-harness-gpui grep -n <pattern> 95f4830e7a686e3877023d3e25579d64674e42f2 -- rust/apps/dsh-gpui
python3 generate-evidence.py   # uses git show exact candidate for every Rust excerpt
ls -la /tmp/dsh48-runtime-lock; cat /tmp/dsh48-runtime-lock/owner
'''
(ART/'commands.txt').write_text(commands)
print('generated', now)
