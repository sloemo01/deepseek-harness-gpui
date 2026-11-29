#!/usr/bin/env python3
"""Exact-commit static validation for fleet60 workspace-ownership-race.

Uses `git show <exact-commit>:<path>` for every Rust source fact. The mutable
parent checkout is never read as candidate source. Oracle files are read from
the clean TypeScript oracle checkout and hashed.
"""
import hashlib
import json
import subprocess
from pathlib import Path
from datetime import datetime, timezone

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/workspace-ownership-race')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
PRIOR_FLEET58 = '725e33f29b3c3e336fa9aade145c7de68d95701b'

FILES = [
    'rust/apps/web/src/backend.rs',
    'rust/crates/api/session-controller/src/units/u002/agent.rs',
    'rust/crates/api/session-controller/src/units/u002/commands.rs',
    'rust/crates/api/session-controller/src/units/u002/composition.rs',
    'rust/crates/api/session-controller/src/units/u002/live.rs',
    'rust/crates/api/session-controller/src/units/u003/host.rs',
    'rust/crates/session/session-persistence/src/runtime.rs',
    'rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs',
    'rust/crates/session/session-projection/src/integration.rs',
]
ORACLE_PATHS = [
    'packages/api/session-controller/src/commands.ts',
    'packages/api/session-controller/src/agent.ts',
    'packages/core/agent/src/index.ts',
    'packages/session/session-persistence-jsonl/src/index.ts',
    'packages/session/session-persistence-jsonl/src/lease.ts',
    'packages/session/session-title/src/index.ts',
    'packages/session/session-title/tests/projection.spec.ts',
]


def utc():
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00', 'Z')


def run(args, **kw):
    return subprocess.check_output(args, text=True, **kw)


def show(commit, path):
    return run(['git', '-C', RUST, 'show', f'{commit}:{path}'])


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def hits(lines, needle):
    return [i for i, line in enumerate(lines, 1) if needle in line]


def first(haystack, default=None):
    return haystack[0] if haystack else default


def excerpt_lines(path, lines, ranges):
    out = []
    for a, b in ranges:
        a = max(1, a)
        b = min(len(lines), b)
        if a > b:
            continue
        out.append(f'--- {path}:{a}-{b}')
        for n in range(a, b + 1):
            out.append(f'{n}: {lines[n-1]}')
    return '\n'.join(out)


def around(line, before, after):
    return (line - before, line + after)


ART.mkdir(parents=True, exist_ok=True)
texts = {p: show(COMMIT, p) for p in FILES}
base_texts = {}
for p in FILES:
    try:
        base_texts[p] = show(PRIOR_FLEET58, p)
    except subprocess.CalledProcessError as exc:
        base_texts[p] = None
line_map = {p: texts[p].splitlines() for p in FILES}

oracle = {}
for p in ORACLE_PATHS:
    fp = Path(ORACLE) / p
    data = fp.read_bytes()
    oracle[p] = {'text': data.decode(), 'sha256': hashlib.sha256(data).hexdigest()}

backend = line_map['rust/apps/web/src/backend.rs']
agent = line_map['rust/crates/api/session-controller/src/units/u002/agent.rs']
commands = line_map['rust/crates/api/session-controller/src/units/u002/commands.rs']
live = line_map['rust/crates/api/session-controller/src/units/u002/live.rs']
persist = line_map['rust/crates/session/session-persistence/src/runtime.rs']
storage = line_map['rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs']
integration = line_map['rust/crates/session/session-projection/src/integration.rs']

# Lexical facts. Test-only registrations are filtered out of backend endpoint wiring.
create_reg_all = hits(backend, 'backend.session_create(request).await')
rename_reg_all = hits(backend, 'backend.session_rename(request).await')
create_reg = [n for n in create_reg_all if n < 6000]
rename_reg = [n for n in rename_reg_all if n < 6000]
create_direct = [n for n in hits(backend, 'create_session_with_seed(header.clone(), permission_seed, None, None)') if 4400 <= n <= 4600]
flush_direct = [n for n in hits(backend, '.flush_session(&session)') if 4400 <= n <= 4600]
append_resume_err = [n for n in hits(backend, '.map_err(|error| failure("session/unavailable", error.to_string()))?') if 3300 <= n <= 3400]
rename_append = hits(backend, '.append_events(request.session_id.as_str(), vec![item])')
alloc_backend = hits(backend, 'self.projections.allocate_facade_token()')
alloc_integration = hits(integration, 'self.allocate_facade_token()')
compose_lines = hits(backend, 'NativeSessionComposition::compose_with_preset_binding')
install_lines = [n for n in hits(backend, 'backend.install_command_serving') if n < 6000]
cmd_create_delegate = hits(commands, '.create_session(ApiSessionCreateRequest')
cmd_rename_resolve = hits(commands, 'let agent = self.resolve_agent(&request.session_id).await?')
agent_err_direct = hits(agent, 'Err(error) => Err(self.map_resume_error(session_id, error))')
agent_map_already = hits(agent, 'AgentServiceFailure::AlreadyOwned(message) => RemoteError::new')
resume_call = hits(agent, '.resume_agent(AgentCompositionRequest')
blank_check = hits(agent, 'if !self.host.is_blank(&agent)')
live_activate = hits(live, '.activate_with_scope(session.clone(), options, scope_key)')
live_resume_activate = hits(live, 'let facade = self')
detach_lines = hits(persist, 'self.detach_without_close(&attachment)')
storage_close_body = hits(storage, 'close_body')
storage_release_handle = hits(storage, 'release_handle')

map_has_recheck = False
if agent_map_already:
    center = agent_map_already[-1]
    body = '\n'.join(agent[max(0, center - 25):min(len(agent), center + 25)])
    map_has_recheck = 'live_agent_result' in body

file_hashes = {}
for p in FILES:
    current = sha(texts[p])
    old = sha(base_texts[p]) if base_texts[p] is not None else None
    file_hashes[p] = {
        'candidate_sha256': current,
        'fleet58_baseline_sha256': old,
        'unchanged_from_fleet58_baseline': old == current,
    }

# Exact no-context diff filtered to ownership/write-handle terms. This catches
# whether post-fleet58 backend edits touched the production mechanisms at all.
diff0 = run(['git', '-C', RUST, 'diff', '--unified=0', PRIOR_FLEET58, COMMIT, '--', 'rust/apps/web/src/backend.rs'])
changed_ownership_lines = []
for line in diff0.splitlines():
    if not line.startswith(('+', '-')) or line.startswith(('+++', '---')):
        continue
    if any(term in line for term in ('session_create', 'session_rename', 'create_session', 'append_events', 'writer', 'ownership', 'flush_session')):
        changed_ownership_lines.append(line)
full_diff = run(['git', '-C', RUST, 'diff', '--unified=40', PRIOR_FLEET58, COMMIT, '--', 'rust/apps/web/src/backend.rs'])
(ART / 'backend-fleet58-to-candidate.diff').write_text(full_diff)
diffstat = run(['git', '-C', RUST, 'diff', '--stat', PRIOR_FLEET58, COMMIT, '--'] + FILES)
(ART / 'relevant-diffstat-fleet58-to-candidate.txt').write_text(diffstat)

facts = {
    'generated_at': utc(),
    'candidate_commit': COMMIT,
    'immediate_baseline_commit': PRIOR_FLEET58,
    'oracle': {
        'head': run(['git', '-C', ORACLE, 'rev-parse', 'HEAD']).strip(),
        'status_clean': run(['git', '-C', ORACLE, 'status', '--porcelain']).strip() == '',
    },
    'file_hashes': file_hashes,
    'backend_diff_ownership_terms': {
        'changed_lines_matching_terms': changed_ownership_lines,
        'only_test_assertions_match': bool(changed_ownership_lines) and all('assert_eq!' in x for x in changed_ownership_lines),
    },
    'create_plane': {
        'registration_calls_backend_session_create_lines': create_reg,
        'registration_hits_including_tests': create_reg_all,
        'direct_runtime_create_lines': create_direct,
        'direct_runtime_flush_lines': flush_direct,
        'assembled_composition_lines': compose_lines,
        'command_serving_installed_lines': install_lines,
        'command_controller_delegates_to_agents_create_session_lines': cmd_create_delegate,
        'oracle_mechanical_expectation': 'packages/api/session-controller/src/commands.ts:120-158 create delegates to agents.createSession',
        'residual': bool(create_reg and create_direct and flush_direct and compose_lines and install_lines and cmd_create_delegate),
    },
    'rename_plane': {
        'registration_calls_backend_session_rename_lines': rename_reg,
        'registration_hits_including_tests': rename_reg_all,
        'direct_append_events_lines': rename_append,
        'append_resume_error_mapped_session_unavailable_lines': append_resume_err,
        'command_controller_rename_resolves_agent_lines': cmd_rename_resolve,
        'oracle_expected_error': 'session/writer-held with sessionId when a foreign writer holds the session',
        'residual': bool(rename_reg and rename_append and append_resume_err and cmd_rename_resolve),
    },
    'resume_error_recheck': {
        'error_path_direct_map_lines': agent_err_direct,
        'map_resume_error_alreadyowned_lines': agent_map_already,
        'map_resume_error_contains_live_agent_recheck': map_has_recheck,
        'oracle_lines': 'packages/api/session-controller/src/agent.ts:194-201 re-reads liveAgent before writer-held',
        'residual': bool(agent_err_direct and agent_map_already and not map_has_recheck),
    },
    'blankness_ordering': {
        'host_resume_call_lines': resume_call,
        'post_activation_is_blank_lines': blank_check,
        'live_activate_with_scope_lines': live_activate,
        'oracle_prepublication_setup': 'oracle reuseSetup checks blankness inside agent resume setup before publication at agent.ts:404-412',
        'residual': bool(resume_call and blank_check and min(blank_check) > min(resume_call) and live_activate),
    },
    'rollback': {
        'detach_without_close_lines': detach_lines,
        'direct_create_flush_failure_no_cleanup_lines': flush_direct,
        'jsonl_close_body_lines': storage_close_body,
        'jsonl_release_handle_lines': storage_release_handle,
        'persist_runtime_unchanged_from_fleet58_baseline': file_hashes['rust/crates/session/session-persistence/src/runtime.rs']['unchanged_from_fleet58_baseline'],
        'jsonl_storage_unchanged_from_fleet58_baseline': file_hashes['rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs']['unchanged_from_fleet58_baseline'],
        'residual': bool(detach_lines and flush_direct and storage_close_body and storage_release_handle),
    },
    'projection_identity': {
        'backend_uses_runtime_allocator_lines': alloc_backend,
        'integration_allocate_token_lines': alloc_integration,
        'oracle_title_init_null': 'packages/session/session-title/src/index.ts:267-279 init null',
        'fixed_by_static_mechanism': bool(alloc_backend and alloc_integration),
    },
    'oracle_file_hashes': {p: v['sha256'] for p, v in oracle.items()},
}

# Small exact candidate excerpts, centered on current candidate line numbers.
backend_ranges = []
for center, before, after in [
    (first(compose_lines), 15, 70),
    (first(alloc_backend), 8, 8),
    (first(append_resume_err), 8, 25),
    (first(create_direct), 18, 65),
    (first(rename_append), 32, 28),
    (first(create_reg), 6, 10),
    (first(rename_reg), 6, 10),
]:
    if center:
        r = around(center, before, after)
        if r not in backend_ranges:
            backend_ranges.append(r)
agent_ranges = [(275, 320), (580, 605), (751, 765)]
commands_ranges = [(300, 340), (390, 415)]
live_ranges = [(852, 905), (1097, 1122)]
persist_ranges = [(480, 540), (615, 626)]
storage_ranges = [(674, 731), (931, 956)]
integration_ranges = [(190, 196), (260, 270)]
composition_ranges = [(90, 140), (176, 210)]
host_ranges = [(1, 60)]

candidate_groups = {
    'rust/apps/web/src/backend.rs': backend_ranges,
    'rust/crates/api/session-controller/src/units/u002/agent.rs': agent_ranges,
    'rust/crates/api/session-controller/src/units/u002/commands.rs': commands_ranges,
    'rust/crates/api/session-controller/src/units/u002/composition.rs': composition_ranges,
    'rust/crates/api/session-controller/src/units/u002/live.rs': live_ranges,
    'rust/crates/api/session-controller/src/units/u003/host.rs': host_ranges,
    'rust/crates/session/session-persistence/src/runtime.rs': persist_ranges,
    'rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs': storage_ranges,
    'rust/crates/session/session-projection/src/integration.rs': integration_ranges,
}
with open(ART / 'candidate-excerpts.txt', 'w') as f:
    for p, ranges in candidate_groups.items():
        f.write(excerpt_lines(p, line_map[p], ranges) + '\n\n')
with open(ART / 'candidate-rollback-storage-excerpt.txt', 'w') as f:
    f.write(excerpt_lines('rust/crates/session/session-persistence/src/runtime.rs', persist, persist_ranges) + '\n\n')
    f.write(excerpt_lines('rust/crates/session/session-persistence-jsonl/src/units/u020c/storage.rs', storage, storage_ranges) + '\n')

oracle_ranges = {
    'packages/api/session-controller/src/commands.ts': [(120, 158), (202, 210)],
    'packages/api/session-controller/src/agent.ts': [(181, 233), (332, 380), (404, 412)],
    'packages/core/agent/src/index.ts': [(182, 195)],
    'packages/session/session-persistence-jsonl/src/index.ts': [(514, 557)],
    'packages/session/session-persistence-jsonl/src/lease.ts': [(118, 134)],
    'packages/session/session-title/src/index.ts': [(267, 279)],
    'packages/session/session-title/tests/projection.spec.ts': [(35, 39)],
}
with open(ART / 'oracle-excerpts.txt', 'w') as f:
    for p, ranges in oracle_ranges.items():
        f.write(excerpt_lines(p, oracle[p]['text'].splitlines(), ranges) + '\n\n')

with open(ART / 'static-analysis.json', 'w') as f:
    json.dump(facts, f, indent=2, sort_keys=True)
print(json.dumps(facts, indent=2, sort_keys=True))
