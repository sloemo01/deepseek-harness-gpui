   370	   * @param ids - carried draft attachment ids.
   371	   * @param uploadImages - whether the target Session stages image uploads; an image draft otherwise sends inline.
   372	   */
   373	  rebindDraftFiles(sessionId: SessionId, ids: readonly DraftAttachmentId[], uploadImages: boolean): void {
   374	    for (const id of ids) {
   375	      const attachment = this.draftAttachments.get(id)
   376	      if (attachment === undefined) continue
   377	      if (attachment.kind === 'image' && !uploadImages) this.dropUpload(id)
   378	      else this.beginFileUpload(sessionId, attachment)
   379	    }
   380	  }
   381	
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
