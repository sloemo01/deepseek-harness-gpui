# oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 packages/shell/bash-local/src/index.ts lines 80-180
    80	  assertPositiveFinite('timeoutMs', config.timeoutMs.get())
    81	  assertPositiveFinite('maxTimeoutMs', config.maxTimeoutMs.get())
    82	  assertPositiveFinite('maxOutputBytes', config.maxOutputBytes.get())
    83	  assertPositiveFinite('maxSpillBytes', config.maxSpillBytes.get())
    84	  assertPositiveFinite('graceMs', config.graceMs.get())
    85	  if (config.graceMs.get() > MAX_TIMER_DELAY_MS) {
    86	    throw new Error(`bash-local: graceMs must be no greater than ${MAX_TIMER_DELAY_MS}`)
    87	  }
    88	}
    89	
    90	/**
    91	 * Local bash executor over `ctx.subprocess`. Bounded output, spill files,
    92	 * managed-range SIGTERM→SIGKILL escalation, and quiescence are the subprocess
    93	 * service's mechanics; this executor supplies their configured budgets per spawn, so a
    94	 * still-running background process stays managed (killed and joined at
    95	 * composition teardown) even across an executor reload.
    96	 */
    97	export class LocalBashExecutor extends ShellExecutor {
    98	  static inject = ['subprocess']
    99	
   100	  static Config = z.object({
   101	    cwd: z.string().volatile(),
   102	    timeoutMs: z.number().default(120_000).volatile(),
   103	    maxTimeoutMs: z.number().default(600_000).volatile(),
   104	    maxOutputBytes: z.number().default(64_000).volatile(),
   105	    maxSpillBytes: z.number().default(DEFAULT_MAX_SPILL_BYTES).volatile(),
   106	    graceMs: z.number().default(DEFAULT_GRACE_MS).volatile(),
   107	  })
   108	
   109	  constructor(ctx: Context, readonly config: Config) {
   110	    super(ctx)
   111	  }
   112	
   113	  /**
   114	   * Resolve a request into a fully-specified spec: fill `workdir` from
   115	   * `config.cwd` (else `process.cwd()`), and `timeoutMs` from
   116	   * `config.timeoutMs`, capped at `config.maxTimeoutMs`. The tool layer calls
   117	   * this before {@link execute}, so it receives explicit values and never
   118	   * re-defaults.
   119	   */
   120	  resolve(request: ShellExecRequest): ShellExecSpec {
   121	    assertServiceableBashConfig(this.config)
   122	    const timeoutMs = clampTimeout(
   123	      request.timeoutMs,
   124	      this.config.timeoutMs.get(),
   125	      this.config.maxTimeoutMs.get(),
   126	      'bash-local: request.timeoutMs',
   127	    )
   128	    const stdoutMaxBytes = request.stdoutMaxBytes ?? this.config.maxOutputBytes.get()
   129	    assertPositiveFinite('request.stdoutMaxBytes', stdoutMaxBytes)
   130	    return {
   131	      command: request.command,
   132	      workdir: request.workdir ?? this.config.cwd.get() ?? process.cwd(),
   133	      timeoutMs,
   134	      onExpiry: request.onExpiry ?? 'kill',
   135	      stdoutMaxBytes,
   136	      ...request.signal ? { signal: request.signal } : {},
   137	      // Carry stdin/ordinary env/trusted dshEnv through verbatim — optional,
   138	      // no config default. The subprocess service owns the scrub and merge order.
   139	      ...request.stdin !== undefined ? { stdin: request.stdin } : {},
   140	      ...request.env !== undefined ? { env: request.env } : {},
   141	      ...request.dshEnv !== undefined ? { dshEnv: request.dshEnv } : {},
   142	      // Carry a sandbox policy through verbatim: this executor never
   143	      // confines, so the field is inert here (the seam contract) — a
   144	      // sandboxing subclass overrides resolve() to stamp its default instead.
   145	      sandboxPolicy: request.sandboxPolicy,
   146	    }
   147	  }
   148	
   149	  /** Map one resolved bash spec and explicit argv onto a fully-specified subprocess spawn. */
   150	  // XXX(stateful-shell): evaluate persistent cwd or PTY sessions when workflows require shell state.
   151	  private spawnSpec(
   152	    spec: ShellExecSpec,
   153	    argv: readonly string[],
   154	    stdoutMaxBytes: number,
   155	    signal: AbortSignal | undefined,
   156	  ): SubprocessSpawnSpec {
   157	    const collect = (maxBytes: number): SubprocessCollect =>
   158	      ({ maxBytes, spill: { maxBytes: this.config.maxSpillBytes.get() } })
   159	    return {
   160	      argv,
   161	      cwd: spec.workdir,
   162	      stdio: {
   163	        stdin: spec.stdin !== undefined ? { data: spec.stdin } : 'ignore',
   164	        stdout: collect(stdoutMaxBytes),
   165	        stderr: collect(this.config.maxOutputBytes.get()),
   166	      },
   167	      graceMs: this.config.graceMs.get(),
   168	      signal,
   169	      // One explicit env map for the seam, layered so the trusted dshEnv
   170	      // snapshot beats both the caller's env and the terminal overrides; the
   171	      // subprocess service merges the whole map after its ambient scrub.
   172	      env: { ...ENV_OVERRIDES, ...spec.env, ...spec.dshEnv },
   173	    }
   174	  }
   175	
   176	  /** The collect-mode readers the executor itself requested (present by construction). */
   177	  private static collected(handle: SubprocessHandle): { stdout: SubprocessOutputReader; stderr: SubprocessOutputReader } {
   178	    const { stdout, stderr } = handle.collected
   179	    /* v8 ignore start -- collect dispositions expose both readers by the seam contract; defensive. */
   180	    if (stdout === undefined || stderr === undefined) {
