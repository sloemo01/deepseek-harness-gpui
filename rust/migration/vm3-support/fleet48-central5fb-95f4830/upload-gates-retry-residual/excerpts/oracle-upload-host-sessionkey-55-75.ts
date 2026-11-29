   55	}
   56	
   57	/** Host service owning upload storage and receipts keyed by each receiving Agent's exact Session. */
   58	export class FileUploads extends TypertRemoteService {
   59	  static inject = ['agents', 'attachments', 'commands', 'connection']
   60	
   61	  private readonly stagedFiles = new WeakMap<Session, Map<FileUploadReceiptId, StagedFileUpload>>()
   62	  // Inside a method called through `ctx.fileUploads`, Cordis returns a new proxy
   63	  // for every function-valued property read from `this`, so `===` against the
   64	  // registered resolver would always be false; a plain object is returned as is.
   65	  private readonly agentResolution: { resolver: AgentResolver | undefined } = { resolver: undefined }
   66	
   67	  /** @param ctx - Host context carrying Agent, attachment, command, and Connection services. */
   68	  constructor(ctx: Context) {
   69	    super(ctx, 'fileUploads')
   70	    // Commands accept staged files only; an image receipt is unknown to them.
   71	    const resolve: CommandFileReceiptResolver = (agent, receiptId) => {
   72	      const staged = this.resolve(agent, receiptId as FileUploadReceiptId)
   73	      return staged?.type === 'file' ? staged.attachment : undefined
   74	    }
   75	    ctx.effect(
