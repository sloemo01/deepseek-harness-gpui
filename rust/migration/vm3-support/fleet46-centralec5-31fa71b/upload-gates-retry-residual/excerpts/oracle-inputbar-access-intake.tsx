   51	  useAccess,
   52	  useProjection, sessionId, variant, occurrence, disabled: inert = false, blocked,
   53	  workspacePickerOpen = false, onRequestWorkspace,
   54	  placeholder, accessory,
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
   71	  const promptError = useSession(s => s.promptError) ?? null
   72	  const running = useSession(s => s.running) ?? false
   73	  const retryableFailure = useProjection('conversationContinuation') ?? undefined
   74	  const pendingHumanInput = useProjection('inbox', inbox =>
   75	    inbox?.['next-step'].some(message =>
   76	      typeof message === 'object' && message !== null && 'source' in message
   77	      && typeof message.source === 'object' && message.source !== null && 'kind' in message.source
   78	      && message.source.kind === 'user') ?? false)
   79	  const historyOpen = useSession(s => s.openState === 'open') ?? false
   80	  const submissionPending = useSession(s => s.pendingSubmissions.length > 0) ?? false
   81	  const subagent = useSession(s => s.subagent) ?? null
   82	  const removed = useSession(s => s.removed) ?? false
   83	  // Plan mode swaps the composer placeholder (the projection is the folded
   84	  // host value; owner-prop placeholders — hero, session-unavailable — win).
   85	  const planActive = useProjection('plan', plan => plan !== undefined && (plan.pending ? !plan.active : plan.active))
   86	  // Absent (undefined: no frame yet) and cleared (null) both mean no goal.
   87	  const hasGoal = useProjection('goal', goal => goal != null)
   88	  // Session-maybe: the machine faces are absent together while no session is
   89	  // current; the bar renders the same DOM inert instead of a parallel tree.
   90	  const live = input !== undefined && keyboard !== undefined && inputActions !== undefined

  145	  const rowRef = useRef<HTMLDivElement | null>(null)
  146	  useLayoutEffect(() => {
  147	    const row = rowRef.current
  148	    if (row === null) return
  149	    return observeControlRow(row)
  150	  }, [])
  151	  const cardRef = useRef<HTMLDivElement | null>(null)
  152	  const scrollRef = useRef<HTMLDivElement | null>(null)
  153	
  154	  const continuable = subagent?.address.mode === 'continuable'
  155	  const disabled = removed || inert || !live || blocked !== undefined
  156	  const locked = disabled
  157	  // The model seat is the ONE control a block leaves live: every block this
  158	  // contract has is cleared by choosing a model, so locking it too would leave
  159	  // the composer asking for the only thing it prevents. The other reasons to
  160	  // be disabled do lock it — there is no session to choose a model for.
  161	  const modelSeatLocked = removed || inert || !live
  162	  const machineBusy = input?.phase === 'adjudicating' || input?.phase === 'submitting' || input?.phase === 'sending'
  163	  // The message waits for the Host to accept it; Send shows progress instead of the arrow.
  164	  const sending = input?.phase === 'sending'
  165	  // The no-workspace surface remains the resident DOM node but acts as the
  166	  // existing picker trigger. Message controls stay locked until a Session
  167	  // exists; the trigger itself is read-only rather than disabled so pointer
  168	  // and keyboard users can reach the recovery action.
  169	  const workspaceTrigger = inert && !removed && onRequestWorkspace !== undefined
  170	  const editorDisabled = removed || (locked && !workspaceTrigger)
  171	  const editable = live && !locked && !machineBusy
  172	  const steeringAvailable = subagent === null || subagent.address.mode === 'continuable'
  173	  const canSteerQueue = !locked && !machineBusy && !commandMenuOpen && empty && running && steeringAvailable
  174	    && input.queue.length > 0
  175	
  176	  useEffect(() => {
  177	    if (input === undefined || inputActions === undefined) return
  178	    if (attachments.length !== input.attachmentIds.length) {
  179	      inputActions.pruneAttachments(attachments.map(attachment => attachment.id))
  180	    }
  181	  }, [attachments, input?.attachmentIds, inputActions])
  182	
  183	  // Scroll the draft scrollport the minimum that brings the selection focus
  184	  // into view — the browser's own behavior for typing, performed for the
  185	  // paths where it does not act (programmatic focus with preventScroll, and
  186	  // session switches that land the caret off screen). The live DOM selection
  187	  // is the ruler; no mirror layer exists to consult.
  188	  const revealSelection = (): void => {
  189	    revealDraftSelection(scrollRef)
  190	  }
  191	
  192	  // Automatic desktop focus restores and reveals the draft selection without
  193	  // scrolling the conversation.
  194	  useEffect(() => {
  195	    if (locked || editor === null) return
  196	    if (isMobileDevice()) return
  197	    focusDraftEditor(editor, revealSelection)
  198	  }, [locked, sessionId, editor])
  199	
  200	  // A read-only phase can move focus to the body. Restore the composer's
  201	  // keyboard position without reopening the mobile keyboard or taking focus
  202	  // from a control the user selected meanwhile.
  203	  const busyPhaseSeen = useRef(false)
  204	  useEffect(() => {
  205	    if (machineBusy) {
  206	      busyPhaseSeen.current = true
  207	      return
  208	    }
  209	    if (!busyPhaseSeen.current) return
  210	    busyPhaseSeen.current = false
  211	    if (locked || editor === null) return
  212	    if (document.activeElement !== null && document.activeElement !== document.body) return
  213	    if (isMobileDevice()) {
  214	      if (cardRef.current !== null) focusWithoutRing(cardRef.current, { preventScroll: true })
  215	    } else {
  216	      focusDraftEditor(editor, revealSelection)
  217	    }
  218	  }, [machineBusy])
  219	
  220	  // A persisted draft arrives AFTER the unlock effect: DefaultConversationViews
  221	  // adopts it in its own mount effect, and a parent's mount effect runs after
  222	  // its children's. Reveal when the draft becomes non-empty so a restored long
  223	  // draft does not stay at its head with the caret at its end. This effect does
  224	  // not focus: send-clear, failed-send restore, and first-character transitions
  225	  // must not steal focus from another control the user moved to.
  226	  useEffect(() => {
  227	    if (locked || draft === '') return
  228	    revealSelection()
  229	  }, [draft !== ''])
  230	
  231	  // Wheel chaining on the draft scrollport, one lifetime (it is never
  232	  // unmounted — the inert state renders the same element disabled). While the
  233	  // capped box can still move in this direction, keep the native scroll; only
  234	  // at its own edge forward the delta to the active conversation scrollport, so
  235	  // a short draft never traps the gesture and a long draft stays scrollable.
  236	  // Hero mounts have no host and keep native wheel scrolling.
  237	  useEffect(() => {
  238	    return installDraftWheel(scrollRef)
  239	  }, [])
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

  365	
  366	  // An ordinary running session keeps Stop while the composer is empty or
  367	  // owner-blocked; an actionable draft gets the busy Send action, delivered
  368	  // through the same mode plain Enter resolves to. The label names that mode
  369	  // only when the click would deliver a plain message right now — an enabled
  370	  // button (no pending upload) over a non-empty draft that is neither a
  371	  // claimed command nor a `/` line headed for adjudication — so it never
  372	  // describes a delivery the click cannot or does not perform; every other
  373	  // state keeps plain Send. A continuable child keeps Send primary and
  374	  // exposes Stop independently, and so does a running session while a
  375	  // message waits for the Host.
  376	  const primaryStops = running && subagent === null && !sending && (empty || blocked !== undefined)
  377	  const primaryRetries = !running && subagent === null && empty && retryableFailure !== undefined
  378	    && !pendingHumanInput && historyOpen && !submissionPending && !disabled && input.queue.length === 0
  379	    && input.phase === 'plain' && retry !== undefined
  380	  // Disabled native buttons may omit mouseleave; their tooltip must close from state.
  381	  const primaryDisabled = primaryStops ? stopAction === undefined
  382	    : (!primaryRetries && empty) || disabled || machineBusy || uploadsPending
  383	  const interruptible = running && (continuable || (sending && subagent === null))
  384	  const primarySubmitMode = resolveSubmitMode(busyEnter, running, 'enter', steeringAvailable)
  385	  const plainMessageDraft = !empty && input?.phase === 'plain' && !draft.trimStart().startsWith('/')
  386	  const primaryLabel = primaryStops
  387	    ? t('input.stop')
  388	    : sending
  389	      ? t('input.sending')
  390	      : primaryRetries
  391	        ? t('input.continue')
  392	        : running && steeringAvailable && !disabled && !uploadsPending && plainMessageDraft
  393	          ? t(primarySubmitMode === 'steer' ? 'input.send.steer' : 'input.send.queue')
  394	          : t('input.send')
  395	  const onPrimary = (): void => {
  396	    if (primaryStops) {
  397	      stopAction?.()
  398	      return
  399	    }
  400	    if (primaryRetries) {
  401	      retry(retryableFailure)
  402	      return
  403	    }
  404	    if (keyboard === undefined) return // absent machine: the button is disabled
  405	    /* v8 ignore next -- defensive: the primary button is disabled for empty, disabled, and pending-upload states. */
  406	    if (!empty && !disabled && !machineBusy && !uploadsPending) keyboard.submit(primarySubmitMode, 'click')
  407	  }
  408	
  409	  // Claim ghost hint: rendered by CSS as generated content after the last
  410	  // paragraph while the claim's args are blank (a hint implies a single-line
  411	  // token draft). The translated per-command hint wins over the claim's own.
  412	  const claimActive = (input?.phase === 'claimed' || input?.phase === 'submitting')
  413	    && input.claim !== undefined && draft.startsWith(input.claim.token)
  414	  const rawHint = claimActive && input.claim.hint !== undefined
