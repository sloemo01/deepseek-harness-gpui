   20	 * @param request - authenticated HTTP request from Connection.
   21	 * @returns JSON result using HTTP status 200 after request validation.
   22	 */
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
