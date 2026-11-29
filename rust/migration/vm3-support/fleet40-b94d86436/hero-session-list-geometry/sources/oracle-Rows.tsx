     1	/**
     2	 * Workspace browser tree row components (figma Cell set 14:3080): pure presentational —
     3	 * all data and callbacks arrive via props. Hover swaps (folder->chevron,
     4	 * time->ellipsis, action buttons) are CSS-only, and a session row's clipped
     5	 * title marquees while the row is hovered or its menu is open. Workspace row
     6	 * menus share captured Workspace actions with right-click. Both row types
     7	 * render the shared `contextMenu.button` factory for their menu trigger.
     8	 * Session hover buttons use the browser's `renderSlot` for the
     9	 * `sidebar.workspaces.session.row.action` list. Session and Workspace
    10	 * hover cards are suppressed while their menu is open.
    11	 */
    12	import { useEffect, useRef } from 'react'
    13	import clsx from 'clsx'
    14	import type { PropsRenderSlots } from '@deepseek-ai/dsh-client-ui-slots'
    15	import {
    16	  HoverCard, IconArchiveOutlineRegular, MarqueeText,
    17	  IconFolderCloseRegular, IconFolderOpenRegular,
    18	  IconNewChatOutlineRegular, IconPinFillRegular,
    19	  IconTriangleRightFillRegular, IconUnarchiveOutlineRegular, relativeTime, StateDot, Tooltip, useHoverMarquee, useRowDragPreview,
    20	} from '@deepseek-ai/dsh-client-ui-primitives'
    21	import type { ShortcutCatalogEntry } from '@deepseek-ai/dsh-client-shortcuts/client'
    22	import type { StateDotState } from '@deepseek-ai/dsh-client-ui-primitives'
    23	import { abbreviateHomePath } from '@deepseek-ai/dsh-util-workspace-path'
    24	import type { WorkspaceId } from '@deepseek-ai/dsh-api-workspace-controller/client'
    25	import type { SessionDragType, WorkspaceBrowserProps } from '../contract/slots.ts'
    26	import type { GroupNode, SearchResultNode, SessionNode } from '../tree.ts'
    27	import css from './Rows.module.css'
    28	
    29	/** Sidebar-owned layout values needed by row copies mounted outside the sidebar. */
    30	const DRAG_PREVIEW_PROPERTIES = [
    31	  '--dsh-sidebar-row-padding',
    32	  '--dsh-sidebar-label-gap',
    33	  '--dsh-sidebar-paint-inset',
    34	] as const
    35	
    36	/** Drag data type carrying a dragged Session row's id. */
    37	const SESSION_DRAG_TYPE: SessionDragType = 'application/x-dsh-session'
    38	
    39	/** The standard locale seat, prop-passed from the browser root. */
    40	type RowTranslate = WorkspaceBrowserProps['t']
    41	
    42	/**
    43	 * Child-seat renderer threaded from the browser root: the row's action lists,
    44	 * its leading and trailing decorations, and its hover-card section. The leading
    45	 * seat is rendered only while the row's primary state is idle, so a status dot and a
    46	 * leading occupant never share the row; the hover seat only while the row's
    47	 * card is open.
    48	 */
    49	type RowRenderSlots = PropsRenderSlots<
    50	  | 'sidebar.workspaces.session.row.action'
    51	  | 'sidebar.session.row.trailing'
    52	  | 'sidebar.session.row.leading'
    53	  | 'sidebar.session.row.hover'
    54	>['renderSlot']
    55	
    56	/** Row display title: blank rows show the localized New Session label. */
    57	function displayTitle(node: SessionNode, t: RowTranslate): string {
    58	  return node.blank ? t('session.new') : (node.title || t('session.untitled'))
    59	}
    60	
    61	/** Localized compact relative time ("刚刚"/"5分钟" in zh, "now"/"5min" in en). */
    62	function timeLabel(updatedAt: number, now: number, t: RowTranslate): string {
    63	  const { unit, n } = relativeTime(updatedAt, now)
    64	  return unit === 'now' ? t('time.now') : t(`time.${unit}`, { n })
    65	}
    66	
    67	/** Hover-card variant: distances wrap in the ago template; the now bucket stays bare (no "now ago"). */
    68	function hoverTimeLabel(updatedAt: number, now: number, t: RowTranslate): string {
    69	  const { unit, n } = relativeTime(updatedAt, now)
    70	  return unit === 'now' ? t('time.now') : t('time.ago', { t: t(`time.${unit}`, { n }) })
    71	}
    72	
    73	/**
    74	 * Absolute creation time through the dictionary's date template (the message
    75	 * clock pattern): `toLocaleString` would follow the browser language, not the
    76	 * app locale, and produce mixed-language text after a switch.
    77	 */
    78	function createdLabel(createdAt: number, t: RowTranslate): string {
    79	  const d = new Date(createdAt)
    80	  const pad2 = (v: number): string => String(v).padStart(2, '0')
    81	  const date = t('date.ymd', { y: d.getFullYear(), m: d.getMonth() + 1, d: d.getDate() })
    82	  return t('hover.created', { time: `${date} ${pad2(d.getHours())}:${pad2(d.getMinutes())}` })
    83	}
    84	
    85	/** Hover-card body: workspace title, display directory path, absolute creation time. */
    86	function WorkspaceHoverContent({ label, cwd, createdAt, t }: {
    87	  label: string
    88	  cwd: string | undefined
    89	  createdAt: number
    90	  t: RowTranslate
    91	}) {
    92	  return (
    93	    <div className={css.hoverContent}>
    94	      <div className={css.hoverTitle}>{label}</div>
    95	      <div className={css.hoverPath}>{cwd}</div>
    96	      <div className={css.hoverTime}>{createdLabel(createdAt, t)}</div>
    97	    </div>
    98	  )
    99	}
   100	
   101	/**
   102	 * Row drag wiring supplied by the tree owner. `drop` reports the half of the
   103	 * row where the pointer released so the owner can resolve an insert anchor.
   104	 */
   105	export interface RowDragProps {
   106	  /** Start dragging this row. */
   107	  start: () => void
   108	  /** A compatible row drag is in flight. */
   109	  active: boolean
   110	  /** Current marker on this row: insert line above, below, or none. */
   111	  marker: 'before' | 'after' | null
   112	  /** Report the hovered half while a compatible drag passes over this row. */
   113	  hover: (half: 'before' | 'after') => void
   114	  drop: (half: 'before' | 'after') => void
   115	  /**
   116	   * End the drag.
   117	   * @param claimed - another drop target accepted the Session as a copy; the owner discards the insert marker.
   118	   */
   119	  end: (claimed: boolean) => void
   120	}
   121	
   122	/** Drag lifecycle owned by a workspace row; its enclosing group owns hit testing. */
   123	interface WorkspaceRowDragProps {
   124	  start: () => void
   125	  end: () => void
   126	}
   127	
   128	/** Pointer-position half of a row (insert line above or below). */
   129	function rowHalf(e: { clientY: number; currentTarget: HTMLElement }): 'before' | 'after' {
   130	  const rect = e.currentTarget.getBoundingClientRect()
   131	  return e.clientY < rect.top + rect.height / 2 ? 'before' : 'after'
   132	}
   133	
   134	/** Owner props of one Workspace header row; the access Hooks are the browser root's own standard seats. */
   135	type ProjectRowItemProps = {
   136	  group: GroupNode
   137	  newShortcut?: ShortcutCatalogEntry | undefined
   138	  containsCurrentDescendant?: boolean
   139	  onToggle: () => void
   140	  onCreate: (workspaceId: WorkspaceId) => void
   141	  /** Present only for real Workspace rows in the grouped view. */
   142	  drag?: WorkspaceRowDragProps | undefined
   143	  /** Host account home; POSIX home-rooted hover paths display as `~`. */
   144	  home?: string | undefined
   145	  t: RowTranslate
   146	} & Pick<WorkspaceBrowserProps, 'useWorkspaceAccess' | 'renderFactorySlot' | 'useContextMenuTarget' | 'useContextMenu'>
   147	
   148	/** The header actions one row offers; an absent create offers no New Session button. */
   149	interface ProjectRowActions {
   150	  readonly create?: (() => void) | undefined
   151	  readonly reorder: boolean
   152	}
   153	
   154	/**
   155	 * Project (workspace) header row: folder + title;
   156	 * hover reveals the chevron and, on a real Workspace, the create button;
   157	 * dwelling on a real Workspace shows its hover card. The ungrouped bucket
   158	 * has neither, because it has no backing Workspace to start a Session in.
   159	 * `containsCurrent` arrives on the node (derivation fact, no renderer scan).
   160	 * Create and drag follow the Workspace access snapshot. Menu providers own
   161	 * their access checks; the ungrouped bucket has no Workspace menu.
   162	 * @param props.group - derived group node.
   163	 * @param props.containsCurrentDescendant - highlight an ancestor even when its subtree is collapsed.
   164	 * @param props.onToggle - expand/collapse the group.
   165	 * @param props.onCreate - start a frontend Session inside the given Workspace.
   166	 * @param props.drag - optional workspace-row drag wiring.
   167	 * @param props.home - host account home for POSIX hover-path abbreviation.
   168	 * @param props.t - the browser root's locale seat.
   169	 * @returns the row element.
   170	 */
   171	export function ProjectRowItem(props: ProjectRowItemProps) {
   172	  const workspaceId = props.group.workspaceId
   173	  return workspaceId === undefined
   174	    ? <UngroupedProjectRow {...props} />
   175	    : <WorkspaceProjectRow {...props} workspaceId={workspaceId} />
   176	}
   177	
   178	/** The ungrouped bucket's header: no backing Workspace to start a Session in or reorder. */
   179	function UngroupedProjectRow(props: ProjectRowItemProps) {
   180	  return <ProjectRow {...props} actions={{ reorder: false }} />
   181	}
   182	
   183	/** A real Workspace's header: every action asks that Workspace's resource. */
   184	function WorkspaceProjectRow({ workspaceId, ...props }: ProjectRowItemProps & { workspaceId: WorkspaceId }) {
   185	  const { useWorkspaceAccess } = props
   186	  const create = useWorkspaceAccess(workspaceId, 'session/create')
   187	  const actions: ProjectRowActions = {
   188	    create: create ? () => { props.onCreate(workspaceId) } : undefined,
   189	    reorder: useWorkspaceAccess(workspaceId, 'workspace/insertBefore'),
   190	  }
   191	  return <ProjectRow {...props} actions={actions} />
   192	}
   193	
   194	function ProjectRow({
   195	  group, containsCurrentDescendant = false, onToggle, drag: offeredDrag, home, newShortcut, t, actions,
   196	  renderFactorySlot, useContextMenuTarget, useContextMenu,
   197	}: Omit<ProjectRowItemProps, 'onCreate'> & { actions: ProjectRowActions }) {
   198	  const { getTriggerProps } = useContextMenu()
   199	  const drag = actions.reorder ? offeredDrag : undefined
   200	  const create = actions.create
   201	  const row = group
   202	  // The ungrouped bucket has no workspace title: its label is dictionary copy.
   203	  const label = row.workspaceId === undefined ? t('group.ungrouped') : row.label
   204	  const active = containsCurrentDescendant || (group.expanded && group.containsCurrent)
   205	  const menuOpen = useContextMenuTarget(target => target?.kind === 'workspace' && target.value.workspaceId === row.workspaceId)
   206	  const dragPreview = useRowDragPreview(css.dragPreview as string, DRAG_PREVIEW_PROPERTIES)
   207	  const workspaceMenuTarget = row.workspaceId !== undefined && row.cwd !== undefined
   208	    ? { workspaceId: row.workspaceId, path: row.cwd } : undefined
   209	  const ownRow = (
   210	    <div
   211	      className={clsx(css.projectRow, menuOpen && css.menuOpen)}
   212	      data-row-key={`workspace:${group.key}`}
   213	      role="treeitem"
   214	      aria-expanded={row.expanded}
   215	      onClick={onToggle}
   216	      {...getTriggerProps(workspaceMenuTarget === undefined ? undefined : { kind: 'workspace', value: { ...workspaceMenuTarget, displayTitle: label } })}
   217	      draggable={drag !== undefined}
   218	      onDragStart={drag === undefined
   219	        ? undefined
   220	        : (e) => {
   221	          e.dataTransfer.effectAllowed = 'move'
   222	          e.dataTransfer.setData('text/plain', row.key)
   223	          drag.start()
   224	          dragPreview.start(e)
   225	        }}
   226	      onDragEnd={() => { if (dragPreview.clear()) drag?.end() }}
   227	    >
   228	      <span className={clsx(css.slot, css.folder, active && css.folderActive)}>
   229	        {row.expanded ? <IconFolderOpenRegular /> : <IconFolderCloseRegular />}
   230	      </span>
   231	      <span className={clsx(css.slot, css.chevron)}>
   232	        <IconTriangleRightFillRegular className={clsx(css.arrow, row.expanded && css.arrowOpen)} />
   233	      </span>
   234	      <span className={css.projectText}>
   235	        <span className={css.title}>{label}</span>
   236	      </span>
   237	      <span className={css.rowActions}>
   238	        {workspaceMenuTarget !== undefined && (
   239	          renderFactorySlot('contextMenu.button', {
   240	            target: { kind: 'workspace', value: { ...workspaceMenuTarget, displayTitle: label } },
   241	            label: t('actions.workspace.aria', { name: label }),
   242	            className: css.iconButton,
   243	          })
   244	        )}
   245	        {create !== undefined && (
   246	          <Tooltip label={t('actions.newSession')} shortcutKeys={newShortcut?.keys} side="bottom" align="end" delayMs={500} portal>
   247	            <button
   248	              type="button"
   249	              className={css.iconButton}
   250	              aria-keyshortcuts={newShortcut?.aria}
   251	              aria-label={t('actions.newSession.aria', { name: label })}
   252	              onClick={(e) => { e.stopPropagation(); create() }}
   253	            >
   254	              <IconNewChatOutlineRegular size={14} />
   255	            </button>
   256	          </Tooltip>
   257	        )}
   258	      </span>
   259	    </div>
   260	  )
   261	  // The ungrouped bucket has no backing Workspace: no card to show.
   262	  if (row.createdAt === undefined) return ownRow
   263	  return (
   264	    <HoverCard
   265	      anchor={ownRow}
   266	      content={<WorkspaceHoverContent
   267	        label={row.label}
   268	        cwd={row.cwd === undefined ? undefined : abbreviateHomePath(row.cwd, home)}
   269	        createdAt={row.createdAt}
   270	        t={t}
   271	      />}
   272	      openDelayMs={800}
   273	      grouped
   274	      disabled={menuOpen}
   275	      copyText={row.cwd}
   276	      copyLabel={t('copy')}
   277	      copiedLabel={t('hover.copied')}
   278	    />
   279	  )
   280	}
   281	
   282	/* v8 ignore next 3 -- closed-union backstop; only reached if the status is forged */
   283	function assertNever(value: never): never {
   284	  throw new Error(`unknown pending interaction: ${String(value)}`)
   285	}
   286	
   287	interface SessionStatus {
   288	  state: StateDotState
   289	  label: string
   290	  /** Compact text that replaces the Session row's update time. */
   291	  trailingLabel?: string
   292	}
   293	
   294	/**
   295	 * Session status presentation; pending interaction is primary and live activity
   296	 * outranks completion reminders.
   297	 */
   298	function sessionStatuses(
   299	  node: Pick<SessionNode, 'pendingInteraction' | 'running' | 'runningSubagentCount' | 'completed' | 'failed'>,
   300	  t: RowTranslate,
   301	): readonly [SessionStatus, ...SessionStatus[]] {
   302	  const subagents: SessionStatus | undefined = node.runningSubagentCount === 0
   303	    ? undefined
   304	    : {
   305	      state: 'ongoing',
   306	      label: t(
   307	        node.runningSubagentCount === 1
   308	          ? 'status.subagentsRunning.one'
   309	          : 'status.subagentsRunning.other',
   310	        { n: node.runningSubagentCount },
   311	      ),
   312	    }
   313	  let pending: SessionStatus | undefined
   314	  switch (node.pendingInteraction) {
   315	    case 'approval':
   316	      pending = {
   317	        state: 'warning',
   318	        label: t('status.waitingApproval'),
   319	        trailingLabel: t('status.compact.approval'),
   320	      }
   321	      break
   322	    case 'plan-review':
   323	      pending = {
   324	        state: 'warning',
   325	        label: t('status.planReview'),
   326	        trailingLabel: t('status.compact.planReview'),
   327	      }
   328	      break
   329	    case 'question':
   330	      pending = {
   331	        state: 'warning',
   332	        label: t('status.waitingAnswer'),
   333	        trailingLabel: t('status.compact.answer'),
   334	      }
   335	      break
   336	    case undefined: break
   337	    /* v8 ignore next -- closed PendingInteractionStatus union */
   338	    default: return assertNever(node.pendingInteraction)
   339	  }
   340	  const completion: SessionStatus = node.failed
   341	    ? { state: 'error', label: t('status.failed') }
   342	    : { state: 'done', label: t('status.unread') }
   343	  const unread: SessionStatus[] = node.completed ? [completion] : []
   344	  if (pending !== undefined) return subagents === undefined ? [pending, ...unread] : [pending, subagents, ...unread]
   345	  if (node.running) {
   346	    const primary: SessionStatus = { state: 'ongoing', label: t('status.running') }
   347	    return subagents === undefined ? [primary, ...unread] : [primary, subagents, ...unread]
   348	  }
   349	  if (subagents !== undefined) return [subagents, ...unread]
   350	  if (node.completed) return [completion]
   351	  return [{ state: 'idle', label: t('status.idle') }]
   352	}
   353	
   354	/** Primary status dot plus every status's screen-reader label, shared by the search and session rows. */
   355	function SessionStatusDots({ statuses }: { statuses: readonly [SessionStatus, ...SessionStatus[]] }) {
   356	  return (
   357	    <>
   358	      <StateDot state={statuses[0].state} />
   359	      {statuses.map(status => (
   360	        <span className={css.visuallyHidden} key={status.label}>{status.label}</span>
   361	      ))}
   362	    </>
   363	  )
   364	}
   365	
   366	/** Non-interactive pinned-row marker; the enclosing row remains the only action. */
   367	function PinnedIndicator({ t }: { t: RowTranslate }) {
   368	  const label = t('row.pinned')
   369	  return (
   370	    <span className={css.pinIndicator} role="img" aria-label={label} title={label}>
   371	      <IconPinFillRegular size={14} />
   372	    </span>
   373	  )
   374	}
   375	
   376	/**
   377	 * Hover-card body: full title, display working directory, relative time, the Session's own scheduled-task
   378	 * section, and every relevant live status. The task section sits above the
   379	 * status lines so they stay the card's trailing status line.
   380	 */
   381	function SessionHoverContent({ node, cwd, now, renderSlot, t }: {
   382	  node: SessionNode
   383	  /** Display working directory; absent omits the line. */
   384	  cwd: string | undefined
   385	  now: number
   386	  renderSlot: RowRenderSlots
   387	  t: RowTranslate
   388	}) {
   389	  // Archived rows show live activity but suppress idle and unread reminders.
   390	  const statuses = sessionStatuses(node.archived ? { ...node, completed: false } : node, t)
   391	    .filter(status => !(node.archived && status.state === 'idle'))
   392	  return (
   393	    <div className={css.hoverContent}>
   394	      <div className={css.hoverTitle}>{displayTitle(node, t)}</div>
   395	      {cwd !== undefined && <div className={css.hoverPath}>{cwd}</div>}
   396	      {/* Same placeholder rule as the row's trailing cell: no timestamp
   397	          before the first prompt. */}
   398	      {!node.blank && <div className={css.hoverTime}>{hoverTimeLabel(node.updatedAt, now, t)}</div>}
   399	      {renderSlot('sidebar.session.row.hover', { sessionId: node.id })}
   400	      {statuses.map(status => (
   401	        <div className={css.hoverStatus} key={status.label}>
   402	          <StateDot state={status.state} />
   403	          <span>{status.label}</span>
   404	        </div>
   405	      ))}
   406	      {node.archived && (
   407	        <div className={clsx(css.hoverStatus, css.hoverArchived)}>
   408	          <IconArchiveOutlineRegular size={14} />
   409	          <span>{t('row.archived')}</span>
   410	        </div>
   411	      )}
   412	    </div>
   413	  )
   414	}
   415	
   416	/**
   417	 * One flat search result: title, Workspace context, and optional content
   418	 * excerpt. Search navigation opens the session only; it does not address an
   419	 * event inside the conversation. Archived rows carry a hover unarchive
   420	 * button, because search is where the filter surfaces them for recovery.
   421	 * @param props.result - merged local/content search row.
   422	 * @param props.currentId - selected session id.
   423	 * @param props.onOpen - open the selected session.
   424	 * @param props.onUnarchive - unarchive an archived result row.
   425	 * @param props.useSessionAccess - the browser root's Session access Hook; the restore control
   426	 * appears only while the snapshot allows `workspace/unarchiveSession` for that Session.
   427	 * @param props.t - Workspace-browser translation seat.
   428	 * @returns the result row.
   429	 */
   430	export function SearchResultItem({
   431	  result, currentId, onOpen, onUnarchive, useSessionAccess, t,
   432	}: {
   433	  result: SearchResultNode
   434	  currentId: string | undefined
   435	  onOpen: (id: SearchResultNode['id']) => void
   436	  onUnarchive: (id: SearchResultNode['id']) => void
   437	  t: RowTranslate
   438	} & Pick<WorkspaceBrowserProps, 'useSessionAccess'>) {
   439	  const selected = result.id === currentId
   440	  const canUnarchive = useSessionAccess(result.id, 'workspace/unarchiveSession')
   441	  const statuses = sessionStatuses(result, t)
   442	  const primaryStatus = statuses[0]
   443	  return (
   444	    <div
   445	      className={clsx(css.searchResultRow, selected && css.selected, result.archived && css.archived)}
   446	      role="treeitem"
   447	      aria-selected={selected}
   448	      aria-description={result.archived ? t('toast.archivedNotOpenable') : undefined}
   449	      onClick={() => { onOpen(result.id) }}
   450	    >
   451	      <span className={css.searchResultHeading}>
   452	        {/* Like session rows, the leading slot owns every row marker; on
   453	            archived rows it stays blank — the grayed row carries the
   454	            archived look. */}
   455	        <span className={css.slot}>
   456	          {!result.archived && primaryStatus.state !== 'idle' && (
   457	            <SessionStatusDots statuses={statuses} />
   458	          )}
   459	        </span>
   460	        <span className={css.searchResultTitle}>{result.title || t('session.untitled')}</span>
   461	        {result.archived && canUnarchive && (
   462	          <span className={css.rowActions}>
   463	            <Tooltip label={t('actions.unarchive')} side="bottom" align="end" delayMs={500} portal>
   464	              <button
   465	                type="button"
   466	                className={css.iconButton}
   467	                aria-label={t('menu.unarchiveSession')}
   468	                onClick={(e) => { e.stopPropagation(); onUnarchive(result.id) }}
   469	              >
   470	                <IconUnarchiveOutlineRegular size={14} />
   471	              </button>
   472	            </Tooltip>
   473	          </span>
   474	        )}
   475	      </span>
   476	      <span className={css.searchResultMeta}>
   477	        <span className={css.searchResultWorkspace}>{result.workspace || t('group.ungrouped')}</span>
   478	        {result.snippet !== undefined && (
   479	          <span className={css.searchResultSnippet}>{result.snippet}</span>
   480	        )}
   481	      </span>
   482	    </div>
   483	  )
   484	}
   485	
   486	/**
   487	 * One top-level 32px session row: leading 16px cell (status dot, or the
   488	 * leading seat while the row's primary state is idle), title, relative time or
   489	 * compact pending label, and the row actions menu. A row that owns a state dot
   490	 * keeps that cell and renders no seat, so an ambient automation mark never
   491	 * appears beside the row's own state dot. An archived row keeps the cell blank:
   492	 * neither marker renders there, and its live status stays on the hover card.
   493	 * The row accepts Tab focus and opens with unmodified Enter or Space; descendant controls
   494	 * handle their own activation without opening the row.
   495	 * @param props.node - derived session node.
   496	 * @param props.currentId - selected session id (row highlight).
   497	 * @param props.now - epoch ms for relative-time formatting.
   498	 * @param props.onOpen - open a session by id.
   499	 * @param props.onRenameRequest - open the rename dialog from a title double-click (id + current title);
   500	 * called only after a single press on the title since the window last lost focus.
   501	 * @param props.renderSlot - child-seat renderer for the row's action lists
   502	 * (`sidebar.workspaces.session.menu.item` / `sidebar.workspaces.session.row.action`),
   503	 * its leading and trailing decorations, and its hover-card section.
   504	 * @param props.onReveal - scroll this row into view after search navigation, then acknowledge it.
   505	 * @param props.drag - optional row-drag target wiring; blank rows, and rows whose access excludes
   506	 * `workspace/insertSessionBefore`, cannot start a drag.
   507	 * @param props.home - host account home for POSIX hover-path abbreviation.
   508	 * @param props.useSessionAccess - the browser root's Session access Hook; the title double-click
   509	 * renames only while it allows `session/rename`.
   510	 * @param props.t - the browser root's locale seat.
   511	 * @returns the session row.
   512	 */
   513	export function SessionNodeItem({
   514	  node, currentId, now, onOpen, onRenameRequest, renderSlot, renderFactorySlot, useContextMenuTarget,
   515	  useContextMenu, onReveal, drag, home, useSessionAccess, t,
   516	}: {
   517	  useContextMenu: WorkspaceBrowserProps['useContextMenu']
   518	  renderFactorySlot: WorkspaceBrowserProps['renderFactorySlot']
   519	  useContextMenuTarget: WorkspaceBrowserProps['useContextMenuTarget']
   520	  node: SessionNode
   521	  currentId: string | undefined
   522	  now: number
   523	  onOpen: (id: SessionNode['id']) => void
   524	  /** Open the rename dialog from a title double-click (id + current title); see the function JSDoc for the press precondition. */
   525	  onRenameRequest: (id: SessionNode['id'], currentTitle: string) => void
   526	  /** Scroll this row into view after search navigation, then acknowledge it. */
   527	  onReveal?: (() => void) | undefined
   528	  /** Present on reorderable-list rows so every row can remain a drop target. */
   529	  drag?: RowDragProps | undefined
   530	  /** Host account home; POSIX home-rooted hover paths display as `~`. */
   531	  home?: string | undefined
   532	  t: RowTranslate
   533	} & Pick<WorkspaceBrowserProps, 'useSessionAccess'> & PropsRenderSlots<
   534	  | 'sidebar.workspaces.session.row.action'
   535	  | 'sidebar.session.row.trailing'
   536	  | 'sidebar.session.row.leading'
   537	  | 'sidebar.session.row.hover'
   538	>) {
   539	  const { getTriggerProps } = useContextMenu()
   540	  const row = node
   541	  const title = displayTitle(node, t)
   542	  const selected = node.id === currentId
   543	  const statuses = sessionStatuses(node, t)
   544	  const primaryStatus = statuses[0]
   545	  const showStatus = primaryStatus.state !== 'idle'
   546	  // Archived rows hold their in-place grayed slot, so manual reorder cannot
   547	  // move them. Pinned rows drag within the pinned block: the browser gates
   548	  // their drop targets to fellow pinned rows.
   549	  const renamable = useSessionAccess(node.id, 'session/rename')
   550	  const reorderable = useSessionAccess(node.id, 'workspace/insertSessionBefore')
   551	  const draggable = !row.blank && !row.archived
   552	  const reorderDraggable = draggable && drag !== undefined && reorderable
   553	  const menuOpen = useContextMenuTarget(target => target?.kind === 'session' && target.value.sessionId === node.id)
   554	  const dragPreview = useRowDragPreview(css.dragPreview as string, DRAG_PREVIEW_PROPERTIES)
   555	  const rowRef = useRef<HTMLDivElement>(null)
   556	  const titleRef = useRef<HTMLSpanElement>(null)
   557	  // On macOS the click that activates the window is not delivered, but the
   558	  // next click arrives with detail 2 and fires dblclick, so rename requires a
   559	  // detail-1 press on this title since the window last lost focus.
   560	  const renameArmed = useRef(false)
   561	  const disarmRename = useRef(() => { renameArmed.current = false }).current
   562	  const marquee = useHoverMarquee(titleRef, { hold: menuOpen })
   563	  useEffect(() => {
   564	    if (onReveal === undefined) return
   565	    rowRef.current?.scrollIntoView({ block: 'nearest' })
   566	    onReveal()
   567	  }, [onReveal])
   568	  const ownRow = (
   569	    <div
   570	      ref={rowRef}
   571	      data-row-key={`session:${node.id}`}
   572	      className={clsx(
   573	        css.sessionRow, selected && css.selected, menuOpen && css.menuOpen,
   574	        row.archived && css.archived,
   575	        drag?.marker === 'before' && css.dropBefore, drag?.marker === 'after' && css.dropAfter,
   576	      )}
   577	      role="treeitem"
   578	      aria-selected={selected}
   579	      aria-description={row.archived ? t('toast.archivedNotOpenable') : undefined}
   580	      tabIndex={0}
   581	
   582	      onClick={() => { onOpen(node.id) }}
   583	      {...getTriggerProps(row.blank ? undefined : { kind: 'session', value: { sessionId: node.id, displayTitle: row.title } }, { onKeyDown: (event) => {
   584	        if (event.target !== event.currentTarget || (event.key !== 'Enter' && event.key !== ' ')) return
   585	        if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
   586	        event.preventDefault()
   587	        onOpen(node.id)
   588	      } })}
   589	      onPointerEnter={marquee.onPointerEnter}
   590	      onPointerLeave={marquee.onPointerLeave}
   591	      draggable={draggable}
   592	      onDragStart={!draggable
   593	        ? undefined
   594	        : (e) => {
   595	          e.dataTransfer.effectAllowed = reorderDraggable ? 'copyMove' : 'copy'
   596	          e.dataTransfer.setData(SESSION_DRAG_TYPE, node.id)
   597	          if (reorderDraggable) {
   598	            e.dataTransfer.setData('text/plain', node.id)
   599	            drag.start()
   600	          }
   601	          dragPreview.start(e)
   602	        }}
   603	      onDragEnd={(e) => { if (dragPreview.clear()) drag?.end(e.dataTransfer.dropEffect === 'copy') }}
   604	      onDragOver={drag === undefined
   605	        ? undefined
   606	        : (e) => {
   607	          if (!drag.active) return
   608	          e.preventDefault()
   609	          e.dataTransfer.dropEffect = 'move'
   610	          drag.hover(rowHalf(e))
   611	        }}
   612	      onDrop={drag === undefined
   613	        ? undefined
   614	        : (e) => {
   615	          if (!drag.active) return
   616	          e.preventDefault()
   617	          drag.drop(rowHalf(e))
   618	        }}
   619	    >
   620	      {/* Pending interaction and own or descendant activity outrank the
   621	          unread reminder, which returns after activity stops
   622	          and clears after the visible content is acknowledged. Archived rows keep the slot
   623	          blank — the grayed row carries the archived look — and their live
   624	          status stays on the hover card only. */}
   625	      <span className={css.slot}>
   626	        {!row.archived && !row.blank && (showStatus
   627	          ? <SessionStatusDots statuses={statuses} />
   628	          : renderSlot('sidebar.session.row.leading', { sessionId: node.id }))}
   629	      </span>
   630	      <MarqueeText
   631	        ref={titleRef}
   632	        className={css.title}
   633	        onMouseDown={(e) => {
   634	          if (e.detail !== 1) return
   635	          renameArmed.current = true
   636	          // One shared function and options: repeated presses add one listener.
   637	          window.addEventListener('blur', disarmRename, { once: true })
   638	        }}
   639	        onDoubleClick={row.blank || !renamable
   640	          ? undefined
   641	          : (e) => {
   642	            e.stopPropagation()
   643	            if (!renameArmed.current) return
   644	            renameArmed.current = false
   645	            onRenameRequest(node.id, row.title)
   646	          }}
   647	      >
   648	        {title}
   649	      </MarqueeText>
   650	      {/* Blank rows have no first prompt, so neither trailing details nor
   651	          actions for existing content are available. */}
   652	      {!row.blank && (
   653	        <span className={css.rowResting}>
   654	          <span
   655	            className={clsx(css.time, primaryStatus.trailingLabel === undefined && css.timestamp)}
   656	            aria-hidden={primaryStatus.trailingLabel === undefined ? undefined : true}
   657	          >
   658	            {primaryStatus.trailingLabel ?? timeLabel(row.updatedAt, now, t)}
   659	          </span>
   660	          {renderSlot('sidebar.session.row.trailing', { sessionId: node.id })}
   661	          {row.pinned && !row.archived && <PinnedIndicator t={t} />}
   662	        </span>
   663	      )}
   664	      {/* The strip's clicks stay in the strip: the trigger and every
   665	          row.action entry act without also opening the row, so an entry's
   666	          button needs no propagation handling of its own. */}
   667	      {!row.blank && (
   668	        <span className={css.rowActions} onClick={(e) => { e.stopPropagation() }}>
   669	          {renderFactorySlot('contextMenu.button', {
   670	            target: { kind: 'session', value: { sessionId: node.id, displayTitle: row.title } },
   671	            label: t('actions.session.aria', { name: title }),
   672	            className: css.iconButton,
   673	          })}
   674	          <span className={css.rowQuickActions}>
   675	            {renderSlot('sidebar.workspaces.session.row.action', { sessionId: node.id, displayTitle: row.title })}
   676	          </span>
   677	        </span>
   678	      )}
   679	    </div>
   680	  )
   681	  return (
   682	    <HoverCard
   683	      anchor={ownRow}
   684	      content={<SessionHoverContent
   685	        node={node}
   686	        cwd={row.cwd === undefined ? undefined : abbreviateHomePath(row.cwd, home)}
   687	        now={now}
   688	        renderSlot={renderSlot}
   689	        t={t}
   690	      />}
   691	      openDelayMs={800}
   692	      grouped
   693	      disabled={menuOpen || drag?.active === true}
   694	      copyText={row.blank || row.title === '' ? undefined : row.title}
   695	      copyLabel={t('copy')}
   696	      copiedLabel={t('hover.copied')}
   697	    />
   698	  )
   699	}
