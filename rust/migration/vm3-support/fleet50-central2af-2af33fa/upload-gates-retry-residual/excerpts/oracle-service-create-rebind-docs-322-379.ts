   322	  /**
   323	   * Create runtime-only draft attachments. Files whose browser MIME is an
   324	   * accepted image type become image drafts with an object URL preview; every
   325	   * other file becomes a file draft. A file draft's background upload starts
   326	   * immediately, and so does an image draft's when `uploadImages` is set; the
   327	   * upload remains owned by this service across Session navigation until
   328	   * completion or explicit removal. An image draft without an upload sends its
   329	   * bytes with the prompt.
   330	   * @param sessionId - target Agent-scope identity.
   331	   * @param files - browser files to register.
   332	   * @param uploadImages - whether the Session accepts image uploads; a subagent continuation does not.
   333	   * @returns ordered draft descriptors.
   334	   */
   335	  createDrafts(sessionId: SessionId, files: readonly File[], uploadImages: boolean): readonly ComposerAttachment[] {
   336	    return files.map((file) => {
   337	      if (isImageMediaType(file.type)) {
   338	        const attachment = browserDraftAttachment(file)
   339	        this.draftAttachments.set(attachment.id, attachment)
   340	        probeDimensions(attachment)
   341	        if (uploadImages) this.beginFileUpload(sessionId, attachment)
   342	        return attachment
   343	      }
   344	      const attachment: ComposerFileAttachment = {
   345	        kind: 'file',
   346	        id: randomUUID() as DraftAttachmentId,
   347	        file,
   348	      }
   349	      this.draftAttachments.set(attachment.id, attachment)
   350	      this.beginFileUpload(sessionId, attachment)
   351	      return attachment
   352	    })
   353	  }
   354	
   355	  /**
   356	   * Restart one failed file or image upload.
   357	   * @param sessionId - target Agent-scope identity.
   358	   * @param id - draft attachment id whose upload previously failed.
   359	   */
   360	  retryFileUpload(sessionId: SessionId, id: DraftAttachmentId): void {
   361	    const attachment = this.draftAttachments.get(id)
   362	    if (attachment === undefined) return
   363	    if (this.fileUploads.getSnapshot()[id]?.status !== 'error') return
   364	    this.beginFileUpload(sessionId, attachment)
   365	  }
   366	
   367	  /**
   368	   * Stage carried file and image drafts again for a new Session.
   369	   * @param sessionId - target Agent-scope identity after a Workspace switch.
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
