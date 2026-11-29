   296	    }, 'ui-conversation: fixed stop reference')
   297	  })
   298	
   299	  const inputHub = new InputHub(ctx, t)
   300	  const composerBlocks = new ComposerBlockRegistry()
   301	
   302	  ctx.inject(['commandUi'], (scope) => {
   303	    const commands = scope.get('commandUi') as FileCommandRegistry
   304	    scope.effect(() => commands.register({
   305	      name: 'file',
   306	      label: () => t('input.file'),
   307	      icon: IconPaperclipOutlineRegular,
   308	      available: session => inputHub.canPickFiles(session.sessionId),
   309	      ui: { kind: 'action', run: (session) => { inputHub.pickFiles(session.sessionId) } },
   310	    }), 'ui-conversation: File action')
   311	  })
   312	
   313	  // Conversation assembly and input share the Session binding lifecycle. The
   314	  // source roster is installed before any consuming Slot entry.
   315	  ctx.uiSession.provide({
