# oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 packages/shell/tool-bash/src/render.ts lines 1-180
     1	/**
     2	 * Model-facing result rendering for the bash tool.
     3	 *
     4	 * @module @deepseek-ai/dsh-tool-bash/render
     5	 */
     6	
     7	import type { ShellRunResult, ShellSandboxInfo, CollectedOutput } from '@deepseek-ai/dsh-shell'
     8	import type { SandboxMode } from '@deepseek-ai/dsh-sandbox'
     9	import { escalationHintMarker, sandboxDenialMarker } from '@deepseek-ai/dsh-sandbox'
    10	
    11	/** Append the truncation notice (with the full-output spill path) to a stream's text. */
    12	function streamText(output: CollectedOutput): string {
    13	  if (!output.truncated) return output.text
    14	  return `${output.text}\n[output truncated; full output: ${output.spillPath ?? '(unavailable)'}]`
    15	}
    16	
    17	/**
    18	 * Shape one finished run into the text the model sees: stdout, then a marked
    19	 * stderr section, then exit-status markers. Non-zero exits are reported, not
    20	 * errored — the model decides how to react; only infrastructure failures
    21	 * (spawn errors, aborts) surface as isError results.
    22	 * @param result - the completed foreground run from the executor.
    23	 * @param escalationModes - the escalation targets this composition advertises;
    24	 *   non-empty adds the same-turn escalation hint after a denial marker
    25	 *   (default `[]`: no hint).
    26	 * @returns the model-facing text: output body (or `(no output)`), then any timeout/stopped/signal/exit markers, each on its own line.
    27	 */
    28	export function renderResult(
    29	  result: ShellRunResult & { stopped?: string },
    30	  escalationModes: readonly SandboxMode[] = [],
    31	): string {
    32	  const out = streamText(result.stdout)
    33	  const err = streamText(result.stderr)
    34	
    35	  let body = out
    36	  if (err.length > 0) {
    37	    // Single newline between sections (stdout usually ends with one already).
    38	    if (body.length > 0 && !body.endsWith('\n')) body += '\n'
    39	    body += `[stderr]\n${err}`
    40	  }
    41	  if (body.length === 0) body = '(no output)'
    42	
    43	  const markers: string[] = []
    44	  // Keep the exit marker last because parseExitStatus anchors there.
    45	  if (result.sandbox?.denied) {
    46	    markers.push(sandboxDenialMarker(result.sandbox.mode))
    47	    // Hint only when the composition exposes escalation, before the final exit marker.
    48	    if (escalationModes.length > 0) {
    49	      markers.push(escalationHintMarker('command'))
    50	    }
    51	  }
    52	  // A command may trap SIGTERM and exit 0 after timeout; still report interruption.
    53	  if (result.timedOut) markers.push(`[timed out after ${result.timeoutMs}ms]`)
    54	  // A kill from outside the call (the human stopping its job) is not a
    55	  // command failure: the reason tells the model not to retry.
    56	  if (result.stopped !== undefined) markers.push(`[stopped: ${result.stopped}]`)
    57	  if (result.signal !== null) {
    58	    markers.push(`[killed by signal: ${result.signal}]`)
    59	  } else if (result.exitCode !== 0) {
    60	    markers.push(`[exit code: ${result.exitCode}]`)
    61	  }
    62	  if (markers.length === 0) return body
    63	
    64	  if (!body.endsWith('\n')) body += '\n'
    65	  return body + markers.join('\n')
    66	}
    67	
    68	/**
    69	 * Shape a foreground call that stopped waiting into the text the model sees:
    70	 * the output captured so far (one consuming registry read taken at that
    71	 * point, so `job_output` continues exactly after it), then the still-running
    72	 * marker. The `tool:jobs` system-prompt section explains how to follow up.
    73	 * @param promoted - the promoted result value: the job id, the wait that
    74	 *   expired, and the output so far.
    75	 * @returns the model-facing text for a promoted call.
    76	 */
    77	export function renderPromoted(promoted: { jobId: string; timeoutMs: number; output: string }): string {
    78	  const body = promoted.output.length > 0
    79	    ? promoted.output.endsWith('\n') ? promoted.output : `${promoted.output}\n`
    80	    : ''
    81	  return `${body}[still running after ${promoted.timeoutMs}ms; moved to background job ${promoted.jobId}]`
    82	}
    83	
    84	/**
    85	 * Shape the one consuming registry read a foreground call embeds in its
    86	 * result when it stops waiting: the output produced so far, plus the
    87	 * dropped-output notice (naming the job's spill files) when the model cursor
    88	 * fell behind the ring, and the sandbox notices. Later `job_output` reads
    89	 * render the same ring through the job tools.
    90	 * @param delta - the read's chunks as rendered text.
    91	 * @param lossy - whether bytes before the delta were evicted unread.
    92	 * @param spillPaths - the complete-stream files the job currently advertises.
    93	 * @param sandbox - settled sandbox facts, when this was a confined process.
    94	 * @param escalationModes - escalation targets advertised by this composition.
    95	 * @returns the delta text with any loss or sandbox notice appended.
    96	 */
    97	export function renderJobRead(
    98	  delta: string,
    99	  lossy: boolean,
   100	  spillPaths: readonly string[],
   101	  sandbox?: ShellSandboxInfo,
   102	  escalationModes: readonly SandboxMode[] = [],
   103	): string {
   104	  const notices: string[] = []
   105	  if (lossy) {
   106	    notices.push(`[some output was dropped from memory; full output: ${spillPaths.length > 0 ? spillPaths.join(', ') : '(unavailable)'}]`)
   107	  }
   108	  if (sandbox?.runnerFailed) {
   109	    notices.push(`[sandbox: the sandbox runner itself failed under ${sandbox.mode} mode — the command did not run; this is a sandbox problem, not a command failure]`)
   110	  } else if (sandbox?.denied) {
   111	    notices.push(sandboxDenialMarker(sandbox.mode))
   112	    if (escalationModes.length > 0) {
   113	      notices.push(escalationHintMarker('command'))
   114	    }
   115	  }
   116	  if (notices.length === 0) return delta
   117	  return `${delta}${delta.length > 0 && !delta.endsWith('\n') ? '\n' : ''}${notices.join('\n')}`
   118	}
   119	
   120	/**
   121	 * The exit-status parse is the shared marker-contract half of the shell-tool
   122	 * rendering story, owned by `@deepseek-ai/dsh-shell` so `dsh-tool-pwsh` reuses
   123	 * it (its renderer emits the same markers). Re-exported here to keep
   124	 * `../src/render.ts` a single import root for bash-tool consumers.
   125	 */
   126	export { parseExitStatus, type ParsedExitStatus } from '@deepseek-ai/dsh-shell'
