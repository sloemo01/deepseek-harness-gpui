     1	import { useCallback, useEffect, useRef, useState } from 'react'
     2	import clsx from 'clsx'
     3	import type { WorkspaceId } from '@deepseek-ai/dsh-workspace/types'
     4	import { workspaceDisplayTitle } from '@deepseek-ai/dsh-api-workspace-controller/default-workspace'
     5	import type { ConversationContentProps, ConversationViewsProps, InputZone } from '../contract/slots.ts'
     6	import { HeroShell, WorkspaceChip, workspaceLabel } from './EmptyHero.tsx'
     7	import css from './ConversationRoot.module.css'
     8	
     9	function ConversationSessionView({ renderSlot }: ConversationViewsProps) {
    10	  return renderSlot('conversation.session', {})
    11	}
    12	
    13	function NoConversationWidthControls() {
    14	  return null
    15	}
    16	
    17	/**
    18	 * Render the shared Conversation body and its occurrence-selected local Components.
    19	 * @param props - Factory input, standard Session sources, and Conversation seats.
    20	 * @returns the Conversation view, Composer, and optional width controls.
    21	 */
    22	export function ConversationContent(props: ConversationContentProps) {
    23	  const {
    24	    sessionId, phase, hero, useSession, useSessions, useSessionStatus,
    25	    useWorkspaces, useInput, useComposerBlock, renderSlot, renderSlotChain,
    26	    moveDraft, t, useFactorySlot,
    27	  } = props
    28	  const session = useSession(snapshot => snapshot)
    29	  const Views = useFactorySlot('views', ConversationSessionView)
    30	  const WidthControls = useFactorySlot('widthControls', NoConversationWidthControls)
    31	  const [body, setBody] = useState<HTMLDivElement | null>(null)
    32	  const pendingInteraction = useSessionStatus(snapshot =>
    33	    sessionId === undefined ? undefined : snapshot.get(sessionId)?.pendingInteraction)
    34	  const inputState = useInput(s => s)
    35	  const cwd = useSessions(s => sessionId === undefined ? undefined : s.byId[sessionId]?.cwd)
    36	  const workspaces = useWorkspaces(s => s)
    37	  // A plugin this package cannot import (ui-model-selection) says this session cannot
    38	  // send; its reason is already localized by whoever raised it.
    39	  const composerBlock = useComposerBlock(block => block)
    40	
    41	  const [pickerOpen, setPickerOpen] = useState(false)
    42	  const [pendingWorkspaceId, setPendingWorkspaceId] = useState<WorkspaceId | undefined>()
    43	  const pickerAnchor = useRef<HTMLButtonElement>(null)
    44	
    45	  // Publishes the two live measurements floating View chrome reads off the
    46	  // scroll body: the seat's height as --dsh-composer-height, so controls clear
    47	  // the composer as it grows, and the scrollport's own height as
    48	  // --dsh-conversation-viewport-height, so a control can sit in the band the
    49	  // seat leaves visible. The scrollport's width goes on the body as
    50	  // --dsh-conversation-viewport-width, where the end reserve's lengths derive
    51	  // from it for the scrollport and the width handles alike; the width counts
    52	  // the scrollport's padding, so the inset it sizes does not change it.
    53	  // Callback ref, not an effect; stable identity prevents observer churn
    54	  // while the first blank session fills the resident body outlet.
    55	  const seatObserver = useRef<ResizeObserver | null>(null)
    56	  const seatResizeRef = useCallback((seat: HTMLDivElement | null): void => {
    57	    seatObserver.current?.disconnect()
    58	    seatObserver.current = null
    59	    const scroller = seat?.parentElement ?? null
    60	    if (seat === null || scroller === null) return
    61	    const content = scroller.closest<HTMLElement>('[data-conversation-content]')
    62	    /* v8 ignore next -- the scroll body renders only inside the Conversation body. */
    63	    if (content === null) return
    64	    let width: number | undefined
    65	    seatObserver.current = new ResizeObserver(() => {
    66	      scroller.style.setProperty('--dsh-composer-height', `${seat.offsetHeight}px`)
    67	      scroller.style.setProperty(
    68	        '--dsh-conversation-viewport-height',
    69	        `${scroller.clientHeight}px`,
    70	      )
    71	      // The body is an ancestor of the whole transcript: write its property only when the width changes,
    72	      // not on every report of the composer's height.
    73	      if (scroller.clientWidth === width) return
    74	      width = scroller.clientWidth
    75	      content.style.setProperty('--dsh-conversation-viewport-width', `${width}px`)
    76	    })
    77	    seatObserver.current.observe(seat)
    78	    // The scrollport's border box: its end inset changes only the content box, and no published length depends on that.
    79	    seatObserver.current.observe(scroller, { box: 'border-box' })
    80	  }, [])
    81	
    82	  const sessionWorkspace = sessionId === undefined
    83	    ? undefined
    84	    : workspaces.items.find(workspace => workspace.sessionIds.includes(sessionId))
    85	  const pendingWorkspace = workspaces.items.find(
    86	    workspace => workspace.workspaceId === pendingWorkspaceId,
    87	  )
    88	
    89	  // Clear the pending pick once the session lands in it, or when the picked
    90	  // workspace disappears from a ready list (deleted from the sidebar).
    91	  useEffect(() => {
    92	    if (pendingWorkspaceId === undefined) return
    93	    if (sessionWorkspace?.workspaceId === pendingWorkspaceId
    94	      || (workspaces.phase === 'ready' && pendingWorkspace === undefined)) {
    95	      setPendingWorkspaceId(undefined)
    96	    }
    97	  }, [pendingWorkspaceId, sessionWorkspace?.workspaceId, workspaces.phase, pendingWorkspace])
    98	
    99	  const zone: InputZone | undefined =
   100	    session === undefined || inputState === undefined ? undefined : { session, input: inputState }
   101	
   102	  // The chip is a selector; label resolution walks the flow top-down:
   103	  //   1. a just-picked workspace (pending) → its title;
   104	  //   2. cold start, no session yet → placeholder ("Choose workspace");
   105	  //   3. the blank session's workspace is in the list → its title;
   106	  //   4. list still loading → cwd folder name bridges so the title does not
   107	  //      flash on refresh (empty cwd → placeholder);
   108	  //   5. list ready but no owning workspace (deleted from the sidebar) →
   109	  //      placeholder, never the deleted folder's name via cwd.
   110	  // A title still automatic reads in the reader's language, matching the
   111	  // sidebar row the same Workspace has there.
   112	  const storedChipTitle = pendingWorkspace?.title
   113	    ?? (sessionId === undefined
   114	      ? undefined
   115	      : sessionWorkspace?.title
   116	        ?? (workspaces.phase === 'ready' || cwd === undefined || cwd === ''
   117	          ? undefined
   118	          : workspaceLabel(cwd)))
   119	  const chipTitle = storedChipTitle === undefined
   120	    ? undefined
   121	    : workspaceDisplayTitle(storedChipTitle, t('workspace.defaultName'))
   122	
   123	  const heroWorkspaceRow = (
   124	    <div className={css.heroWorkspaceRow}>
   125	      <WorkspaceChip
   126	        buttonRef={pickerAnchor}
   127	        label={chipTitle}
   128	        menuOpen={pickerOpen}
   129	        onClick={() => { setPickerOpen(open => !open) }}
   130	        t={t}
   131	      />
   132	      {renderSlot('conversation.hero.workspace', {
   133	        open: pickerOpen,
   134	        anchorRef: pickerAnchor,
   135	        selectedId: pendingWorkspaceId ?? sessionWorkspace?.workspaceId,
   136	        onPick: (workspaceId) => {
   137	          setPickerOpen(false)
   138	          setPendingWorkspaceId(workspaceId)
   139	          void props.onWorkspaceSelected(workspaceId, moveDraft).catch(() => {
   140	            setPendingWorkspaceId(current => current === workspaceId ? undefined : current)
   141	          })
   142	        },
   143	        onClose: () => { setPickerOpen(false) },
   144	      })}
   145	      {renderSlot('conversation.hero.agentPreset', {})}
   146	      {sessionId === undefined ? null : <div className={css.heroOptions}>{renderSlot('conversation.hero.options', {})}</div>}
   147	    </div>
   148	  )
   149	
   150	  // The placeholder chip ("Choose workspace") and the Workspace-trigger input travel
   151	  // together: no workspace picked yet (cold start, no session at all), or a
   152	  // blank session whose workspace vanished (deleted from the sidebar). The
   153	  // bar is ONE session-maybe slot rendered unconditionally — inert is a prop,
   154	  // not a different tree, so the textarea DOM survives the transition.
   155	  const inert = sessionId === undefined || (hero && chipTitle === undefined)
   156	  // A raised block is the same inert posture with the blocker's own reason:
   157	  // one disabled textarea, never a second tree. The no-workspace state wins
   158	  // when both hold — picking a workspace is the earlier prerequisite.
   159	  const blocked = !inert && composerBlock !== undefined
   160	  const inputBar = renderSlot('conversation.composer.bar', {
   161	    variant: hero ? 'hero' : 'composer',
   162	    occurrence: props.variant,
   163	    ...(inert
   164	      ? {
   165	        disabled: true,
   166	        placeholder: t('placeholder.workspace'),
   167	        workspacePickerOpen: pickerOpen,
   168	        onRequestWorkspace: () => { setPickerOpen(true) },
   169	      }
   170	      : blocked
   171	        // `blocked`, not `disabled`: the bar refuses input either way, but a
   172	        // block keeps the model seat live because choosing a model is how the
   173	        // user clears it.
   174	        ? { blocked: composerBlock, placeholder: composerBlock.reason }
   175	        : hero ? { placeholder: t('placeholder.hero') } : {}),
   176	  })
   177	
   178	  const composerBar = (
   179	    <div className={clsx(css.composerStack, hero && css.composerHero)}>
   180	      {hero && <HeroShell t={t} renderSlot={renderSlot} headline={props.headline} />}
   181	      {hero && heroWorkspaceRow}
   182	      {zone !== undefined && renderSlot('conversation.input.dock', zone)}
   183	      {inputBar}
   184	    </div>
   185	  )
   186	
   187	  const composer = renderSlotChain(
   188	    'conversation.composer',
   189	    { sessionId, session, pendingInteraction },
   190	    { fallback: composerBar, fallbackOnly: sessionId === undefined, overlay: true },
   191	  )
   192	
   193	  // Sticky wraps the whole chain output (fallback + elected overlay), not
   194	  // only `.composerStack`: overlay:true renders those as siblings, and sticky
   195	  // on the fallback alone would leave a business-owned takeover at the content
   196	  // end off-screen when the user is not pinned to the floor.
   197	  const composerSeat = (
   198	    <div ref={seatResizeRef} className={css.composerSeat} data-composer-seat="" data-conversation-region="composer">
   199	      {composer}
   200	    </div>
   201	  )
   202	
   203	  return (
   204	    <div
   205	      ref={setBody}
   206	      className={clsx(css.body, props.variant === 'embedded' && css.embeddedBody)}
   207	      data-conversation-content=""
   208	      data-conversation-session={sessionId}
   209	      data-conversation-region="chat"
   210	      data-content-phase={phase}
   211	    >
   212	      {/* The frame wraps the scroll body in every phase, so leaving the home keeps the composer mounted. */}
   213	      {renderSlot('conversation.hero.frame', { hero: hero && props.variant !== 'embedded' }, {
   214	        children: (
   215	          <div className={css.scrollBody} data-conversation-scroll="">
   216	            {sessionId === undefined ? null : <Views />}
   217	            {composerSeat}
   218	          </div>
   219	        ),
   220	      })}
   221	      <WidthControls container={body} phase={phase} />
   222	    </div>
   223	  )
   224	}
