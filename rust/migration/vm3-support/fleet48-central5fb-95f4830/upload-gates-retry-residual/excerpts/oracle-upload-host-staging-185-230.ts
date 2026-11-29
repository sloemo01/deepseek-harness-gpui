  185	    return { receiptId: this.stage(agent, staged), image: staged.attachment }
  186	  }
  187	
  188	  /**
  189	   * Resolve one staged receipt for the receiving Agent's exact Session.
  190	   * @param agent - receiving Agent.
  191	   * @param receiptId - opaque receipt minted for one completed upload.
  192	   * @returns the staged file or image, or `undefined` for an unknown or foreign receipt.
  193	   */
  194	  resolve(agent: Agent, receiptId: FileUploadReceiptId): StagedAttachment | undefined {
  195	    return this.stagedFiles.get(agent.session)?.get(receiptId)?.attachment
  196	  }
  197	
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
  225	
  226	  /**
  227	   * Retire every receipt accepted by one removed queue occurrence.
  228	   * @param agent - receiving Agent.
  229	   * @param requestId - prompt identity carried by the queue occurrence.
  230	   */
