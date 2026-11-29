   185	    blocks: ComposerBlocks
   186	    /** Live upload concurrency limit, absent until the Host sends one; a raised limit starts queued uploads at once. */
   187	    maxConcurrentFileUploads: ObservableSnapshot<number | undefined>
   188	  }) {
   189	    super(ctx, 'conversation')
   190	    this.input = config.input
   191	    this.blocks = config.blocks
   192	    this.maxConcurrentFileUploads = config.maxConcurrentFileUploads
   193	    ctx.effect(() => config.maxConcurrentFileUploads.subscribe(() => { this.pumpFileUploads() }), 'conversation: upload concurrency')
   194	    ctx.effect(() => async () => {
   195	      const operations = [...this.fileUploadOperations.values()]
   196	      for (const operation of operations) operation.controller.abort()
   197	      await Promise.allSettled([...this.pendingFileUploads])
   198	      this.fileUploadOperations.clear()
   199	      this.fileUploadQueue.length = 0
   200	      for (const attachment of this.draftAttachments.values()) {
   201	        if (attachment.kind === 'image') revokePreview(attachment.previewUrl)
   202	      }
   203	      this.draftAttachments.clear()
   204	      this.fileUploads.set({})
   205	    }, 'conversation draft attachments')
