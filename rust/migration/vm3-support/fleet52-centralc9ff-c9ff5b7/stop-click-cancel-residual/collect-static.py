#!/usr/bin/env python3
"""Collect exact-commit Rust candidate and TypeScript oracle excerpts for stop/cancel validation."""
import datetime, json, pathlib, subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/stop-click-cancel-residual')
STATIC = ART / 'static'
STATIC.mkdir(exist_ok=True)
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
TS_REPO = '/Users/devin/repos/deepseek-harness'
COMMIT = 'c9ff5b7565c004d124b2c523119c712b01256938'


def run(cmd):
    return subprocess.run(cmd, text=True, capture_output=True, check=True).stdout


def git_show(path, start, end):
    text = run(['git', '-C', RUST_REPO, 'show', f'{COMMIT}:{path}'])
    lines = text.splitlines()
    out = []
    for no in range(start, min(end, len(lines)) + 1):
        out.append(f'{no:6d}\t{lines[no - 1]}')
    return '\n'.join(out) + '\n'


def oracle(path, ranges):
    p = pathlib.Path(TS_REPO) / path
    lines = p.read_text(errors='replace').splitlines()
    chunks = []
    for start, end in ranges:
        chunks.append(f'--- {path}:{start}-{end} ---')
        chunks.extend(f'{no:6d}\t{lines[no - 1]}' for no in range(start, min(end, len(lines)) + 1))
    return '\n'.join(chunks) + '\n'

candidate_sections = []
def add(path, start, end):
    global candidate_sections
    candidate_sections.append(f'--- {path}:{start}-{end} ---\n' + git_show(path, start, end))

# Live running projection and stop/cancel path.
add('rust/crates/api/session-controller/src/units/u003/session.rs', 363, 407)
add('rust/crates/api/session-controller/src/units/u003/session.rs', 608, 633)
add('rust/crates/api/session-controller/src/units/u003/session.rs', 1007, 1028)
add('rust/crates/api/session-controller/src/units/u003/session.rs', 1371, 1381)
add('rust/crates/api/session-controller/src/units/u003/manager.rs', 289, 299)
add('rust/crates/api/session-controller/src/units/u003/manager.rs', 846, 861)
add('rust/crates/api/session-controller/src/units/u003/service.rs', 618, 640)
(STATIC / 'candidate-running-cancel-session.txt').write_text('\n'.join(candidate_sections))

candidate_sections = []
add('rust/apps/dsh-gpui/src/main.rs', 5223, 5235)
add('rust/apps/dsh-gpui/src/main.rs', 13691, 13705)
add('rust/apps/dsh-gpui/src/main.rs', 18912, 19091)
add('rust/apps/dsh-gpui/src/main.rs', 19956, 19962)
(STATIC / 'candidate-gpui-inputbar-shell.txt').write_text('\n'.join(candidate_sections))

candidate_sections = []
add('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', 160, 210)
add('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', 630, 646)
add('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', 1108, 1160)
(STATIC / 'candidate-inputbar-component.txt').write_text('\n'.join(candidate_sections))

candidate_sections = []
add('rust/crates/api/session-controller/src/units/u002/commands.rs', 830, 865)
add('rust/crates/api/session-controller/src/units/u002/live.rs', 260, 275)
add('rust/crates/core/agent/src/live.rs', 995, 1025)
(STATIC / 'candidate-queue-preserving-cancel.txt').write_text('\n'.join(candidate_sections))

candidate_sections = []
add('rust/crates/api/remotes/src/units/u010b/remote_events.rs', 66, 100)
add('rust/crates/api/session-controller/src/units/u010b/remote_events.rs', 1, 22)
(STATIC / 'candidate-remote-event-catalog.txt').write_text('\n'.join(candidate_sections))

# Exact negative wiring grep: production call sites/emissions, excluding migration evidence.
def git_grep(pattern, paths):
    cmd = ['git', '-C', RUST_REPO, 'grep', '-n', '-E', pattern, COMMIT, '--'] + paths
    r = subprocess.run(cmd, text=True, capture_output=True)
    return r.stdout if r.returncode in (0, 1) else r.stderr

negative = []
negative.append('## git grep exact candidate: handle_session_status call sites\n')
negative.append(git_grep('handle_session_status', ['rust/crates', 'rust/apps']))
negative.append('\n## git grep exact candidate: api-session/status emission/consumer references\n')
negative.append(git_grep('api-session/status|API_SESSION_STATUS', ['rust/crates', 'rust/apps']))
negative.append('\n## git grep exact candidate: agent/status references in api/apps/client\n')
negative.append(git_grep('agent/status', ['rust/crates/api', 'rust/apps', 'rust/crates/client']))
negative.append('\n## git grep exact candidate: prompt_error consumers in rust/apps\n')
negative.append(git_grep('prompt_error|promptError', ['rust/apps']))
(STATIC / 'candidate-exact-greps.txt').write_text(''.join(negative))

oracle_text = []
oracle_text.append(oracle('packages/api/session-controller/src/index.ts', [(197, 219)]))
oracle_text.append(oracle('packages/api/session-controller/src/client/index.ts', [(121, 140)]))
oracle_text.append(oracle('packages/api/session-controller/src/client/sessions/manager.ts', [(702, 711)]))
oracle_text.append(oracle('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx', [(63, 82), (105, 141), (370, 407), (437, 447)]))
oracle_text.append(oracle('packages/api/session-controller/src/commands.ts', [(523, 541)]))
oracle_text.append(oracle('packages/client/ui-conversation/src/client/service.ts', [(553, 558)]))
oracle_text.append(oracle('packages/client/ui-conversation/src/client/apply.ts', [(262, 266)]))
(STATIC / 'oracle-excerpts.txt').write_text('\n'.join(oracle_text))

head = run(['git', '-C', TS_REPO, 'rev-parse', 'HEAD']).strip()
(STATIC / 'oracle-head.txt').write_text(head + '\n')
manifest = {
    'generated_at': datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z'),
    'candidate_commit': COMMIT,
    'typescript_oracle_head': head,
    'files': sorted(p.name for p in STATIC.iterdir() if p.is_file()),
}
(ART / 'static-analysis-files.json').write_text(json.dumps(manifest, indent=2, sort_keys=True))
print(json.dumps(manifest, sort_keys=True))
