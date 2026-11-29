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
