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
   281	    const picked = e.target.files === null ? [] : [...e.target.files]
   282	    // Reset so picking the same file again re-fires the change event.
   283	    e.target.value = ''
   284	    if (picked.length > 0) intakeFiles(picked)
   285	  }
   286	
   287	  // The keymap handlers read live bar state through this ref so the editor
   288	  // registration survives re-renders without re-arming per keystroke.
   289	  const gate = useRef({
   290	    locked, machineBusy, canSteerQueue, running, steeringAvailable, busyEnter,
   291	    intakeFiles, uploadsPending, uploadsHeldText, showToast, canAcceptDrop,
   292	  })
   293	  gate.current = {
   294	    locked, machineBusy, canSteerQueue, running, steeringAvailable, busyEnter,
   295	    intakeFiles, uploadsPending, uploadsHeldText, showToast, canAcceptDrop,
   296	  }
   297	
   298	  useEffect(() => {
   299	    if (keyboard === undefined) return
   300	    return installDraftFilePicker(keyboard, gate, fileInputRef)
   301	  }, [keyboard])
   302	
   303	  useEffect(() => {
   304	    if (editor === null || keyboard === undefined) return
   305	    return installDraftKeymap(editor, keyboard, gate)
