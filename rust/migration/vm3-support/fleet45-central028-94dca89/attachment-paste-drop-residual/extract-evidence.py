#!/usr/bin/env python3
"""Extract exact-candidate Rust and TypeScript-oracle evidence snippets; artifact-only."""
import subprocess
from pathlib import Path

OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/attachment-paste-drop-residual')
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
COMMIT = '94dca89161d346718661593dcac0d0b06be36273'

def git_lines(repo, spec):
    return subprocess.check_output(['git','-C',repo,'show',spec], text=True).splitlines()

def write_range(sink, lines, ref, path, start, end):
    sink.write(f'--- {ref}:{path}:{start}-{end} ---\n')
    for number in range(start, min(end, len(lines)) + 1):
        sink.write(f'{number}: {lines[number-1]}\n')
    sink.write('\n')

rust_ranges = [
('rust/Cargo.toml', [(452,455)]),
('rust/crates/ui-prelude/src/composer_view.rs', [(282,315)]),
('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', [(529,668),(1000,1038)]),
('rust/crates/client/ui-conversation/src/units/u119a/slots.rs', [(910,944)]),
('rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs', [(1,27),(67,190)]),
('rust/crates/client/ui-conversation/src/units/u121a/apply.rs', [(504,630)]),
('rust/crates/client/ui-conversation/src/units/u121b/keymap.rs', [(49,82),(327,356)]),
('rust/crates/client/ui-attachment/src/units/u146a/mod.rs', [(134,167),(184,245),(474,501)]),
('rust/crates/client/ui-attachment/src/units/u146a/view.rs', [(230,264),(342,367),(621,653),(669,694),(749,814),(1216,1224),(1265,1293),(1348,1365)]),
('rust/crates/client/ui-file-drag/src/units/u168a/mod.rs', [(22,106)]),
('rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs', [(97,164),(388,530)]),
('rust/apps/dsh-gpui/src/main.rs', [(1917,1944),(4851,4868),(5078,5098),(11969,12055),(12313,12366),(13357,13415),(18735,18768)]),
('rust/crates/boot/app-boot/src/units/u093a/factories.rs', [(300,317)]),
('rust/apps/web/src/command_plane.rs', [(780,788)]),
]
for target in ['rust-excerpts.txt','oracle-excerpts.txt','gpui-dependency-excerpts.txt','usage-grep.txt']:
    (OUT/target).write_text('')
for path,ranges in rust_ranges:
    lines = git_lines(RUST_REPO, f'{COMMIT}:{path}')
    with open(OUT/'rust-excerpts.txt','a') as sink:
        for start,end in ranges:
            sink.write(f'--- {COMMIT}:{path}:{start}-{end} ---\n')
            for number in range(start, min(end,len(lines))+1):
                sink.write(f'{number}: {lines[number-1]}\n')
            sink.write('\n')

oracle_ranges = [
('packages/client/ui-conversation/src/client/input/file-intake.ts', [(21,99)]),
('packages/client/ui-conversation/src/client/input/editor/keymap.ts', [(342,358)]),
('packages/client/ui-attachment/src/client/drop-events.ts', [(32,94)]),
('packages/client/ui-attachment/src/client/ComposerAttachments.tsx', [(45,61),(87,123)]),
('packages/client/ui-conversation/src/client/apply.ts', [(496,538)]),
('packages/attachment/attachment-local/src/file-store.ts', [(47,85),(93,107),(115,140)]),
('packages/attachment/attachment-local/src/store.ts', [(271,300),(308,336),(349,378)]),
('packages/client/ui-attachment/src/AttachmentRail.tsx', [(100,122)]),
]
oracle_head = subprocess.check_output(['git','-C',ORACLE_REPO,'rev-parse','HEAD'], text=True).strip()
for path,ranges in oracle_ranges:
    lines = (Path(ORACLE_REPO)/path).read_text().splitlines()
    with open(OUT/'oracle-excerpts.txt','a') as sink:
        for start,end in ranges:
            sink.write(f'--- oracle@{oracle_head}:{path}:{start}-{end} ---\n')
            for number in range(start, min(end,len(lines))+1):
                sink.write(f'{number}: {lines[number-1]}\n')
            sink.write('\n')

# Pinned gpui dependency excerpts (read-only cargo registry source used by exact Cargo.toml gpui = 0.2.2).
gpui = Path('/Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2')
for rel,ranges in [('src/platform.rs',[(1502,1515)]),('src/platform/mac/platform.rs',[(1102,1136)]),('src/elements/div.rs',[(536,553),(2817,2828)])]:
    lines=(gpui/rel).read_text().splitlines()
    with open(OUT/'gpui-dependency-excerpts.txt','a') as sink:
        for start,end in ranges:
            sink.write(f'--- gpui-0.2.2/{rel}:{start}-{end} ---\n')
            for number in range(start,min(end,len(lines))+1): sink.write(f'{number}: {lines[number-1]}\n')
            sink.write('\n')

# Exact-production-use grep; migration IR and tests are retained visibly rather than silently filtered.
terms=['classify_file_intake','handle_paste','ComposerFileIntake','ComposerBarInjected','register_file_intake','drag_enter','drop_items','render_file_drag_overlay','FileDragState','composer_draft_files_from_paths','InputBarEvent::ExternalFiles','InputBarEvent::PasteFiles','LocalAttachmentStore']
with open(OUT/'usage-grep.txt','a') as sink:
    for term in terms:
        sink.write(f'--- git grep exact candidate: {term} ---\n')
        proc=subprocess.run(['git','-C',RUST_REPO,'grep','-n',term,COMMIT,'--','rust/crates','rust/apps'],text=True,capture_output=True)
        rows=[line for line in proc.stdout.splitlines() if 'migration/ts2rust' not in line]
        sink.write('\n'.join(rows)+('\n' if rows else 'NO MATCHES\n'))
        sink.write('\n')
    sink.write('--- git grep -F exact candidate: .on_drop in composer/attachment/shell paths ---\n')
    proc=subprocess.run(['git','-C',RUST_REPO,'grep','-n','-F','.on_drop',COMMIT,'--','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-conversation','rust/crates/client/ui-attachment'],text=True,capture_output=True)
    rows=proc.stdout.splitlines()
    sink.write('\n'.join(rows)+('\n' if rows else 'NO MATCHES\n'))
