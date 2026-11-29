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
   206	  }
   207	
   208	  /**
   209	   * Send a prompt into the scoped session. Business failures also land in the
   210	   * session snapshot's promptError (object-layer state); the rejection here
   211	   * exists for caller choreography (the composer restores the draft on it).
   212	   * @param text - prompt text, sent verbatim as one text block.
   213	   */
   214	  async send(text: string): Promise<void> {
   215	    const session = this.scopedSession('send')
   216	    const result = await session.prompt([{ type: 'text', text }], 'queue')
   217	    if (!result.ok) throw new Error(`conversation.send failed: ${result.error.code}: ${result.error.message}`)
   218	  }
   219	
   220	  /**
   221	   * Submit ordered draft attachments with text through one host admission. A
   222	   * local submission echo is registered first and enters the session snapshot
   223	   * once the Host accepts the prompt; serialization and the prompt round-trip
   224	   * start after the browser can paint the composer's sending state. The
   225	   * outcome is success as soon as the Host accepts the prompt, which an Inbox
   226	   * row carrying the request id can show before the receipt. The echo's
   227	   * observed retirement seeds admitted image previews into the durable cache
   228	   * and removes every attachment from the draft registry; an accepted prompt
   229	   * whose echo retires unobserved also releases them. Until the Host accepts
   230	   * the prompt, every attachment remains registered for the composer.
   231	   * @param session - target session.
   232	   * @param text - serialized prompt text.
   233	   * @param attachmentIds - ordered draft-local attachment ids.
   234	   * @param mode - queue or steer delivery selected by composer policy.
   235	   * @param signal - optional cancellation for the complete Host admission.
   236	   * @param accept - called inside the Session's acceptance, before the echo renders, so the composer settles with it.
   237	   * @returns the Host admission outcome; local attachment preparation failures reject.
   238	   */
   239	  async sendSession(
   240	    session: SessionFace,
   241	    text: string,
   242	    attachmentIds: readonly DraftAttachmentId[],
   243	    mode: InputSubmitMode,
   244	    signal?: AbortSignal,
   245	    accept?: () => void,
   246	  ): Promise<SubmitOutcome> {
   247	    const attachments = this.resolveDraftAttachments(attachmentIds)
   248	    if (attachments.length !== attachmentIds.length) {
   249	      throw new Error('conversation.sendSession: one or more draft attachments are no longer available')
   250	    }
   251	    const uploads = this.fileUploads.getSnapshot()
   252	    const uploadFor = (attachment: ComposerAttachment): Extract<DraftFileUpload, { status: 'ready' }> => {
   253	      const upload = uploads[attachment.id]
   254	      if (upload === undefined || upload.status !== 'ready') {
   255	        throw new Error('conversation.sendSession: one or more files have not finished uploading')
   256	      }
   257	      return upload
   258	    }
   259	    // A file draft's upload always stores a file; only image drafts store an image.
   260	    const storedFileOf = (attachment: ComposerFileAttachment): FileAttachmentRef =>
   261	      (uploadFor(attachment) as Extract<DraftFileUpload, { readonly file: FileAttachmentRef }>).file
   262	    // An image draft without an upload, such as a subagent continuation's, sends its bytes inline.
   263	    const imageReceipts = new Map(attachments.flatMap(attachment => attachment.kind === 'image'
   264	      && uploads[attachment.id] !== undefined ? [[attachment.id, uploadFor(attachment).receiptId] as const] : []))
   265	    const pendingAttachments = attachments.map(attachment => attachment.kind === 'image'
   266	      ? {
   267	        type: 'image' as const,
   268	        value: {
   269	          previewUrl: attachment.previewUrl,
   270	          ...(attachment.file.name === '' ? {} : { name: attachment.file.name }),
   271	          ...(attachment.width === undefined ? {} : { width: attachment.width }),
   272	          ...(attachment.height === undefined ? {} : { height: attachment.height }),
   273	        },
   274	      }
   275	      : { type: 'file' as const, value: storedFileOf(attachment) })
   276	    const serializeAttachments = (): Promise<Parameters<SessionFace['prompt']>[0]> => Promise.all(
   277	      attachments.map(async (attachment) => {
   278	        if (attachment.kind === 'file') return { type: 'file' as const, receiptId: uploadFor(attachment).receiptId }
   279	        const receiptId = imageReceipts.get(attachment.id)
   280	        return receiptId === undefined
   281	          ? { type: 'image' as const, ...await this.encodeImage(attachment.file) }
   282	          : { type: 'file' as const, receiptId }
   283	      }),
   284	    )
   285	    // The composer owns the attachments until the Host accepts the prompt.
   286	    const ownership = { accepted: false, retiredUnobserved: false }
   287	    const acceptance = Promise.withResolvers<undefined>()
   288	    const submission = session.beginSubmission({
   289	      mode,
   290	      text,
   291	      attachments: pendingAttachments,
   292	      onAccept: () => {
   293	        ownership.accepted = true
   294	        accept?.()
   295	        acceptance.resolve(undefined)
   296	      },
   297	      onRetire: (settlement) => {
   298	        if (settlement.reason === 'observed') this.settleSubmittedAttachments(session.sessionId, attachments, settlement)
   299	        else if (ownership.accepted) this.releaseDraftAttachments(attachments)
   300	        else ownership.retiredUnobserved = true
   301	      },
   302	    })
   303	    let content: Parameters<SessionFace['prompt']>[0]
   304	    try {
   305	      await nextPaint()
   306	      const uploaded = await serializeAttachments()
   307	      content = [...uploaded, ...(text === '' ? [] : [{ type: 'text' as const, text }])]
   308	    } catch (error) {
   309	      submission.abandon()
   310	      throw error
   311	    }
   312	    // An Inbox row can show the acceptance before the receipt; a receipt that fails afterwards changes
   313	    // nothing here because the Host already holds the message.
   314	    const result = await Promise.race([session.prompt(content, mode, signal, submission.requestId), acceptance.promise])
   315	    if (result !== undefined && !result.ok) return { kind: 'error' }
   316	    ownership.accepted = true
   317	    // An accepted prompt whose echo already retired unobserved, as when its queue entry was removed.
   318	    if (ownership.retiredUnobserved) this.releaseDraftAttachments(attachments)
   319	    return { kind: 'success' }
   320	  }
   321	
   322	  /**
   323	   * Create runtime-only draft attachments. Files whose browser MIME is an
   324	   * accepted image type become image drafts with an object URL preview; every
   325	   * other file becomes a file draft. A file draft's background upload starts
