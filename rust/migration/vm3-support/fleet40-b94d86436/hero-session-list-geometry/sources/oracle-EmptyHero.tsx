     1	// The composer remains in ConversationRoot so switching out of the blank-draft
     2	// phase does not remount its textarea.
     3	
     4	import { useState } from 'react'
     5	import type { ReactNode, RefObject } from 'react'
     6	import {
     7	  FISH_LOGO_PATH, FISH_LOGO_VIEWBOX, IconChevronDownOutlineRegular, IconFolderCloseRegular, IconFolderOpenRegular,
     8	} from '@deepseek-ai/dsh-client-ui-primitives'
     9	import { workspaceTitleOf } from '@deepseek-ai/dsh-util-workspace-path'
    10	import type { ConversationContentProps } from '../contract/slots.ts'
    11	import css from './HeroShell.module.css'
    12	
    13	/** The owner's locale seat type, passed to hero chrome as a plain prop. */
    14	type HeroTranslate = ConversationContentProps['t']
    15	
    16	/**
    17	 * Basename label for the workspace chip (the shared derivation);
    18	 * separator-only paths echo the raw cwd.
    19	 * @param cwd - workspace directory path (non-empty).
    20	 * @returns chip label.
    21	 */
    22	export function workspaceLabel(cwd: string): string {
    23	  const base = workspaceTitleOf(cwd)
    24	  return base !== '' ? base : cwd
    25	}
    26	
    27	/**
    28	 * The workspace chip (folder + label + chevron), always interactive: before
    29	 * the first message the workspace stays switchable — picking another one
    30	 * moves the New Session flow to that workspace's blank session. Without a
    31	 * label the chip renders its placeholder state: closed folder + the
    32	 * "Choose workspace" call to action.
    33	 * @param props.label - chip label (see {@link workspaceLabel}); omitted → placeholder.
    34	 * @param props.menuOpen - menu expansion echo.
    35	 * @param props.onClick - menu toggle.
    36	 * @returns the chip button element.
    37	 */
    38	export function WorkspaceChip({ buttonRef, label, menuOpen = false, onClick, t }: {
    39	  buttonRef?: RefObject<HTMLButtonElement>
    40	  label?: string | undefined
    41	  menuOpen?: boolean
    42	  onClick?: () => void
    43	  t: HeroTranslate
    44	}) {
    45	  return (
    46	    <button
    47	      ref={buttonRef}
    48	      type="button"
    49	      className={css.workspace}
    50	      aria-label={t('hero.chooseWorkspace')}
    51	      aria-haspopup="menu"
    52	      aria-expanded={menuOpen}
    53	      onClick={onClick}
    54	    >
    55	      {label === undefined
    56	        ? <IconFolderCloseRegular className={css.folder} size={16} />
    57	        : <IconFolderOpenRegular className={css.folder} size={16} />}
    58	      <span className={css.workspaceLabel}>{label ?? t('hero.chooseWorkspace')}</span>
    59	      <IconChevronDownOutlineRegular className={css.chevron} size={12} />
    60	    </button>
    61	  )
    62	}
    63	
    64	/** Hero chrome props. The workspace row rides the InputBar accessory hole, not here. */
    65	export interface HeroShellProps {
    66	  /** The owner's locale seat, passed down as a plain prop. */
    67	  t: HeroTranslate
    68	  /** Authorized renderer for the hero brand-mark slot. */
    69	  renderSlot: ConversationContentProps['renderSlot']
    70	  /** Text shown instead of the default headline and preview badge. */
    71	  headline?: string | undefined
    72	  /** Overlay content after the stack (modals). */
    73	  children?: ReactNode
    74	}
    75	
    76	/* Hover swim morph targets: the resting FISH_LOGO_PATH with weighted
    77	   regional deformation baked in (generated programmatically — parse the
    78	   path's absolute M/C/L/Z commands, displace points with smoothstep falloff
    79	   weights, emit the same command structure so SMIL can interpolate `d`
    80	   between them). Tail: rotation about (15.6, 5.2) with weight growing toward
    81	   the tail tip (x>15, y<8.5) — UP -7°, DOWN +6°. Mouth/fin swoosh: a bend,
    82	   not a rotation — vertical lift with weight-squared falloff from the body
    83	   anchor (14.1, 15.0), so the near end stays seated and the mouth corner
    84	   sweeps most, a smile lift (UP -0.7 units at the tip, DOWN +0.5). The eye
    85	   subpaths carry zero weight and stay fixed. */
    86	const HERO_SWIM_UP_PATH =
    87	  'M22.403 0.567C22.145 0.477 22.068 0.718 21.939 0.85C21.895 0.893 21.86 0.947 21.824 0.997C21.515 1.421 21.13 1.721 20.591 1.77C19.829 1.867 19.221 2.244 18.712 2.958C18.535 2.227 18.116 1.839 17.516 1.626C17.203 1.506 16.887 1.379 16.663 1.064C16.508 0.839 16.462 0.581 16.383 0.329C16.332 0.176 16.283 0.02 16.121 -0.002C15.944 -0.029 15.875 0.133 15.805 0.269C15.52 0.822 15.408 1.43 15.42 2.046C15.449 3.432 16.031 4.532 17.202 5.274C17.337 5.356 17.374 5.445 17.335 5.582C17.261 5.862 17.169 6.134 17.086 6.413C17.032 6.59 16.952 6.63 16.764 6.558C16.118 6.301 15.562 5.909 15.074 5.433C14.248 4.633 13.5 3.751 12.568 3.06C12.349 2.898 12.13 2.748 11.903 2.605C10.952 1.682 12.028 0.923 12.277 0.833C12.537 0.739 12.367 0.416 11.526 0.42C10.684 0.424 9.914 0.706 8.933 1.081C8.789 1.138 8.638 1.179 8.484 1.213C7.593 1.044 6.668 1.006 5.702 1.115C3.883 1.318 2.43 2.178 1.362 3.646C0.079 5.41 -0.223 7.415 0.147 9.506C0.535 11.71 1.66 13.535 3.389 14.962C5.181 16.441 7.246 17.166 9.601 17.027C11.032 16.944 12.624 16.753 14.421 15.232C14.874 15.458 15.35 15.548 16.138 15.615C16.746 15.672 17.331 15.585 17.784 15.491C18.493 15.341 18.444 14.684 18.188 14.564C16.108 13.595 16.565 13.989 16.15 13.67C17.206 12.42 18.82 10.198 19.363 7.086C19.421 6.709 19.484 6.171 19.469 5.866C19.458 5.681 19.493 5.604 19.681 5.556C20.199 5.412 20.691 5.172 21.125 4.806C22.366 3.824 22.758 2.554 22.708 1.1C22.7 0.878 22.649 0.654 22.403 0.567ZM11.175 14.451C9.159 12.726 8.182 12.088 7.778 12.067C7.401 12.047 7.469 12.505 7.552 12.807C7.639 13.103 7.752 13.313 7.91 13.581C8.02 13.758 8.095 14.01 7.801 14.16C7.152 14.487 6.023 13.806 5.97 13.772C4.657 12.85 3.559 11.766 2.785 10.369C2.037 9.025 1.603 7.583 1.532 6.044C1.513 5.672 1.622 5.541 1.992 5.473C2.479 5.383 2.981 5.364 3.468 5.436C5.525 5.736 7.276 6.675 8.744 8.323C9.582 9.299 10.216 10.425 10.869 11.496C11.563 12.592 12.31 13.603 13.262 14.414C13.598 14.696 13.866 14.91 14.123 15.068C13.349 15.154 12.058 15.167 11.175 14.452L11.175 14.451ZM12.141 8.26C12.141 8.095 12.273 7.963 12.439 7.963C12.476 7.963 12.511 7.971 12.541 7.982C12.582 7.997 12.62 8.019 12.65 8.053C12.704 8.106 12.733 8.181 12.733 8.26C12.733 8.425 12.601 8.556 12.435 8.556C12.27 8.556 12.141 8.425 12.141 8.26ZM15.142 9.799C14.949 9.878 14.757 9.945 14.572 9.953C14.284 9.968 13.972 9.851 13.802 9.709C13.537 9.487 13.348 9.363 13.27 8.977C13.236 8.812 13.255 8.556 13.284 8.41C13.352 8.094 13.277 7.892 13.055 7.708C12.873 7.558 12.643 7.516 12.39 7.516C12.296 7.516 12.209 7.475 12.145 7.441C12.039 7.389 11.952 7.257 12.035 7.096C12.062 7.043 12.19 6.916 12.22 6.893C12.563 6.698 12.96 6.762 13.326 6.908C13.665 7.047 13.922 7.302 14.292 7.663C14.669 8.098 14.738 8.218 14.953 8.545C15.123 8.801 15.277 9.063 15.383 9.364C15.447 9.551 15.364 9.705 15.142 9.799Z'
    88	const HERO_SWIM_DOWN_PATH =
    89	  'M23.271 2.216C23.039 2.071 22.91 2.287 22.755 2.388C22.703 2.42 22.656 2.464 22.61 2.505C22.214 2.848 21.771 3.054 21.225 2.956C20.412 2.784 19.68 2.919 19.005 3.435C18.92 2.663 18.493 2.157 17.808 1.798C17.446 1.621 17.08 1.449 16.83 1.111C16.656 0.872 16.611 0.612 16.524 0.354C16.469 0.198 16.414 0.039 16.223 0.009C16.017 -0.024 15.936 0.137 15.856 0.271C15.539 0.822 15.418 1.43 15.429 2.046C15.454 3.432 16.041 4.538 17.196 5.36C17.325 5.456 17.356 5.547 17.312 5.674C17.229 5.936 17.134 6.191 17.051 6.454C16.999 6.623 16.921 6.659 16.738 6.58C16.107 6.306 15.56 5.909 15.074 5.433C14.248 4.633 13.5 3.751 12.568 3.06C12.349 2.898 12.13 2.748 11.903 2.605C10.952 1.682 12.028 0.923 12.277 0.833C12.537 0.739 12.367 0.416 11.526 0.42C10.684 0.424 9.914 0.706 8.933 1.081C8.789 1.138 8.638 1.179 8.484 1.213C7.593 1.044 6.668 1.006 5.702 1.115C3.883 1.318 2.43 2.178 1.362 3.646C0.079 5.41 -0.223 7.415 0.147 9.506C0.535 11.71 1.66 13.535 3.389 14.962C5.181 16.441 7.246 17.166 9.601 17.027C11.032 16.944 12.624 16.753 14.421 15.232C14.874 15.458 15.35 15.548 16.138 15.615C16.746 15.672 17.331 15.585 17.784 15.491C18.493 15.341 18.444 14.684 18.188 14.564C16.108 13.595 16.565 13.989 16.15 13.67C17.206 12.42 18.82 10.198 19.278 7.246C19.318 6.948 19.375 6.534 19.371 6.293C19.371 6.145 19.411 6.092 19.597 6.098C20.113 6.109 20.619 6.051 21.096 5.891C22.503 5.375 23.169 4.232 23.448 2.804C23.49 2.586 23.491 2.356 23.271 2.216ZM11.175 14.49C9.159 13.005 8.182 12.567 7.778 12.621C7.401 12.673 7.469 13.087 7.552 13.354C7.639 13.619 7.752 13.797 7.91 14.024C8.02 14.175 8.095 14.406 7.801 14.609C7.152 15.063 6.023 14.63 5.97 14.609C4.657 13.941 3.559 12.965 2.785 11.569C2.037 10.225 1.603 8.783 1.532 7.244C1.513 6.872 1.622 6.741 1.992 6.673C2.479 6.583 2.981 6.564 3.468 6.636C5.525 6.936 7.276 7.843 8.744 9.163C9.582 9.888 10.216 10.783 10.869 11.679C11.563 12.659 12.31 13.617 13.262 14.415C13.598 14.696 13.866 14.91 14.123 15.068C13.349 15.155 12.058 15.177 11.175 14.491L11.175 14.49ZM12.141 8.26C12.141 8.095 12.273 7.963 12.439 7.963C12.476 7.963 12.511 7.971 12.541 7.982C12.582 7.997 12.62 8.019 12.65 8.053C12.704 8.106 12.733 8.181 12.733 8.26C12.733 8.425 12.601 8.556 12.435 8.556C12.27 8.556 12.141 8.425 12.141 8.26ZM15.142 9.799C14.949 9.878 14.757 9.945 14.572 9.953C14.284 9.968 13.972 9.851 13.802 9.709C13.537 9.487 13.348 9.363 13.27 8.977C13.236 8.812 13.255 8.556 13.284 8.41C13.352 8.094 13.277 7.892 13.055 7.708C12.873 7.558 12.643 7.516 12.39 7.516C12.296 7.516 12.209 7.475 12.145 7.441C12.039 7.389 11.952 7.257 12.035 7.096C12.062 7.043 12.19 6.916 12.22 6.893C12.563 6.698 12.96 6.762 13.326 6.908C13.665 7.047 13.922 7.302 14.292 7.663C14.669 8.098 14.738 8.218 14.953 8.545C15.123 8.801 15.277 9.063 15.383 9.364C15.447 9.551 15.364 9.705 15.142 9.799Z'
    90	
    91	/**
    92	 * The hero fish (34px wide), static at rest. Hovering swims the whale in
    93	 * place: a gentle head-up sway (CSS, on the hitbox hover) while the body
    94	 * itself morphs — SMIL interpolates `d` through the tail-up and tail-down
    95	 * targets on the same 1.6s period, so the tail wags and the fin flutters in
    96	 * real curve deformation. Decorative — hidden from the accessibility tree;
    97	 * reduced motion keeps the static filled logo on hover (sampled at
    98	 * mouseenter; a mid-hover preference change takes effect on the next enter).
    99	 * @param props.hovering - driven by the hitbox parent's pointer state.
   100	 * @returns the fish svg element.
   101	 */
   102	function HeroFish({ hovering }: { hovering: boolean }) {
   103	  return (
   104	    <svg
   105	      className={css.fish}
   106	      width={34}
   107	      height={(34 * FISH_LOGO_VIEWBOX.height) / FISH_LOGO_VIEWBOX.width}
   108	      viewBox={`0 0 ${FISH_LOGO_VIEWBOX.width} ${FISH_LOGO_VIEWBOX.height}`}
   109	      fill="none"
   110	      aria-hidden="true"
   111	    >
   112	      <path d={FISH_LOGO_PATH} fill="currentColor">
   113	        {hovering && (
   114	          <animate
   115	            attributeName="d"
   116	            values={`${FISH_LOGO_PATH};${HERO_SWIM_UP_PATH};${FISH_LOGO_PATH};${HERO_SWIM_DOWN_PATH};${FISH_LOGO_PATH}`}
   117	            keyTimes="0;0.35;0.55;0.75;1"
   118	            calcMode="spline"
   119	            keySplines="0.45 0 0.55 1;0.45 0 0.55 1;0.45 0 0.55 1;0.45 0 0.55 1"
   120	            dur="1.6s"
   121	            repeatCount="indefinite"
   122	          />
   123	        )}
   124	      </path>
   125	    </svg>
   126	  )
   127	}
   128	
   129	/**
   130	 * Render the hero chrome (headline only; no composer, no workspace row).
   131	 * @param props - see {@link HeroShellProps}.
   132	 * @returns the centered hero element tree.
   133	 */
   134	export function HeroShell({ t, renderSlot, headline, children }: HeroShellProps) {
   135	  const [hovering, setHovering] = useState(false)
   136	  return (
   137	    <div className={css.root}>
   138	      <div className={css.stack}>
   139	        <div className={css.headline}>
   140	          {/* figma 34:10412: fish 34×25 leading the headline, gap 10. */}
   141	          <span
   142	            className={css.fishHitbox}
   143	            onPointerEnter={(event) => {
   144	              if (event.pointerType !== 'touch'
   145	                && window.matchMedia('(hover: hover) and (prefers-reduced-motion: no-preference)').matches) {
   146	                setHovering(true)
   147	              }
   148	            }}
   149	            onPointerLeave={() => { setHovering(false) }}
   150	          >
   151	            {renderSlot('conversation.hero.brand.mark', { size: 34, className: css.fish }, {
   152	              fallback: <HeroFish hovering={hovering} />,
   153	            })}
   154	          </span>
   155	          <span className={css.titleGroup}>
   156	            {/* Own element: keeps the headline text addressable apart from the badge. */}
   157	            <span>{headline ?? t('hero.headline')}</span>
   158	            {headline === undefined && <span className={css.previewBadge}>{t('hero.preview')}</span>}
   159	          </span>
   160	        </div>
   161	        <div className={css.body}>
   162	          {/* The composer remains mounted outside this component. */}
   163	        </div>
   164	      </div>
   165	      {children}
   166	    </div>
   167	  )
   168	}
