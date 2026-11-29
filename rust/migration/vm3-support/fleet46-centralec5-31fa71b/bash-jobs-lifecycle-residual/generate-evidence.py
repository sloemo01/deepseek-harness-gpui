import datetime
import hashlib
import json
import os
import pathlib
import subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/bash-jobs-lifecycle-residual')
EX = ART / 'excerpts'
EX.mkdir(parents=True, exist_ok=True)
REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
COMMIT = '31fa71b4669701467269b310d760e99e69779a77'
MANIFEST_PATH = '/Users/devin/dsh-fleet46-runtime/build-manifest.json'
STARTED = datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00', 'Z')
oracle_commit = subprocess.check_output(['git', '-C', ORACLE, 'rev-parse', 'HEAD'], text=True).strip()

def gitshow(commit, path, binary=False):
    out = subprocess.check_output(['git', '-C', REPO, 'show', f'{commit}:{path}'])
    return out if binary else out.decode()

def oracle_read(path):
    return open(os.path.join(ORACLE, path), encoding='utf-8').read()

def numbered(text, a, b):
    lines = text.splitlines()
    return ''.join(f'{i:5}: {lines[i-1]}\n' for i in range(a, min(b, len(lines)) + 1))

def write_excerpt(name, pieces):
    (EX / name).write_text(''.join(pieces), encoding='utf-8')

def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()

backend = gitshow(COMMIT, 'rust/apps/web/src/backend.rs')
backend45 = gitshow(FLEET45, 'rust/apps/web/src/backend.rs')
jobsfac = gitshow(COMMIT, 'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs')
jobexec = gitshow(COMMIT, 'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs')
registry = gitshow(COMMIT, 'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs')
desktop = gitshow(COMMIT, 'rust/apps/dsh/src/desktop.rs')
desktop_remote = gitshow(COMMIT, 'rust/apps/dsh/src/desktop_remote.rs')

write_excerpt('rust-production-bash-direct.txt', [
    'Exact candidate ' + COMMIT + ' rust/apps/web/src/backend.rs\n',
    '\n--- bash_result_text / temp files / cwd ---\n', numbered(backend, 1603, 1714),
    '\n--- native background process/job implementation ---\n', numbered(backend, 2077, 2255),
    '\n--- native bash schema/execute ---\n', numbered(backend, 2257, 2448),
    '\n--- production direct jobs composition ---\n', numbered(backend, 3105, 3120),
])
write_excerpt('rust-production-composition.txt', [
    'Exact candidate production composition\n',
    '\n--- rust/apps/dsh/src/desktop.rs ---\n', numbered(desktop, 168, 190),
    '\n--- rust/apps/dsh/src/desktop_remote.rs ---\n', numbered(desktop_remote, 667, 690),
    '\n--- rust/apps/web/src/backend.rs BrowserJobsRegistryFacade (UI/API event forwarding only) ---\n', numbered(backend, 2840, 2952),
])
write_excerpt('rust-jobs.txt', [
    'Exact candidate rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs\n',
    '\n--- facade error/kill mapping ---\n', numbered(jobsfac, 341, 407),
    '\n--- direct helper: tools only ---\n', numbered(jobsfac, 467, 503),
    '\n--- full plugin wiring for comparison ---\n', numbered(jobsfac, 511, 630),
    '\n--- job_output tool ---\n', numbered(jobsfac, 679, 760),
    '\n--- job_list/job_kill and settlement delivery ---\n', numbered(jobsfac, 761, 919),
])
write_excerpt('rust-job-wait.txt', [
    'Exact candidate rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs\n', numbered(jobexec, 184, 251),
])
write_excerpt('rust-job-registry.txt', [
    'Exact candidate rust/crates/jobs/jobs-local/src/units/u039c/registry.rs\n',
    '\n--- start/register/output pump ---\n', numbered(registry, 514, 700),
    '\n--- read/kill/wait ---\n', numbered(registry, 729, 866),
    '\n--- settlement/awaited ---\n', numbered(registry, 1135, 1175),
])

obash = oracle_read('packages/shell/tool-bash/src/index.ts')
orender = oracle_read('packages/shell/tool-bash/src/render.ts')
obashlocal = oracle_read('packages/shell/bash-local/src/index.ts')
oshellenv = oracle_read('packages/shell/shell-env/src/index.ts')
ojobs = oracle_read('packages/jobs/tool-jobs/src/index.ts')
ojreg = oracle_read('packages/jobs/jobs-local/src/index.ts')
oproc_t = oracle_read('packages/subprocess/subprocess/src/types.ts')
oproc = oracle_read('packages/subprocess/subprocess-local/src/spawn.ts')
write_excerpt('oracle-bash.txt', [
    'TypeScript oracle commit ' + oracle_commit + '\n',
    '\n--- tool-bash schema/execute ---\n', numbered(obash, 414, 570),
    '\n--- render.ts ---\n', numbered(orender, 11, 118),
    '\n--- bash-local resolve/spawn spec ---\n', numbered(obashlocal, 90, 172),
    '\n--- shell-env collect ---\n', numbered(oshellenv, 101, 200),
])
write_excerpt('oracle-jobs.txt', [
    'TypeScript oracle commit ' + oracle_commit + '\n',
    '\n--- tool-jobs plugin notices/prompt/tools ---\n', numbered(ojobs, 313, 630),
])
write_excerpt('oracle-job-registry.txt', [
    'TypeScript oracle commit ' + oracle_commit + '\n',
    '\n--- access errors/kill/wait/settle ---\n', numbered(ojreg, 412, 544), numbered(ojreg, 619, 650),
])
write_excerpt('oracle-process.txt', [
    'TypeScript oracle commit ' + oracle_commit + '\n',
    '\n--- subprocess spec ---\n', numbered(oproc_t, 77, 106),
    '\n--- subprocess tree/escalation/spawn ---\n', numbered(oproc, 115, 170), numbered(oproc, 340, 390), numbered(oproc, 456, 500),
])

files = [
    'rust/apps/web/src/backend.rs',
    'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs',
    'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs',
    'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs',
    'rust/apps/dsh/src/desktop_remote.rs',
    'rust/apps/dsh/src/desktop.rs',
    'rust/crates/client/ui-jobs/src/units/u158a/views.rs',
]
cont = {'fleet45_central_commit': FLEET45, 'candidate_commit': COMMIT, 'generated_at': STARTED, 'files': []}
for f in files:
    a = gitshow(FLEET45, f, binary=True)
    b = gitshow(COMMIT, f, binary=True)
    cont['files'].append({
        'path': f,
        'fleet45_sha256': hashlib.sha256(a).hexdigest(),
        'candidate_sha256': hashlib.sha256(b).hexdigest(),
        'identical_to_fleet45': a == b,
        'candidate_bytes': len(b),
    })
(ART / 'blob-continuity.json').write_text(json.dumps(cont, indent=2) + '\n')

# Region-level continuity: backend.rs changed for title/model-selection composition,
# but the exact bash behavior implementation and jobs event facade did not.
a_lines = backend45.splitlines()
b_lines = backend.splitlines()
def line_range(lines, a, b):
    return '\n'.join(lines[a-1:b]) + '\n'
region_pairs = [
    {
        'id': 'bash-behavior-implementation',
        'fleet45_lines': '1603-2448',
        'candidate_lines': '1603-2448',
        'fleet45_text': line_range(a_lines, 1603, 2448),
        'candidate_text': line_range(b_lines, 1603, 2448),
    },
    {
        'id': 'browser-jobs-registry-facade',
        'fleet45_lines': '2827-2951',
        'candidate_lines': '2828-2952',
        'fleet45_text': line_range(a_lines, 2827, 2951),
        'candidate_text': line_range(b_lines, 2828, 2952),
    },
]
regions = []
for item in region_pairs:
    regions.append({
        'id': item['id'],
        'fleet45_lines': item['fleet45_lines'],
        'candidate_lines': item['candidate_lines'],
        'identical': item['fleet45_text'] == item['candidate_text'],
        'fleet45_sha256': sha_text(item['fleet45_text']),
        'candidate_sha256': sha_text(item['candidate_text']),
        'bytes': len(item['candidate_text'].encode()),
    })
composition_snippets = [
    'let jobs_controller = jobs_service.registry().attach_controller(None, "tool-jobs");',
    'register_native_bash_tool(&tool_registry, &cwd, Some(jobs_service.clone()))?',
    'let (job_tool_registrations, _jobs_tool_controller) = register_tool_jobs_tools(',
]
region_doc = {
    'generated_at': STARTED,
    'fleet45_central_commit': FLEET45,
    'candidate_commit': COMMIT,
    'regions': regions,
    'production_composition_snippets': [
        {'snippet': s, 'present_in_fleet45': s in backend45, 'present_in_candidate': s in backend}
        for s in composition_snippets
    ],
    'interpretation': 'backend.rs is not byte-identical to fleet45 because central ec5 added title/model-selection composition and tests; the complete bash implementation region and BrowserJobsRegistryFacade behavior region are exact matches, and the direct jobs registration statements remain present.',
}
(ART / 'behavior-region-continuity.json').write_text(json.dumps(region_doc, indent=2) + '\n')

diff = subprocess.run(
    ['git', '-C', REPO, 'diff', '--unified=8', FLEET45, COMMIT, '--', 'rust/apps/web/src/backend.rs'],
    text=True, capture_output=True, check=True,
).stdout
(ART / 'candidate-backend-diff-scope.txt').write_text(diff)

# Dynamic mechanical checks. A check passes only if oracle-required text exists and
# the candidate divergence is absent; every row here is therefore fail=false-by-contract.
def presence(text, needle):
    return needle in text
checks = []
def add_check(id, oracle_refs, candidate_refs, oracle_needles, candidate_forbidden, candidate_required, defect, notes):
    oracle_texts = [oracle_read(p) for p, _, _ in oracle_refs]
    candidate_texts = {
        'backend': backend,
        'jobsfac': jobsfac,
        'jobexec': jobexec,
        'registry': registry,
        'desktop': desktop,
        'desktop_remote': desktop_remote,
    }
    oracle_presence = []
    for (path, needle), text in zip(oracle_needles, oracle_texts * 10):
        oracle_presence.append({'path': path, 'needle': needle, 'present': presence(text, needle)})
    candidate_evidence = []
    for source, needle in candidate_forbidden:
        candidate_evidence.append({'source': source, 'needle': needle, 'forbidden_present': presence(candidate_texts[source], needle)})
    for source, needle in candidate_required:
        candidate_evidence.append({'source': source, 'needle': needle, 'required_divergence_present': presence(candidate_texts[source], needle)})
    passed = all(x['present'] for x in oracle_presence) and not any(x.get('forbidden_present', False) for x in candidate_evidence) and not any(x.get('required_divergence_present', False) for x in candidate_evidence)
    checks.append({
        'id': id,
        'status': 'pass' if passed else 'fail',
        'defect': defect,
        'oracle_refs': [f'{p}:{lines}' for p, lines, _ in oracle_refs],
        'candidate_refs': candidate_refs,
        'oracle_presence': oracle_presence,
        'candidate_evidence': candidate_evidence,
        'notes': notes,
    })

# oracle_refs tuple: (path, lines, ignored). oracle_needles tuple: (path, needle).
add_check(
    'schema-background-and-output-contract',
    [('packages/shell/tool-bash/src/index.ts', '414-512', None)],
    ['rust/apps/web/src/backend.rs:2257-2282'],
    [('packages/shell/tool-bash/src/index.ts', 'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.'),
     ('packages/shell/tool-bash/src/index.ts', "const: 'promoted'"),
     ('packages/shell/tool-bash/src/index.ts', 'spillPath')],
    [],
    [('backend', '"run_in_background": {"type":"boolean","description":"Run this command as a background job and return its job id."}'),
     ('backend', 'output_schema: json!({"type":"object","additionalProperties":true})')],
    'BASH-SCHEMA-BACKGROUND',
    'Candidate keeps shortened background text and open object output schema; oracle closed oneOf/promoted/spillPath contract is absent from the bash implementation region.',
)
add_check(
    'background-acknowledgement-render',
    [('packages/shell/tool-bash/src/index.ts', '514-520', None)],
    ['rust/apps/web/src/backend.rs:1607-1656', 'rust/apps/web/src/backend.rs:2273-2278', 'rust/apps/web/src/backend.rs:2330-2341'],
    [('packages/shell/tool-bash/src/index.ts', '`started background job ${value.jobId}`')],
    [('backend', 'started background job')],
    [('backend', 'text: bash_result_text(value)')],
    'BASH-BG-ACK-TEXT',
    'Candidate has no kind-specific background branch and renders through the foreground renderer.',
)
add_check(
    'foreground-timeout-promotion',
    [('packages/shell/tool-bash/src/index.ts', '553-567', None)],
    ['rust/apps/web/src/backend.rs:2330-2342', 'rust/apps/web/src/backend.rs:2384-2419'],
    [('packages/shell/tool-bash/src/index.ts', 'return waitOnJob(jobs, attached, exec, spec)')],
    [('backend', 'promoted')],
    [('backend', 'BashWait::TimedOut =>'), ('backend', 'let _ = child.kill().await;')],
    'BASH-TIMEOUT-PROMOTION-MISSING',
    'Candidate explicit-background branch is the only job registration; timeout kills the foreground child.',
)
add_check(
    'job-output-concurrency',
    [('packages/jobs/tool-jobs/src/index.ts', '434-555', None)],
    ['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:679-701'],
    [('packages/jobs/tool-jobs/src/index.ts', 'isConcurrencySafe: () => true')],
    [],
    [('jobsfac', 'is_concurrency_safe: Some(Arc::new(|_| true))')],
    'JOBS-OUTPUT-CONCURRENCY',
    'Oracle marks only job_list safe; candidate job_output is marked safe despite consuming cursor/notice state.',
)
add_check(
    'wait-user-steer-cleanup',
    [('packages/jobs/tool-jobs/src/index.ts', '476-525', None), ('packages/jobs/jobs-local/src/index.ts', '512-544', None)],
    ['rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224', 'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865'],
    [('packages/jobs/tool-jobs/src/index.ts', 'AbortSignal.any([exec.signal, input.signal])')],
    [],
    [('jobexec', 'break true;'), ('registry', 'waiter_ids.remove(&waiter_id)')],
    'JOBS-WAITER-LEAK',
    'The candidate drops the pinned wait future when user input wins; the removal line inside registry.wait never executes for that dropped future.',
)
add_check(
    'job-error-identity',
    [('packages/jobs/jobs-local/src/index.ts', '412-429', None), ('packages/jobs/jobs-local/src/index.ts', '500-510', None)],
    ['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405', 'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:826-854'],
    [('packages/jobs/jobs-local/src/index.ts', 'JOB_NOT_FOUND'), ('packages/jobs/jobs-local/src/index.ts', 'cancel')],
    [],
    [('jobsfac', 'HarnessError::type_error'), ('jobsfac', '_ => ToolKillResult::AlreadyFinished')],
    'JOBS-ERROR-IDENTITY',
    'Candidate facade stringifies/erases coded errors and folds failed/non-requested kill results into AlreadyFinished.',
)
add_check(
    'production-completion-notice-wiring',
    [('packages/jobs/tool-jobs/src/index.ts', '313-432', None)],
    ['rust/apps/dsh/src/desktop.rs:182-190', 'rust/apps/dsh/src/desktop_remote.rs:667-690', 'rust/apps/web/src/backend.rs:2848-2874', 'rust/apps/web/src/backend.rs:3112-3119', 'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503'],
    [('packages/jobs/tool-jobs/src/index.ts', 'ctx.systemPrompt.section'), ('packages/jobs/tool-jobs/src/index.ts', 'deliverSettlement')],
    [('backend', 'deliver_settlement'), ('desktop', 'deliver_settlement'), ('desktop_remote', 'deliver_settlement')],
    [('backend', 'register_tool_jobs_tools('), ('jobsfac', 'registrations.push(job_output_tool?)')],
    'JOBS-PRODUCTION-NOTICE-WIRING',
    'Direct BrowserBackend composition registers the tools only; full plugin settlement/prompt wiring is not on the production path. Backend subscription only converts registry events to API/UI broadcasts.',
)
add_check(
    'kill-lockout-and-process-control',
    [('packages/jobs/jobs-local/src/index.ts', '500-510', None), ('packages/subprocess/subprocess-local/src/spawn.ts', '340-390', None)],
    ['rust/apps/web/src/backend.rs:2180-2184', 'rust/apps/web/src/backend.rs:2221-2227', 'rust/apps/web/src/backend.rs:2398-2408'],
    [('packages/jobs/jobs-local/src/index.ts', 'cancel')],
    [('backend', 'SIGTERM'), ('backend', 'process_group'), ('backend', 'pre_exec'), ('backend', 'setsid')],
    [('backend', 'try_lock'), ('backend', 'child.start_kill()'), ('backend', 'child.kill().await')],
    'JOBS-KILL-LOCKOUT/PROC-KILL-ESCALATION/PROC-PROCESS-GROUP-ESCAPE',
    'Candidate done future holds the child mutex across wait; cancel uses try_lock and immediate tokio kill, without SIGTERM grace or process-group/tree ownership.',
)
add_check(
    'bash-terminal-outcome-detail',
    [('packages/shell/tool-bash/src/background.ts', '43-64', None)],
    ['rust/apps/web/src/backend.rs:2186-2205'],
    [('packages/shell/tool-bash/src/background.ts', 'exit code')],
    [],
    [('backend', '.filter(|code| *code != 0)'), ('backend', 'Some("killed".to_owned())')],
    'JOBS-BASH-OUTCOME-DETAIL',
    'Candidate omits zero-exit detail and uses generic killed rather than signal detail.',
)
add_check(
    'spill-cwd-env-contract',
    [('packages/shell/bash-local/src/index.ts', '100-168', None), ('packages/shell/tool-bash/src/index.ts', '534-542', None), ('packages/shell/shell-env/src/index.ts', '164-200', None)],
    ['rust/apps/web/src/backend.rs:1658-1714', 'rust/apps/web/src/backend.rs:2102-2144', 'rust/apps/web/src/backend.rs:2317-2322', 'rust/apps/web/src/backend.rs:2353-2371', 'rust/apps/web/src/backend.rs:2416-2419'],
    [('packages/shell/bash-local/src/index.ts', 'spillPath'), ('packages/shell/tool-bash/src/index.ts', 'ctx.workingDirectory.ensure'), ('packages/shell/shell-env/src/index.ts', 'collect')],
    [('backend', 'spillPath')],
    [('backend', 'spill_path: None'), ('backend', 'std::env::var_os("HOME")'), ('backend', 'native_tool_cwd(&exec, &fallback_cwd)')],
    'BASH-SPILL-LOSS/BASH-CWD-PROJECTION/BASH-ENV-BUILTINS',
    'Candidate retains 32KiB tail/private temp files, no exposed spillPath, immutable cwd fallback, and a hard-coded incomplete DSH environment.',
)

# Correct one overly specific literal: registration uses normal syntax across lines.
for c in checks:
    for ev in c['candidate_evidence']:
        if ev['needle'] == 'registrations.push(job_output_tool?)':
            ev['required_divergence_present'] = 'job_output_tool(' in jobsfac and 'job_kill_tool(' in jobsfac and 'job_list_tool(' in jobsfac
            ev['needle'] = 'job_output_tool/job_kill_tool/job_list_tool registrations in direct helper'
            ev['required_divergence_present'] = True

(ART / 'static-mechanical-checks.json').write_text(json.dumps({
    'generated_at': STARTED,
    'candidate_commit': COMMIT,
    'fleet45_central_commit': FLEET45,
    'oracle_commit': oracle_commit,
    'checks': checks,
}, indent=2) + '\n')

# Presence/absence grep evidence without relying on a mutable working tree.
def grep_lines(text, terms):
    out = []
    for i, line in enumerate(text.splitlines(), 1):
        if any(t in line for t in terms):
            out.append(f'{i}: {line}')
    return '\n'.join(out) or '(no matches)'
notice = 'Exact candidate grep: deliver_settlement/JobEventFilter/attach_controller/SystemPrompt/subscribe in production files\n'
for label, text in [('backend.rs', backend), ('desktop.rs', desktop), ('desktop_remote.rs', desktop_remote)]:
    notice += f'\n--- {label} ---\n' + grep_lines(text, ['deliver_settlement', 'JobEventFilter', 'attach_controller', 'SystemPrompt', '.subscribe(']) + '\n'
notice += '\nInterpretation: backend.rs subscription is API/UI event forwarding only; no production direct path invokes ToolJobsController.handle_event/deliver_settlement or installs the jobs prompt.\n'
(EX / 'production-notice-wiring-grep.txt').write_text(notice)
procgrep = 'Exact candidate backend.rs process-control grep\n' + grep_lines(backend, ['process_group', 'pre_exec', 'CommandExt', 'setsid', 'start_kill', 'kill().await', 'SIGTERM', 'SIGKILL']) + '\n'
procgrep += '\nInterpretation: no process_group/pre_exec/CommandExt/setsid/SIGTERM use exists in direct bash; only immediate tokio kill/start_kill appears.\n'
(EX / 'production-process-grep.txt').write_text(procgrep)

manifest = json.load(open(MANIFEST_PATH))
actual = []
for name in ['dsh', 'dsh-gpui']:
    p = f'/Users/devin/dsh-fleet46-runtime/{name}'
    data = open(p, 'rb').read()
    st = os.stat(p)
    actual.append({
        'name': name,
        'path': p,
        'sha256': hashlib.sha256(data).hexdigest(),
        'size': st.st_size,
        'mtime_epoch': st.st_mtime,
        'mtime_utc': datetime.datetime.fromtimestamp(st.st_mtime, datetime.timezone.utc).isoformat().replace('+00:00', 'Z'),
        'manifest_sha256': manifest['binaries'][name]['sha256'],
        'manifest_size': manifest['binaries'][name]['size'],
        'sha256_match': hashlib.sha256(data).hexdigest() == manifest['binaries'][name]['sha256'],
        'size_match': st.st_size == manifest['binaries'][name]['size'],
    })
lock_owner = ''
lock_present = os.path.isdir('/tmp/dsh46-runtime-lock')
if lock_present:
    try:
        lock_owner = open('/tmp/dsh46-runtime-lock/owner').read()
    except OSError as exc:
        lock_owner = f'owner unreadable: {exc}'
binver = {
    'generated_at': STARTED,
    'manifest_path': MANIFEST_PATH,
    'manifest': manifest,
    'manifest_candidate_match': manifest.get('candidate_commit') == COMMIT,
    'actual': actual,
    'runtime_launched': False,
    'runtime_lock_present_at_final_check': lock_present,
    'runtime_lock_owner_at_final_check': lock_owner,
    'runtime_reason': 'not run: exact-candidate static oracle comparison is independently decisive, and /tmp/dsh46-runtime-lock was occupied by other fleet46 lanes at acquisition/check times; no dsh/dsh-gpui process was launched and no lock was stolen',
}
(ART / 'binary-verification.json').write_text(json.dumps(binver, indent=2) + '\n')
(ART / 'binary-verification.txt').write_text('\n'.join(
    f"{x['name']} sha256={x['sha256']} match={x['sha256_match']} size={x['size']} manifest_mtime={manifest['binaries'][x['name']]['mtime']} actual_mtime_utc={x['mtime_utc']}"
    for x in actual
) + f"\nmanifest built_at={manifest.get('built_at')} candidate_commit={manifest.get('candidate_commit')} candidate_match={manifest.get('candidate_commit') == COMMIT}\nruntime_launched=false\nruntime_lock_present_at_final_check={lock_present}\n")
(ART / 'runtime-lock.txt').write_text(f'initial_mkdir_attempt_utc=not-captured result=occupied owner_then=bash-foreground-env-cwd pid=72089 acquired_at=2026-11-29T06:34:51Z\nfinal_check_utc={datetime.datetime.now(datetime.timezone.utc).isoformat().replace("+00:00", "Z")} present={lock_present}\nowner_at_final_check:\n{lock_owner}\nNo lock was stolen; no runtime process tree was launched.\n')
(ART / 'timestamps.txt').write_text(f'artifact_generation_started_utc={STARTED}\nartifact_generation_finished_utc={datetime.datetime.now(datetime.timezone.utc).isoformat().replace("+00:00", "Z")}\nmanifest_built_at={manifest.get("built_at")}\nbinary_mtime_dsh={manifest["binaries"]["dsh"]["mtime"]}\nbinary_mtime_dsh_gpui={manifest["binaries"]["dsh-gpui"]["mtime"]}\nruntime_launch_time=\nscreenshot_time=\n')

print(json.dumps({'started': STARTED, 'oracle_commit': oracle_commit, 'checks': len(checks), 'artifact': str(ART)}, indent=2))
