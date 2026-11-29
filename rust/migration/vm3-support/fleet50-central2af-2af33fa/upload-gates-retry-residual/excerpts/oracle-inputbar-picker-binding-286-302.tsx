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
