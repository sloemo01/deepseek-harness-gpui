    60	  // A page whose access snapshot excludes prompting, stopping, or uploading to this Session is offered
    61	  // no Send, no Stop, or no file intake rather than a disabled control. `useAccess` is undefined only
    62	  // without a Session, where the bar is an inert placeholder with no keyboard, stop, or file intake.
    63	  const promptDenied = useAccess('session/prompt') === false
    64	  const cancelDenied = useAccess('session/cancel') === false
    65	  const uploadDenied = useAccess('fileUploads/upload') === false
    66	  const stopAction = cancelDenied ? undefined : stop
