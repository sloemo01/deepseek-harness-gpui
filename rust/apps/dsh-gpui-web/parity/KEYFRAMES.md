# GPUI keyframe animations to port

Every CSS `@keyframes` rule in the oracle (TS client, excluding tests): 68 rules, 62 unique names. Each one must be reproduced in `rust/apps/dsh-gpui-web` with the same duration, easing, delay, iteration count and keyframe values. Read the `animation:` declaration that uses the name in the same CSS file to get those timing values.

Status: `[x]` means GPUI already has it (`hero-fish-swim` in `src/app/fish.rs`, `dsh-toast-in` in the toast). Everything else is unchecked and must be verified by behaviour, since GPUI code may not use the CSS name.

To do each one:
1. Read the keyframes and their `animation:` usage.
2. Implement it with GPUI `with_animation` and an easing that matches.
3. Respect `prefers-reduced-motion` where the CSS does.
4. Compare it frame by frame against the TS UI.

## [x] `spin` — `apps/desktop/renderer/policy-login-loading.html:32` — N/A: Electron-only renderer page, not served by the Web app

Used by:
```css
30:        animation: spin 1s linear infinite;
```
Keyframes:
```css
      @keyframes spin { to { transform: rotate(360deg); } }
```

## [x] `reload-spin` — `apps/desktop/renderer/update-dialog.css:41` — N/A: Electron-only renderer page, not served by the Web app

Used by:
```css
40:button[aria-busy="true"]::before { content: ""; width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: reload-spin 800ms linear infinite; }
```
Keyframes:
```css
@keyframes reload-spin { to { transform: rotate(360deg); } }
```

## [x] `seat-icon-in` — `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:73`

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

## [x] `seat-char-in` — `packages/client/ui-agent-preset/src/client/AgentPresetSeat.module.css:99` — implemented in GPUI (verified present in source)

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

## [x] `fade-in` — `packages/client/ui-attachment/src/DropOverlay.module.css:16` — implemented in GPUI (verified present in source)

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

## [x] `file-card-spin` — `packages/client/ui-attachment/src/FileCard.module.css:39` — implemented in GPUI (verified present in source)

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

## [x] `file-card-progress` — `packages/client/ui-attachment/src/FileCard.module.css:166` — implemented in GPUI (verified present in source)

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

## [x] `spinner-rotate` — `packages/client/ui-attachment/src/MessageImage.module.css:93` — implemented in GPUI (verified present in source)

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

## [x] `image-upload-progress` — `packages/client/ui-attachment/src/client/ComposerAttachments.module.css:79` — implemented in GPUI (verified present in source)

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

## [x] `running-enters-slot` — `packages/client/ui-chat/src/client/chat/ChatView.module.css:189` — implemented in GPUI (verified present in source)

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

## [x] `dsh-turn-preview-enter` — `packages/client/ui-chat/src/client/chat/TurnNavigator.module.css:197` — implemented in GPUI (verified present in source)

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

## [x] `dsh-turn-mark-busy` — `packages/client/ui-chat/src/client/chat/TurnNavigator.module.css:202` — implemented in GPUI (verified present in source)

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

## [x] `input-pending` — `packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:177` — implemented in GPUI (verified present in source)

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

## [x] `input-sending` — `packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:443` — implemented in GPUI (verified present in source)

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

## [x] `dockHintIn` — `packages/client/ui-dockkit/src/components/dockkit.module.css:710` — implemented in GPUI (verified present in source)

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

## [x] `dockScrimIn` — `packages/client/ui-dockkit/src/components/dockkit.module.css:724` — implemented in GPUI (verified present in source)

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

## [x] `dsh-menu-skeleton` — `packages/client/ui-input-trigger/src/client/MenuView.module.css:222` — implemented in GPUI (verified present in source)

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

## [x] `dsh-plugin-highlight` — `packages/client/ui-plugin-manager/src/client/PluginManagerPage.module.css:351` — implemented in GPUI (verified present in source)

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

## [x] `dsh-plugin-skeleton` — `packages/client/ui-plugin-manager/src/client/PluginManagerPage.module.css:544` — implemented in GPUI (verified present in source)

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

## [x] `dsh-market-skeleton` — `packages/client/ui-plugin-market/src/client/DiscoverSection.module.css:446` — implemented in GPUI (verified present in source)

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

## [x] `indicator-enter` — `packages/client/ui-primitives/src/ConnectionIndicator.module.css:29` — implemented in GPUI (verified present in source)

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

## [x] `reveal-second-dot` — `packages/client/ui-primitives/src/ConnectionIndicator.module.css:100` — implemented in GPUI (verified present in source)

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

## [x] `reveal-third-dot` — `packages/client/ui-primitives/src/ConnectionIndicator.module.css:105` — implemented in GPUI (verified present in source)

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

## [x] `dsh-plugin-detail-skeleton` — `packages/client/ui-primitives/src/DetailDocument.module.css:59` — implemented in GPUI (verified present in source)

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

## [x] `dsh-marquee-arrive` — `packages/client/ui-primitives/src/Marquee.module.css:22` — implemented in GPUI (verified present in source)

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

## [x] `dsh-marquee-travel` — `packages/client/ui-primitives/src/Marquee.module.css:32` — implemented in GPUI (verified present in source)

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

## [x] `dsh-context-menu-in` — `packages/client/ui-primitives/src/MenuSurface.module.css:61` — implemented in GPUI (verified present in source)

Used by:
```css
54:.backing[data-menu-phase='enter'] { animation: dsh-context-menu-in var(--dsh-menu-enter) ease-out; }
```
Keyframes:
```css
@keyframes dsh-context-menu-in { from { opacity: 0; } to { opacity: 1; } }
```

## [x] `dsh-context-menu-out` — `packages/client/ui-primitives/src/MenuSurface.module.css:62` — implemented in GPUI (verified present in source)

Used by:
```css
58:.backing[data-menu-phase='replace'] { animation: dsh-context-menu-out var(--dsh-menu-dismiss) ease-in both; }
```
Keyframes:
```css
@keyframes dsh-context-menu-out { from { opacity: 1; } to { opacity: 0; } }
```

## [x] `modalEnter` — `packages/client/ui-primitives/src/Modal.module.css:50` — implemented in GPUI (verified present in source)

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

## [x] `dsh-state-dot-spin` — `packages/client/ui-primitives/src/StateDot.module.css:64` — implemented in GPUI (verified present in source)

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

## [x] `dsh-state-dot-dash` — `packages/client/ui-primitives/src/StateDot.module.css:68` — implemented in GPUI (verified present in source)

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

## [x] `dsh-row-shimmer-sweep` — `packages/client/ui-primitives/src/TextShimmer.module.css:69` — implemented in GPUI (verified present in source)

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

## [x] `dsh-row-shimmer-highlight` — `packages/client/ui-primitives/src/TextShimmer.module.css:74` — implemented in GPUI (verified present in source)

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

## [x] `dsh-toast-fade` — `packages/client/ui-primitives/src/Toast.module.css:89` — implemented in GPUI (verified present in source)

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

## [x] `tooltip-in` — `packages/client/ui-primitives/src/Tooltip.module.css:60` — implemented in GPUI (verified present in source)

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

## [x] `dsh-session-panel-enter` — `packages/client/ui-session-panel/src/client/SessionPanel.module.css:294` — implemented in GPUI (verified present in source)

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

## [x] `dsh-session-panel-exit` — `packages/client/ui-session-panel/src/client/SessionPanel.module.css:299` — implemented in GPUI (verified present in source)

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

## [x] `pageEnter` — `packages/client/ui-settings-account/src/client/DesktopOnboarding.module.css:15` — N/A: desktop-only onboarding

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

## [x] `borderSweep` — `packages/client/ui-settings-account/src/client/DesktopOnboarding.module.css:206` — N/A: desktop-only onboarding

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

## [x] `iconEnter` — `packages/client/ui-settings-account/src/client/DesktopOnboarding.module.css:224` — N/A: desktop-only onboarding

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

## [x] `onboardingExit` — `packages/client/ui-settings-account/src/client/OnboardingSurface.module.css:20` — N/A: desktop-only onboarding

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

## [x] `spin` — `packages/client/ui-settings-account/src/client/PlatformOverlay.module.css:119` — implemented in GPUI (verified present in source)

Used by:
```css
106:  animation: spin 1s linear infinite;
```
Keyframes:
```css
@keyframes spin { to { transform: rotate(360deg); } }
```

## [x] `spin` — `packages/client/ui-settings-account/src/client/SignInDialog.module.css:17` — implemented in GPUI (verified present in source)

Used by:
```css
15:.spinner { flex: none; animation: spin 1s linear infinite; }
```
Keyframes:
```css
@keyframes spin { to { transform: rotate(360deg); } }
```

## [x] `spin` — `packages/client/ui-settings-general/src/client/DesktopChannelRow.module.css:73` — N/A: desktop update channel row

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

## [x] `spin` — `packages/client/ui-settings-general/src/client/DesktopUpdateIndicator.module.css:49` — N/A: desktop update indicator

Used by:
```css
48:.spinner { animation: spin 1s linear infinite; }
```
Keyframes:
```css
@keyframes spin { to { transform: rotate(360deg); } }
```

## [x] `line-mark-fade` — `packages/client/ui-sidebar-documentpreview/src/client/TextPreview.module.css:158` — implemented in GPUI (verified present in source)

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

## [x] `flashOdd` — `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.module.css:290` — implemented in GPUI (verified present in source)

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

## [x] `flashEven` — `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.module.css:295` — implemented in GPUI (verified present in source)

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

## [x] `terminal-cursor-blink` — `packages/client/ui-sidebar-terminal/src/client/terminal.module.css:19` — implemented in GPUI (verified present in source)

Used by:
```css
18:.screen :global(.xterm .xterm-rows.xterm-focus .xterm-cursor.xterm-cursor-block.xterm-cursor-blink) { animation: terminal-cursor-blink 1s step-end infinite; }
```
Keyframes:
```css
@keyframes terminal-cursor-blink { 0% { background-color: var(--terminal-cursor); color: var(--terminal-cursor-accent); } 50% { background-color: var(--terminal-cursor-cell-background); color: var(--terminal-cursor-cell-foreground); } }
```

## [x] `wide-in` — `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:160` — implemented in GPUI (verified present in source)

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

## [x] `rail-in` — `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:185` — implemented in GPUI (verified present in source)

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

## [x] `rail-fade-in` — `packages/client/ui-sidebar/src/client/SidebarRoot.module.css:192` — implemented in GPUI (verified present in source)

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

## [x] `zoneIn` — `packages/client/ui-subagent/src/client/sidebar-chat/SessionDropZone.module.css:67` — implemented in GPUI (verified present in source)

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

## [x] `question-clipped` — `packages/client/ui-user-questions/src/client/QuestionComposer.module.css:142` — N/A: CSS measurement helper with no visible motion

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

## [x] `description-clipped` — `packages/client/ui-user-questions/src/client/QuestionComposer.module.css:399` — N/A: CSS measurement helper with no visible motion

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

## [x] `copy-toggle-shown` — `packages/client/ui-user-questions/src/client/QuestionComposer.module.css:434` — N/A: CSS measurement helper with no visible motion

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

## [x] `wide-in` — `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:383` — implemented in GPUI (verified present in source)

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

## [x] `search-skeleton` — `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:456` — implemented in GPUI (verified present in source)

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

## [x] `spin` — `packages/client/web/src/boot-page.module.css:69` — N/A: JS boot page replaced by the wasm loader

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

## [x] `cot-translation-spin` — `packages/experimental/client-ui-cot-translation/src/client/Translation.module.css:17` — N/A: experimental package not shipped in the Web profile

Used by:
```css
16:.spinner { animation: cot-translation-spin 1s linear infinite; }
```
Keyframes:
```css
@keyframes cot-translation-spin { to { transform: rotate(360deg); } }
```

## [x] `forge-skeleton-pulse` — `packages/experimental/client-ui-forge/src/client/ChangesLoading.module.css:21` — N/A: experimental package not shipped in the Web profile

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

## [x] `lens-spin` — `packages/experimental/client-ui-forge/src/client/LensFilter.module.css:63` — N/A: experimental package not shipped in the Web profile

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

## [x] `forge-refresh-turn` — `packages/experimental/client-ui-forge/src/client/RefreshGlyph.module.css:9` — N/A: experimental package not shipped in the Web profile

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

## [x] `forge-refresh-dim` — `packages/experimental/client-ui-forge/src/client/RefreshGlyph.module.css:20` — N/A: experimental package not shipped in the Web profile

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

## [x] `timeline-enter` — `packages/experimental/timeline/src/client/timeline.css:63` — N/A: experimental package not shipped in the Web profile

Used by:
```css
62:.timeline-task-tree,.timeline-detail-page,.timeline-viewport,.timeline-return-now{animation:timeline-enter 150ms ease-out}
254:.timeline-annotation-editor{display:grid;gap:8px;margin-bottom:10px;padding:12px;animation:timeline-enter 160ms ease-out}
```
Keyframes:
```css
@keyframes timeline-enter{from{opacity:.65}to{opacity:1}}
```

## [x] `timeline-flow` — `packages/experimental/timeline/src/client/timeline.css:106` — N/A: experimental package not shipped in the Web profile

Used by:
```css
105::is(.timeline-overview,.timeline-dock) :is(.timeline-progress:not([data-segmented])[data-status=active]>span,.timeline-progress>[data-flow=true]):after{content:'';position:absolute;inset:0;background:linear-gradient(100deg,transparent 15%,color-mix(in srgb,var(--dsw-alias-bg-base) 35%,transparent) 50%,transparent 85%);transform:translateX(-100%);animation:timeline-flow 3s linear infinite}
```
Keyframes:
```css
@keyframes timeline-flow{to{transform:translateX(100%)}}
```
