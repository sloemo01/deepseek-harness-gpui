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
   240	
   241	  // Intake pre-check: an addition that would break a projected image limit is
   242	  // refused as a whole batch, announced immediately, and never enters the
   243	  // rail. Only the image subset is limit-checked: generic files carry no
   244	  // client-side size or count limit and upload as soon as they are picked.
   245	  // The host enforces the same image limits at submit for callers that bypass
   246	  // this composer.
   247	  const intakeFiles = useCallback((files: readonly File[], directories?: ReadonlySet<File>): void => {
   248	    if (uploadDenied || locked || machineBusy || (subagent !== null && !continuable)
   249	      || addFiles === undefined || files.length === 0) return
   250	    const rejected = ((): string | null => {
   251	      // Child prompts support images, but not generic file receipts or the
   252	      // Desktop path-reference fallback. Refuse mixed batches before intake.
   253	      if (continuable && files.some(file => directories?.has(file) || !isImageMediaType(file.type))) {
   254	        return t('image.unsupportedType')
   255	      }
   256	      if (imageLimits !== undefined) {
   257	        const mediaTypes = imageLimits.mediaTypes as readonly string[]
   258	        const images = files.filter(file => mediaTypes.includes(file.type))
   259	        const imageAttachments = attachments.filter(attachment => attachment.kind === 'image')
   260	        if (imageAttachments.length + images.length > imageLimits.maxImagesPerMessage) {
   261	          return t('image.tooMany', { count: imageLimits.maxImagesPerMessage })
   262	        }
   263	        if (images.some(file => file.size > imageLimits.maxImageBytes)) {
   264	          return t('image.fileTooLarge', { size: imageSizeText(imageLimits.maxImageBytes) })
   265	        }
   266	        const total = imageAttachments.reduce((sum, attachment) => sum + attachment.file.size, 0)
   267	          + images.reduce((sum, file) => sum + file.size, 0)
   268	        if (total > imageLimits.maxMessageImageBytes) {
   269	          return t('image.totalTooLarge', { size: imageSizeText(imageLimits.maxMessageImageBytes) })
   270	        }
   271	      }
   272	      return addFiles(files, directories)
   273	    })()
   274	    if (rejected !== null) showToast(rejected)
   275	  }, [uploadDenied, locked, machineBusy, subagent, continuable, addFiles, attachments, imageLimits, showToast, t])
   276	
   277	  const canAcceptDrop = !uploadDenied && (subagent === null || continuable) && !locked && !machineBusy && addFiles !== undefined
   278	
   279	  const fileInputRef = useRef<HTMLInputElement | null>(null)
   280	  const onPickFiles = (e: ChangeEvent<HTMLInputElement>): void => {
