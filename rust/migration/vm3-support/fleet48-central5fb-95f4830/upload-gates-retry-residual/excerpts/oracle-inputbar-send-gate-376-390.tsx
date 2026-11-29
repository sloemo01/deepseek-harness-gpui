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
