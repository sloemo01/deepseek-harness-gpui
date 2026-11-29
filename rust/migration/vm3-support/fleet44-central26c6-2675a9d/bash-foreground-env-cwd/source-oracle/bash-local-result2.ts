   285	    let providerFailureReported = false
   286	    const consumeProviderFailure = (): string => {
   287	      if (providerFailure === undefined || providerFailureReported) return ''
   288	      providerFailureReported = true
   289	      return providerFailure.note
   290	    }
   291	    const observedStderr: SubprocessOutputReader = {
   292	      readFrom: (fromByte) => {
   293	        if (providerFailure === undefined) return collected.stderr.readFrom(fromByte)
   294	        const note = Buffer.from(providerFailure.note, 'utf8')
   295	        return { text: note.subarray(Math.min(fromByte, note.length)).toString('utf8'), nextOffset: note.length, lossy: false }
   296	      },
   297	    }
   298	
   299	    let stdoutOffset = 0
   300	    let stderrOffset = 0
   301	    let resultPromise: Promise<ShellRunResult> | undefined
   302	    const proc: ShellExecution = {
   303	      status: 'running',
   304	      exitCode: null,
   305	      signal: null,
   306	      observed: { stdout: collected.stdout, stderr: observedStderr },
   307	      done: spawned.then((outcome) => {
   308	        // Any signal termination is killed, including a command signaling itself.
   309	        if (proc.status === 'running') {
   310	          proc.status = spawnSignal?.aborted === true || outcome.signal !== null ? 'killed' : 'completed'
   311	        }
   312	        proc.exitCode = outcome.exitCode
   313	        proc.signal = outcome.signal
   314	        this.onProcessDone(proc, collected.stderr.readFrom(0).text, false)
   315	        disarm()
   316	      }, (error: unknown) => {
   317	        // A live handle whose rejection follows this execution's own
   318	        // termination — kill() or the spawn signal's abort — reports its
   319	        // terminal outcome: a provider that terminated the range before the
   320	        // target started has no exit to report and rejects with the
   321	        // cancellation reason instead. The result projection classifies it
   322	        // from the deadline wiring; nothing is a provider failure. A
   323	        // synchronous spawn throw never produced a handle and stays a failure.
   324	        if (running !== undefined && (proc.status === 'killed' || spawnSignal?.aborted === true)) {
   325	          proc.status = 'killed'
   326	          this.onProcessDone(proc, collected.stderr.readFrom(0).text, false)
   327	          disarm()
   328	          return
   329	        }
   330	        // Provider failures settle the handle as killed and surface on stderr for every reader.
   331	        proc.status = 'killed'
   332	        let detail = 'unprintable provider failure'
   333	        try {
   334	          detail = String(error)
   335	        } catch (_unprintableRejection) {
   336	          // A rejection value whose coercion throws keeps the fallback detail, so ShellProcess.done still settles.
   337	        }
   338	        providerFailure = { error, note: `subprocess failed before reporting an outcome: ${detail}` }
   339	        this.onProcessDone(proc, providerFailure.note, true, error)
   340	        disarm()
   341	      }),
   342	      readOutput: (): ShellProcessRead => {
   343	        const out = collected.stdout.readFrom(stdoutOffset)
   344	        const err = collected.stderr.readFrom(stderrOffset)
   345	        stdoutOffset = out.nextOffset
   346	        stderrOffset = err.nextOffset
   347	
   348	        const providerFailure = consumeProviderFailure()
   349	        const failureSeparator = err.text.length > 0 && !err.text.endsWith('\n') ? '\n' : ''
   350	        const errText = err.text
   351	          + (providerFailure.length > 0 ? `${failureSeparator}${providerFailure}` : '')
   352	        // Single newline between sections: stdout chunks usually end with one
   353	        // already; add it only when missing.
   354	        const separator = out.text.length > 0 && !out.text.endsWith('\n') ? '\n' : ''
   355	        const delta = out.text
   356	          + (errText.length > 0 ? `${separator}[stderr]\n${errText}` : '')
   357	        return {
   358	          delta,
   359	          lossy: out.lossy || err.lossy,
   360	          ...out.spillPath !== undefined ? { stdoutSpillPath: out.spillPath } : {},
   361	          ...err.spillPath !== undefined ? { stderrSpillPath: err.spillPath } : {},
   362	        }
   363	      },
   364	      kill: (): boolean => {
   365	        if (proc.status !== 'running') return false
   366	        proc.status = 'killed'
   367	        running?.terminate()
   368	        return true
   369	      },
   370	      result: (): Promise<ShellRunResult> => {
   371	        resultPromise ??= proc.done.then(() => {
   372	          // Infrastructure-failure parity with the historical foreground path:
   373	          // a spawn that never produced a process rejects the projection.
   374	          if (providerFailure !== undefined) throw providerFailure.error
   375	          return {
   376	            exitCode: proc.exitCode,
   377	            signal: proc.signal,
   378	            ...classify(),
   379	            timeoutMs: spec.timeoutMs,
   380	            stdout: finalOutput(collected.stdout),
   381	            stderr: finalOutput(collected.stderr),
   382	          }
   383	        })
   384	        return resultPromise
   385	      },
   386	    }
   387	    if (!preparationTimedOut) onStarted?.(proc)
   388	    return proc
   389	  }
   390	
