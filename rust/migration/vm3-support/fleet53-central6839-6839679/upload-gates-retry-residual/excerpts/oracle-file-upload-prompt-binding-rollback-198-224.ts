   198	  /**
   199	   * Bind receipts while one prompt enters an Agent inbox.
   200	   * Disposal restores every prior binding unless the caller commits successful delivery.
   201	   * @param agent - receiving Agent.
   202	   * @param receiptIds - distinct staged receipts referenced by the prompt.
   203	   * @param requestId - prompt identity later observed in queue or history.
   204	   * @returns binding kept after commit until queue or history observation retires its receipts.
   205	   */
   206	  bindPrompt(
   207	    agent: Agent,
   208	    receiptIds: readonly FileUploadReceiptId[],
   209	    requestId: string,
   210	  ): PromptFileBinding {
   211	    const staged = this.stagedFiles.get(agent.session)
   212	    const bound = receiptIds.map((receiptId) => {
   213	      const upload = staged?.get(receiptId)
   214	      if (upload === undefined) throw fileNotStaged()
   215	      return { upload, previous: upload.requestId }
   216	    })
   217	    for (const { upload } of bound) upload.requestId = requestId
   218	    return new PromptFileBindingGuard(() => {
   219	      for (const { upload, previous } of bound) {
   220	        if (previous === undefined) delete upload.requestId
   221	        else upload.requestId = previous
   222	      }
   223	    })
   224	  }
