   512	    if (attachment.kind === 'image') revokePreview(attachment.previewUrl)
   513	    // The stored Host object stays durable; only the draft's upload state ends.
   514	    this.dropUpload(id)
   515	  }
   516	
   517	  /** Abort one draft's active upload and drop its upload state. */
   518	  private dropUpload(id: DraftAttachmentId): void {
   519	    const operation = this.fileUploadOperations.get(id)
   520	    this.fileUploadOperations.delete(id)
   521	    operation?.controller.abort()
   522	    this.forgetUpload(id)
   523	  }
   524	
   525	  /** Drop one draft's upload state. */
   526	  private forgetUpload(id: DraftAttachmentId): void {
   527	    const uploads = this.fileUploads.getSnapshot()
   528	    if (!(id in uploads)) return
   529	    this.fileUploads.set(Object.fromEntries(Object.entries(uploads).filter(([key]) => key !== id)))
   530	  }
   531	
   532	  /**
   533	   * Release a set of browser-owned draft attachments.
   534	   * @param attachments - descriptors to release.
   535	   */
   536	  releaseDraftAttachments(attachments: readonly ComposerAttachment[]): void {
   537	    for (const attachment of attachments) this.releaseDraftAttachment(attachment.id)
   538	  }
   539	
   540	  /** Apply one operation to a pending queue occurrence. */
   541	  async updateQueue(itemId: MessageId, action: QueueAction): Promise<void> {
   542	    const session = this.scopedSession('updateQueue')
   543	    const result = await session.updateQueue(itemId, action)
   544	    if (!result.ok) {
   545	      if (
