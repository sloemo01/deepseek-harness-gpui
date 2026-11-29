# oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 packages/subprocess/subprocess/src/types.ts lines 70-110
    70	
    71	/**
    72	 * A fully-specified spawn request. This seam applies no defaults: every
    73	 * disposition, limit, and directory is explicit, so the caller's own config —
    74	 * not a hidden subprocess-service default — decides them (the `dsh-shell`
    75	 * request/spec split is the owning template).
    76	 */
    77	export interface SubprocessSpawnSpec {
    78	  /** Executable and arguments; `argv[0]` is the program. Never shell-interpreted here. */
    79	  argv: readonly string[]
    80	  /** Working directory for the child. */
    81	  cwd: string
    82	  /** Per-stream stdio dispositions. */
    83	  stdio: SubprocessStdio
    84	  /**
    85	   * Positive finite grace period in milliseconds, no greater than
    86	   * `MAX_TIMER_DELAY_MS`, available to the provider's termination procedure
    87	   * and used for draining still-open collected pipes after the process exits
    88	   * (an inherited descriptor held by a survivor cannot hold the outcome open
    89	   * indefinitely). Providers document whether range termination is staged or
    90	   * immediate.
    91	   */
    92	  graceMs: number
    93	  /**
    94	   * Abort signal — starts the terminate escalation on the managed range when
    95	   * it fires. The caller owns deadlines and cause classification; this seam
    96	   * only reacts to the abort.
    97	   */
    98	  signal?: AbortSignal | undefined
    99	  /**
   100	   * Explicit environment entries merged onto the implementation's scrubbed
   101	   * parent base (see `scrubbedParentEnv`), with no namespace validation. A
   102	   * string is a deliberate caller opt-in, so a forwarded credential-shaped
   103	   * entry or current `DSH_*` fact survives the scrub; `undefined` is a
   104	   * tombstone that removes an ordinary ambient entry from the child.
   105	   */
   106	  env?: NodeJS.ProcessEnv | undefined
   107	}
   108	
   109	/**
   110	 * Exit facts of one closed process — Node's `close`-event vocabulary.
