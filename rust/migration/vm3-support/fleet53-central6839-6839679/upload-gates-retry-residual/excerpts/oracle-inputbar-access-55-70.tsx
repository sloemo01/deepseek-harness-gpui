    55	}: InputBarProps) {
    56	  const input = useInput(s => s)
    57	  const notice = useNotices(s => s)
    58	  const busyEnter = useBusyEnter(s => s)
    59	  const stopKeys = useStopShortcut(keys => keys)
    60	  // A page whose access snapshot excludes prompting, stopping, or uploading to this Session is offered
    61	  // no Send, no Stop, or no file intake rather than a disabled control. `useAccess` is undefined only
    62	  // without a Session, where the bar is an inert placeholder with no keyboard, stop, or file intake.
    63	  const promptDenied = useAccess('session/prompt') === false
    64	  const cancelDenied = useAccess('session/cancel') === false
    65	  const uploadDenied = useAccess('fileUploads/upload') === false
    66	  const stopAction = cancelDenied ? undefined : stop
    67	  void useLexicon // hook seat stays bound by the inject compartment; text-ref decoration rides the shell's editor transforms
    68	  const commandMenuOpen = useMenuLauncher(source => source === 'command')
    69	  const [activity, setActivity] = useState(false)
    70	  useEffect(() => { setActivity(false) }, [sessionId])
