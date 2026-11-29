   254	  /** Stage one stored upload under a new receipt for the Agent's exact Session. */
   255	  private stage(agent: Agent, attachment: StagedAttachment): FileUploadReceiptId {
   256	    if (this.ctx.agents.get(agent.id) !== agent) {
   257	      throw new RemoteError(
   258	        'session/not-found',
   259	        `session "${agent.id}" was disposed before its file upload completed`,
   260	        { sessionId: agent.id },
   261	      )
   262	    }
   263	    let staged = this.stagedFiles.get(agent.session)
   264	    if (staged === undefined) {
   265	      staged = new Map()
   266	      this.stagedFiles.set(agent.session, staged)
   267	    }
   268	    const receiptId = randomUUID() as FileUploadReceiptId
   269	    staged.set(receiptId, { attachment })
   270	    return receiptId
   271	  }
   272	
   273	  private async resolveAgent(sessionId: SessionId): Promise<Agent> {
   274	    const live = this.ctx.agents.get(sessionId)
   275	    if (live !== undefined) return live
   276	    const resolver = this.agentResolution.resolver
   277	    if (resolver === undefined) {
   278	      throw new RemoteError('session/not-found', `session "${sessionId}" is not attached`, { sessionId })
   279	    }
   280	    return resolver(sessionId)
   281	  }
   282	
   283	  private assertOrdinaryAgent(agent: Agent): void {
   284	    if (agent.session.header.origin === 'subagent') {
   285	      throw new RemoteError(
   286	        'subagent/attachment-invalid' as never,
   287	        'subagent conversations do not accept file uploads',
   288	        { reason: 'SUBAGENT_FILE_UNSUPPORTED' } as never,
   289	      )
   290	    }
   291	  }
