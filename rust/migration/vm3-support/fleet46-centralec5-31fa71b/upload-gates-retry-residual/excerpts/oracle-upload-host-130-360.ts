  130	    readonly signal?: AbortSignal
  131	    readonly name?: string
  132	  }): Promise<FileUploadValue> {
  133	    const agent = await this.resolveAgent(request.sessionId)
  134	    const file = await this.store(agent, async () => this.ctx.attachments.saveFileStream({
  135	      data: request.data,
  136	      ...(request.signal === undefined ? {} : { signal: request.signal }),
  137	      ...(request.name === undefined ? {} : { name: request.name }),
  138	    }))
  139	    return { receiptId: this.stage(agent, { type: 'file', attachment: file }), file }
  140	  }
  141	
  142	  /**
  143	   * Persist one prompt image for a Session: read at most the smaller of the
  144	   * deployment's per-image and per-message byte limits, then validate,
  145	   * normalize, and store the image the way prompt admission does, so a later
  146	   * prompt cites it by receipt.
  147	   * Cancellation before storage begins stores nothing; a cancelled upload
  148	   * never receives a receipt, although an image whose storage already began
  149	   * stays in the content-addressed store.
  150	   * @param request - Session identity, ordered bytes, the declared media type that this deployment
  151	   * must accept, cancellation, and optional display name.
  152	   * @returns the staged receipt and durable normalized image reference.
  153	   */
  154	  async uploadImageStream(request: {
  155	    readonly sessionId: SessionId
  156	    readonly data: AsyncIterable<Uint8Array>
  157	    readonly mediaType: string
  158	    readonly signal?: AbortSignal
  159	    readonly name?: string
  160	  }): Promise<ImageUploadValue> {
  161	    const agent = await this.resolveAgent(request.sessionId)
  162	    const limits = this.ctx.attachments.imageLimits
  163	    const mediaType = limits.mediaTypes.find(type => type === request.mediaType)
  164	    if (mediaType === undefined) {
  165	      throw new RemoteError(
  166	        'session/attachment-invalid' as never,
  167	        `Image type ${request.mediaType} is not accepted by this deployment.`,
  168	        { reason: 'UNSUPPORTED_IMAGE_TYPE' } as never,
  169	      )
  170	    }
  171	    const staged = await this.store(agent, async () => {
  172	      // One image must also fit a whole message; stop at the smaller bound, as read-image does.
  173	      const data = await readAtMost(request.data, Math.min(limits.maxImageBytes, limits.maxMessageImageBytes), request.signal)
  174	      // readAtMost checks cancellation per chunk; an abort after the last chunk still stops here.
  175	      request.signal?.throwIfAborted()
  176	      const refs = await this.ctx.attachments.saveImages([{
  177	        data,
  178	        mediaType,
  179	        ...(request.name === undefined ? {} : { name: request.name }),
  180	      }])
  181	      request.signal?.throwIfAborted()
  182	      // saveImages returns one reference per input, in input order.
  183	      return { type: 'image' as const, attachment: refs[0] as ImageAttachmentRef, encodedBytes: data.byteLength }
  184	    })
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
  231	  retirePrompt(agent: Agent, requestId: string): void {
  232	    this.retire(agent.session, requestId)
  233	  }
  234	
  235	  /** Store one upload for an ordinary Agent; storage failures become Remote failures. */
  236	  private async store<T>(agent: Agent, save: () => Promise<T>): Promise<T> {
  237	    this.assertOrdinaryAgent(agent)
  238	    try {
  239	      return await save()
  240	    } catch (error) {
  241	      if (remoteErrorOf(error) !== undefined) throw error
  242	      if (this.ctx.attachments.isAttachmentError(error)) {
  243	        throw new RemoteError('session/attachment-invalid' as never, error.message, { reason: error.code } as never)
  244	      }
  245	      throw new RemoteError(
  246	        'gateway/internal',
  247	        `failed to store file upload: ${String(error)}`,
  248	        {},
  249	        { cause: error },
  250	      )
  251	    }
  252	  }
  253	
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
  292	
  293	  private observeSessionEvent(session: Session, event: SessionEvent): void {
  294	    if (event.type !== 'user/message' || event.data.source.kind !== 'user'
  295	      || !('rpcId' in event.data.source)) return
  296	    if (typeof event.data.source.rpcId === 'string') this.retire(session, event.data.source.rpcId)
  297	  }
  298	
  299	  private retire(session: Session, requestId: string): void {
  300	    const staged = this.stagedFiles.get(session)
  301	    if (staged === undefined) return
  302	    for (const [receiptId, upload] of staged) {
  303	      if (upload.requestId === requestId) staged.delete(receiptId)
  304	    }
  305	    if (staged.size === 0) this.stagedFiles.delete(session)
  306	  }
  307	}
  308	
  309	/** Collect one body of at most `limit` bytes, refusing it as soon as it passes the limit. */
  310	async function readAtMost(data: AsyncIterable<Uint8Array>, limit: number, signal?: AbortSignal): Promise<Uint8Array> {
  311	  const chunks: Uint8Array[] = []
  312	  let length = 0
  313	  for await (const chunk of data) {
  314	    signal?.throwIfAborted()
  315	    length += chunk.byteLength
  316	    if (length > limit) {
  317	      throw new RemoteError(
  318	        'session/attachment-invalid' as never,
  319	        'Image exceeds the configured byte limit.',
  320	        { reason: 'IMAGE_TOO_LARGE' } as never,
  321	      )
  322	    }
  323	    chunks.push(chunk)
  324	  }
  325	  const bytes = new Uint8Array(length)
  326	  let offset = 0
  327	  for (const chunk of chunks) {
  328	    bytes.set(chunk, offset)
  329	    offset += chunk.byteLength
  330	  }
  331	  return bytes
  332	}
  333	
  334	function fileNotStaged(): RemoteError {
  335	  return new RemoteError(
  336	    'session/attachment-invalid' as never,
  337	    'File was not uploaded for this session.',
  338	    { reason: 'FILE_NOT_STAGED' } as never,
  339	  )
  340	}
  341	
  342	export default FileUploads
