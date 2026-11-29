# oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 packages/shell/tool-bash/src/index.ts lines 1-620
     1	/**
     2	 * Model-facing Consumer of the `ctx.shell` capability seam. While a job
     3	 * registry is composed, every call registers its process with `ctx.jobs` as
     4	 * it starts: `run_in_background` returns the id at once, and a foreground call
     5	 * waits on its job until the command finishes or the wait times out, at which
     6	 * point it returns the same id. Without a registry the tool is foreground-only
     7	 * and the executor's deadline kills the command.
     8	 *
     9	 * TODO(permissions): deployment policy belongs in `tools/pre-execute` and
    10	 * sandboxing executors; see docs/architecture.md § Where new behavior goes.
    11	 * @module @deepseek-ai/dsh-tool-bash
    12	 */
    13	
    14	import type {} from '@deepseek-ai/dsh-working-directory'
    15	import { FiberState } from '@deepseek-ai/cordis'
    16	import type { Context } from '@deepseek-ai/cordis'
    17	import z from '@deepseek-ai/schemastery'
    18	import { isAbsolute, sep } from 'node:path'
    19	import { defineTool, TOOL_ABORTED, ToolArgsError, ToolContextUnavailableError } from '@deepseek-ai/dsh-tools'
    20	import type { GenericCallView, TerminalCallView, ToolDefinition, ToolExecution, ToolResult, ToolResultView } from '@deepseek-ai/dsh-tools'
    21	import { HarnessError } from '@deepseek-ai/dsh-llm'
    22	import type { JobId, JobRegistry, JobView } from '@deepseek-ai/dsh-jobs'
    23	import type {} from '@deepseek-ai/dsh-user-approval'
    24	import type {} from '@deepseek-ai/dsh-shell-env'
    25	import type { SandboxExecutionPolicy, SandboxMode } from '@deepseek-ai/dsh-sandbox'
    26	import { ESCALATION_TARGETS, approveEscalation, sandboxPermissionsDescription, validateEscalationArgs } from '@deepseek-ai/dsh-sandbox'
    27	import { subprocessSpawnFailure } from '@deepseek-ai/dsh-subprocess'
    28	import type { SandboxPolicyService } from '@deepseek-ai/dsh-sandbox-policy'
    29	import { DSH_ENV_PREFIX } from '@deepseek-ai/dsh-shell'
    30	import type { ShellExecRequest, ShellExecSpec, ShellExecution, ShellRunResult } from '@deepseek-ai/dsh-shell'
    31	import { processJob, processOutcome, processSources, ringDelta } from './background.ts'
    32	import type { ProcessJobHooks } from './background.ts'
    33	import { parseExitStatus, renderJobRead, renderPromoted, renderResult } from './render.ts'
    34	
    35	export const name = 'tool-bash'
    36	export const inject = ['tools', 'shell', 'systemPrompt', 'shellEnv', 'workingDirectory']
    37	
    38	/** Configuration for the bash tool. */
    39	export interface Config {
    40	  /**
    41	   * Expose `run_in_background` while a job registry is composed (default
    42	   * true); disabled calls are also rejected. Without a registry the tool is
    43	   * foreground-only regardless.
    44	   */
    45	  enableRunInBackground?: boolean
    46	  /**
    47	   * Keep a foreground command that reaches its timeout running as a
    48	   * background job instead of killing it (default true). Applies only while
    49	   * background execution is available: with `enableRunInBackground` false or
    50	   * no job registry, the executor's deadline kills the command. A foreground
    51	   * command the registry refuses at its start (admission or a missing
    52	   * controller) also runs under the deadline kill.
    53	   */
    54	  promoteOnTimeout?: boolean
    55	}
    56	
    57	/** Runtime configuration schema for the bash tool plugin. */
    58	export const Config: z<Config> = z.object({
    59	  enableRunInBackground: z.boolean().default(true),
    60	  promoteOnTimeout: z.boolean().default(true),
    61	})
    62	
    63	/** Parsed tool args; execute validates value constraints absent from ParameterSchemaSpec. */
    64	interface BashToolArgs {
    65	  command: string
    66	  description: string
    67	  timeoutMs?: number
    68	  workdir?: string
    69	  run_in_background?: boolean
    70	  sandbox_permissions?: string
    71	  /** Optional for an omitted or repeated effective mode; widening requires a non-empty reason. */
    72	  justification?: string
    73	}
    74	
    75	/** Which optional argument groups the registered schema advertises in this composition. */
    76	interface AdvertisedArgs {
    77	  /** `sandbox_permissions` and `justification`; advertised only with a sandboxing executor. */
    78	  escalation: boolean
    79	  /** `run_in_background`; advertised unless `enableRunInBackground: false`. */
    80	  background: boolean
    81	}
    82	
    83	/**
    84	 * Reject arguments the schema does not advertise. Schema validation checks
    85	 * advertised keys only, so these still reach `execute`; the model fixes the call
    86	 * by dropping them, which makes them argument errors. Runs before escalation
    87	 * pairing checks, approval, and working-directory setup.
    88	 * @param args - the call's arguments.
    89	 * @param advertised - the argument groups this composition advertises.
    90	 */
    91	function rejectUnadvertisedArgs(
    92	  args: { sandbox_permissions?: string; justification?: string; run_in_background?: boolean },
    93	  advertised: AdvertisedArgs,
    94	): void {
    95	  if (!advertised.escalation && (args.sandbox_permissions !== undefined || (args.justification ?? '').trim() !== '')) {
    96	    throw new ToolArgsError(['sandbox_permissions and justification are not available in this composition (no sandboxing executor to escalate)'])
    97	  }
    98	  if (!advertised.background && args.run_in_background === true) {
    99	    throw new ToolArgsError(['run_in_background is disabled for this deployment (enableRunInBackground: false)'])
   100	  }
   101	}
   102	
   103	function validateBashArgs(args: BashToolArgs, effectiveMode: SandboxMode | undefined, advertised: AdvertisedArgs): void {
   104	  if (args.command.trim().length === 0) {
   105	    throw new ToolArgsError(['invalid command: expected a non-empty string'])
   106	  }
   107	  if (args.description.trim().length === 0) {
   108	    throw new ToolArgsError(['invalid description: expected a non-empty string'])
   109	  }
   110	  if (args.timeoutMs !== undefined && (!Number.isFinite(args.timeoutMs) || args.timeoutMs <= 0)) {
   111	    throw new ToolArgsError([`invalid timeoutMs: expected a positive number, got ${JSON.stringify(args.timeoutMs)}`])
   112	  }
   113	  rejectUnadvertisedArgs(args, advertised)
   114	  if (args.sandbox_permissions !== undefined && args.sandbox_permissions === effectiveMode) return
   115	  const justification = args.sandbox_permissions === undefined && args.justification?.trim() === ''
   116	    ? undefined
   117	    : args.justification
   118	  validateEscalationArgs(args.sandbox_permissions, justification)
   119	}
   120	
   121	function bashDescription(): string {
   122	  return 'Execute a bash command (`bash -c`) and return its stdout/stderr. '
   123	    + 'Each call runs in a fresh shell; pass `workdir` instead of using `cd`. '
   124	    + `Managed \`$${DSH_ENV_PREFIX}*\` variables expose current harness environment facts. `
   125	    + 'Long output is truncated to its tail; the full output is saved to a file whose path is reported when available. '
   126	    + 'Provide `description` before `command` in the arguments. '
   127	    + 'Before any delete or move, verify that the resolved absolute target path is the intended one; never run it against a computed path you have not checked. '
   128	    + 'An unset variable expands to an empty string, so guard variables in such paths with `${VAR:?}`. '
   129	    + 'Commands may run under a file sandbox; a blocked file operation is reported as `[sandbox: file access denied under <mode> mode]`, a policy denial: do not retry another way.'
   130	}
   131	
   132	/**
   133	 * Present foreground calls as terminals and background starts as generic cards.
   134	 * The command remains the title on both paths; foreground cwd is passed through
   135	 * for the bridge to resolve, while background descriptions remain card content.
   136	 */
   137	type BashCallArgs = { command: string; description: string; workdir?: string; run_in_background?: boolean }
   138	
   139	function presentBashCall(args: BashCallArgs): GenericCallView | TerminalCallView {
   140	  if (args.run_in_background === true) {
   141	    return {
   142	      card: 'generic',
   143	      title: args.command,
   144	      kind: 'execute',
   145	      rawInput: args.command,
   146	      content: [{ type: 'text', text: args.description }],
   147	    }
   148	  }
   149	  return {
   150	    card: 'terminal',
   151	    title: args.command,
   152	    description: args.description,
   153	    ...args.workdir !== undefined ? { cwd: args.workdir } : {},
   154	  }
   155	}
   156	
   157	/**
   158	 * Present completed foreground output as a terminal; background acknowledgements
   159	 * and execution errors use generic fenced output without an exit-status pill.
   160	 */
   161	function presentBashResult(args: unknown, result: ToolResult): ToolResultView | undefined {
   162	  const block = result.content.length === 1 ? result.content[0] : undefined
   163	  if (block === undefined || block.type !== 'text') return undefined
   164	  const raw = block.text
   165	  const isBackground = typeof args === 'object' && args !== null && (args as { run_in_background?: unknown }).run_in_background === true
   166	  const isPromoted = (result as { value?: { kind?: unknown } }).value?.kind === 'promoted'
   167	  // Background acknowledgements, promotions, and errors have no terminal exit status.
   168	  if (isBackground || isPromoted || result.isError) {
   169	    return { card: 'generic', content: [{ type: 'text', text: `\`\`\`console\n${raw.replace(/\n+$/, '')}\n\`\`\`` }] }
   170	  }
   171	  // The exit marker becomes the card's exit pill, so it leaves the output body.
   172	  const { body, ...exit } = parseExitStatus(raw)
   173	  return { card: 'terminal', output: body, ...exit }
   174	}
   175	
   176	/** Resolve a relative per-call override against the Session's current directory. */
   177	function resolveWorkdir(modelWorkdir: string | undefined, sessionCwd: string | undefined): string | undefined {
   178	  if (modelWorkdir === undefined) return sessionCwd
   179	  if (sessionCwd !== undefined && !isAbsolute(modelWorkdir)) {
   180	    return `${sessionCwd}${sep}${modelWorkdir}`
   181	  }
   182	  return modelWorkdir
   183	}
   184	
   185	/** Detach the executor DTO from readonly Service Definition types into plain JSON data. */
   186	function canonicalBashResult(result: ShellRunResult, cwd: string) {
   187	  const output = (stream: ShellRunResult['stdout']) => ({
   188	    text: stream.text,
   189	    truncated: stream.truncated,
   190	    ...stream.spillPath !== undefined ? { spillPath: stream.spillPath } : {},
   191	  })
   192	  return {
   193	    cwd,
   194	    exitCode: result.exitCode,
   195	    signal: result.signal,
   196	    timedOut: result.timedOut,
   197	    aborted: result.aborted,
   198	    timeoutMs: result.timeoutMs,
   199	    stdout: output(result.stdout),
   200	    stderr: output(result.stderr),
   201	    ...result.sandbox !== undefined ? {
   202	      sandbox: {
   203	        mode: result.sandbox.mode,
   204	        denied: result.sandbox.denied,
   205	        ...result.sandbox.enforcement !== undefined ? { enforcement: result.sandbox.enforcement } : {},
   206	        ...result.sandbox.runnerFailed !== undefined ? { runnerFailed: result.sandbox.runnerFailed } : {},
   207	      },
   208	    } : {},
   209	  }
   210	}
   211	
   212	/** The structured abort the foreground paths throw when the caller cancels the call. */
   213	function toolAborted(): HarnessError {
   214	  const error = new HarnessError('tool call aborted', TOOL_ABORTED)
   215	  error.name = 'AbortError'
   216	  return error
   217	}
   218	
   219	/**
   220	 * Report a launch or preparation rejection as this tool's failure. This
   221	 * call's cancellation reason stays as thrown so the registry records it as
   222	 * aborted; a platform spawn error is classified as a subprocess spawn failure
   223	 * with the original as `cause`; any other value, including a coded error,
   224	 * keeps its own identity.
   225	 */
   226	function launchFailure(error: unknown, signal: AbortSignal): unknown {
   227	  return signal.aborted && error === signal.reason ? error : subprocessSpawnFailure(error, 'bash')
   228	}
   229	
   230	/** A registered command: its id, the process once the starter spawned it, and the reason an outside kill gave. */
   231	interface StartedJob {
   232	  readonly id: JobId
   233	  readonly process: () => ShellExecution | undefined
   234	  readonly stopped: () => string | undefined
   235	  /** The original error of a registration whose preparation failed before the process published. */
   236	  readonly failure: () => { error: unknown } | undefined
   237	}
   238	
   239	/** Canonical background-handle properties shared by the bash output union. */
   240	const BACKGROUND_OUTPUT_PROPERTIES = {
   241	  kind: { type: 'string', required: true, const: 'background' },
   242	  jobId: { type: 'string', required: true },
   243	  cwd: { type: 'string', required: true },
   244	} as const
   245	
   246	export function apply(ctx: Context, config: Config = {}): void {
   247	  const backgroundEnabled = config.enableRunInBackground ?? true
   248	  // Keeping a timed-out command needs the whole background surface: the job
   249	  // tools to collect and stop it, and the registry itself at execution time.
   250	  const promoteOnTimeout = (config.promoteOnTimeout ?? true) && backgroundEnabled
   251	  const defaultMode = ctx.shell.sandboxMode
   252	  const escalationModes: readonly SandboxMode[] = defaultMode === undefined ? [] : ESCALATION_TARGETS
   253	  const sandboxPolicy: SandboxPolicyService | undefined = defaultMode === undefined ? undefined : ctx.get('sandboxPolicy')
   254	  if (defaultMode !== undefined && sandboxPolicy === undefined) {
   255	    throw new Error('tool-bash: the mounted bash executor confines but ctx.sandboxPolicy is missing')
   256	  }
   257	  /** Resolve the complete standing policy for this call when a confining executor is mounted. */
   258	  const resolveSandboxPolicy = (exec: ToolExecution): SandboxExecutionPolicy | undefined =>
   259	    sandboxPolicy?.resolve(exec.agent === undefined ? {} : { session: exec.agent.session })
   260	
   261	  /**
   262	   * Resolve a sandbox-escalation request through `ctx.approval` BEFORE
   263	   * anything executes, delegating the shared fail-closed sequence (strict
   264	   * widening, channel resolution, outcome mapping) to
   265	   * {@link approveEscalation}. This tool contributes only the approval
   266	   * ingredients; {@link validateBashArgs} has already rejected the fields when
   267	   * no sandboxing executor advertises them. The shared policy resolver is
   268	   * required whenever the executor advertises confinement, so a split
   269	   * composition fails at tool-plugin load.
   270	   */
   271	  const approveBashEscalation = (
   272	    mode: string,
   273	    justification: string,
   274	    exec: ToolExecution,
   275	    standingPolicy: SandboxExecutionPolicy | undefined,
   276	  ): Promise<SandboxMode> => {
   277	    const effectiveMode = (standingPolicy as SandboxExecutionPolicy).mode
   278	    return approveEscalation(
   279	      { requestedMode: mode, justification, effectiveMode, subject: 'command' },
   280	      {
   281	        approver: ctx.get('approval'),
   282	        agent: exec.agent,
   283	        callId: exec.callId,
   284	        toolName: 'bash',
   285	        signal: exec.signal,
   286	      },
   287	    )
   288	  }
   289	
   290	  // Cross-call guidance belongs in the prompt rather than one-call schema prose.
   291	  ctx.systemPrompt.section({
   292	    name: 'tool:bash',
   293	    order: ctx.systemPrompt.getSectionOrder('TOOL_BASH'),
   294	    text: 'Check the [exit code: N] marker on every bash result; investigate failures before moving on.',
   295	    retirement: 'The bash tool is no longer available. Its guidance no longer applies.',
   296	  })
   297	
   298	  /**
   299	   * One registration of the `bash` tool. With a registry, every call
   300	   * registers its process as a job at its start; without one the tool is
   301	   * foreground-only and the executor's deadline kills the command.
   302	   */
   303	  const bashTool = (jobs: JobRegistry | undefined): ToolDefinition => {
   304	    const background = jobs !== undefined
   305	    const promote = background && promoteOnTimeout
   306	    /** Register the command as a job; the process spawns inside the starter, after admission. */
   307	    const startJob = (registry: JobRegistry, args: BashToolArgs, exec: ToolExecution, spec: ShellExecSpec): StartedJob => {
   308	      let proc: ShellExecution | undefined
   309	      let stopped: string | undefined
   310	      let hooks: ProcessJobHooks | undefined
   311	      const id = registry.start({
   312	        kind: 'bash',
   313	        label: args.command,
   314	        toolCall: { callId: exec.callId, rootCallId: exec.rootCallId },
   315	        ...exec.agent ? { owner: exec.agent.id } : {},
   316	        output: processSources(() => proc),
   317	        run: () => {
   318	          const job = processJob(
   319	            async (signal) => {
   320	              proc = await ctx.shell.execute({ ...spec, signal })
   321	              return proc
   322	            },
   323	            started => processOutcome(started, escalationModes),
   324	          )
   325	          hooks = job
   326	          return {
   327	            done: job.done,
   328	            // A kill from outside this call (the human's, a parallel job_kill)
   329	            // reaches the process here; its reason is what the model reads.
   330	            cancel: (reason) => {
   331	              stopped = reason
   332	              job.cancel(reason)
   333	            },
   334	          }
   335	        },
   336	      })
   337	      return { id, process: () => proc, stopped: () => stopped, failure: () => hooks?.failure() }
   338	    }
   339	    /** Wait on a registered foreground command until it settles or the timeout passes. */
   340	    const waitOnJob = async (registry: JobRegistry, attached: StartedJob, exec: ToolExecution, spec: ShellExecSpec) => {
   341	      const owner = exec.agent?.id
   342	      const timeoutMs = spec.timeoutMs
   343	      /**
   344	       * Stop the job on this call's own account and stay on it until it
   345	       * settles, so the settlement is `awaited` and no completion notice
   346	       * follows a result this call already carries; the record then leaves
   347	       * with the call, as the model never saw the id.
   348	       */
   349	      const stop = async (reason: string): Promise<JobView> => {
   350	        registry.kill(attached.id, owner, reason)
   351	        const settled = await registry.wait(attached.id, timeoutMs, owner)
   352	        if (settled.status !== 'running' && settled.status !== 'stopping') registry.remove(attached.id, owner)
   353	        return settled
   354	      }
   355	      let view: JobView
   356	      try {
   357	        view = await registry.wait(attached.id, timeoutMs, owner, exec.signal)
   358	      } catch {
   359	        // A wait on the caller's own live job rejects only for the caller's
   360	        // abort: the model's call is over, so the command goes with it, as
   361	        // under the deadline kill.
   362	        await stop('tool call aborted')
   363	        throw toolAborted()
   364	      }
   365	      if ((view.status === 'running' || view.status === 'stopping') && attached.process() === undefined) {
   366	        // The wait expired while preparation still ran: nothing is running
   367	        // to keep, so this is the deadline's preparation timeout, with the
   368	        // settled empty result the executor's own deadline would have given.
   369	        await stop('timed out during preparation')
   370	        return {
   371	          kind: 'foreground' as const,
   372	          cwd: spec.workdir,
   373	          exitCode: null,
   374	          signal: null,
   375	          timedOut: true,
   376	          aborted: false,
   377	          timeoutMs,
   378	          stdout: { text: '', truncated: false },
   379	          stderr: { text: '', truncated: false },
   380	          ...spec.sandboxPolicy !== undefined ? { sandbox: { mode: spec.sandboxPolicy.mode, denied: false } } : {},
   381	        }
   382	      }
   383	      if (view.status === 'running' || view.status === 'stopping') {
   384	        // The wait timed out: the job keeps running. One consuming read seeds
   385	        // the result with the output so far, so `job_output` continues exactly
   386	        // where this result stops.
   387	        const read = registry.read(attached.id, owner)
   388	        return {
   389	          kind: 'promoted' as const,
   390	          cwd: spec.workdir,
   391	          jobId: attached.id,
   392	          timeoutMs,
   393	          output: renderJobRead(
   394	            ringDelta(read.chunks), read.lossy, read.job.output.spillPaths ?? [], attached.process()?.sandbox, escalationModes,
   395	          ),
   396	        }
   397	      }
   398	      // Settled while the call waited: the model never saw the id, so the
   399	      // record leaves the registry with this result. The process handle keeps
   400	      // the split streams and classification the foreground result needs.
   401	      registry.remove(attached.id, owner)
   402	      const process = attached.process()
   403	      // No process was published: the starter failed before the spawn. The
   404	      // original error keeps its class and code, exactly as the foreground
   405	      // projection would have rejected; a kill before the spawn has only its detail.
   406	      if (process === undefined) {
   407	        const failure = attached.failure()
   408	        throw failure === undefined ? new Error(view.detail) : launchFailure(failure.error, exec.signal)
   409	      }
   410	      const result = await process.result().catch((error: unknown) => { throw launchFailure(error, exec.signal) })
   411	      const stopped = attached.stopped()
   412	      return { kind: 'foreground' as const, ...canonicalBashResult(result, spec.workdir), ...stopped !== undefined ? { stopped } : {} }
   413	    }
   414	    return defineTool({
   415	      name: 'bash',
   416	      description: bashDescription(),
   417	      parameters: {
   418	        description: {
   419	          type: 'string',
   420	          required: true,
   421	          description: 'Clear, concise description of what this command does in active voice, '
   422	            + '5-10 words (shown in the UI). Examples: "ls" → "List files in current directory"; '
   423	            + '"git status" → "Show working tree status"; "npm install" → "Install package dependencies".',
   424	        },
   425	        command: { type: 'string', required: true, description: 'The bash command to execute.' },
   426	        timeoutMs: {
   427	          type: 'number',
   428	          description: promote
   429	            ? 'Timeout in milliseconds. The executor applies its configured default and cap; on expiry the command moves to the background as a job instead of being killed.'
   430	            : 'Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry.',
   431	        },
   432	        workdir: { type: 'string', description: 'Working directory for this command. Defaults to the session workspace; a relative path is resolved against it.' },
   433	        ...background ? {
   434	          run_in_background: { type: 'boolean' as const, description: 'Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.' },
   435	        } : {},
   436	        ...escalationModes.length > 0 ? {
   437	          sandbox_permissions: {
   438	            type: 'string' as const,
   439	            enum: [...escalationModes],
   440	            description: sandboxPermissionsDescription('command'),
   441	          },
   442	          justification: {
   443	            type: 'string' as const,
   444	            description: 'Required with sandbox_permissions: one sentence for the user explaining why this exact command needs the wider access. '
   445	              + 'Use the language of the user’s current request.',
   446	          },
   447	        } : {},
   448	      },
   449	      output: {
   450	        schema: {
   451	          oneOf: [
   452	            {
   453	              type: 'object',
   454	              additionalProperties: false,
   455	              properties: BACKGROUND_OUTPUT_PROPERTIES,
   456	            },
   457	            {
   458	              type: 'object',
   459	              additionalProperties: false,
   460	              properties: {
   461	                kind: { type: 'string', required: true, const: 'promoted' },
   462	                cwd: { type: 'string', required: true },
   463	                jobId: { type: 'string', required: true },
   464	                timeoutMs: { type: 'number', required: true },
   465	                output: { type: 'string', required: true },
   466	              },
   467	            },
   468	            {
   469	              type: 'object',
   470	              additionalProperties: false,
   471	              properties: {
   472	                kind: { type: 'string', required: true, const: 'foreground' },
   473	                cwd: { type: 'string', required: true },
   474	                exitCode: { required: true, oneOf: [{ type: 'integer' }, { type: 'null' }] },
   475	                signal: { required: true, oneOf: [{ type: 'string' }, { type: 'null' }] },
   476	                timedOut: { type: 'boolean', required: true },
   477	                aborted: { type: 'boolean', required: true },
   478	                stopped: { type: 'string' },
   479	                timeoutMs: { type: 'number', required: true },
   480	                stdout: {
   481	                  type: 'object',
   482	                  additionalProperties: false,
   483	                  required: true,
   484	                  properties: {
   485	                    text: { type: 'string', required: true },
   486	                    truncated: { type: 'boolean', required: true },
   487	                    spillPath: { type: 'string' },
   488	                  },
   489	                },
   490	                stderr: {
   491	                  type: 'object',
   492	                  additionalProperties: false,
   493	                  required: true,
   494	                  properties: {
   495	                    text: { type: 'string', required: true },
   496	                    truncated: { type: 'boolean', required: true },
   497	                    spillPath: { type: 'string' },
   498	                  },
   499	                },
   500	                sandbox: {
   501	                  type: 'object',
   502	                  additionalProperties: false,
   503	                  properties: {
   504	                    mode: { type: 'string', required: true },
   505	                    denied: { type: 'boolean', required: true },
   506	                    enforcement: { type: 'string' },
   507	                    runnerFailed: { type: 'boolean' },
   508	                  },
   509	                },
   510	              },
   511	            },
   512	          ],
   513	        },
   514	        render: (_args, value) => [{
   515	          type: 'text',
   516	          text: value.kind === 'background'
   517	            ? `started background job ${value.jobId}`
   518	            : value.kind === 'promoted'
   519	              ? renderPromoted(value)
   520	              : renderResult(value as { kind: 'foreground' } & ShellRunResult, escalationModes),
   521	        }],
   522	        presentationMeta: (_args, value) => ({ cwd: value.cwd }),
   523	      },
   524	      async execute(args: BashToolArgs, exec) {
   525	        // Description is display metadata; workdir defaults to the caller's session.
   526	        const standingPolicy = resolveSandboxPolicy(exec)
   527	        validateBashArgs(args, standingPolicy?.mode, { escalation: escalationModes.length > 0, background: backgroundEnabled })
   528	        const approvedMode = args.sandbox_permissions !== undefined && args.justification !== undefined
   529	          ? await approveBashEscalation(args.sandbox_permissions, args.justification, exec, standingPolicy)
   530	          : undefined
   531	        const policy = approvedMode === undefined
   532	          ? standingPolicy
   533	          : { ...(standingPolicy as SandboxExecutionPolicy), mode: approvedMode }
   534	        const cwd = exec.agent === undefined ? undefined : await ctx.workingDirectory.ensure(exec.agent, exec.signal)
   535	        const workdir = resolveWorkdir(args.workdir, cwd)
   536	        const dshEnv = ctx.shellEnv.collect(exec)
   537	        const request: ShellExecRequest = {
   538	          command: args.command,
   539	          ...workdir !== undefined ? { workdir } : {},
   540	          ...args.timeoutMs !== undefined ? { timeoutMs: args.timeoutMs } : {},
   541	          dshEnv,
   542	          ...policy !== undefined ? { sandboxPolicy: policy } : {},
   543	        }
   544	        if (args.run_in_background === true) {
   545	          if (jobs === undefined) {
   546	            throw new ToolContextUnavailableError('background jobs unavailable: load @deepseek-ai/dsh-jobs and @deepseek-ai/dsh-tool-jobs')
   547	          }
   548	          // The caller owns cancellation until ctx.jobs commits detached ownership.
   549	          if (exec.signal.aborted) throw toolAborted()
   550	          const spec = ctx.shell.resolve({ ...request, onExpiry: 'none' })
   551	          return { kind: 'background' as const, jobId: startJob(jobs, args, exec, spec).id, cwd: spec.workdir }
   552	        }
   553	        // A foreground call is a job the tool waits on, so the command is
   554	        // visible and killable from the moment it starts and outlives the wait
   555	        // when the timeout passes. Admission refused at the start (the owner's
   556	        // job limit, no controller) runs the command under the deadline kill
   557	        // instead, exactly as a composition without a registry does.
   558	        if (jobs !== undefined && promote) {
   559	          const spec = ctx.shell.resolve({ ...request, onExpiry: 'none' })
   560	          let attached: StartedJob | undefined
   561	          try {
   562	            attached = startJob(jobs, args, exec, spec)
   563	          } catch (error) {
   564	            ctx.logger.warn(`bash: job registration refused, running in the foreground with the timeout kill instead: ${String(error)}`)
   565	          }
   566	          if (attached !== undefined) return waitOnJob(jobs, attached, exec, spec)
   567	        }
   568	        const spec = ctx.shell.resolve({ ...request, signal: exec.signal })
   569	        let result: ShellRunResult
   570	        try {
   571	          result = await (await ctx.shell.execute(spec)).result()
   572	        } catch (error) {
   573	          throw launchFailure(error, exec.signal)
   574	        }
   575	        if (result.aborted) throw toolAborted()
   576	        return { kind: 'foreground' as const, ...canonicalBashResult(result, spec.workdir) }
   577	      },
   578	      presentCall: presentBashCall,
   579	      presentResult: presentBashResult,
   580	    })
   581	  }
   582	
   583	  // The background surface follows the registry. The foreground-only variant
   584	  // registers now unless a registry is already composed, the job-backed
   585	  // variant replaces it for as long as `ctx.jobs` is present, and the
   586	  // foreground-only one returns when the registry unloads while this plugin
   587	  // stays. Both registrations belong to this plugin's own fiber.
   588	  if (!backgroundEnabled) {
   589	    ctx.tools.register(bashTool(undefined))
   590	    return
   591	  }
   592	  let foregroundOnly = ctx.get('jobs') === undefined ? ctx.tools.register(bashTool(undefined)) : undefined
   593	  ctx.inject(['jobs'], (jobCtx) => {
   594	    foregroundOnly?.()
   595	    foregroundOnly = undefined
   596	    const unregister = ctx.tools.register(bashTool(jobCtx.jobs))
   597	    jobCtx.effect(() => () => {
   598	      unregister()
   599	      if (ctx.fiber.state === FiberState.ACTIVE) foregroundOnly = ctx.tools.register(bashTool(undefined))
   600	    })
   601	  })
   602	}
