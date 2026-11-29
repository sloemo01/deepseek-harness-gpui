    23	export async function handleFileUploadHttp(service: FileUploads, request: Request): Promise<Response> {
    24	  if (request.method !== 'POST') {
    25	    return new Response(null, { status: 405, headers: { allow: 'POST' } })
    26	  }
    27	  const mediaType = request.headers.get('content-type')?.split(';', 1)[0]?.trim().toLowerCase()
    28	  if (mediaType !== 'application/octet-stream') {
    29	    return new Response('content type must be application/octet-stream', { status: 415 })
    30	  }
    31	  const url = new URL(request.url)
    32	  const sessionId = url.searchParams.get('sessionId')
    33	  if (sessionId === null || sessionId === '') {
    34	    return new Response('sessionId is required', { status: 400 })
    35	  }
    36	  const name = url.searchParams.get('name') ?? undefined
    37	  const imageMediaType = url.searchParams.get('mediaType') ?? undefined
    38	  const upload = {
    39	    sessionId: brandString<SessionId>(sessionId),
    40	    data: requestBodyChunks(request.body),
    41	    signal: request.signal,
    42	    ...(name === undefined ? {} : { name }),
    43	  }
    44	  let result: FileUploadHttpResult
    45	  try {
    46	    result = {
    47	      ok: true,
    48	      value: imageMediaType === undefined
    49	        ? await service.uploadStream(upload)
    50	        : await service.uploadImageStream({ ...upload, mediaType: imageMediaType }),
    51	    }
    52	  } catch (error) {
    53	    const failure = remoteErrorOf(error)
    54	    result = {
    55	      ok: false,
    56	      error: failure !== undefined
    57	        ? { code: failure.code, message: failure.message, details: failure.details }
    58	        : {
    59	          code: 'gateway/internal',
    60	          message: error instanceof Error ? error.message : String(error),
    61	          details: {},
    62	        },
    63	    }
    64	  }
    65	  return new Response(JSON.stringify(result), {
    66	    status: 200,
    67	    headers: {
    68	      'content-type': 'application/json; charset=utf-8',
    69	      'cache-control': 'no-store',
    70	    },
    71	  })
    72	}
