   176	  /** The collect-mode readers the executor itself requested (present by construction). */
   177	  private static collected(handle: SubprocessHandle): { stdout: SubprocessOutputReader; stderr: SubprocessOutputReader } {
   178	    const { stdout, stderr } = handle.collected
   179	    /* v8 ignore start -- collect dispositions expose both readers by the seam contract; defensive. */
   180	    if (stdout === undefined || stderr === undefined) {
   181	      throw new Error('bash-local: subprocess implementation dropped a requested collect stream')
   182	    }
   183	    /* v8 ignore stop */
   184	    return { stdout, stderr }
   185	  }
   186	
   187	  async execute(spec: ShellExecSpec): Promise<ShellExecution> {
   188	    return this.executeArgv(spec, ['bash', '-c', spec.command])
   189	  }
   190	
   191	  /**
   192	   * Execute an explicit argv with the lifecycle, environment, output,
   193	   * deadline, and cancellation semantics of this executor. Subclasses use this
   194	   * after replacing the public command's shell argv at an execution boundary.
   195	   * @param spec - resolved execution settings and caller-owned command metadata.
   196	   * @param argvOrPrepare - exact argv, or preparation using the execution cancellation signal.
   197	   * @param onStarted - installs provider facts synchronously before the handle can settle.
   198	   * @returns the live execution handle; spawn rejection settles the handle as
   199	   *   killed while `result()` carries the same failure as its rejection.
   200	   */
   201	  protected async executeArgv(
   202	    spec: ShellExecSpec,
   203	    argvOrPrepare: readonly string[] | ((signal: AbortSignal) => Promise<readonly string[]>),
   204	    onStarted?: (process: ShellExecution) => void,
   205	  ): Promise<ShellExecution> {
   206	    // Deadline wiring by expiry policy. Each arm supplies the spawn signal,
   207	    // the result projection's first-cause classification, and the disarm the
   208	    // settlement continuation runs. `ShellExpiryPolicy` has exactly these two
   209	    // members, so the `else` arm is `'none'`.
   210	    let spawnSignal: AbortSignal | undefined
   211	    let classify: () => { timedOut: boolean; aborted: boolean }
   212	    let disarm = (): void => {}
   213	    if (spec.onExpiry === 'kill') {
   214	      // One fused deadline combines timeout and upstream cancellation; only
   215	      // this executor's timeout reason counts as timedOut, outer deadlines as aborts.
   216	      const d = deadline(spec.signal, spec.timeoutMs, 'BASH_TIMEOUT')
   217	      spawnSignal = d.signal
   218	      classify = () => {
   219	        const timedOut = timeoutOf(d.signal, 'BASH_TIMEOUT') !== undefined
   220	        return { timedOut, aborted: d.signal.aborted && !timedOut }
   221	      }
   222	      disarm = () => { d[Symbol.dispose]() }
   223	    } else {
   224	      // No deadline: callers stop the process through kill() or spec.signal.
   225	      spawnSignal = spec.signal
   226	      classify = () => ({ timedOut: false, aborted: spec.signal?.aborted === true })
   227	    }
   228	
   229	    let argv: readonly string[] = []
   230	    let preparationTimedOut = false
   231	    if (typeof argvOrPrepare === 'function') {
   232	      const signal = spawnSignal ?? new AbortController().signal
   233	      const cancelled = Promise.withResolvers<never>()
   234	      const abort = (): void => { cancelled.reject(signal.reason) }
   235	      signal.addEventListener('abort', abort, { once: true })
   236	      try {
   237	        argv = await Promise.race([
   238	          Promise.resolve().then(() => { signal.throwIfAborted(); return argvOrPrepare(signal) }),
   239	          cancelled.promise,
   240	        ])
   241	        signal.throwIfAborted()
   242	      } catch (error) {
   243	        if (!classify().timedOut) {
   244	          disarm()
   245	          throw error
   246	        }
   247	        preparationTimedOut = true
   248	      } finally { signal.removeEventListener('abort', abort) }
   249	    } else { argv = argvOrPrepare }
   250	
   251	    // A synchronous spawn throw (pre-aborted signal, alternative subprocess
   252	    // implementations) is contained into the same settled-killed shape as an
   253	    // asynchronous spawn rejection, so execute() itself never throws for a
   254	    // spawn problem and result() carries the failure uniformly.
   255	    let running: SubprocessHandle | undefined
   256	    let syncSpawnError: { error: unknown } | undefined
   257	    try {
   258	      if (!preparationTimedOut) {
   259	        running = this.ctx.subprocess.spawn(this.spawnSpec(spec, argv, spec.stdoutMaxBytes, spawnSignal))
   260	      }
   261	    } catch (error) {
   262	      syncSpawnError = { error }
   263	    }
   264	    const emptyReader: SubprocessOutputReader = {
   265	      readFrom: () => ({ text: '', lossy: false, nextOffset: 0 }),
   266	    }
   267	    const collected = running !== undefined
   268	      ? LocalBashExecutor.collected(running)
   269	      : { stdout: emptyReader, stderr: emptyReader }
   270	    const spawnThrow = (): unknown => (syncSpawnError as { error: unknown }).error
   271	    const spawned = preparationTimedOut
   272	      ? Promise.resolve({ exitCode: null, signal: null })
   273	      : running !== undefined ? running.done
   274	      // The original throw is preserved for callers even when it was not an Error.
   275	      // eslint-disable-next-line prefer-promise-reject-errors
   276	        : Promise.reject(spawnThrow())
   277	
   278	    // A provider rejection produces no process output, so the subprocess
   279	    // service has nothing to buffer: once the provider rejected, its
   280	    // stage-neutral note is the whole stderr stream for every reader. The
   281	    // observed reader serves it at offset 0, the consuming read folds it in
   282	    // exactly once, and the retained error is the result() projection's
   283	    // rejection.
   284	    let providerFailure: { error: unknown; note: string } | undefined
   285	    let providerFailureReported = false
