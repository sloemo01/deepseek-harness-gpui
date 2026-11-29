   365	        composerBlock: sessionId === undefined ? ABSENT_BLOCK : composerBlocks.storeFor(sessionId),
   366	      },
   367	      moveDraft: (nextId) => {
   368	        if (sessionId !== undefined && nextId !== sessionId) {
   369	          const from = inputHub.shell(sessionId)
   370	          // A draft with a submission in flight stays with the Session that is admitting it.
   371	          if (from.snapshot.phase !== 'plain' && from.snapshot.phase !== 'claimed') return
   372	          const draft = from.draftSnapshot
   373	          const attachmentIds = from.snapshot.attachmentIds
   374	          const next = inputHub.shell(nextId)
   375	          if (attachmentIds.length === 0 || next.addAttachments(attachmentIds)) {
   376	            const binding = sessions.binding(nextId)
   377	            if (binding === undefined) {
   378	              throw new Error(`ui-conversation: session "${nextId}" resolved no binding`)
   379	            }
   380	            // The same rule as intake: only an ordinary Session stages image uploads.
   381	            const ordinary = binding.session.getSnapshot().subagent === null
   382	            concreteConversation(ctx).rebindDraftFiles(nextId, attachmentIds, ordinary)
   383	            if (draft.text !== '') {
   384	              next.setDraft(draft)
   385	              from.setDraft('')
   386	            }
   387	            if (attachmentIds.length > 0) {
   388	              for (const id of attachmentIds) from.removeAttachment(id)
   389	            }
   390	          }
   391	        }
   392	      },
