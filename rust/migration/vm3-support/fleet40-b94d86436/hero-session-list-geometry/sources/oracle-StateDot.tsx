     1	import clsx from 'clsx'
     2	import css from './StateDot.module.css'
     3	import { IconCheckOutlineRegular } from './icons/index.tsx'
     4	
     5	/**
     6	 * State semantic: green done / amber user-attention / tertiary-grey loading /
     7	 * red error / neutral-grey idle for a tracked subject with nothing in progress.
     8	 */
     9	export type StateDotState = 'done' | 'warning' | 'ongoing' | 'error' | 'idle'
    10	
    11	/**
    12	 * Pin the loader's CSS animations to document time zero. A CSS animation starts
    13	 * when its element is inserted and restarts when the element is moved or shown
    14	 * again, so loaders started at different moments rotate out of phase; one shared
    15	 * start time keeps every visible loader in step. Mount pins the first start; the
    16	 * element's own `animationstart` listener pins each restart.
    17	 * @param element - the mounted loader, or null on unmount.
    18	 */
    19	function syncSpinner(element: SVGSVGElement | null): void {
    20	  if (element === null) return
    21	  pinSpinner(element)
    22	  element.addEventListener('animationstart', () => { pinSpinner(element) })
    23	}
    24	
    25	/**
    26	 * Set every CSS animation in the loader's subtree to start at document time zero.
    27	 * @param element - the mounted loader.
    28	 */
    29	function pinSpinner(element: SVGSVGElement): void {
    30	  // jsdom (the unit lane) implements no Web Animations despite lib.dom's
    31	  // non-optional typing; the optional call leaves that lane unsynced.
    32	  const spinner = element as { getAnimations?: SVGSVGElement['getAnimations'] }
    33	  for (const animation of spinner.getAnimations?.({ subtree: true }) ?? []) animation.startTime = 0
    34	}
    35	
    36	/**
    37	 * Render a state dot.
    38	 * @param props.state - which of `done`, `warning`, `ongoing`, `error`, or `idle` to show.
    39	 * @param props.size - outer diameter in px; defaults to 14 for ongoing and 10 for solid states.
    40	 * @param props.className - extra class for layout placement.
    41	 * @param props.appearance - compact dot by default; step uses a filled check or hollow pending circle.
    42	 * @returns the dot element (aria-hidden; pair with text for accessibility).
    43	 */
    44	export function StateDot({ state, size, className, appearance = 'dot' }: {
    45	  state: StateDotState
    46	  size?: number | undefined
    47	  className?: string | undefined
    48	  appearance?: 'dot' | 'step'
    49	}) {
    50	  const edge = size ?? (state === 'ongoing' ? 14 : 10)
    51	  if (state === 'ongoing') {
    52	    return (
    53	      <svg
    54	        ref={syncSpinner}
    55	        className={clsx(css.spinner, className)}
    56	        data-state="ongoing"
    57	        width={edge}
    58	        height={edge}
    59	        viewBox="0 0 24 24"
    60	        aria-hidden="true"
    61	      >
    62	        <g className={css.spinnerMotion}>
    63	          <circle className={css.spinnerTrack} cx="12" cy="12" r="9.5" />
    64	          <circle className={css.spinnerArc} cx="12" cy="12" r="9.5" />
    65	        </g>
    66	      </svg>
    67	    )
    68	  }
    69	  return (
    70	    <span
    71	      className={clsx(appearance === 'step' ? css.step : css.dot, className)}
    72	      data-state={state}
    73	      style={{ width: edge, height: edge }}
    74	      aria-hidden="true"
    75	    >{appearance === 'step' && state === 'done' && <IconCheckOutlineRegular size={edge - 2} />}</span>
    76	  )
    77	}
