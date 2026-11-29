    97	  const empty = draft.trim() === '' && attachments.length === 0
    98	  const uploads = useFileUploads(snapshot => snapshot)
    99	  // Send waits for every picked file and every uploading image: uploading and
   100	  // failed drafts both hold the gate (a failed upload is retried or removed,
   101	  // never silently dropped). An image draft without an upload sends inline.
   102	  const uploadsPending = attachments.some(attachment => attachment.kind === 'file'
   103	    ? uploads[attachment.id]?.status !== 'ready'
   104	    : uploads[attachment.id] !== undefined && uploads[attachment.id]?.status !== 'ready')
   105	  // Transient error banner (machine notices, image-intake rejections, and
