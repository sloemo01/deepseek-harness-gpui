194:     ctx.effect(() => async () => {
195:       const operations = [...this.fileUploadOperations.values()]
196:       for (const operation of operations) operation.controller.abort()
197:       await Promise.allSettled([...this.pendingFileUploads])
198:       this.fileUploadOperations.clear()
199:       this.fileUploadQueue.length = 0
200:       for (const attachment of this.draftAttachments.values()) {
201:         if (attachment.kind === 'image') revokePreview(attachment.previewUrl)
202:       }
203:       this.draftAttachments.clear()
204:       this.fileUploads.set({})
205:     }, 'conversation draft attachments')
...
247:     const attachments = this.resolveDraftAttachments(attachmentIds)
248:     if (attachments.length !== attachmentIds.length) {
249:       throw new Error('conversation.sendSession: one or more draft attachments are no longer available')
250:     }
251:     const uploads = this.fileUploads.getSnapshot()
252:     const uploadFor = (attachment: ComposerAttachment): Extract<DraftFileUpload, { status: 'ready' }> => {
253:       const upload = uploads[attachment.id]
254:       if (upload === undefined || upload.status !== 'ready') {
255:         throw new Error('conversation.sendSession: one or more files have not finished uploading')
256:       }
257:       return upload
258:     }
259:     // A file draft's upload always stores a file; only image drafts store an image.
260:     const storedFileOf = (attachment: ComposerFileAttachment): FileAttachmentRef =>
261:       (uploadFor(attachment) as Extract<DraftFileUpload, { readonly file: FileAttachmentRef }>).file
262:     // An image draft without an upload, such as a subagent continuation's, sends its bytes inline.
263:     const imageReceipts = new Map(attachments.flatMap(attachment => attachment.kind === 'image'
264:       && uploads[attachment.id] !== undefined ? [[attachment.id, uploadFor(attachment).receiptId] as const] : []))
265:     const pendingAttachments = attachments.map(attachment => attachment.kind === 'image'
266:       ? {
267:         type: 'image' as const,
268:         value: {
269:           previewUrl: attachment.previewUrl,
270:           ...(attachment.file.name === '' ? {} : { name: attachment.file.name }),
271:           ...(attachment.width === undefined ? {} : { width: attachment.width }),
272:           ...(attachment.height === undefined ? {} : { height: attachment.height }),
273:         },
274:       }
275:       : { type: 'file' as const, value: storedFileOf(attachment) })
276:     const serializeAttachments = (): Promise<Parameters<SessionFace['prompt']>[0]> => Promise.all(
277:       attachments.map(async (attachment) => {
278:         if (attachment.kind === 'file') return { type: 'file' as const, receiptId: uploadFor(attachment).receiptId }
279:         const receiptId = imageReceipts.get(attachment.id)
280:         return receiptId === undefined
281:           ? { type: 'image' as const, ...await this.encodeImage(attachment.file) }
282:           : { type: 'file' as const, receiptId }
283:       }),
284:     )
285:     // The composer owns the attachments until the Host accepts the prompt.
286:     const ownership = { accepted: false, retiredUnobserved: false }
287:     const acceptance = Promise.withResolvers<undefined>()
288:     const submission = session.beginSubmission({
289:       mode,
290:       text,
291:       attachments: pendingAttachments,
292:       onAccept: () => {
293:         ownership.accepted = true
294:         accept?.()
295:         acceptance.resolve(undefined)
296:       },
297:       onRetire: (settlement) => {
298:         if (settlement.reason === 'observed') this.settleSubmittedAttachments(session.sessionId, attachments, settlement)
299:         else if (ownership.accepted) this.releaseDraftAttachments(attachments)
300:         else ownership.retiredUnobserved = true
301:       },
302:     })
303:     let content: Parameters<SessionFace['prompt']>[0]
304:     try {
305:       await nextPaint()
306:       const uploaded = await serializeAttachments()
307:       content = [...uploaded, ...(text === '' ? [] : [{ type: 'text' as const, text }])]
308:     } catch (error) {
309:       submission.abandon()
310:       throw error
311:     }
312:     // An Inbox row can show the acceptance before the receipt; a receipt that fails afterwards changes
313:     // nothing here because the Host already holds the message.
314:     const result = await Promise.race([session.prompt(content, mode, signal, submission.requestId), acceptance.promise])
315:     if (result !== undefined && !result.ok) return { kind: 'error' }
316:     ownership.accepted = true
317:     // An accepted prompt whose echo already retired unobserved, as when its queue entry was removed.
318:     if (ownership.retiredUnobserved) this.releaseDraftAttachments(attachments)
319:     return { kind: 'success' }
...
382:   private beginFileUpload(sessionId: SessionId, attachment: ComposerAttachment): void {
383:     this.fileUploadOperations.get(attachment.id)?.controller.abort()
384:     const controller = new AbortController()
385:     this.fileUploads.update((draft) => {
386:       draft[attachment.id] = { status: 'uploading', loaded: 0 }
387:     })
388:     let settle!: () => void
389:     const done = new Promise<void>((resolve) => { settle = resolve })
390:     this.fileUploadOperations.set(attachment.id, { controller, done })
391:     this.pendingFileUploads.add(done)
392:     void done.then(() => { this.pendingFileUploads.delete(done) })
393:     const name = attachment.file.name === '' ? undefined : attachment.file.name
394:     const onProgress = (progress: { readonly loaded: number; readonly total?: number }): void => {
395:       if (this.fileUploadOperations.get(attachment.id)?.controller !== controller) return
396:       this.fileUploads.update((draft) => {
397:         if (!(attachment.id in draft)) return
398:         draft[attachment.id] = {
399:           status: 'uploading',
400:           loaded: progress.loaded,
401:           ...(progress.total === undefined ? {} : { total: progress.total }),
402:         }
403:       })
404:     }
405:     const run = async (): Promise<void> => {
...
