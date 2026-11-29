#!/usr/bin/env python3
"""Generate exact-commit static evidence for fleet50 bash-jobs-lifecycle-residual.

Read-only validation helper: it uses `git show <commit>:path` and never mutates either repository.
"""
from __future__ import annotations

import hashlib
import json
import os
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/bash-jobs-lifecycle-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = Path('/Users/devin/repos/deepseek-harness')
COMMIT = '2af33fae601a4cfcadca2582fa313f4737286564'
FLEET48 = '95f4830e7a686e3877023d3e25579d64674e42f2'
ORACLE_COMMIT = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

CANDIDATE_PATHS = {
    'backend': 'rust/apps/web/src/backend.rs',
    'desktop': 'rust/apps/dsh/src/desktop.rs',
    'desktop_remote': 'rust/apps/dsh/src/desktop_remote.rs',
    'sandbox_factories': 'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',
    'jobs_factories': 'rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs',
    'tool_jobs_execute': 'rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs',
    'jobs_registry': 'rust/crates/jobs/jobs-local/src/units/u039c/registry.rs',
    'bash_local_process': 'rust/crates/shell/bash-local/src/units/u110b/process.rs',
    'bash_sandbox': 'rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs',
    'shell_env': 'rust/crates/shell/shell-env/src/units/u114a/mod.rs',
    'boot_factories': 'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
}

ORACLE_PATHS = {
    'tool_bash_index': 'packages/shell/tool-bash/src/index.ts',
    'tool_bash_render': 'packages/shell/tool-bash/src/render.ts',
    'tool_bash_background': 'packages/shell/tool-bash/src/background.ts',
    'tool_jobs_index': 'packages/jobs/tool-jobs/src/index.ts',
    'jobs_local_index': 'packages/jobs/jobs-local/src/index.ts',
    'shell_env_index': 'packages/shell/shell-env/src/index.ts',
    'working_directory_index': 'packages/session/working-directory/src/index.ts',
    'bash_local_index': 'packages/shell/bash-local/src/index.ts',
    'subprocess_spawn': 'packages/subprocess/subprocess-local/src/spawn.ts',
    'subprocess_types': 'packages/subprocess/subprocess/src/types.ts',
}


def run(cmd: list[str], cwd: str | None = None) -> str:
    return subprocess.check_output(cmd, cwd=cwd, text=True)


def git_show(repo: str, commit: str, path: str) -> str:
    return run(['git', '-C', repo, 'show', f'{commit}:{path}'])


def git_text_or_none(repo: str, commit: str, path: str) -> str | None:
    try:
        return git_show(repo, commit, path)
    except subprocess.CalledProcessError:
        return None


def sha(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def numbered(text: str, start: int, end: int) -> str:
    lines = text.splitlines()
    return '\n'.join(f'{n:5d}\t{lines[n-1]}' for n in range(start, min(end, len(lines)) + 1)) + '\n'


def find_lines(text: str, needle: str) -> list[int]:
    return [i + 1 for i, line in enumerate(text.splitlines()) if needle in line]


def write(path: str, text: str) -> None:
    p = ART / path
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding='utf-8')


def main() -> None:
    now = datetime.now(timezone.utc).isoformat()
    candidate = {key: git_show(RUST, COMMIT, path) for key, path in CANDIDATE_PATHS.items()}
    oracle = {key: (ORACLE / path).read_text(encoding='utf-8') for key, path in ORACLE_PATHS.items()}

    # Hash continuity against fleet48. Missing paths are explicit rather than treated as unchanged.
    continuity = {}
    for key, path in CANDIDATE_PATHS.items():
        before = git_text_or_none(RUST, FLEET48, path)
        after = candidate[key]
        continuity[key] = {
            'path': path,
            'fleet48_sha256': sha(before) if before is not None else None,
            'candidate_sha256': sha(after),
            'byte_identical_to_fleet48': before == after if before is not None else False,
            'existed_in_fleet48': before is not None,
        }
    write('blob-continuity.json', json.dumps(continuity, indent=2) + '\n')

    backend = candidate['backend']
    desktop = candidate['desktop']
    remote = candidate['desktop_remote']
    sf = candidate['sandbox_factories']
    jf = candidate['jobs_factories']
    tje = candidate['tool_jobs_execute']
    reg = candidate['jobs_registry']
    blp = candidate['bash_local_process']
    bs = candidate['bash_sandbox']

    expected_bg = 'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.'
    expected_timeout_promote = 'on expiry the command moves to the background as a job instead of being killed.'
    expected_ack = '`started background job ${value.jobId}`'

    checks = {
        'production_backend': {
            'mentions_run_in_background_anywhere': 'run_in_background' in backend,
            'mentions_job_output_anywhere': 'job_output' in backend,
            'mentions_job_list_anywhere': 'job_list' in backend,
            'mentions_job_kill_anywhere': 'job_kill' in backend,
            'schema_has_workdir': '"workdir"' in backend[backend.index('fn register_native_bash_tool'):backend.index('/// Live ownership')],
            'schema_has_run_in_background': '"run_in_background"' in backend[backend.index('fn register_native_bash_tool'):backend.index('/// Live ownership')],
            'output_schema_is_open_additional_properties_true': '"additionalProperties":true' in backend,
            'uses_process_current_dir_not_session_projection': 'let cwd = std::env::current_dir()' in backend,
            'uses_tokio_command_bin_bash': 'tokio::process::Command::new("/bin/bash")' in backend,
            'has_process_group_or_setsid': 'process_group' in backend or 'setsid' in backend,
            'has_sigterm_or_sigkill_logic': 'SIGTERM' in backend or 'SIGKILL' in backend,
            'legacy_tools_default_none': 'legacy_tools: None' in backend,
            'production_constructs_fresh_tool_registry': 'let tool_registry = Arc::new(ToolRegistry::new());' in backend,
            'production_registers_native_bash_before_optional_legacy': 'let bash_registration = register_native_bash_tool(&tool_registry)?;' in backend,
            'turn_composition_uses_that_fresh_registry': 'TurnCompositionServices::nvidia_nim_with_api_key_resolver(\n                tool_registry,' in backend,
        },
        'desktop_composition': {
            'desktop_extracts_booted_tools_service': 'get::<ToolRegistry' in desktop or 'get("tools")' in desktop,
            'desktop_extracts_booted_jobs_service': 'get::<JobsService' in desktop or 'get("jobs")' in desktop,
            'desktop_extracts_only_llm_default_presets_permissions_plugin_manager_relevant_slice': all(x in desktop for x in ['get::<LlmRuntime>("llm")', 'get::<AgentDefaultModelConfig>("agentDefaultModel")', 'PLUGIN_MANAGER_SERVICE_KEY']),
            'desktop_remote_passes_legacy_tools': 'legacy_tools' in remote,
            'desktop_remote_uses_default_options': '..dsh_app_web::backend::BrowserBackendOptions::default()' in remote,
        },
        'native_shell_composition_unwired_in_gpui': {
            'schema_has_run_in_background': '"run_in_background"' in sf,
            'schema_background_description_oracle_exact': expected_bg in sf,
            'schema_timeout_promotion_description_oracle_exact': expected_timeout_promote in sf,
            'output_schema_has_background_and_promoted': '"const": "background"' in sf and '"const": "promoted"' in sf,
            'render_ack_oracle_exact': 'started background job' in sf,
            'render_ack_actual_bracketed_running_variant': '[running in background job' in sf,
            'foreground_timeout_promotion_branch_exists': '"kind":"promoted"' in sf,
            'job_output_source_spill_hardcoded_none': 'spill_path: None' in sf,
            'bash_run_result_streams_have_no_spill_field': 'pub struct CollectedOutput' in bs and 'spill_path' not in bs[bs.index('pub struct CollectedOutput'):bs.index('pub struct BashRunResult')],
            'cwd_uses_agent_header_not_working_directory_ensure': 'agent.header().cwd.clone()' in sf,
            'execution_facts_profile_none': 'profile: None' in sf,
            'execution_facts_node_none': 'node_executable: None' in sf,
        },
        'native_jobs_composition_unwired_in_gpui': {
            'job_output_marked_concurrency_safe': 'is_concurrency_safe: Some(Arc::new(|_| true))' in jf[jf.index('fn job_output_tool'):jf.index('impl Clone for ComposedJobsFacade')],
            'job_list_marked_concurrency_safe': 'is_concurrency_safe: Some(Arc::new(|_| true))' in jf[jf.index('fn job_list_tool'):jf.index('fn job_kill_tool')],
            'facade_read_error_maps_to_bare_message': '.map_err(|error| error.message)' in jf[jf.index('async fn read'):jf.index('async fn get')],
            'facade_kill_error_collapses_to_already_finished': '_ => ToolKillResult::AlreadyFinished' in jf,
            'user_steered_branch_drops_wait_future_before_cleanup': 'if user_steered() {\n            break true;' in tje,
            'registry_waiter_cleanup_is_inside_wait_future': 'job.waiter_ids.remove(&waiter_id);' in reg,
            'completion_notice_subscription_exists_in_native_plugin': 'registry.subscribe(' in jf and 'deliver_settlement' in jf,
            'system_prompt_section_exists_in_native_plugin': 'SYSTEM_PROMPT_TEXT' in jf,
        },
        'native_process_support': {
            'bash_local_process_group_zero': 'process_group(0)' in blp,
            'bash_local_negative_pgid_signal': 'kill(-pid, signal)' in blp,
            'bash_local_sigterm_then_sigkill_escalation': 'TERM' in blp and 'KILL' in blp and 'escalation_at' in blp,
            'bash_local_spill_collector_exists': 'spill_path: read.spill_path' in blp,
        },
        'oracle_reference_strings': {
            'oracle_background_description_exact_present': expected_bg in oracle['tool_bash_index'],
            'oracle_timeout_promotion_text_present': expected_timeout_promote in oracle['tool_bash_index'],
            'oracle_ack_exact_source_present': 'started background job' in oracle['tool_bash_index'],
            'oracle_job_output_not_marked_concurrency_safe': 'isConcurrencySafe' not in oracle['tool_jobs_index'][oracle['tool_jobs_index'].index("name: 'job_output'"):oracle['tool_jobs_index'].index("name: 'job_list'")],
            'oracle_job_list_marked_concurrency_safe': 'isConcurrencySafe: () => true' in oracle['tool_jobs_index'],
        },
    }
    write('static-mechanical-checks.json', json.dumps(checks, indent=2) + '\n')

    # Source index: first line for key anchors, exact commit/source. Ranges are 1-based inclusive.
    anchors = {
        'candidate': {
            'backend_options_legacy_default': ('backend', 1774, 1799),
            'backend_native_bash_renderer_schema_execute': ('backend', 1864, 2085),
            'backend_production_tool_registry_composition': ('backend', 2460, 2505),
            'desktop_booted_service_extraction': ('desktop', 164, 190),
            'desktop_remote_backend_options': ('desktop_remote', 755, 770),
            'web_dispatcher_backend_options': ('backend', 4614, 4632),
            'native_shell_schema': ('sandbox_factories', 779, 870),
            'native_shell_render': ('sandbox_factories', 1060, 1115),
            'native_bash_job_source_outcome': ('sandbox_factories', 1438, 1515),
            'native_timeout_promotion': ('sandbox_factories', 1690, 1810),
            'native_shell_execute_background_cwd_env': ('sandbox_factories', 1868, 2075),
            'native_shell_plugin_registration': ('sandbox_factories', 2208, 2292),
            'jobs_facade_error_identity': ('jobs_factories', 338, 405),
            'tool_jobs_plugin_notice_wiring': ('jobs_factories', 459, 620),
            'job_output_tool': ('jobs_factories', 635, 710),
            'job_kill_tool': ('jobs_factories', 757, 815),
            'tool_jobs_wait_release': ('tool_jobs_execute', 184, 249),
            'registry_kill_wait': ('jobs_registry', 771, 881),
            'bash_local_process_group_spill_escalation': ('bash_local_process', 215, 470),
            'bash_sandbox_no_spill_projection': ('bash_sandbox', 660, 700),
            'shell_env_collect': ('shell_env', 331, 370),
        },
        'oracle': {
            'bash_schema_render_execute': ('tool_bash_index', 414, 580),
            'bash_promotion_wait': ('tool_bash_index', 383, 413),
            'bash_renderer_spill': ('tool_bash_render', 11, 118),
            'bash_background_outcome_sources_cancel': ('tool_bash_background', 43, 144),
            'tool_jobs_prompt_notice_output_kill': ('tool_jobs_index', 313, 614),
            'jobs_error_kill_wait_settlement': ('jobs_local_index', 412, 544),
            'jobs_settlement_exactly_once': ('jobs_local_index', 619, 654),
            'shell_env_collect': ('shell_env_index', 159, 200),
            'working_directory_ensure': ('working_directory_index', 155, 189),
            'bash_local_spill_env': ('bash_local_index', 90, 174),
            'subprocess_tree_escalation': ('subprocess_spawn', 126, 157),
            'subprocess_grace_sigterm_sigkill': ('subprocess_spawn', 360, 390),
            'subprocess_detached_spawn': ('subprocess_spawn', 456, 500),
            'subprocess_spec_grace': ('subprocess_types', 77, 105),
        },
    }
    index = {'generated_at': now, 'candidate_commit': COMMIT, 'oracle_commit': ORACLE_COMMIT, 'anchors': {}}
    for side, mapping in anchors.items():
        index['anchors'][side] = {}
        for name, (key, start, end) in mapping.items():
            source = candidate if side == 'candidate' else oracle
            path = CANDIDATE_PATHS.get(key) if side == 'candidate' else ORACLE_PATHS.get(key)
            index['anchors'][side][name] = {'path': path, 'lines': [start, end]}
    write('source-index.json', json.dumps(index, indent=2) + '\n')

    excerpt_specs = [
        ('candidate-production-composition.txt', 'candidate', [
            'backend_options_legacy_default', 'backend_native_bash_renderer_schema_execute',
            'backend_production_tool_registry_composition', 'desktop_booted_service_extraction',
            'desktop_remote_backend_options', 'web_dispatcher_backend_options']),
        ('candidate-native-shell.txt', 'candidate', [
            'native_shell_schema', 'native_shell_render', 'native_bash_job_source_outcome',
            'native_timeout_promotion', 'native_shell_execute_background_cwd_env',
            'native_shell_plugin_registration']),
        ('candidate-jobs.txt', 'candidate', [
            'jobs_facade_error_identity', 'tool_jobs_plugin_notice_wiring', 'job_output_tool',
            'job_kill_tool', 'tool_jobs_wait_release', 'registry_kill_wait']),
        ('candidate-process-env.txt', 'candidate', [
            'bash_local_process_group_spill_escalation', 'bash_sandbox_no_spill_projection',
            'shell_env_collect']),
        ('oracle-bash.txt', 'oracle', [
            'bash_schema_render_execute', 'bash_promotion_wait', 'bash_renderer_spill',
            'bash_background_outcome_sources_cancel']),
        ('oracle-jobs.txt', 'oracle', [
            'tool_jobs_prompt_notice_output_kill', 'jobs_error_kill_wait_settlement',
            'jobs_settlement_exactly_once']),
        ('oracle-process-env.txt', 'oracle', [
            'shell_env_collect', 'working_directory_ensure', 'bash_local_spill_env',
            'subprocess_tree_escalation', 'subprocess_grace_sigterm_sigkill',
            'subprocess_detached_spawn', 'subprocess_spec_grace']),
    ]
    for filename, side, names in excerpt_specs:
        out = []
        for name in names:
            key, start, end = anchors[side][name]
            source = candidate if side == 'candidate' else oracle
            path = CANDIDATE_PATHS.get(key) if side == 'candidate' else ORACLE_PATHS.get(key)
            commit = COMMIT if side == 'candidate' else ORACLE_COMMIT
            out.append(f'===== {name}: {path}:{start}-{end} @ {commit} =====\n')
            out.append(numbered(source[key], start, end))
        write('excerpts/' + filename, '\n'.join(out))

    # Production-composition grep evidence: positive extraction list and absence checks.
    grep_lines = []
    for label, text, needles in [
        ('backend.rs', backend, ['run_in_background', 'job_output', 'job_list', 'job_kill', 'register_tool_jobs_tools', 'BrowserJobsRegistryFacade']),
        ('desktop.rs', desktop, ['get::<ToolRegistry', 'get("tools")', 'JobsService', 'get::<LlmRuntime>("llm")', 'PLUGIN_MANAGER_SERVICE_KEY']),
        ('desktop_remote.rs', remote, ['legacy_tools', 'BrowserBackendOptions::default', 'compose_plugin_manager: false']),
    ]:
        for needle in needles:
            hits = find_lines(text, needle)
            grep_lines.append(f'{label} contains {needle!r}: {hits if hits else "NO MATCH"}')
    write('excerpts/production-composition-grep.txt', '\n'.join(grep_lines) + '\n')

    # Runtime freshness evidence at generation time. Later polls can append to runtime-polls.jsonl.
    manifest = Path('/Users/devin/dsh-fleet50-runtime/build-manifest.json')
    runtime = {
        'checked_at': now,
        'manifest_path': str(manifest),
        'manifest_exists': manifest.exists(),
        'runtime_dir_exists': manifest.parent.exists(),
        'lock_path': '/tmp/dsh50-runtime-lock',
        'lock_exists_at_check': Path('/tmp/dsh50-runtime-lock').exists(),
        'status': 'blocked: manifest absent at static-evidence generation; no binary launched and no runtime lock acquired',
        'candidate_commit_required': COMMIT,
    }
    if manifest.exists():
        try:
            runtime['manifest'] = json.loads(manifest.read_text())
        except Exception as exc:  # evidence only
            runtime['manifest_parse_error'] = str(exc)
    write('binary-verification.json', json.dumps(runtime, indent=2) + '\n')
    with (ART / 'runtime-polls.jsonl').open('a', encoding='utf-8') as fh:
        fh.write(json.dumps({'checked_at': now, 'manifest_exists': manifest.exists(), 'runtime_dir_exists': manifest.parent.exists(), 'lock_exists': runtime['lock_exists_at_check']}) + '\n')

    write('timestamps.txt', f'static_evidence_generated_at={now}\n')


if __name__ == '__main__':
    main()
