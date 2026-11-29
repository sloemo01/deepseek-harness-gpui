     1	/**
     2	 * The agent-preset chip on the new-session screen, beside the workspace
     3	 * picker.
     4	 *
     5	 * It lives here rather than in the composer because the choice is only
     6	 * available before a conversation starts: once a turn has run, the session's
     7	 * history was produced under that preset's tools and the host refuses to swap
     8	 * them. A control that spends most of its life disabled belongs on the screen
     9	 * where it still works.
    10	 *
    11	 * The menu opens on the staged choice, which starts as the deployment default.
    12	 * Picking stages; the choice reaches a session when one becomes current.
    13	 */
    14	
    15	import { useEffect, useMemo, useRef, useState } from 'react'
    16	import type { ObservableSnapshot, SnapshotStore } from '@deepseek-ai/dsh-client-store'
    17	import type { InjectFace, PropsLocale, PropsRuntime } from '@deepseek-ai/dsh-client-ui-slots'
    18	import {
    19	  IconAgentPresetOutlineRegular, IconChevronDownOutlineRegular, IconWarningOutlineRegular, Menu, Toast,
    20	} from '@deepseek-ai/dsh-client-ui-primitives'
    21	// Type-only: pulls the ui-conversation SlotMap merge (the hero seat).
    22	import type {} from '@deepseek-ai/dsh-client-ui-conversation/client'
    23	import type { AgentPresetSeatState } from './seat-store.ts'
    24	import { presetDisplayText } from './locales.ts'
    25	import { requiresCodingTools } from './settings-store.ts'
    26	import css from './AgentPresetSeat.module.css'
    27	
    28	/** Registration-side business face for the hero chip. */
    29	export interface AgentPresetSeatInjected {
    30	  hooks: {
    31	    /** Shared Developer tools preference; off hides the PTC and Minimal menu choices. */
    32	    developerTools: ObservableSnapshot<boolean>
    33	    /** Seat snapshot bound by the renderer as useAgentPresetSeat. */
    34	    agentPresetSeat: SnapshotStore<AgentPresetSeatState>
    35	  }
    36	  /** Read the roster when the chip first renders. */
    37	  load: () => Promise<void>
    38	  /** Stage one preset for the next session; resolves to a refusal, or undefined. */
    39	  select: (id: string) => Promise<string | undefined>
    40	  /** Acknowledge the refusal whose Toast finished. */
    41	  dismissRefusal: (error: AgentPresetSeatState['error']) => void
    42	  /** Clear the one-shot introduce cue once the chip has played it. */
    43	  introduced: () => void
    44	}
    45	
    46	/* Introduce timeline: the icon eases in first (the CSS animation shares this
    47	   duration); the name's characters start fading up the moment it lands, each
    48	   taking the fade duration to settle. The cue clears after the last one. The
    49	   stagger is capped twice: per tick for short CJK names, and by one shared
    50	   reveal window so a long Latin name finishes in the same time as its CJK
    51	   counterpart instead of dragging the run out per character. */
    52	const INTRO_TEXT_DELAY_MS = 150
    53	const INTRO_CHAR_STAGGER_MS = 40
    54	const INTRO_TEXT_REVEAL_MS = 200
    55	const INTRO_CHAR_FADE_MS = 400
    56	
    57	/** Duration of a selection-refusal banner, including a revision becoming unavailable during a pick. */
    58	const REFUSAL_HOLD_MS = 8000
    59	
    60	/**
    61	 * Per-character start offset for the introduce reveal.
    62	 * @param count - character count of the shown preset name.
    63	 * @returns milliseconds between successive character starts.
    64	 */
    65	function introStaggerMs(count: number): number {
    66	  if (count <= 1) return 0
    67	  return Math.min(INTRO_CHAR_STAGGER_MS, INTRO_TEXT_REVEAL_MS / (count - 1))
    68	}
    69	
    70	/** Full component props. */
    71	export type AgentPresetSeatProps =
    72	  PropsRuntime<'conversation.hero.agentPreset'>
    73	  & PropsLocale<'settings.agentPreset'>
    74	  & InjectFace<AgentPresetSeatInjected>
    75	
    76	/**
    77	 * Render the new-session agent-preset chip.
    78	 * @param props - composed slot props.
    79	 * @returns The chip and any pending selection refusal, or null outside the main view.
    80	 */
    81	export function AgentPresetSeat({
    82	  sessionId, useSessionRetainInfo, load, select, dismissRefusal, introduced, useAgentPresetSeat, useDeveloperTools, t,
    83	}: AgentPresetSeatProps) {
    84	  const developerTools = useDeveloperTools(value => value)
    85	  const state = useAgentPresetSeat(snapshot => snapshot)
    86	  const main = useSessionRetainInfo(info => sessionId === undefined
    87	    || (info?.retainedBy.mainView ?? 0) > 0)
    88	  const [open, setOpen] = useState(false)
    89	  // The seq keys the banner, so picking the same broken preset twice replays
    90	  // it rather than leaving the first one silently in place.
    91	  const toastSeq = useRef(0)
    92	  const [toast, setToast] = useState<{ seq: number; error: Exclude<AgentPresetSeatState['error'], string | null> } | null>(null)
    93	
    94	  useEffect(() => {
    95	    if (state.error !== null && typeof state.error === 'object') {
    96	      toastSeq.current += 1
    97	      setToast({ seq: toastSeq.current, error: state.error })
    98	    } else setToast(null)
    99	  }, [state.error])
   100	
   101	  useEffect(() => {
   102	    void load()
   103	  }, [load])
   104	
   105	  const options = useMemo(
   106	    () => state.options.filter(option => developerTools || !requiresCodingTools(option)),
   107	    [state.options, developerTools],
   108	  )
   109	
   110	  useEffect(() => {
   111	    setOpen(false)
   112	  }, [developerTools, options.length])
   113	
   114	  const chosen = state.options.find(option => option.id === state.current)
   115	  const chosenText = chosen === undefined ? undefined : presetDisplayText(chosen, t)
   116	  const label = chosenText?.name ?? state.current
   117	  const ready = state.options.length > 0 && state.current !== ''
   118	
   119	  // The introduce cue: the pick was staged from another screen (the settings
   120	  // creator entry), so the chip announces it — the icon eases in and each
   121	  // character of the name fades up on a stagger (CSS owns the motion; this
   122	  // effect only arms it and acknowledges the cue once the run is over).
   123	  const [introducing, setIntroducing] = useState(false)
   124	  useEffect(() => {
   125	    if (!state.introduce || !ready) return
   126	    const characters = Array.from(label)
   127	    if (characters.length === 0 || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
   128	      introduced()
   129	      return
   130	    }
   131	    setIntroducing(true)
   132	    const done = window.setTimeout(() => {
   133	      setIntroducing(false)
   134	      introduced()
   135	    }, INTRO_TEXT_DELAY_MS + (characters.length - 1) * introStaggerMs(characters.length) + INTRO_CHAR_FADE_MS)
   136	    return () => { window.clearTimeout(done) }
   137	  }, [state.introduce, ready, label, introduced])
   138	
   139	  // A refused initial composition still needs its Toast when there is no chip to show.
   140	  if (!main) return null
   141	
   142	  // One wrapper span: the chip is a flex row with a gap, so loose character
   143	  // spans would each pick up the gap between them.
   144	  const characters = Array.from(label)
   145	  const stagger = introStaggerMs(characters.length)
   146	  const shownLabel = introducing
   147	    ? (
   148	      <span className={css.introText}>
   149	        {characters.map((character, index) => (
   150	          <span
   151	            key={index}
   152	            className={css.introChar}
   153	            style={{ animationDelay: `${INTRO_TEXT_DELAY_MS + index * stagger}ms` }}
   154	          >
   155	            {character}
   156	          </span>
   157	        ))}
   158	      </span>
   159	    )
   160	    : label
   161	
   162	  return (
   163	    <>
   164	      {ready && <Menu
   165	        open={open && options.length > 0}
   166	        onClose={() => { setOpen(false) }}
   167	        items={options.map((option) => {
   168	          const text = presetDisplayText(option, t)
   169	          return {
   170	            id: option.id,
   171	            // Name and description together: the id alone never says what a
   172	            // preset does, which is why the roster carries display copy.
   173	            label: (
   174	              <span className={css.item}>
   175	                <span className={css.itemName}>{text.name}</span>
   176	                <span className={css.itemDesc}>{text.description ?? t('noDescription')}</span>
   177	              </span>
   178	            ),
   179	          }
   180	        })}
   181	        selectedId={state.current}
   182	        onSelect={(id) => {
   183	          setOpen(false)
   184	          void select(id)
   185	        }}
   186	        align="start"
   187	        portal
   188	        className={css.menuAnchor}
   189	        anchor={(
   190	          <button
   191	            type="button"
   192	            className={css.seat}
   193	            aria-haspopup="menu"
   194	            aria-expanded={open && options.length > 0}
   195	            title={(typeof state.error === 'object' ? state.error?.reason : state.error) ?? t('seatHint')}
   196	            disabled={state.busy || options.length === 0}
   197	            onClick={() => { setOpen(value => !value) }}
   198	          >
   199	            <IconAgentPresetOutlineRegular className={introducing ? `${css.seatIcon} ${css.introIcon}` : css.seatIcon} />
   200	            <span className={css.seatLabel}>{shownLabel}</span>
   201	            <IconChevronDownOutlineRegular className={css.chevron} />
   202	          </button>
   203	        )}
   204	      />}
   205	      {toast !== null && (
   206	        <Toast
   207	          key={toast.seq}
   208	          text={t('switchRefused', { name: presetDisplayText(toast.error.preset, t).name, reason: toast.error.reason })}
   209	          icon={<IconWarningOutlineRegular />}
   210	          holdMs={REFUSAL_HOLD_MS}
   211	          // The composer card, which is the content column this chip sits
   212	          // above rather than inside — hence a page query, not `closest`.
   213	          // Absent, the banner centers on the window, which is off-center
   214	          // whenever the sidebar is open.
   215	          anchor={document.querySelector<HTMLElement>('[data-composer-card]')}
   216	          onDone={() => { dismissRefusal(toast.error) }}
   217	        />
   218	      )}
   219	    </>
   220	  )
   221	}
