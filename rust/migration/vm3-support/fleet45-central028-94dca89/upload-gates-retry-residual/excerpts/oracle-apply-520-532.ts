   520	            references.push({
   521	              source: 'reference', ref: mention, label: directory ? `${label}/` : label,
   522	              appearance: directory ? 'folder' : 'file', clipboardText: mention,
   523	            })
   524	          }
   525	          try {
   526	            // The Host stages uploads for ordinary Sessions only; a subagent continuation's images travel inline.
   527	            const ordinary = sessions.binding(sessionId)?.session.getSnapshot().subagent === null
   528	            const drafts = conversation.createDrafts(sessionId, uploads, ordinary)
   529	            if (!shell.addFiles(references, drafts.map(draft => draft.id))) {
   530	              conversation.releaseDraftAttachments(drafts)
   531	              return t('attachment.dropBlocked')
   532	            }
