   382	  private beginFileUpload(sessionId: SessionId, attachment: ComposerAttachment): void {
   383	    this.fileUploadOperations.get(attachment.id)?.controller.abort()
   384	    const controller = new AbortController()
   385	    this.fileUploads.update((draft) => {
   386	      draft[attachment.id] = { status: 'uploading', loaded: 0 }
   387	    })
   388	    let settle!: () => void
   389	    const done = new Promise<void>((resolve) => { settle = resolve })
   390	    this.fileUploadOperations.set(attachment.id, { controller, done })
   391	    this.pendingFileUploads.add(done)
   392	    void done.then(() => { this.pendingFileUploads.delete(done) })
   393	    const name = attachment.file.name === '' ? undefined : attachment.file.name
   394	    const onProgress = (progress: { readonly loaded: number; readonly total?: number }): void => {
   395	      if (this.fileUploadOperations.get(attachment.id)?.controller !== controller) return
   396	      this.fileUploads.update((draft) => {
   397	        if (!(attachment.id in draft)) return
   398	        draft[attachment.id] = {
   399	          status: 'uploading',
   400	          loaded: progress.loaded,
   401	          ...(progress.total === undefined ? {} : { total: progress.total }),
   402	        }
   403	      })
   404	    }
   405	    const run = async (): Promise<void> => {
   406	      try {
   407	        if (controller.signal.aborted
   408	          || this.fileUploadOperations.get(attachment.id)?.controller !== controller) return
   409	        const result = attachment.kind === 'image'
   410	          ? await this.ctx.fileUpload.uploadImage(
   411	            sessionId, attachment.file, imageMediaType(attachment.file.type), name, controller.signal, onProgress,
   412	          )
   413	          : await this.ctx.fileUpload.upload(sessionId, attachment.file, name, controller.signal, onProgress)
   414	        if (this.fileUploadOperations.get(attachment.id)?.controller !== controller) return
   415	        this.fileUploads.update((draft) => {
   416	          if (!(attachment.id in draft)) return
   417	          if (result.ok) {
   418	            draft[attachment.id] = 'file' in result.value
   419	              ? { status: 'ready', receiptId: result.value.receiptId, file: result.value.file }
   420	              : { status: 'ready', receiptId: result.value.receiptId }
   421	            return
   422	          }
   423	          const { error } = result
   424	          // A Host refusal keeps its reason: retrying the same bytes cannot succeed.
   425	          draft[attachment.id] = error.code === 'session/attachment-invalid' || error.code === 'subagent/attachment-invalid'
   426	            ? { status: 'error', message: error.message, reason: error.details.reason }
   427	            : { status: 'error', message: error.message }
   428	        })
   429	      } catch (error) {
   430	        if (this.fileUploadOperations.get(attachment.id)?.controller !== controller) return
   431	        this.fileUploads.update((draft) => {
   432	          if (!(attachment.id in draft)) return
   433	          draft[attachment.id] = {
   434	            status: 'error',
   435	            message: error instanceof Error ? error.message : String(error),
   436	          }
   437	        })
   438	      } finally {
   439	        if (this.fileUploadOperations.get(attachment.id)?.controller === controller) {
   440	          this.fileUploadOperations.delete(attachment.id)
   441	        }
   442	      }
   443	    }
   444	    this.fileUploadQueue.push({ run, settle })
   445	    this.pumpFileUploads()
   446	  }
   447	
   448	  /** Start queued upload Workers until the configured concurrency is occupied. */
   449	  private pumpFileUploads(): void {
   450	    while (this.activeFileUploads < (this.maxConcurrentFileUploads.getSnapshot() ?? ABSENT_UPLOAD_LIMIT)) {
   451	      const task = this.fileUploadQueue.shift()
   452	      if (task === undefined) return
   453	      this.activeFileUploads += 1
   454	      void task.run().finally(() => {
   455	        this.activeFileUploads -= 1
   456	        task.settle()
   457	        this.pumpFileUploads()
   458	      })
   459	    }
   460	  }
