  590	  /**
  591	   * Settle one submission's draft attachments when its echo is observed: each
  592	   * file is released, and each image leaves the registry, handing its preview
  593	   * URL to the durable image cache (seeded under the admitted reference so the
  594	   * transcript node renders immediately while the cache reads canonical
  595	   * bytes) or revoking it when the cache already holds that reference.
  596	   */
  597	  private settleSubmittedAttachments(
  598	    sessionId: SessionId,
  599	    attachments: readonly ComposerAttachment[],
  600	    retirement: Extract<PendingSubmissionRetirement, { readonly reason: 'observed' }>,
  601	  ): void {
  602	    const uiConversation = this.ctx.get('uiConversation')
  603	    let observedIndex = 0
  604	    for (const attachment of attachments) {
  605	      const live = this.draftAttachments.get(attachment.id)
  606	      const ref = retirement.attachments[observedIndex++]
  607	      if (live === undefined) continue
  608	      if (attachment.kind === 'file') {
  609	        this.releaseDraftAttachment(attachment.id)
  610	        continue
  611	      }
  612	      this.draftAttachments.delete(attachment.id)
  613	      this.forgetUpload(attachment.id)
  614	      if (ref !== undefined && 'mediaType' in ref
  615	        && uiConversation?.seedImageUrl(sessionId, ref, attachment.previewUrl) === true) continue
  616	      revokePreview(attachment.previewUrl)
  617	    }
  618	  }
  619	
  620	  /** Canonical base64 wire form of one browser image file. */
  621	  private async encodeImage(file: File): Promise<Omit<Extract<SubmitAttachment, { type: 'image' }>, 'type'>> {
  622	    return {
  623	      mediaType: imageMediaType(file.type),
  624	      data: await base64ImageOf(file),
  625	      ...(file.name === '' ? {} : { name: file.name }),
