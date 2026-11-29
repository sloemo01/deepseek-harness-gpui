# oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 packages/shell/shell-env/src/index.ts lines 150-230
   150	      for (const [key] of variables) this.keyOwners.set(key, contributor.name)
   151	      yield () => {
   152	        this.contributors.delete(contributor.name)
   153	        for (const [key] of variables) this.keyOwners.delete(key)
   154	      }
   155	    }.bind(this), 'bashEnv.register()')
   156	    return () => void dispose()
   157	  }
   158	
   159	  /**
   160	   * Build the trusted `DSH_*` snapshot for one shell tool execution.
   161	   * @param execution - the current tool execution.
   162	   * @returns an immutable environment overlay containing built-ins and current contributions.
   163	   */
   164	  collect(execution: ToolExecution): DshEnvironment {
   165	    const values: Record<DshEnvironmentKey, string> = {
   166	      [DSH_HOME_ENV]: this.dshHome,
   167	      [DSH_SHELL_KEY]: '1',
   168	    }
   169	    // A single-executable application runs its embedded entry instead of a script argument. The
   170	    // browser worker image answers no `node:sea`, so the module is looked up at run time.
   171	    const sea = process.getBuiltinModule('node:sea') as typeof import('node:sea') | undefined
   172	    if (sea === undefined || !sea.isSea()) values[DSH_NODE_EXECUTABLE_KEY] = process.execPath
   173	    if (execution.agent !== undefined) {
   174	      values[DSH_SESSION_ID_KEY] = execution.agent.session.header.id
   175	    }
   176	    const profile = this.ctx.get('profileContext')
   177	    if (profile !== undefined) {
   178	      values[DSH_PROFILE_KEY] = profile.name
   179	      values[DSH_PROFILE_DIR_KEY] = profile.dir
   180	      values[DSH_INSTALL_DIR_KEY] = dirname(profile.installAnchor)
   181	    }
   182	
   183	    for (const contributor of [...this.contributors.values()].sort((left, right) => left.name.localeCompare(right.name))) {
   184	      const resolved = contributor.resolve(execution)
   185	      for (const [rawKey, value] of Object.entries(resolved)) {
   186	        const key = rawKey as DshEnvironmentKey
   187	        if (!Object.hasOwn(contributor.variables, key)) {
   188	          throw new ShellEnvError(`bash env contributor "${contributor.name}" returned undeclared key "${key}"`, 'SHELL_ENV_CONTRIBUTION_INVALID')
   189	        }
   190	        if (typeof value !== 'string') {
   191	          throw new ShellEnvError(
   192	            `bash env contributor "${contributor.name}" returned a non-string value for "${key}"`,
   193	            'SHELL_ENV_CONTRIBUTION_INVALID',
   194	          )
   195	        }
   196	        values[key] = value
   197	      }
   198	    }
   199	
   200	    return Object.freeze(Object.fromEntries(Object.entries(values).sort(([left], [right]) => left.localeCompare(right))))
   201	  }
   202	
   203	  // TODO(bash-env-list-builtins): Include registry-owned built-ins before diagnostics,
   204	  // prompt, or UI code treats list() as an exhaustive environment catalog.
   205	  /**
   206	   * Enumerate plugin-contributed variables without executing their resolvers.
   207	   * @returns declarations sorted by environment variable name.
   208	   */
   209	  list(): BashEnvVariableInfo[] {
   210	    return [...this.contributors.values()]
   211	      .flatMap(contributor => Object.entries(contributor.variables).map(([key, variable]) => ({
   212	        contributor: contributor.name,
   213	        description: variable.description,
   214	        key: key as DshEnvironmentKey,
   215	      })))
   216	      .sort((left, right) => left.key.localeCompare(right.key))
   217	  }
   218	}
   219	
   220	/**
   221	 * Load the shell-env plugin: register the `ctx.shellEnv` registry service.
   222	 * @param ctx - Cordis context that owns the service and registrations.
   223	 * @param config - home-directory configuration for the built-in variables.
   224	 */
   225	export function apply(ctx: Context, config: Config = {}): void {
   226	  new ShellEnvRegistry(ctx, config)
   227	}
