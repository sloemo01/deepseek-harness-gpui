# GPUI keyframe animations to port

Every CSS `@keyframes` rule in the oracle (TS client, excluding tests): 68 rules, 62 unique names. Each one must be reproduced in `rust/apps/dsh-gpui-web` with the same duration, easing, delay, iteration count and keyframe values. Read the `animation:` declaration that uses the name in the same CSS file to get those timing values.

The per-animation headings use `## [x]` for checked entries and `## [ ]` for entries that still need implementation or verification. The current tally is 32 checked and 37 unchecked headings; it excludes the motion checklist below.

Next in visible order: finish both marquee comparisons, then mount the turn navigator with older-history jumps and verify its busy pulse and preview. Check the running indicator for typing-dot behavior separately. The Rust host already exposes terminal endpoints, but GPUI Web needs a terminal panel before cursor blink can be compared. Then verify question copy-toggle overflow, phased menus, onboarding `borderSweep`, dock hints, `pageEnter`/`zoneIn`, and remaining skeletons. Use the same workspace in both clients and capture intermediate and settled frames, including the reduced-motion behavior where applicable.

To do each one:
1. Read the keyframes and their `animation:` usage.
2. Implement it with GPUI `with_animation` and an easing that matches.
3. Respect `prefers-reduced-motion` where the CSS does.
4. Compare it frame by frame against the TS UI.

## Motion outside CSS keyframes

- [ ] [CSS transitions and smooth scrolling declarations](GPUI-CSS-TRANSITIONS.md): match each selector's state changes, timing, and media conditions.
- [ ] Preview source chooser: [embedded CSS](../../packages/experimental/webworker-runtime/src/client/source-chooser.ts) transitions option background and border and submit background over 120 ms with `ease`; disabled under reduced motion.
- [ ] Home logo SVG morph: [EmptyHero](../../packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx) mounts the path animation on pointer enter when hover and motion are supported. Base → up → base → down → base at 0%, 35%, 55%, 75%, 100%; 1.6 s infinite with `cubic-bezier(0.45, 0, 0.55, 1)` per segment.
- [ ] Home whale breach: [blank-home click](../../packages/client/ui-brand-official/src/client/home-whale/PixelWhale.tsx) starts a canvas animation backed by sprite atlas and procedural artwork; [24 fps for 5.7 s](../../packages/client/ui-brand-official/src/client/home-whale/artwork.ts), linear clock with [fade envelope](../../packages/client/ui-brand-official/src/client/home-whale/renderer.ts); reduced motion suppresses playback.
- [ ] Notification promotion: [dismissal](../../packages/client/ui-account-notifications/src/client/notice-transition.ts) animates surviving cards from measured old rectangles to the updated transforms, 250 ms ease-out; disabled when card transitions are disabled.
- [ ] Animated rows: [insertions and removals](../../packages/client/ui-primitives/src/AnimatedRows.tsx) fade in or out over 100 ms and reused rows translate to new positions over 200 ms, all ease-out; disabled under reduced motion.
- [ ] Desktop onboarding exit: [continue](../../packages/client/ui-settings-account/src/client/DesktopOnboarding.tsx) fades opacity 1 → 0 over 40 ms ease-out; reduced motion exits immediately.
- [ ] Inspector changed cell: [value change](../../packages/experimental/session-inspector/src/client/views/InspectorTable.tsx) flashes background from the change color to transparent over 700 ms linear; skipped under reduced motion.
- [ ] Inspector row reveal: [navigation](../../packages/experimental/session-inspector/src/client/views/chat-node/reveal.ts) centers the requested row, waits for scroll to settle, then animates overlay opacity 0.65 → 0.1 → 0.5 → 0 over 700 ms linear; reduced motion skips the pulse.
- [ ] Transcript flow: [coordinated collapse and reveal](../../packages/client/ui-chat/src/client/chat/flow-motion.ts) blends height and margin with smoothstep over 110 ms after a 50 ms delay; closing nontraveling rows fade linearly over the first 70 ms. Reduced motion applies final state immediately.
- [ ] Transcript follow: [active bottom follow](../../packages/client/ui-chat/src/client/chat/use-scroll-follow.ts) uses browser-defined smooth scroll when growth moves the floor; it retargets ongoing motion and jumps when near the floor or motion is reduced.
- [ ] Navigation scroll: [trajectory rows](../../packages/client/ui-trajectory/src/client/TrajectoryTable.tsx) and [plugin search hits](../../packages/client/ui-plugin-manager/src/client/PluginManagerPage.tsx) request browser-defined smooth scroll to the destination.
- [ ] Floating dock return: [overscrolled release](../../packages/client/ui-dockkit/src/components/FloatLayer.tsx) uses a [damped spring](../../packages/client/ui-dockkit/src/engine/spring.ts) with undamped period 0.32 s, damping ratio 0.72, and 900 ms maximum; reduced motion snaps to the target.
- [ ] Sidebar drag scroll: [drag near an edge](../../packages/client/ui-sidebar/src/client/scroll-handoff.ts) drives scroll every frame with speed ramped over up to 48 px and capped at 1 px/ms, frame step capped at 50 ms; stops when the drag goes stale after 600 ms.
- [ ] Voice level and waveform: [device preview](../../packages/experimental/client-ui-voice-input/src/client/MicrophonePicker.tsx) samples amplitude every animation frame and lights eight bars on a −60–0 dB scale; [recording waveform](../../packages/experimental/client-ui-voice-input/src/client/Waveform.tsx) shifts 80 samples at 50 ms intervals. Both are live input displays with no easing or reduced-motion override.
- [ ] Terminal dependency motion: the [sidebar terminal](../../packages/client/ui-sidebar-terminal/src/client/terminal.tsx) enables xterm 6 cursor blink and imports its stylesheet. Xterm generates block, bar, and underline blink keyframes in `DomRenderer.ts`: focused cursor only, 1 s `step-end` infinite, visibility changes at 50%. Its scrollbars fade opacity in over 100 ms linear and out over 800 ms linear when the fade class is present. Neither implementation sets a reduced-motion override.

Polling, render batching, and timers that only update clock text are not interpolated motion. The tracked PNG, WebP, GIF, and SVG search found one self-animated image, the running whale APNG below; the home whale WebP is a static atlas driven by the canvas renderer. Dependency-generated motion beyond the imported terminal renderer still needs a usage audit before this inventory is complete.

## [ ] `spin` — `apps/desktop/renderer/policy-login-loading.html:32`

Used by:
```css
30:        animation: spin 1s linear infinite;
```
Keyframes:
```css
      @keyframes spin { to { transform: rotate(360deg); } }
```

## [ ] `reload-spin` — `apps/desktop/renderer/update-dialog.css:41`

Used by:
```css
40:button[aria-busy="true"]::before { content: ""; width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: reload-spin 800ms linear infinite; }
```
Keyframes:
```css
@keyframes reload-spin { to { transform: rotate(360deg); } }
```

## [ ] `seat-icon-in` — `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:73`

Used by:
```css
70:  animation: seat-icon-in 0.15s cubic-bezier(0.16, 1, 0.3, 1) both;
```
Keyframes:
```css
@keyframes seat-icon-in {
  from {
    opacity: 0;
    transform: scale(0.5);
  }

  to {
    opacity: 1;
    transform: scale(1);
  }
}
```

## [ ] `seat-char-in` — `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:99`

Used by:
```css
96:  animation: seat-char-in 0.4s ease-out forwards;
```
Keyframes:
```css
@keyframes seat-char-in {
  from {
    opacity: 0;
    transform: translateY(4px);
  }

  to {
    opacity: 1;
    transform: none;
  }
}
```

## [ ] `fade-in` — `packages/client/ui-attachment/src/DropOverlay.module.css:16`

Used by:
```css
13:  animation: fade-in 160ms ease-out;
```
Keyframes:
```css
@keyframes fade-in {
  from { opacity: 0; }
  to { opacity: 1; }
}
```

## [x] `file-card-spin` — `packages/client/ui-attachment/src/FileCard.module.css:39`

Pending file cards render a 20 px ring with a 2 px stroke and a quarter-circle opening, rotating once per 800 ms linearly, with no delay or reduced-motion override. Paired held-upload frames: `phase8-fresh-UxrWOx/{light,dark}/file-upload-{a,b}-paired.png`; dark reduced-motion frames: `phase8-fresh-quZQtM/dark/file-upload-{a,b}-paired.png`. These samples are not phase-aligned.

Used by:
```css
36:  animation: file-card-spin 0.8s linear infinite;
```
Keyframes:
```css
@keyframes file-card-spin {
  to { transform: rotate(360deg); }
}
```

## [x] `file-card-progress` — `packages/client/ui-attachment/src/FileCard.module.css:166`

A 35%-width bar sweeps from −70% to 220% of its own width in 1200 ms, alternates indefinitely with CSS `ease-in-out`, and has no delay or reduced-motion override. A computable upload total switches to a stationary bar whose width is the transferred fraction. Paired indeterminate frames: `phase8-fresh-3GLkJO/{light,dark}/file-upload-{a,b}-paired.png`; reduced motion: `phase8-fresh-0VCNDB/dark/file-upload-{a,b}-paired.png`. The GPUI determinate samples at 25% and 75% are in `phase8-fresh-7HXCnD/light/file-determinate-{25,75}-gpui.png`.

Used by:
```css
159:  animation: file-card-progress 1.2s ease-in-out infinite alternate;
```
Keyframes:
```css
@keyframes file-card-progress {
  from { transform: translateX(-70%); }
  to { transform: translateX(220%); }
}
```

## [ ] `spinner-rotate` — `packages/client/ui-attachment/src/MessageImage.module.css:93`

Used by:
```css
90:  animation: spinner-rotate 0.9s linear infinite;
```
Keyframes:
```css
@keyframes spinner-rotate {
  to { transform: rotate(360deg); }
}
```

## [x] `image-upload-progress` — `packages/client/ui-attachment/src/client/ComposerAttachments.module.css:79`

GPUI Web displays a 35%-width bar on the uploading image thumbnail. It alternates every 1200 ms with CSS `ease-in-out` and no delay. Reduced motion leaves the bar stationary; when the byte total is known, the uploaded fraction sets the stationary width. Paired indeterminate captures: `phase8-fresh-azT4kr/{light,dark}/image-upload-{a,b}-paired.png`; dark reduced motion: `phase8-fresh-xyCPI4/dark/image-upload-{a,b}-paired.png`.

Used by:
```css
72:  animation: image-upload-progress 1.2s ease-in-out infinite alternate;
```
Keyframes:
```css
@keyframes image-upload-progress {
  from { transform: translateX(-70%); }
  to { transform: translateX(220%); }
}
```

## [ ] `running-enters-slot` — `packages/client/ui-chat/src/client/chat/ChatView.module.css:189`

When admitted steering becomes the last transcript row before the running status, GPUI animates the status for 140 ms with no delay, once. At 35 ms the oracle measured −10.2395 px translation and 0.975803 opacity. In Parity workspace, the paired `steering-{mid,settled}-paired.png` frames in `phase8-fresh-yNFoUf/light/` and `phase8-fresh-LcKCrX/dark/` show the status moving. The earlier dark reduced-motion pair in `phase8-fresh-4LLWRn/dark/` shows the static slot. The oracle also suppresses the animation during input folding, which GPUI does not yet port. The captured GPUI background-job rows change the absolute transcript placement, so these frames compare movement relative to the admitted bubble.

Used by:
```css
176:    animation: running-enters-slot 140ms cubic-bezier(0.2, 0.8, 0.2, 1);
```
Keyframes:
```css
@keyframes running-enters-slot {
  from {
    opacity: 0;
    translate: 0 calc(-44px - var(--dsh-content-font-delta, 0px));
  }
  40% {
    opacity: 1;
  }
}
```

## [ ] `dsh-turn-preview-enter` — `packages/client/ui-chat/src/client/chat/TurnNavigator.module.css:197`

Used by:
```css
174:  animation: dsh-turn-preview-enter 120ms ease-out;
```
Keyframes:
```css
@keyframes dsh-turn-preview-enter {
  from { opacity: 0; transform: translateX(-4px); }
  to { opacity: 1; transform: translateX(0); }
}
```

## [ ] `dsh-turn-mark-busy` — `packages/client/ui-chat/src/client/chat/TurnNavigator.module.css:202`

Selecting an unloaded turn starts the 1000 ms pulse while the jump loads older history. It repeats without delay and stops when the jump settles or is cancelled; reduced motion disables it. GPUI Web does not mount the shared Rust turn navigator, so it has no exposed unloaded-turn jump to exercise.

Used by:
```css
124:  animation: dsh-turn-mark-busy 1s ease-in-out infinite;
```
Keyframes:
```css
@keyframes dsh-turn-mark-busy {
  0%,
  100% { opacity: 1; }
  50% { opacity: 0.35; }
}
```

## [x] `hero-fish-swim` — `packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css:101`

Used by:
```css
118:    animation: hero-fish-swim 1.6s ease-in-out infinite;
```
Keyframes:
```css
@keyframes hero-fish-swim {
  0%,
  100% {
    transform: none;
  }

  35% {
    transform: rotate(-4deg) translate(-0.4px, -0.9px);
  }

  70% {
    transform: rotate(1.6deg) translate(0.3px, 0.2px);
  }
}
```

## [x] `input-pending` — `packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:177` (unused)

The stylesheet defines the pending dot, but the oracle never mounts its class. Adjudicating and submitting lock the editor without mounting a pending animation; GPUI likewise does not add one.

Used by:
```css
174:  animation: input-pending 1s ease-in-out infinite alternate;
```
Keyframes:
```css
@keyframes input-pending {
  from { opacity: 0.35; }
  to { opacity: 1; }
}
```

## [x] `input-sending` — `packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:443`

The spinner is active while the prompt request awaits acceptance. Both clients keep the full primary fill and rotate linearly without delay, in 800 ms normally and 2400 ms under reduced motion. Paired samples: `phase8-fresh-NVT6CV/{light,dark}/composer-sending-{a,b}-paired.png`; reduced motion: `phase8-fresh-clR7YL/dark/composer-sending-{a,b}-paired.png`. The samples show rotation, not phase-aligned pixels.

Used by:
```css
434:  animation: input-sending 800ms linear infinite;
```
Keyframes:
```css
@keyframes input-sending {
  to { transform: rotate(360deg); }
}
```

## [ ] `dockHintIn` — `packages/client/ui-dockkit/src/components/dockkit.module.css:710`

On entry to the center drop target, GPUI eases the card's opacity and paint scale together for 140 ms with no delay. The scale applies to the outline, glyph and label without changing layout. Paired 70 ms captures in Parity workspace: `phase8-fresh-y50gM1/{light,dark}/dock-motion-mid-paired.png`; dark reduced motion: `phase8-fresh-fsncN3/dark/dock-motion-mid-paired.png`. The oracle plays the entrance in both motion preferences. The side drop zones and center card artwork remain unmatched.

Used by:
```css
681:  animation: dockHintIn 140ms ease-out;
```
Keyframes:
```css
@keyframes dockHintIn {
  from {
    opacity: 0;
    transform: scale(0.98);
  }

  to {
    opacity: 1;
    transform: none;
  }
}
```

## [ ] `dockScrimIn` — `packages/client/ui-dockkit/src/components/dockkit.module.css:724`

The same captures show the scrim fading without shrinking. GPUI still reveals more of the unblurred pane content at the midpoint than the oracle.

Used by:
```css
626:  animation: dockScrimIn 140ms ease-out;
```
Keyframes:
```css
@keyframes dockScrimIn {
  from {
    opacity: 0;
  }

  to {
    opacity: 1;
  }
}
```

## [x] `dsh-menu-skeleton` — `packages/client/ui-input-trigger/src/client/MenuView.module.css:222`

The pending file-reference group pulses both skeleton bars; populated groups retain their rows instead. Paired light and dark captures are `phase8-fresh-UdNbCz/{light,dark}/reference-skeleton-{0,1,2,3}-paired.png` in the worker evidence directory. The snapshots show the pulse but are not phase-aligned.

Used by:
```css
219:  animation: dsh-menu-skeleton 2s cubic-bezier(0.36, 0, 0.64, 1) infinite;
```
Keyframes:
```css
@keyframes dsh-menu-skeleton {
  0% { opacity: 1; }
  40% { opacity: 0.6; }
  80%, 100% { opacity: 1; }
}
```

## [ ] `dsh-plugin-highlight` — `packages/client/ui-plugin-manager/src/client/PluginManagerPage.module.css:351`

Used by:
```css
348:  animation: dsh-plugin-highlight 2400ms ease-out;
```
Keyframes:
```css
@keyframes dsh-plugin-highlight {
  0%,
  55% {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--dsw-alias-state-business-primary) 40%, transparent);
  }

  100% {
    box-shadow: 0 0 0 0 transparent;
  }
}
```

## [x] `dsh-plugin-skeleton` — `packages/client/ui-plugin-manager/src/client/PluginManagerPage.module.css:544`

The GPUI plugin list pulses while inventory loads and stays static when reduced motion is enabled. Paired samples at 0, 400, 800, and 1800 ms are in `phase8-fresh-ezdJc2/{light,dark}/plugin-skeleton-{full,mid,low,hold}-paired.png`; the reduced-motion pair is in `phase8-fresh-9G8dW9/dark/plugin-skeleton-mid-paired.png`. The pulse matches across the sampled phases; the skeleton heading width and row positions differ.

Used by:
```css
517:  animation: dsh-plugin-skeleton 2s cubic-bezier(0.36, 0, 0.64, 1) infinite;
```
Keyframes:
```css
@keyframes dsh-plugin-skeleton {
  0% { opacity: 1; }
  40% { opacity: 0.6; }
  80%, 100% { opacity: 1; }
}
```

## [x] `dsh-market-skeleton` — `packages/client/ui-plugin-market/src/client/DiscoverSection.module.css:446`

The Discover loading placeholders pulse every 2,000 ms without delay, easing each interval independently and holding full opacity from 80% to 100%. Reduced motion holds full opacity without animating. The opt-in Discover tab rendered the pulse in both clients while the index list request was held in Parity workspace: `phase8-fresh-kaqv5S/light/discover-loading-{a,b}-paired.png`, `phase8-fresh-CxleMj/dark/discover-loading-{a,b}-paired.png`; reduced motion: `phase8-fresh-AceKzP/dark/discover-loading-{a,b}-paired.png`. These frames are not synchronized to the same animation timestamp.

Used by:
```css
429:  animation: dsh-market-skeleton 2s cubic-bezier(0.36, 0, 0.64, 1) infinite;
```
Keyframes:
```css
@keyframes dsh-market-skeleton {
  0% { opacity: 1; }
  40% { opacity: 0.6; }
  80%, 100% { opacity: 1; }
}
```

## [x] `indicator-enter` — `packages/client/ui-primitives/src/ConnectionIndicator.module.css:29`

The reconnect pill enters and leaves in 150 ms with CSS ease-out and no delay. Reduced motion removes both fades. A socket disconnect and recovery in the same selected Parity workspace exercised both fades: `phase8-fresh-JnUsnZ/{light,dark}/connection-{enter-mid,enter-settled,recovered,exit-mid,exit-cleared}-paired.png`; reduced motion: `phase8-fresh-gaoum9/dark/connection-{enter-mid,enter-settled,recovered,exit-mid,exit-cleared}-paired.png`. These are intermediate visual states, not phase-aligned pixel comparisons.

Used by:
```css
22:  animation: indicator-enter 150ms ease-out;
```
Keyframes:
```css
@keyframes indicator-enter {
  from {
    opacity: 0;
  }
}
```

## [x] `reveal-second-dot` — `packages/client/ui-primitives/src/ConnectionIndicator.module.css:100`

GPUI reserves the full ellipsis width and reveals each dot without shifting the label. Paired captures at the one-, two-, and three-dot phases are in `phase8-fresh-PP4usX/{light,dark}/connection-{one,two,three}-paired.png`. The dark reduced-motion captures in `phase8-fresh-V8SUpY/dark/` show all three dots throughout.

Used by:
```css
93:  animation: reveal-second-dot 1.5s step-end infinite;
```
Keyframes:
```css
@keyframes reveal-second-dot {
  0%, 33.32% { opacity: 0; }
  33.33%, 100% { opacity: 1; }
}
```

## [x] `reveal-third-dot` — `packages/client/ui-primitives/src/ConnectionIndicator.module.css:105`

Used by:
```css
97:  animation: reveal-third-dot 1.5s step-end infinite;
```
Keyframes:
```css
@keyframes reveal-third-dot {
  0%, 66.65% { opacity: 0; }
  66.66%, 100% { opacity: 1; }
}
```

## [x] `dsh-plugin-detail-skeleton` — `packages/client/ui-primitives/src/DetailDocument.module.css:59`

The GPUI bundle detail shows three pulsing bars while its document loads, with a static fallback for reduced motion. Paired Voice input captures at 0, 400, 800, and 1800 ms are in `phase8-fresh-bKylwX/{light,dark}/plugin-detail-skeleton-{full,mid,low,hold}-paired.png`; the reduced-motion pair is in `phase8-fresh-MYhTp1/dark/plugin-detail-skeleton-mid-paired.png`.

Used by:
```css
53:  animation: dsh-plugin-detail-skeleton 2s cubic-bezier(0.36, 0, 0.64, 1) infinite;
```
Keyframes:
```css
@keyframes dsh-plugin-detail-skeleton {
  0% { opacity: 1; }
  40% { opacity: 0.6; }
  80%, 100% { opacity: 1; }
}
```

## [ ] `dsh-marquee-arrive` — `packages/client/ui-primitives/src/Marquee.module.css:22`

Session titles and background-job command labels in GPUI Web drop the 12 px trailing fade when travel ends. Reduced motion shows the far edge immediately. Paired captures in the selected `Parity workspace`: sidebar `phase8-fresh-{OipxgQ/dark,rsFoMS/light,RoAnQu/dark}/marquee-{mid,arrived}-paired.png` (last pair reduced), and job rows `phase8-fresh-{2QsqFb/dark,AT4MyI/light}/jobs-marquee-{mid,arrived}-paired.png` (light pair reduced), under the GPUI worker evidence directory.

Used by:
```css
19:  animation: dsh-marquee-arrive 0s var(--dsh-marquee-duration) forwards;
```
Keyframes:
```css
@keyframes dsh-marquee-arrive {
  to { mask-image: linear-gradient(to right, transparent, #000 12px); }
}
```

## [ ] `dsh-marquee-travel` — `packages/client/ui-primitives/src/Marquee.module.css:32`

Both GPUI Web consumers animate once at 30 px/s, with no delay, when text overflows by more than 8 px. Leaving resets the text unless the session context menu holds it. The raw job captures above also include rest and return; the TypeScript job fixture measured 677 px of travel and 22,567 ms. After removing hidden trailing metadata from the sidebar's hovered layout, a dark recheck shows both title cells travel and return in `phase8-fresh-x7avnY/dark/marquee-{rest,mid,arrived,return}-title-paired.png`. Exact title-cell widths, phase-aligned job frames, context-menu hold, and touch input still need paired verification.

Used by:
```css
29:  animation: dsh-marquee-travel var(--dsh-marquee-duration) linear forwards;
```
Keyframes:
```css
@keyframes dsh-marquee-travel {
  to { transform: translateX(calc(-1 * var(--dsh-marquee-range))); }
}
```

## [x] `dsh-context-menu-in` — `packages/client/ui-primitives/src/MenuSurface.module.css:61`

The composer Add and slash suggestions mount an unphased `MenuSurface`; they do not play this keyframe. In both themes, paired checks on the empty composer and in-session composer show immediate opening, unmount on Escape, and no animation when typing `/` replaces the Add menu. Captures: `phase8-fresh-8uUHaU/{light,dark}/add-motion-{hero,session}-{open,dismiss,replace}-paired.png` in the worker evidence directory.

The shared conversation and sidebar context menu prepares for 20 ms before opening. It then fades from transparent to opaque once over 40 ms with CSS `ease-out` and no animation delay. Reduced motion retains preparation and skips the fade. Paired midpoint captures in Parity workspace are `phase8-fresh-lx5Tsc/{light,dark}/context-enter-mid-paired.png`; reduced motion: `phase8-fresh-CBqHPx/dark/context-enter-mid-paired.png` and `phase8-fresh-kJXTQa/light/context-enter-mid-paired.png`. These verify the fade, not exact menu content or material compositing.

Used by:
```css
54:.backing[data-menu-phase='enter'] { animation: dsh-context-menu-in var(--dsh-menu-enter) ease-out; }
```
Keyframes:
```css
@keyframes dsh-context-menu-in { from { opacity: 0; } to { opacity: 1; } }
```

## [x] `dsh-context-menu-out` — `packages/client/ui-primitives/src/MenuSurface.module.css:62`

The shared context menu fades from opaque to transparent once with CSS `ease-in` and no animation delay: 80 ms on dismissal, 10 ms on replacement. Reduced motion skips the fades. Right-clicking the Parity workspace row replaces the conversation More menu; Escape dismisses the active menu. Paired midpoint captures are `phase8-fresh-lx5Tsc/{light,dark}/context-{replacement,dismiss}-mid-paired.png`; reduced motion: `phase8-fresh-CBqHPx/dark/context-{replacement,dismiss}-mid-paired.png` and `phase8-fresh-kJXTQa/light/context-{replacement,dismiss}-mid-paired.png`. The captures verify the two fade phases, not exact material compositing or row placement.

Used by:
```css
58:.backing[data-menu-phase='replace'] { animation: dsh-context-menu-out var(--dsh-menu-dismiss) ease-in both; }
```
Keyframes:
```css
@keyframes dsh-context-menu-out { from { opacity: 1; } to { opacity: 0; } }
```

## [ ] `modalEnter` — `packages/client/ui-primitives/src/Modal.module.css:50`

The session Feedback card and backdrop each fade in over 200 ms with `cubic-bezier(0.4, 0, 0.2, 1)`. Reduced motion paints the final state immediately. Paired midpoint captures are `phase8-fresh-7iniX7/{light,dark}/feedback-modal-mid-paired.png` in the worker evidence directory. Other modal consumers remain unverified.

Used by:
```css
29:  animation: modalEnter var(--ds-transition-duration) var(--ds-ease-in-out);
47:  animation: modalEnter var(--ds-transition-duration) var(--ds-ease-in-out);
```
Keyframes:
```css
@keyframes modalEnter {
  from { opacity: 0; }
  to { opacity: 1; }
}
```

## [x] `dsh-state-dot-spin` — `packages/client/ui-primitives/src/StateDot.module.css:64`

Used by:
```css
44:  animation: dsh-state-dot-spin 1.5s linear infinite;
```
Keyframes:
```css
@keyframes dsh-state-dot-spin {
  to { transform: rotate(360deg); }
}
```

## [x] `dsh-state-dot-dash` — `packages/client/ui-primitives/src/StateDot.module.css:68`

Used by:
```css
61:  animation: dsh-state-dot-dash 1.5s ease-in-out infinite;
```
Keyframes:
```css
@keyframes dsh-state-dot-dash {
  0% {
    stroke-dasharray: 12 150;
    stroke-dashoffset: 0;
  }

  50% {
    stroke-dasharray: 24 150;
    stroke-dashoffset: -6;
  }

  100% {
    stroke-dasharray: 12 150;
    stroke-dashoffset: 0;
  }
}
```

## [x] `dsh-row-shimmer-sweep` — `packages/client/ui-primitives/src/TextShimmer.module.css:69`

Used by:
```css
41:  animation-name: dsh-row-shimmer-sweep;
```
Keyframes:
```css
@keyframes dsh-row-shimmer-sweep {
  0% { transform: translateX(-100%); }
  66.6667%, 100% { transform: translateX(100%); }
}
```

## [x] `dsh-row-shimmer-highlight` — `packages/client/ui-primitives/src/TextShimmer.module.css:74`

Used by:
```css
58:  animation-name: dsh-row-shimmer-highlight;
```
Keyframes:
```css
@keyframes dsh-row-shimmer-highlight {
  0% { transform: translateX(100%); }
  66.6667%, 100% { transform: translateX(-100%); }
}
```

## [x] Running whale tail (APNG mask) — `packages/client/ui-chat/src/client/chat/ChatView.module.css`

The running status mounts the 14 px whale seat (adjusted by the content-font delta). The animated mask uses the running label color and the APNG's 60 frames at 50 ms each, looping every 3 seconds without a delay. Reduced motion and forced colors use the static SVG path. There is no separate CSS transform or easing.

Paired samples: `phase8-fresh-3qcRTh/{light,dark}/whale-frame-{0..5}-paired.png` and reduced-motion `phase8-fresh-Gol6RN/dark/whale-frame-2-paired.png` in the worker evidence directory. These samples show movement and theme tint in both renderers, but are not phase-aligned pixel comparisons.

## [x] `dsh-toast-in` — `packages/client/ui-primitives/src/Toast.module.css:77`

Keyframes:
```css
@keyframes dsh-toast-in {
  from {
    opacity: 0;
    transform: translate(-50%, -6px);
  }

  to {
    opacity: 1;
    transform: translate(-50%, 0);
  }
}
```

## [x] `dsh-toast-fade` — `packages/client/ui-primitives/src/Toast.module.css:89`

The GPUI toast holds at full opacity for 3 seconds by default (6 seconds for archive notices), then fades for 1 second with CSS `ease`. Reduced motion skips the entrance slide but retains the fade. Paired copy-confirmation captures in the worker evidence directory: `phase8-fresh-8mt2hz/light/toast-fading-paired.png` and `phase8-fresh-cYjhjb/dark/toast-fading-paired.png`.

Used by:
```css
100:    animation: dsh-toast-fade 1000ms ease var(--dsh-toast-hold, 3000ms) forwards;
```
Keyframes:
```css
@keyframes dsh-toast-fade {
  to {
    opacity: 0;
    visibility: hidden;
  }
}
```

## [x] `tooltip-in` — `packages/client/ui-primitives/src/Tooltip.module.css:60`

GPUI Web sidebar and compaction tooltips fade from opacity 0 to 1 over 150 ms, once with no animation delay and `cubic-bezier(0.4, 0, 0.2, 1)`. Reduced motion skips the fade. The Parity workspace New session action shows intermediate and final opacity in `phase8-fresh-YclBBk/dark/` and `phase8-fresh-6rp0CN/light/` (`tooltip-{mid,settled}-paired.png`); the GPUI tooltip crop is unchanged across the reduced-motion frames in `phase8-fresh-Z8atJE/dark/`. Tooltip placement, colors and shortcut labels are not identical; the compaction tooltip was not captured.

Used by:
```css
25:  animation: tooltip-in 150ms var(--ds-ease-in-out);
```
Keyframes:
```css
@keyframes tooltip-in {
  from { opacity: 0; }
}
```

## [x] `dsh-session-panel-enter` — `packages/client/ui-session-panel/src/client/SessionPanel.module.css:294`

Paired 80 ms captures cover overlay (`phase8-fresh-cjkDBq`) and docked (`phase8-fresh-lLzaOM`) toggles in light and dark, with GPUI opacity 0.7043. The light reduced-motion pair (`phase8-fresh-yJw0ny`) shows the final state immediately. Panel styling and contents are not identical.

Used by:
```css
96:  animation: dsh-session-panel-enter 160ms cubic-bezier(0.4, 0, 0.2, 1);
```
Keyframes:
```css
@keyframes dsh-session-panel-enter {
  from { opacity: 0; transform: translateX(var(--panel-edge)); }
  to { opacity: 1; transform: translateX(0); }
}
```

## [x] `dsh-session-panel-exit` — `packages/client/ui-session-panel/src/client/SessionPanel.module.css:299`

The same overlay and docked checks capture the exit at 80 ms, with GPUI opacity 0.2957; reduced motion removes the panel immediately.

Used by:
```css
100:  animation: dsh-session-panel-exit 160ms cubic-bezier(0.4, 0, 0.2, 1) forwards;
```
Keyframes:
```css
@keyframes dsh-session-panel-exit {
  from { opacity: 1; transform: translateX(0); }
  to { opacity: 0; transform: translateX(var(--panel-edge)); }
}
```

## [ ] `pageEnter` — `packages/client/ui-settings-account/src/client/DesktopOnboarding.module.css:15`

Used by:
```css
9:  animation: pageEnter 100ms ease-out;
```
Keyframes:
```css
@keyframes pageEnter {
  from { opacity: 0; }
  to { opacity: 1; }
}
```

## [ ] `borderSweep` — `packages/client/ui-settings-account/src/client/DesktopOnboarding.module.css:206`

Used by:
```css
196:.selected::after { animation: borderSweep 14s linear infinite; }
```
Keyframes:
```css
@keyframes borderSweep {
  from { --dsh-onboarding-border-angle: 90deg; }
  to { --dsh-onboarding-border-angle: 450deg; }
}
```

## [ ] `iconEnter` — `packages/client/ui-settings-account/src/client/DesktopOnboarding.module.css:224`

Used by:
```css
218:.iconsEntering > svg { animation: iconEnter var(--ds-transition-duration) var(--ds-ease-in-out) both; }
```
Keyframes:
```css
@keyframes iconEnter {
  from { opacity: 0; transform: scale(0.8); }
  to { opacity: 1; transform: scale(1); }
}
```

## [ ] `onboardingExit` — `packages/client/ui-settings-account/src/client/OnboardingSurface.module.css:20`

Used by:
```css
16:  animation: onboardingExit 180ms ease-out forwards;
```
Keyframes:
```css
@keyframes onboardingExit {
  from { opacity: 1; }
  to { opacity: 0; }
}
```

## [ ] `spin` — `packages/client/ui-settings-account/src/client/PlatformOverlay.module.css:119`

Used by:
```css
106:  animation: spin 1s linear infinite;
```
Keyframes:
```css
@keyframes spin { to { transform: rotate(360deg); } }
```

## [ ] `spin` — `packages/client/ui-settings-account/src/client/SignInDialog.module.css:17`

Used by:
```css
15:.spinner { flex: none; animation: spin 1s linear infinite; }
```
Keyframes:
```css
@keyframes spin { to { transform: rotate(360deg); } }
```

## [ ] `spin` — `packages/client/ui-settings-general/src/client/DesktopChannelRow.module.css:73`

Used by:
```css
70:  animation: spin 1s linear infinite;
```
Keyframes:
```css
@keyframes spin {
  to { transform: rotate(360deg); }
}
```

## [ ] `spin` — `packages/client/ui-settings-general/src/client/DesktopUpdateIndicator.module.css:49`

Used by:
```css
48:.spinner { animation: spin 1s linear infinite; }
```
Keyframes:
```css
@keyframes spin { to { transform: rotate(360deg); } }
```

## [x] `line-mark-fade` — `packages/client/ui-sidebar-documentpreview/src/client/TextPreview.module.css:158`

Opening a Markdown file link with a line target reveals the row and paints one 2,000 ms `ease-in` highlight with no delay. It holds at full opacity for 600 ms, then fades to zero and clears. The fade also runs under reduced motion, as in TypeScript. TypeScript-left and GPUI-right captures in Parity workspace: `phase8-fresh-dkQUGp/dark/`, `phase8-fresh-XYIlF1/light/`, and reduced motion `phase8-fresh-tbO9Gw/dark/` (each contains `line-mark-{full,mid,cleared}-paired.png`). The frames are not phase-locked.

Used by:
```css
155:  animation: line-mark-fade 2s ease-in forwards;
```
Keyframes:
```css
@keyframes line-mark-fade {
  0%,
  30% {
    opacity: 1;
  }

  100% {
    opacity: 0;
  }
}
```

## [x] `flashOdd` — `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.module.css:290`

Revealing an already-visible dock pane plays a 600 ms inset glow with no delay and `cubic-bezier(0.4, 0, 0.2, 1)`. Reduced motion holds the glow until it clears at 600 ms. Both clients used `Parity workspace`. Paired captures: `phase8-fresh-pLRp54/light/flashOdd-mid-paired.png`, `phase8-fresh-bUo8LY/dark/flashOdd-mid-paired.png`, and reduced motion `phase8-fresh-y92BLu/dark/flashOdd-mid-paired.png`. The floating variant uses an exterior glow and was not paired.

Used by:
```css
282:  animation-name: flashOdd;
```
Keyframes:
```css
@keyframes flashOdd {
  from { box-shadow: var(--sidebar-right-flash-from); }
  to { box-shadow: var(--sidebar-right-flash-to); }
}
```

## [x] `flashEven` — `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.module.css:295`

A repeat reveal restarts the same glow. Paired captures use the same directories as `flashOdd`, with the filename `flashEven-mid-paired.png`.

Used by:
```css
287:  animation-name: flashEven;
```
Keyframes:
```css
@keyframes flashEven {
  from { box-shadow: var(--sidebar-right-flash-from); }
  to { box-shadow: var(--sidebar-right-flash-to); }
}
```

## [ ] `terminal-cursor-blink` — `packages/client/ui-sidebar-terminal/src/client/terminal.module.css:19`

The focused block cursor alternates once per second with no delay or reduced-motion override. GPUI Web renders a Terminal guide card but does not mount an interactive terminal, so there is no focused cursor to compare.

Used by:
```css
18:.screen :global(.xterm .xterm-rows.xterm-focus .xterm-cursor.xterm-cursor-block.xterm-cursor-blink) { animation: terminal-cursor-blink 1s step-end infinite; }
```
Keyframes:
```css
@keyframes terminal-cursor-blink { 0% { background-color: var(--terminal-cursor); color: var(--terminal-cursor-accent); } 50% { background-color: var(--terminal-cursor-cell-background); color: var(--terminal-cursor-cell-foreground); } }
```

## [x] `wide-in` — `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:160`

Paired sidebar enter captures: `phase8-fresh-320bHE/{light,dark}/sidebar-wide-in-mid-paired.png`; reduced motion: `phase8-fresh-OfagTz/light/sidebar-wide-in-reduced-paired.png`.

Used by:
```css
157:  animation: wide-in 200ms var(--ds-ease-in-out);
```
Keyframes:
```css
@keyframes wide-in {
  from { opacity: 0; }
}
```

## [x] `rail-in` — `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:185`

Paired rail captures: `phase8-fresh-320bHE/{light,dark}/sidebar-rail-in-mid-paired.png`; reduced motion: `phase8-fresh-OfagTz/light/sidebar-rail-in-reduced-paired.png`.

Used by:
```css
178:  animation: rail-in 150ms var(--ds-ease-in-out) backwards;
```
Keyframes:
```css
@keyframes rail-in {
  from {
    opacity: 0;
    transform: translateX(49px);
  }
}
```

## [x] `rail-fade-in` — `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:192`

The same paired rail captures cover the footer fading in without a horizontal offset.

Used by:
```css
182:  animation: rail-fade-in 150ms var(--ds-ease-in-out) backwards;
```
Keyframes:
```css
@keyframes rail-fade-in {
  from { opacity: 0; }
}
```

## [ ] `zoneIn` — `packages/client/ui-subagent/src/client/sidebar-chat/SessionDropZone.module.css:67`

Used by:
```css
34:  animation: zoneIn 140ms ease-out;
```
Keyframes:
```css
@keyframes zoneIn {
  from { opacity: 0; }
  to { opacity: 1; }
}
```

## [ ] `question-clipped` — `packages/client/ui-user-questions/src/client/QuestionComposer.module.css:142`

Used by:
```css
137:  animation-name: question-clipped;
```
Keyframes:
```css
@keyframes question-clipped {
  from, to {
    margin-bottom: calc(-1lh - 2px);
    clip-path: inset(0 0 calc(1lh + 2px) 0);
    mask-image: linear-gradient(#000, #000), linear-gradient(to right, #000 calc(100% - 56px), transparent calc(100% - 28px));
    mask-size: 100% 1lh, 100% 1lh;
    mask-position: 0 0, 0 1lh;
    mask-repeat: no-repeat;
  }
}
```

## [ ] `description-clipped` — `packages/client/ui-user-questions/src/client/QuestionComposer.module.css:399`

Used by:
```css
394:  animation-name: description-clipped;
```
Keyframes:
```css
@keyframes description-clipped {
  from, to {
    margin-bottom: calc(-1lh - 2px);
    clip-path: inset(0 0 calc(1lh + 2px) 0);
    mask-image: linear-gradient(to right, #000 calc(100% - 56px), transparent calc(100% - 28px));
    mask-size: 100% 1lh;
    mask-repeat: no-repeat;
  }
}
```

## [ ] `copy-toggle-shown` — `packages/client/ui-user-questions/src/client/QuestionComposer.module.css:434`

Used by:
```css
157:  animation-name: copy-toggle-shown;
413:  animation-name: copy-toggle-shown;
```
Keyframes:
```css
@keyframes copy-toggle-shown {
  from, to {
    visibility: visible;
  }
}
```

## [ ] `wide-in` — `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:383`

Used by:
```css
380:  animation: wide-in 200ms var(--ds-ease-in-out);
```
Keyframes:
```css
@keyframes wide-in {
  from { opacity: 0; }
}
```

## [x] `search-skeleton` — `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:456`

Pending content search shows two skeleton rows without local matches and one beneath local matches. The 2000 ms loop begins without delay, dims to 0.6 at 40%, and recovers to 1 at 80%; reduced motion keeps the rows static. Paired two-row captures in the selected Parity workspace: `phase8-fresh-9fBo2l/{light,dark}/search-skeleton-{a,b,cleared}-paired.png`; reduced motion: `phase8-fresh-YQH6FR/dark/search-skeleton-{a,b,cleared}-paired.png`. The one-row count has a Rust unit test but was not captured.

Used by:
```css
442:  animation: search-skeleton 2s cubic-bezier(0.36, 0, 0.64, 1) infinite;
```
Keyframes:
```css
@keyframes search-skeleton {
  0% { opacity: 1; }
  40% { opacity: 0.6; }
  80%, 100% { opacity: 1; }
}
```

## [ ] `spin` — `packages/client/web/src/boot-page.module.css:69`

Used by:
```css
52:  animation: spin 0.8s linear infinite;
```
Keyframes:
```css
@keyframes spin {
  to { transform: rotate(360deg); }
}
```

## [ ] `cot-translation-spin` — `packages/experimental/client-ui-cot-translation/src/client/Translation.module.css:17`

Used by:
```css
16:.spinner { animation: cot-translation-spin 1s linear infinite; }
```
Keyframes:
```css
@keyframes cot-translation-spin { to { transform: rotate(360deg); } }
```

## [ ] `forge-skeleton-pulse` — `packages/experimental/client-ui-forge/src/client/ChangesLoading.module.css:21`

Used by:
```css
18:  animation: forge-skeleton-pulse 2s cubic-bezier(0.36, 0, 0.64, 1) infinite;
```
Keyframes:
```css
@keyframes forge-skeleton-pulse {
  0% { opacity: 1; }
  40% { opacity: 0.6; }
  80%, 100% { opacity: 1; }
}
```

## [ ] `lens-spin` — `packages/experimental/client-ui-forge/src/client/LensFilter.module.css:63`

Used by:
```css
54:  animation: lens-spin 0.9s linear infinite;
```
Keyframes:
```css
@keyframes lens-spin {
  to {
    transform: rotate(360deg);
  }
}
```

## [ ] `forge-refresh-turn` — `packages/experimental/client-ui-forge/src/client/RefreshGlyph.module.css:9`

Used by:
```css
6:  animation: forge-refresh-turn 1s linear infinite;
```
Keyframes:
```css
@keyframes forge-refresh-turn {
  to { transform: rotate(360deg); }
}
```

## [ ] `forge-refresh-dim` — `packages/experimental/client-ui-forge/src/client/RefreshGlyph.module.css:20`

Used by:
```css
16:    animation-name: forge-refresh-dim;
```
Keyframes:
```css
@keyframes forge-refresh-dim {
  50% { opacity: 0.4; }
}
```

## [ ] `timeline-enter` — `packages/experimental/timeline/src/client/timeline.css:63`

Used by:
```css
62:.timeline-task-tree,.timeline-detail-page,.timeline-viewport,.timeline-return-now{animation:timeline-enter 150ms ease-out}
254:.timeline-annotation-editor{display:grid;gap:8px;margin-bottom:10px;padding:12px;animation:timeline-enter 160ms ease-out}
```
Keyframes:
```css
@keyframes timeline-enter{from{opacity:.65}to{opacity:1}}
```

## [ ] `timeline-flow` — `packages/experimental/timeline/src/client/timeline.css:106`

Used by:
```css
105::is(.timeline-overview,.timeline-dock) :is(.timeline-progress:not([data-segmented])[data-status=active]>span,.timeline-progress>[data-flow=true]):after{content:'';position:absolute;inset:0;background:linear-gradient(100deg,transparent 15%,color-mix(in srgb,var(--dsw-alias-bg-base) 35%,transparent) 50%,transparent 85%);transform:translateX(-100%);animation:timeline-flow 3s linear infinite}
```
Keyframes:
```css
@keyframes timeline-flow{to{transform:translateX(100%)}}
```
