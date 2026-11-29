#!/usr/bin/env python3
import json
from datetime import datetime, timezone
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/bash-jobs-lifecycle-residual')
COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
ORACLE_COMMIT='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
NOW=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def defect(id,title,classification,severity,active,summary,candidate_refs,oracle_refs,repro,surface):
    return {
      'id':id,'title':title,'fleet45_overlap':classification,'severity':severity,'active_defect':active,
      'summary':summary,'behavior_surface':surface,'candidate_refs':candidate_refs,'oracle_refs':oracle_refs,
      'reproduction_or_static_proof':repro
    }

rows=[]
def add(row): rows.append(row)

add(defect(
 'GPUI-JOBS-TOOLING-ABSENT','GPUI production path exposes only a foreground-only bash shim; background-job tools are absent','new','critical',True,
 'The direct GPUI BrowserBackend composes a fresh ToolRegistry, registers its built-in bash shim, and leaves legacy/native profile tooling inactive. Its schema accepts only description/command/timeoutMs and there are no job_output/job_list/job_kill registrations or completion-notice subscriptions. This supersedes several fleet45 partial mismatches with total feature absence in the user-visible GPUI path.',
 ['rust/apps/web/src/backend.rs:1776-1795 (BrowserBackendOptions defaults legacy_tools: None)','rust/apps/web/src/backend.rs:1969-2085 (foreground-only bash shim)','rust/apps/web/src/backend.rs:2469-2476 (fresh registry plus optional legacy only)','rust/apps/web/src/backend.rs:2496-2499 (turn composition receives that registry)','rust/apps/dsh/src/desktop_remote.rs:760-765 (GPUI host uses default options)'],
 ['packages/shell/tool-bash/src/index.ts:433-435,544-551 (run_in_background contract)','packages/jobs/tool-jobs/src/index.ts:434-614 (job tools contract)','packages/jobs/tool-jobs/src/index.ts:372-432 (completion delivery)'],
 ['Static exact-source proof: compare GPUI schema keys at backend.rs:1973-1977 with oracle run_in_background at oracle index.ts:433-435; grep exact candidate backend.rs for job_output/job_list/job_kill registrations (none in the GPUI registry path). Runtime repro if lock available: open GPUI session, inspect exposed tools or ask the model to call bash with run_in_background; schema has no such property and no job tools exist.'],
 'direct GPUI BrowserBackend / desktop remote'))

add(defect(
 'BASH-SCHEMA-BACKGROUND','bash schema/background field coverage does not match oracle','residual','high',True,
 'The native profile implementation now has run_in_background and a closed output union, but the exact text is still not the oracle: background copy is paraphrased, and timeout copy is the non-promotion kill text even though promotion is configured. The GPUI production shim is worse: it omits run_in_background, workdir, sandbox_permissions/justification and uses an open object output schema.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:789-814 (native parameter copy)','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:822-927 (native output schema)','rust/apps/web/src/backend.rs:1969-1988 (GPUI shim schema/open output)'],
 ['packages/shell/tool-bash/src/index.ts:426-435 (exact timeout/background descriptions)','packages/shell/tool-bash/src/index.ts:449-520 (closed output schema and renderer)'],
 ['Mechanical comparison: oracle exact background description is absent from exact candidate source; native timeout text is the oracle non-promotion alternative despite wait_on_bash_job promotion. GPUI schema lacks run_in_background entirely.'],
 'native profile and GPUI'))

add(defect(
 'BASH-BG-ACK-TEXT','background acknowledgement text does not match oracle','residual','medium',True,
 'Native profile rendering returns "[running in background job <id>]" while the oracle returns exactly "started background job <id>". In the GPUI path no background result exists at all.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1068-1078','rust/apps/web/src/backend.rs:1973-1977 (no background input)'],
 ['packages/shell/tool-bash/src/index.ts:514-520'],
 ['Static renderer diff. Runtime in native profile, if reachable: bash run_in_background=true would produce bracketed running text rather than exact oracle ack.'],
 'native profile; absent in GPUI'))

add(defect(
 'BASH-CWD-PROJECTION','bash cwd bypasses workingDirectory.ensure projection','residual','high',True,
 'Native execution resolves the session cwd from agent.header().cwd and falls back to the sandbox workspace root; it does not call the oracle working-directory service that can materialize/persist the authoritative session workspace. The GPUI shim uses the host process current working directory.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1970-1984','rust/apps/web/src/backend.rs:2007,2015'],
 ['packages/shell/tool-bash/src/index.ts:534-541'],
 ['Static proof: no workingDirectory.ensure call exists in the candidate shell execution path; oracle calls it before resolveWorkdir. Runtime repro would set a session cwd/workspace through the oracle service and execute pwd.'],
 'native profile and GPUI'))

add(defect(
 'BASH-ENV-BUILTINS','shell environment omits oracle managed facts in execution','residual','medium',True,
 'The shell-env service supports DSH_HOME/DSH_SHELL/DSH_SESSION_ID/profile/install/node facts, but the bash call site passes only session_id and hard-codes profile/node executable facts to None, losing oracle profile/install/node facts. The GPUI shim performs no shell-env collection at all.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1977-1984','rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-376','rust/apps/web/src/backend.rs:2012-2019'],
 ['packages/shell/tool-bash/src/index.ts:536,541','packages/shell/tool-bash/src/index.ts:537-543'],
 ['Static proof: candidate ExecutionFacts construction has profile: None and node_executable: None. Runtime repro in native profile: bash `env | grep ^DSH_` lacks profile/install/node facts expected under oracle composition.'],
 'native profile; worse in GPUI'))

add(defect(
 'BASH-SPILL-LOSS','large/bash-job output has no durable spill path and can be lost','residual','high',True,
 'The production native bash job source hard-codes spill_path None, foreground normalization hard-codes stdout_spill/stderr_spill None, and the production subprocess provider is bounded in-memory collection without oracle private spill files. The GPUI shim writes temporary files but reads only the first 64 KiB and deletes them in Drop, with no spillPath.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1425-1444','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1320-1366','rust/crates/subprocess/subprocess-local/src/local.rs:17-69','rust/apps/web/src/backend.rs:1919-1967,2042-2053'],
 ['packages/shell/tool-bash/src/render.ts:11-15,97-118','packages/shell/tool-bash/src/index.ts:480-498'],
 ['Static proof plus oracle comparison. Runtime repro: emit >64KiB from background or foreground bash; oracle exposes full-output spill path, candidate exposes truncation without a valid private spill path.'],
 'native profile and GPUI'))

add(defect(
 'JOBS-OUTPUT-CONCURRENCY','job_output is falsely marked concurrency-safe','residual','medium',True,
 'job_output consumes the model output cursor and may withdraw completion notices, so parallel calls race and lose output. Candidate still marks it concurrency-safe true. Oracle marks only job_list concurrency-safe and leaves job_output unsafe by omission.',
 ['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:635-657','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:729-751'],
 ['packages/jobs/tool-jobs/src/index.ts:434-547','packages/jobs/tool-jobs/src/index.ts:549-555'],
 ['Static proof: registry read advances model_cursor at candidate registry.rs:733-734 while the tool declares is_concurrency_safe true. Runtime repro: two concurrent job_output calls on one active job split/consume chunks nondeterministically.'],
 'native profile; job tool absent in GPUI'))

add(defect(
 'JOBS-WAITER-LEAK','user-steered/aborted job_output wait can leak registry waiter state and suppress completion notices','residual','high',True,
 'Although jobs-local now removes waiter ids if its async wait reaches cleanup, the tool layer pins the wait future and simply drops it when user input wins its 25ms polling loop or when the outer abort select wins. Dropping before polling completion means the post-select cleanup never runs. The stale waiter id makes settlement report awaited=true, so the tool-jobs controller suppresses the completion notice.',
 ['rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:668-686','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-874','rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:1161-1181'],
 ['packages/jobs/tool-jobs/src/index.ts:476-524','packages/jobs/jobs-local/src/index.ts:512-544,646-650'],
 ['Static control-flow proof. Runtime repro: start a long job, invoke job_output wait=true, insert user-authored next-step input before settlement, let the job finish without another waiter; registry still counts a waiter and no completion notice is delivered.'],
 'native profile; job tool absent in GPUI'))

add(defect(
 'JOBS-ERROR-IDENTITY','jobs errors lose name/code identity and kill collapses errors to already-finished','residual','medium',True,
 'The candidate JobsFacade converts JobError to a bare message, so JOB_NOT_FOUND, JOB_FOREIGN_SESSION, and wait-abort identity cannot reach the typed oracle boundary. Its kill facade maps every non-Requested outcome—including errors—to AlreadyFinished, so unknown/foreign jobs can be reported as already finished.',
 ['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:337-400','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:407-415'],
 ['packages/jobs/jobs-local/src/index.ts:412-429,512-544','packages/jobs/tool-jobs/src/index.ts:571-614'],
 ['Static proof. Runtime repro: call job_kill with an unknown/foreign job id; oracle propagates typed JobError, candidate facade returns already-finished.'],
 'native profile; job tool absent in GPUI'))

add(defect(
 'PROC-KILL-ESCALATION','production process termination is immediate SIGKILL, not SIGTERM-then-SIGKILL escalation','residual','high',True,
 'The generic subprocess-local provider actually used by the composed bash sandbox creates process groups but stop_child immediately sends SIGKILL to the group; no SIGTERM grace stage exists. A separate more faithful bash-local implementation exists, but it is not the provider used in this composition. GPUI kill_on_drop likewise has no staged tree termination.',
 ['rust/crates/subprocess/subprocess-local/src/local.rs:17-69,174-189,260-274','rust/apps/web/src/backend.rs:2012-2031'],
 ['packages/subprocess/subprocess/src/types.ts:84-98','packages/subprocess/subprocess-local/src/spawn.ts:360-388'],
 ['Static provider comparison. Runtime repro: background bash traps SIGTERM and logs the first signal; oracle receives SIGTERM before SIGKILL, candidate production path receives only SIGKILL.'],
 'native profile production provider and GPUI'))

add(defect(
 'JOBS-PRODUCTION-NOTICE-WIRING','GPUI production composition still does not wire jobs prompt/completion-notice delivery','residual','high',True,
 'Central43a8 now wires completion delivery in the native profile ToolJobsPlugin, but the direct GPUI BrowserBackend does not compose that plugin at all: no system-prompt section, no registry subscription, no followup/inject notice delivery, and no job tools. Thus the fleet45 direct-production defect remains in the target surface even though the unused/native-profile implementation improved.',
 ['rust/apps/web/src/backend.rs:2469-2499','rust/apps/dsh/src/desktop_remote.rs:760-765','rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-564 (native-profile wiring not reached by GPUI)'],
 ['packages/jobs/tool-jobs/src/index.ts:372-432'],
 ['Static wiring proof. Runtime repro in GPUI: no completion notice can appear because the job tools/service are never exposed.'],
 'direct GPUI BrowserBackend'))

add(defect(
 'BASH-TIMEOUT-PROMOTION-MISSING','foreground bash timeout is killed/timed out rather than promoted in GPUI; native implementation improved but schema still lies','residual','high',True,
 'The native profile implementation now attaches jobs and returns kind=promoted when a foreground wait expires, so that part is materially fixed outside GPUI. The GPUI shim still returns a foreground timedOut result and drops/kills the child. In addition, native schema text still says timeout kills the command even when promotion exists.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1702-1791,2021-2072','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:794-797','rust/apps/web/src/backend.rs:2027-2053'],
 ['packages/shell/tool-bash/src/index.ts:428-430,553-566','packages/shell/tool-bash/src/render.ts:68-82'],
 ['Static control-flow proof. Runtime repro in GPUI: bash sleep 5 with timeoutMs 100 returns timedOut foreground instead of jobId/promoted.'],
 'GPUI residual; native-profile core mostly fixed but schema residual'))

add(defect(
 'PROC-PROCESS-GROUP-ESCAPE','GPUI bash does not isolate/terminate process trees; descendants can escape timeout/abort','residual','high',True,
 'The production native subprocess provider now uses process_group(0) and group termination, fixing this class in the native profile. The GPUI shim spawns /bin/bash directly with tokio kill_on_drop, with no process-group creation or tree termination, so descendants outside the direct child can survive timeout/abort.',
 ['rust/apps/web/src/backend.rs:2012-2031','rust/crates/subprocess/subprocess-local/src/local.rs:48-69,174-189 (native-profile contrast)'],
 ['packages/subprocess/subprocess-local/src/spawn.ts:126-151,462-500'],
 ['Static control-flow proof. Runtime repro in GPUI: `bash -c "sleep 60 & wait"` with short timeout; direct shell is dropped but child sleep can survive because no process-group tree kill exists.'],
 'GPUI residual; native profile fixed'))


add(defect(
 'JOBS-COMPLETION-IDLE-STATUS','completion notice wake/inject decision uses empty inbox rather than agent idle status','new','medium',True,
 'The oracle delivers completion notices with followup only when owner.status is exactly idle; a busy owner receives inject. The candidate has an exact Agent.status() method but instead treats empty next-turn/next-step inboxes as idle. A running agent often has empty inboxes while a turn is in progress, so completion notices can be routed as waking follow-up turns rather than non-waking next-step injections, changing ordering and interruption behavior.',
 ['rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:819-874','rust/crates/core/agent/src/live.rs:592-599,973-986'],
 ['packages/jobs/tool-jobs/src/index.ts:372-412'],
 ['Static proof: oracle tests `owner.status === \'idle\'` at oracle index.ts:400; candidate computes `idle` from empty inbox lanes at jobs_factories.rs:848 even though Agent.status() exists. Runtime repro: run a busy agent with empty queues, settle a background job, and observe followup/wake instead of inject.'],
 'native profile; job tools absent in GPUI'))

# fixed/stale rows
add(defect(
 'JOBS-KILL-LOCKOUT','bash job cancellation lockout/no-op','fixed','medium',False,
 'The fleet45 lockout is not reproduced in the central native implementation: job specs carry a CancellationToken into the executor before process publication, cancellation can reach the subprocess provider, and the race window after startup is explicitly handled. It is not runtime-proven because the runtime lock never became available, and GPUI absence is counted separately.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1491-1521,1570-1607'],
 ['packages/shell/tool-bash/src/background.ts:110-144'],
 ['Static only. Treat as fixed in native implementation pending runtime confirmation; GPUI has no job to kill.'],
 'native profile'))

add(defect(
 'JOBS-BASH-OUTCOME-DETAIL','bash job terminal detail now records signal/exit detail','fixed','low',False,
 'The native bash job outcome now mirrors oracle detail: killed jobs carry signal/killed-before-exit detail and completed jobs carry exit-code detail, including exit code 0. GPUI still exposes no jobs, counted separately.',
 ['rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1447-1489'],
 ['packages/shell/tool-bash/src/background.ts:43-64'],
 ['Static only. Native implementation fixed; GPUI absence covered by GPUI-JOBS-TOOLING-ABSENT.'],
 'native profile'))

# matrix
matrix=[]
for d in rows:
    matrix.append({
      'id':d['id'],
      'status':'fail' if d['active_defect'] else 'pass-static',
      'fleet45_overlap':d['fleet45_overlap'],
      'severity':d['severity'],
      'surface':d['behavior_surface'],
      'evidence':d['candidate_refs'][:3]
    })

defects_doc={
 'lane':'bash-jobs-lifecycle-residual',
 'generated_at':NOW,
 'candidate_commit':COMMIT,
 'oracle_commit':ORACLE_COMMIT,
 'defect_count':sum(1 for d in rows if d['active_defect']),
 'active_defects':sum(1 for d in rows if d['active_defect']),
 'fixed_or_inactive_rows':sum(1 for d in rows if not d['active_defect']),
 'runtime':'not launched: /tmp/dsh51-runtime-lock was continuously occupied by other lanes; binaries were hash-verified but not executed',
 'defects':rows
}
(OUT/'defects.json').write_text(json.dumps(defects_doc,indent=2)+'\n')
(OUT/'matrix.json').write_text(json.dumps({'lane':'bash-jobs-lifecycle-residual','generated_at':NOW,'candidate_commit':COMMIT,'rows':matrix},indent=2)+'\n')

summary_lines='\n'.join(f"| {d['id']} | {d['fleet45_overlap']} | {'FAIL' if d['active_defect'] else 'PASS/static'} | {d['severity']} | {d['summary'].replace('|','/')} |" for d in rows)
evidence=f'''# bash-jobs-lifecycle-residual — central43a8 validation

Generated: `{NOW}`  
Candidate: `{COMMIT}` (all candidate source evidence obtained with `git show {COMMIT}:<path>` from `/Users/devin/repos/deepseek-harness-gpui`)  
Oracle: `/Users/devin/repos/deepseek-harness` at `{ORACLE_COMMIT}`

## Verdict

**FAIL — 14 active defects.** Central43a8 is not a clean remediation for background jobs. It now contains a substantially richer native-profile jobs/bash implementation, but the direct GPUI production path bypasses that implementation and composes only a foreground-only `bash` shim. The native-profile implementation itself still has oracle mismatches in exact schema text, ack text, cwd projection, environment facts, spill retention, concurrency metadata, waiter release, error identity, termination escalation, and completion-notice routing.

## Runtime status

No `dsh`/`dsh-gpui` process was launched. The required mkdir serialization lock `/tmp/dsh51-runtime-lock` was continuously occupied by other lanes at each check (`memory-payload-node-attribution`, `workspace-relaunch-autoselect`, then `file-glob-grep-tools-residual`). The manifest described exact commit `{COMMIT}`; both binary SHA-256 values and sizes matched. File mtimes did not match the manifest exactly (`binary-verification.json`), another reason no unverified launch was attempted. Because this report is static-only, structured `binary_built_at` is empty even though the manifest records `2026-11-29T09:24:01.185045+00:00`.

## Architecture split that controls interpretation

1. **GPUI production path:** `rust/apps/web/src/backend.rs:1776-1795` defaults `legacy_tools` to `None`; `backend.rs:2469-2476` creates a fresh registry and registers the built-in bash shim; `backend.rs:2496-2499` passes that registry into turn composition; `rust/apps/dsh/src/desktop_remote.rs:760-765` uses those defaults. That shim at `backend.rs:1969-2085` accepts only `description`, `command`, and `timeoutMs`.
2. **Native profile composition:** base bundle includes jobs/tool-bash/tool-jobs (`rust/crates/bundle/base/oracle/cordis.patch.yml:96-98,284-297`). This implementation is much closer than fleet45 and now includes job-backed timeout promotion (`sandbox_factories.rs:1702-1791`) plus completion delivery wiring (`jobs_factories.rs:467-564`). It is nevertheless not the GPUI path and still has the defects below.

## Pass/fail matrix

| id | fleet45 overlap | status | severity | finding |
|---|---:|---:|---:|---|
{summary_lines}

## Key oracle/candidate diffs

- Oracle exact background schema and ack: `packages/shell/tool-bash/src/index.ts:433-435` and `:514-520`; candidate native schema copy at `sandbox_factories.rs:802-805` is paraphrased and ack at `:1068-1078` is bracketed. GPUI lacks the field entirely (`backend.rs:1973-1977`).
- Oracle timeout promotion contract: `index.ts:428-430,553-566` and `render.ts:68-82`; native implementation now promotes (`sandbox_factories.rs:1785-1791`) but schema still uses kill text (`:794-797`), and GPUI still returns foreground `timedOut` (`backend.rs:2042-2053`).
- Oracle cwd/env: `index.ts:534-541`; candidate native uses header cwd and omits profile/node facts (`sandbox_factories.rs:1970-1984`), while GPUI uses host process cwd (`backend.rs:2007`).
- Oracle spill visibility: `render.ts:11-15,97-118`; candidate hard-codes no spill in job sources (`sandbox_factories.rs:1442`) and the GPUI shim deletes temporary capture files after keeping only the first 64 KiB (`backend.rs:1919-1967`).
- Oracle job_output consumes output and is not concurrency-safe (`oracle index.ts:434-547` versus explicit safe `job_list` at `:553-555`); candidate consumes cursor (`registry.rs:733-734`) and still declares safe (`jobs_factories.rs:656`).
- Oracle wait releases/cleans waiters (`jobs-local/src/index.ts:512-544`); candidate registry cleanup exists only if the wait future is polled to completion (`registry.rs:837-874`), while tool code drops the pinned future on user steer (`execute.rs:194-224`).
- Oracle subprocess termination uses SIGTERM then SIGKILL (`subprocess-local/src/spawn.ts:360-388`); candidate production provider uses immediate SIGKILL (`subprocess-local/src/local.rs:260-274`).
- Oracle completion wake routing checks owner idle status (`tool-jobs/src/index.ts:400-412`); candidate infers idleness from empty inbox lanes (`jobs_factories.rs:848`) even though `Agent.status()` exists (`core/agent/src/live.rs:594-599`).

## Artifact inventory

- `defects.json` — detailed defect records and reproduction/static proofs.
- `matrix.json` — machine-readable pass/fail matrix.
- `static-mechanical-checks.json` — exact-substring mechanical checks against exact-candidate source.
- `binary-verification.json` — manifest and sha256/size/mtime verification; no binary copied.
- `excerpts/` — small numbered exact-candidate and oracle source excerpts.
- `commands.log` — commands/evidence-generation procedure.
- `static-evidence-generator.py`, `write-final-artifacts.py` — reproducible artifact generators.

No product source file was edited. No commit, push, PR, dependency installation, cargo build, broad test suite, or extra worktree was performed.
'''
(OUT/'evidence.md').write_text(evidence)

result={
 'lane':'bash-jobs-lifecycle-residual',
 'status':'fail',
 'summary':'14 active defects: GPUI bypasses native jobs/bash entirely; native-profile remediation still mismatches schema/ack/cwd/env/spill/concurrency/wait/errors/termination/completion routing. Two fleet45 rows are fixed in native implementation but do not rescue the GPUI path.',
 'artifact_dir':str(OUT),
 'defect_count':sum(1 for d in rows if d['active_defect']),
 'central_commit':COMMIT,
 'binary_built_at':'',
 'oracle_commit':ORACLE_COMMIT,
 'runtime':{
   'launched':False,
   'blocked_reason':'runtime lock continuously occupied by other lanes; no process launched; manifest hash verification recorded in binary-verification.json',
   'manifest_built_at':'2026-11-29T09:24:01.185045+00:00',
   'lock_final_observation':'locked by lane=file-glob-grep-tools-residual pid=18773 at 2026-11-29T09:34:33Z'
 },
 'counts':{'active_defects':sum(1 for d in rows if d['active_defect']),'fixed_or_inactive_fleet45_rows':2,'matrix_rows':len(rows)},
 'artifacts':sorted(p.name for p in OUT.iterdir())
}
(OUT/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'wrote':str(OUT),'defect_count':result['defect_count'],'rows':len(rows)},indent=2))
