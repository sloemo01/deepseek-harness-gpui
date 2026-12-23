# Oracle values mechanically used

TypeScript oracle sources are under `/Users/devin/repos/deepseek-harness`; Rust targets are in this worktree.

## Session header and tabs

Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx`

- `deriveAncestry` at lines 75-92 walks upward from the current session only while `origin === 'subagent'`, stops at the first non-subagent or missing/cyclic parent, and includes the current session as the terminal crumb.
- `showTabs = !hideChrome && tabs.length > 1` at line 119.
- The tab row uses `role="tablist"` and each view button uses `role="tab"` at lines 228-241.
- The current crumb is plain text with classes `crumb crumbCurrent` at line 166; parents are buttons; `/` separators are emitted for index > 0 at line 187.
- When no entry actions are registered, no visible-tab truncation is applied (`visibleTabs = preferred`) at line 146. The Rust browser currently has only the two fixed built-in views and no entry-action registrations, so both fixed tabs are always visible.

Oracle CSS already present in the Rust shell and now used by real DOM: `rust/crates/client/web/src/browser_shell.css`

- Header grid: `auto minmax(0, 1fr)`, padding `10px 28px 0 20px`, minimum height 76px; blank headers remove the bottom padding/rule.
- Tabs: `.cr-tabs` margin-top 10px, padding-left 8px; `.cr-viewTabs` gap 32px and min-height 25px.
- Tab hit geometry: min-height 35px, horizontal hit inline 10px, font 13px/16px weight 500, active business-primary underline 2px; label maximum 88px.

Rust implementation anchors:

- `ConversationHeader`: `rust/crates/client/web/src/browser_app.rs:4582`
- `active_session_ancestry`: same file, immediately before the header helpers
- locale keys: `rust/crates/client/web/src/shell_copy.json:309` (`view.chat`) and `:3805` (`view.trajectory`)

## Width axis and measured geometry

Oracle: `ConversationWidthControls.tsx:163` publishes `--dsh-conversation-column-width` as a measured pixel length. `ConversationContent.tsx:66-75` publishes:

- `--dsh-composer-height` from `seat.offsetHeight`
- `--dsh-conversation-viewport-height` from `scroller.clientHeight`
- `--dsh-conversation-viewport-width` from measured content width

Oracle width values retained in `browser_shell.css:2671-2678`:

- chat content: `clamp(680px, calc(var(--dsh-conversation-column-width) * 0.64), 880px)`
- composer card maximum: content width + 32px (therefore 912px at the 880px cap)
- composer side clearance: 16px
- composer dock inset: 8px

Rust implementation anchors:

- ResizeObserver/CSSOM publishers: `rust/crates/client/web/src/browser_app.rs:5029-5110`
- `.cr-body` width-axis custom properties: `rust/crates/client/web/src/browser_shell.css:2640-2707`
- composer dock reservation: `browser_shell.css:3151`

The properties are written through `HtmlElement.style().set_property`, not inline style text, preserving the CSP approach already documented in the Rust shell.

## Environment session panel

Oracle: `packages/client/ui-session-panel/src/client/SessionPanel.module.css`

- panel metrics custom properties at lines 14-17: clear 40px, edge 8px, minimum width 300px
- end reserve at lines 51-52: `calc(40px + 8px + 300px)` = 348px
- docked width at lines 60-64: `clamp(300px, aside gutter - 40px - 8px, 360px)`
- top 12px, right 8px; maximum height is viewport height minus composer height minus 24px
- overlay width: `min(280px, calc(100% - 2 * 8px))`
- generic rows: min-height 28px, horizontal padding 6px, icon 16px, font `xs/13`
- panel entrance/exit motion: 160ms `cubic-bezier(0.4, 0, 0.2, 1)`

Oracle copy: `packages/client/ui-session-panel/src/client/locales.ts`

- `panel.name`: `Session panel`
- `toggle.show`: `Show session panel`
- `toggle.hide`: `Hide session panel`
- `toggle.unavailable`: `Switch to the Chat view to show the session panel`
- `section.environment`: `Environment`
- `project.label`: `Working folder`
- `project.actions`: `Working folder actions`

Oracle data priority in `ProjectRow.tsx`: projected current `workingDirectory`, then created-in session cwd, then workspace path.

Rust implementation anchors:

- visibility/projection logic: `rust/crates/client/web/src/browser_app.rs:4543-4578`
- panel component: `browser_app.rs:4637`
- ported geometry: `rust/crates/client/web/src/browser_shell.css:5790-5998`
- copy: `shell_copy.json` `sessionPanel` entries around lines 3867-3905

The Rust implementation uses the same 348px end reserve and docked/overlay distinction. Because the browser shell does not yet have the oracle's slot/probe registry, the fit decision is computed from the same center-column/content-width inequality and the reserve is published directly as a CSSOM custom property.

## Model label and effort

Oracle: `packages/client/ui-model-selection/src/client/ModelSelect.tsx`

- effective effort: `state.current?.reasoningEffort ?? reasoning?.defaultEffort` at line 145
- display effort: `reasoning.efforts.find(level => level.id === effectiveEffort)?.name ?? effectiveEffort` at line 152 (therefore id `high` renders as catalog name `High` when advertised)
- trigger renders `.triggerEffort` only when an effort label exists at line 525

Oracle trigger geometry retained in `browser_shell.css:5383-5464`:

- max-width 360px, height 28px, gap 4px, padding `0 4px 0 8px`
- font 13px/20px weight 400
- effort uses caption color and shrink factor 1000 before the model name ellipsizes

Rust implementation anchors:

- catalog effort metadata and display-name resolution: `browser_app.rs` `parse_model_catalog`
- session `modelSelection` baseline + post-baseline event resolution: `browser_app.rs:1305-1377`
- trigger rendering uses `.ms-triggerEffort`; exact line can be found by `ms-triggerEffort` in `browser_app.rs`

## Turn/step counter

Oracle: `packages/client/ui-chat/src/client/chat/StatsPills.tsx`

- composer dock activity pill is the counter; `stats.steps === 0` hides it at line 257
- count copy is `t('stats.counts', { turns, steps })` at line 258
- decode speed reads `decodeTokens / (decodeMs / 1000)` at lines 172-174
- compact performance mode shows only speed; detailed mode shows counts plus optional speed separated by `·`
- `formatTokensPerSecond` in `message-chrome.ts:71-76`: whole tokens from 10 up, one decimal below 10

Oracle pill CSS in `StatsPills.module.css`:

- anchor font secondary minus 1px; line-height `20px + font delta`
- pill inline-flex, gap 6px, padding `1px 8px`, radius sm, tertiary ink, tabular nums
- SVG 14px
- separator is a middle dot with margin `0 6px`

English count copy: `{turns} turns {steps} steps`.

Backend authoritative fold: `rust/crates/session/session-stats/src/units/u028c/mod.rs`

- `step/end` is the counted step event
- distinct turns increment once per turn at `step/end`
- `assistant/message` closes an open step for llm/ttft/decode timing
- `tool/call` / `tool/result` pairs contribute tool time
- stale pending calls are dropped at `turn/end`

Rust implementation anchors:

- browser-safe mirror fold: `browser_app.rs` `apply_browser_stats_event` and `current_browser_session_stats`
- snapshot baseline capture: `browser_app.rs:1379`
- activity pill: `browser_app.rs:4670`
- pill CSS: `browser_shell.css:6003-6038`
- localized count copy: `shell_copy.json:63`

The browser does not add a dependency on the native session-stats or LLM crates. It captures the exact `sessionStats` projection baseline (`{ asOfSeq, values }`) and folds only post-baseline events already bounded by the central browser transcript cache. If a composition omits that projection, the same field-name fold is applied to the bounded event window as an honest fallback.
