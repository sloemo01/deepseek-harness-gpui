# oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 packages/session/working-directory/src/index.ts lines 140-260
   140	      return assembly
   141	    }, { prepend: true })
   142	    ctx.effect(() => async () => {
   143	      this.lifecycle.abort(new WorkingDirectoryError('working-directory service disposed', 'WORKING_DIRECTORY_UNAVAILABLE'))
   144	      await Promise.allSettled(this.operations)
   145	    })
   146	  }
   147	
   148	  /**
   149	   * Read the committed directory without filesystem I/O: where relative paths resolve, and the workspace
   150	   * root of everything that follows the Session's checkout.
   151	   * @param session - Session whose directory is requested.
   152	   * @returns the directory of the last Host move, the original project before any, or the deployment
   153	   * default when none is recorded.
   154	   */
   155	  get(session: Session): string {
   156	    return this.workingDirectoryProjectionHandle.stateOf(session) ?? this.defaultDirectory
   157	  }
   158	
   159	  /**
   160	   * Validate the current directory and restore the original project when it disappeared.
   161	   * @param agent - live or unpublished Agent owning the Session.
   162	   * @param signal - cancellation for filesystem inspection.
   163	   * @returns the existing directory; recovery is committed before fulfillment. A notice failure is
   164	   * warned without reverting the committed state.
   165	   * @throws {@link WorkingDirectoryError} `WORKING_DIRECTORY_UNAVAILABLE` when the original project is also
   166	   *   unavailable or the service is disposed, or the rejection of a `working-directory/access` listener.
   167	   */
   168	  ensure(agent: Agent, signal?: AbortSignal): Promise<string> {
   169	    return this.serialize(agent, signal, control => this.ctx.waterfall('working-directory/access', { agent, path: null, signal: control }, async () => {
   170	      const current = this.get(agent.session)
   171	      const target = await this.ctx.fs.resolve(current, { signal: control })
   172	      const info = await this.ctx.fs.stat(target, control)
   173	      control.throwIfAborted()
   174	      agent.ctx.fiber.assertActive()
   175	      if (info?.type === 'directory') {
   176	        if (this.workingDirectoryProjectionHandle.stateOf(agent.session) === null) {
   177	          agent.session.append('workspace-root/change', { cwd: current })
   178	        }
   179	        return current
   180	      }
   181	      const original = agent.session.header.cwd ?? this.defaultDirectory
   182	      const restored = await this.directory(original, original, control, () => new WorkingDirectoryError(
   183	        `working-directory: directory does not exist: ${JSON.stringify(original)}; the current working directory ${JSON.stringify(current)} is also unavailable`,
   184	        'WORKING_DIRECTORY_UNAVAILABLE',
   185	      ))
   186	      this.commit(agent, restored, true, control)
   187	      return restored
   188	    }))
   189	  }
   190	
   191	  /**
   192	   * Move one Session's directory to `path`. Existing processes keep their directories. Callers are
   193	   * Host operations that chose the directory; a model-supplied path would move the workspace-write
   194	   * boundary with it.
   195	   * @param agent - live or unpublished Agent owning the Session.
   196	   * @param path - absolute path or a path relative to its current directory.
   197	   * @param signal - cancellation before the durable change.
   198	   * @returns the canonical absolute directory, committed before fulfillment.
   199	   * A notice failure is warned; the next request still receives the committed directory.
   200	   * @throws {@link WorkingDirectoryError} `WORKING_DIRECTORY_INVALID` for an empty path and
   201	   *   `WORKING_DIRECTORY_NOT_FOUND` when the path is not an existing directory, or the rejection of a
   202	   *   `working-directory/access` listener.
   203	   */
   204	  set(agent: Agent, path: string, signal?: AbortSignal): Promise<string> {
   205	    return this.serialize(agent, signal, control => this.ctx.waterfall('working-directory/access', { agent, path, signal: control }, async () => {
   206	      if (path.length === 0) throw new WorkingDirectoryError('working-directory: path must not be empty', 'WORKING_DIRECTORY_INVALID')
   207	      const directory = await this.directory(path, this.get(agent.session), control)
   208	      this.commit(agent, directory, false, control)
   209	      return directory
   210	    }))
   211	  }
   212	
   213	  private contextText(session: Session): string {
   214	    return `Current working directory: ${JSON.stringify(this.get(session))}.`
   215	  }
   216	
   217	  private async directory(
   218	    path: string,
   219	    cwd: string,
   220	    signal: AbortSignal,
   221	    missing = (): WorkingDirectoryError => new WorkingDirectoryError(
   222	      `working-directory: directory does not exist: ${JSON.stringify(path)}`,
   223	      'WORKING_DIRECTORY_NOT_FOUND',
   224	    ),
   225	  ): Promise<string> {
   226	    const target = await this.ctx.fs.resolve(path, { cwd, signal })
   227	    const info = await this.ctx.fs.stat(target, signal)
   228	    signal.throwIfAborted()
   229	    if (info?.type !== 'directory') throw missing()
   230	    return this.ctx.fs.processPath(target)
   231	  }
   232	
   233	  private commit(agent: Agent, directory: string, recovered: boolean, signal: AbortSignal): void {
   234	    signal.throwIfAborted()
   235	    agent.ctx.fiber.assertActive()
   236	    const previous = this.get(agent.session)
   237	    if (previous === directory) return
   238	    agent.session.append('workspace-root/change', { cwd: directory })
   239	    const notice = createUserMessage({
   240	      content: [{
   241	        type: 'text',
   242	        text: recovered
   243	          ? `The working directory ${JSON.stringify(previous)} is unavailable. The working directory is now ${JSON.stringify(directory)}.`
   244	          : `The working directory changed from ${JSON.stringify(previous)} to ${JSON.stringify(directory)}.`,
   245	      }],
   246	      source: { kind: 'working-directory' },
   247	    })
   248	    try {
   249	      agent.inject(notice)
   250	    } catch (error) {
   251	      this.ctx.logger.warn(`working-directory: committed ${JSON.stringify(directory)}, but could not queue its notice: ${String(error)}`)
   252	    }
   253	  }
   254	
   255	  private serialize<T>(agent: Agent, signal: AbortSignal | undefined, action: (signal: AbortSignal) => Promise<T>): Promise<T> {
   256	    const session = agent.session
   257	    const control = signal === undefined
   258	      ? this.lifecycle.signal
   259	      : AbortSignal.any([this.lifecycle.signal, signal])
   260	    const operation = (this.pending.get(session) ?? Promise.resolve()).then(() => {
