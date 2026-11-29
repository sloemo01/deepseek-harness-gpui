60:   // A page whose access snapshot excludes prompting, stopping, or uploading to this Session is offered
61:   // no Send, no Stop, or no file intake rather than a disabled control. `useAccess` is undefined only
62:   // without a Session, where the bar is an inert placeholder with no keyboard, stop, or file intake.
63:   const promptDenied = useAccess('session/prompt') === false
64:   const cancelDenied = useAccess('session/cancel') === false
65:   const uploadDenied = useAccess('fileUploads/upload') === false
66:   const stopAction = cancelDenied ? undefined : stop
...
247:   const intakeFiles = useCallback((files: readonly File[], directories?: ReadonlySet<File>): void => {
248:     if (uploadDenied || locked || machineBusy || (subagent !== null && !continuable)
249:       || addFiles === undefined || files.length === 0) return
...
277:   const canAcceptDrop = !uploadDenied && (subagent === null || continuable) && !locked && !machineBusy && addFiles !== undefined
278: 
279:   const fileInputRef = useRef<HTMLInputElement | null>(null)
280:   const onPickFiles = (e: ChangeEvent<HTMLInputElement>): void => {
281:     const picked = e.target.files === null ? [] : [...e.target.files]
282:     // Reset so picking the same file again re-fires the change event.
283:     e.target.value = ''
284:     if (picked.length > 0) intakeFiles(picked)
285:   }
286: 
287:   // The keymap handlers read live bar state through this ref so the editor
288:   // registration survives re-renders without re-arming per keystroke.
289:   const gate = useRef({
290:     locked, machineBusy, canSteerQueue, running, steeringAvailable, busyEnter,
291:     intakeFiles, uploadsPending, uploadsHeldText, showToast, canAcceptDrop,
292:   })
293:   gate.current = {
294:     locked, machineBusy, canSteerQueue, running, steeringAvailable, busyEnter,
295:     intakeFiles, uploadsPending, uploadsHeldText, showToast, canAcceptDrop,
296:   }
297: 
298:   useEffect(() => {
299:     if (keyboard === undefined) return
300:     return installDraftFilePicker(keyboard, gate, fileInputRef)
...
522:             <input
523:               ref={fileInputRef}
524:               type="file"
525:               multiple
526:               disabled={!canAcceptDrop || subagent !== null}
527:               hidden
528:               onChange={onPickFiles}
529:             />
...
