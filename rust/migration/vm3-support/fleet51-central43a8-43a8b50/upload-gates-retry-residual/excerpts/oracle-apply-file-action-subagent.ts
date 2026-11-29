302:   ctx.inject(['commandUi'], (scope) => {
303:     const commands = scope.get('commandUi') as FileCommandRegistry
304:     scope.effect(() => commands.register({
305:       name: 'file',
306:       label: () => t('input.file'),
307:       icon: IconPaperclipOutlineRegular,
308:       available: session => inputHub.canPickFiles(session.sessionId),
309:       ui: { kind: 'action', run: (session) => { inputHub.pickFiles(session.sessionId) } },
310:     }), 'ui-conversation: File action')
...
526:             // The Host stages uploads for ordinary Sessions only; a subagent continuation's images travel inline.
527:             const ordinary = sessions.binding(sessionId)?.session.getSnapshot().subagent === null
528:             const drafts = conversation.createDrafts(sessionId, uploads, ordinary)
...
