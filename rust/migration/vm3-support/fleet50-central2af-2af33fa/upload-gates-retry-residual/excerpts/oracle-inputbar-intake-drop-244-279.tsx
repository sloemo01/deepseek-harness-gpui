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
