#!/usr/bin/env python3
"""Build the ui-scroll-overflow-contract validation matrix artifacts.

Support-lane tooling only. It reads nothing and writes only files in this lane directory.
"""
import csv
import datetime
import json
import os

OUT = os.path.dirname(os.path.abspath(__file__))


def cite(path, a, b, note):
    return {"path": path, "line_start": a, "line_end": b, "note": note}


def row(id, surface, category, summary, targets, cites, facts, expect, steps, priority="P1"):
    return {
        "id": id,
        "surface": surface,
        "category": category,
        "priority": priority,
        "oracle_contract_summary": summary,
        "target_scopes": targets,
        "evidence": cites,
        "oracle_facts_verified": facts,
        "parity_expectation_inference": expect,
        "suggested_validation_steps": steps,
        "fact_status": "oracle facts are directly verified from cited TypeScript/CSS; parity expectation is an inference that the Rust/GPUI rewrite must preserve those user-visible semantics unless product deliberately changes them.",
    }


R = []

R.append(row(
    "conv-active-scrollport", "conversation", "scroll ownership",
    "The active conversation uses one vertical scroll body with a stable scrollbar gutter; horizontal handling is left to chat/view-specific rules.",
    ["rust/crates/client/ui-conversation/src/units/u119c"],
    [
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 446, 451, "active phase root and scroll body ownership"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 564, 581, "scrollBody overflow-y auto, stable gutter, end inset"),
    ],
    [
        "`.scrollBody` is the active-phase vertical scroller (`overflow-y: auto`).",
        "The scroll gutter is reserved unconditionally as `stable`.",
        "The composer is inside this same scroll body rather than being outside the scrolling context.",
    ],
    "GPUI must have one authoritative vertical transcript scrollport, reserve stable scrollbar width to avoid horizontal drift, and avoid creating a competing composer-level vertical scroller.",
    [
        "Open a conversation with enough turns to overflow vertically.",
        "Verify wheel/trackpad scroll moves the transcript while the composer stays visible.",
        "Toggle enough content to cross the scrollbar threshold and verify the input card does not shift horizontally.",
    ],
))

R.append(row(
    "conv-composer-sticky-floor", "conversation", "scroll pinning",
    "The composer seat is sticky at the scrollport floor, sits above transcript chrome, uses overflow-anchor:none, and paints a fixed 36px fade band.",
    ["rust/crates/client/ui-conversation/src/units/u119c"],
    [cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 596, 631, "sticky composer seat geometry, z-order, overflow anchoring, fade")],
    [
        "The seat uses `position: sticky; bottom: 0` and `margin-top: auto`.",
        "Its z-index is 9, above the back-to-bottom control and transcript sticky chrome.",
        "`overflow-anchor: none` prevents composer content becoming a browser scroll anchor.",
        "The fade is fixed at 36px and does not stretch as the draft grows.",
    ],
    "GPUI should pin the composer at the visible bottom even for short and long transcripts, keep it visually above transcript overlays, exclude it from scroll-anchor compensation, and reproduce the fixed-height fade if visual parity is in scope.",
    [
        "Start with a short transcript: composer rests at bottom rather than directly under content.",
        "Scroll upward in a long transcript: composer remains visible.",
        "Stream markdown with sticky code banners: composer precedence remains correct.",
    ],
))

R.append(row(
    "conv-composer-overlay-mode", "conversation", "scroll ownership",
    "Views that elect a composer overlay switch the outer body into a non-scrolling clipping shell; the view owns inner scrolling and the composer becomes absolute.",
    ["rust/crates/client/ui-conversation/src/units/u119c"],
    [cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 634, 671, "composer overlay scroller and seat rules")],
    [
        "A composer-overlay body keeps `overflow-y: auto` but is documented as never scrolling because the view owns inner scrollers.",
        "Scrollbar gutter changes from stable to auto in overlay mode.",
        "The composer seat becomes `position: absolute` at the bottom and compensates horizontally by the scrollbar width.",
    ],
    "If GPUI supports composer-overlay views, it must not double-scroll the outer body and inner view; the overlay composer must remain bottom-aligned and width-aligned with the normal composer.",
    [
        "Open a view that uses composer overlay.",
        "Verify only the view content scrolls.",
        "Switch between Chat and overlay tabs and verify the input card does not drift sideways.",
    ],
))

R.append(row(
    "chat-horizontal-clip", "conversation/chat", "overflow clipping",
    "The standalone Chat scroller clips horizontal overflow and auto-scrolls vertically; inside the shared conversation scrollport it leaves vertical scrolling to the host while still clipping horizontal overflow.",
    ["rust/crates/client/ui-chat/src/units/u120b"],
    [
        cite("packages/client/ui-chat/src/client/chat/ChatView.module.css", 22, 38, "standalone chat overflow rules"),
        cite("packages/client/ui-chat/src/client/chat/ChatView.module.css", 50, 64, "host scrollport mode"),
    ],
    [
        "Standalone `.scroll` uses `overflow-x: clip` and `overflow-y: auto`.",
        "The comment states horizontal scrollable overflow must never be exposed because transient absolutely positioned selection surfaces otherwise make the transcript jitter.",
        "In `[data-conversation-scroll]`, `.scroll` uses `overflow-y: visible` while retaining `overflow-x: clip`.",
    ],
    "GPUI must never expose a horizontal transcript scrollbar for ordinary chat chrome or selection overlays, while retaining exactly one vertical scrolling owner in embedded and standalone modes.",
    [
        "Render very long inline content, markdown, and text-selection overlays.",
        "Verify no horizontal scrollbar or horizontal scroll offset appears in transcript.",
        "Verify vertical scrolling still works when Chat is hosted by ConversationRoot.",
    ],
))

R.append(row(
    "chat-tail-follow", "conversation/chat", "scroll pinning",
    "Chat bottom-follow is intentional state, not merely ‘currently at bottom’: a 25px tolerance classifies pinned state, growth follows only while pinned, own input force-follows, and reader movement cancels ownership after sampling.",
    ["rust/crates/client/ui-chat/src/units/u115b", "rust/crates/client/ui-chat/src/units/u122b"],
    [
        cite("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", 7, 8, "follow threshold and sample interval"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", 83, 88, "followTail operation"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", 155, 169, "scroll arrival handling"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", 274, 278, "follow controller construction with threshold + 1"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-scroll.ts", 87, 108, "own input and content-growth policy"),
        cite("packages/client/ui-chat/src/client/chat/use-scroll-follow.ts", 138, 157, "smooth/instant bottom positioning and reduced motion"),
    ],
    [
        "`FOLLOW_THRESHOLD` is 24 and the controller is constructed with threshold + 1, so the effective tolerance is 25px.",
        "A new user/steering/submission input cancels navigation and follows the tail; steering is instant while some own-input paths may be smooth.",
        "Content growth follows only when `followingTail` remains true.",
        "Smooth scrolling is suppressed to an instant jump when `prefers-reduced-motion: reduce` matches.",
        "Reader movement is sampled after 500ms or scrollend before final ownership is committed.",
    ],
    "GPUI must implement pinned-to-bottom as persistent intent with a small tolerance, streaming growth must not yank a deliberately scrolled-up reader to bottom, sending a message must re-pin, and reduced-motion users must not get smooth scrolling.",
    [
        "Pin at bottom and stream a long response: newest content remains visible.",
        "Scroll up 200px while streaming: position is retained.",
        "Send a new message: transcript returns to bottom.",
        "Enable reduced motion: tail jumps are instant rather than smooth.",
    ],
))

R.append(row(
    "chat-scroll-memory", "conversation/chat", "scroll persistence",
    "Chat scroll memory is semantic: an anchor key plus viewport-relative top, with raw scrollTop fallback; null memory means follow the tail.",
    ["rust/crates/client/ui-chat/src/units/u115b", "rust/crates/client/ui-chat/src/units/u122b"],
    [
        cite("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", 120, 134, "restore saved semantic position or tail"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", 211, 216, "commit null or semantic position"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-viewport.ts", 680, 725, "capture visible anchor and offsets"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-viewport.ts", 788, 798, "restore semantic anchor with raw fallback"),
    ],
    [
        "Following tail saves null.",
        "A non-tail reader position saves an anchor key, anchorTop, and scrollTop.",
        "Restore first locates the semantic anchor and falls back to raw scrollTop when the row is absent.",
    ],
    "GPUI should store per-session semantic scroll positions rather than only pixel offsets, restore the same reading line across session switches/reloads where feasible, and use bottom-follow as the null/default state.",
    [
        "Scroll to a recognizable mid-history message, switch sessions, return: same message and relative offset are restored.",
        "At bottom, switch away/back: still bottom-pinned.",
        "Delete/unload the anchor row if possible: raw fallback does not crash or jump to top.",
    ],
))

R.append(row(
    "chat-history-prepend-preservation", "conversation/chat", "history scroll anchoring",
    "Older-history loading is gesture-aware and preserves a semantic/paging anchor; manual loading pauses tail-follow, while automatic prepend is blocked during touch, inner scrolling, motion, pointer use, or unavailable measurement.",
    ["rust/crates/client/ui-chat/src/units/u115b", "rust/crates/client/ui-chat/src/units/u122b"],
    [
        cite("packages/client/ui-chat/src/client/chat/use-chat-navigation.ts", 116, 125, "manual loadEarlier"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-navigation.ts", 145, 198, "automatic/manual history consumption policy"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-viewport.ts", 800, 833, "manual paging and semantic preservation entry points"),
    ],
    [
        "Manual history loading pauses following before consuming pages.",
        "Pending history can be consumed as native, preserve, or prepend depending on `historyConsumption()`.",
        "Touch and inner-scroll modes defer consumption; motion, pointer, and unavailable modes cancel automatic intent.",
        "Automatic loading is suppressed while the reader follows the tail or the scrollport cannot confirm the history start.",
    ],
    "GPUI infinite history must not visibly jump when older rows prepend, must not fight touch/nested scrolling, and must not auto-load simply because streaming content changes while the user is bottom-pinned.",
    [
        "Open long history and scroll to top: older rows load without moving the visible row.",
        "Click/load-earlier control: visible anchor remains stable.",
        "Repeat during touch/nested process-body scrolling: no premature prepend jump.",
        "Remain bottom-pinned while streaming: no unwanted upward history loading.",
    ],
))

R.append(row(
    "chat-resize-reconcile", "conversation/chat", "resize behavior",
    "Viewport/content/composer resize events reconcile navigation and either re-follow the tail or refresh the active turn without overriding unsampled reader movement.",
    ["rust/crates/client/ui-chat/src/units/u115b", "rust/crates/client/ui-chat/src/units/u122b"],
    [
        cite("packages/client/ui-chat/src/client/chat/use-chat-scroll.ts", 128, 137, "resize handling"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-reading.ts", 192, 197, "onResize policy"),
        cite("packages/client/ui-chat/src/client/chat/use-chat-viewport.ts", 134, 150, "ResizeObserver over column, scroller, composer"),
    ],
    [
        "Resize observations cover the transcript column, outer scroller, and composer seat.",
        "While following tail, resize re-follows bottom; otherwise it recalculates the visible active turn.",
        "Pending reader input suppresses automatic resize correction.",
    ],
    "GPUI window, sidebar, font-size, composer-height, and content-width changes must preserve bottom-pinning when pinned and avoid stealing scroll position while a user gesture is still being sampled.",
    [
        "Pin bottom and resize window narrower/wider: remains at bottom.",
        "Scroll upward, resize: the same general reading position is retained.",
        "Grow composer to max height: transcript controls and pinning remain correct.",
    ],
))

R.append(row(
    "chat-transcript-not-virtualized", "conversation/chat", "virtualization boundary",
    "The main transcript is not currently virtualized in the TypeScript oracle; only fixed-pitch turn-rail marks use TanStack Virtual. Chat flow items are documented as possible future natural measurement/mount units.",
    ["rust/crates/client/ui-chat/src/units/u115a", "rust/crates/client/ui-chat/src/units/u120b"],
    [
        cite("packages/client/ui-chat/src/client/chat/ChatView.module.css", 100, 104, "flowItem future virtualizer comment"),
        cite("packages/client/ui-chat/src/client/chat/TurnNavigator.tsx", 1, 6, "virtual turn rail import/title"),
        cite("packages/client/ui-chat/src/client/chat/TurnNavigator.tsx", 110, 177, "useVirtualizer configuration"),
    ],
    [
        "A repo-wide search found `@tanstack/react-virtual` in `TurnNavigator.tsx` and `ui-trajectory`, not in the main Chat transcript flow.",
        "`flowItem` is explicitly only a neutral future measurement/mount unit for a virtualizer.",
        "The turn rail uses fixed 10px item sizing, overscan 3, direct transform DOM updates, and includes focused neighbors outside the normal virtual range.",
    ],
    "GPUI parity does not require transcript row virtualization as a behavioral clone, but if GPUI virtualizes for performance it must preserve anchoring, search-hidden rows, keyboard focus, measurement, scroll memory, and streaming growth semantics. The turn rail itself should be virtual or equivalently bounded.",
    [
        "Inspect behavior with hundreds/thousands of turns: no blank rows or focus loss.",
        "Use browser find/search-hidden rows if supported.",
        "Verify scroll restoration and streaming remain correct if rows are virtualized.",
    ],
    "P0",
))

R.append(row(
    "chat-turn-rail-scrolling", "conversation/chat", "virtualization and overflow",
    "The turn rail is a fixed-pitch virtualized ladder inside a capped scrolling frame, with hidden scrollbar, contained chaining, end fades, initial centering on active turn, and no compression of marks.",
    ["rust/crates/client/ui-chat/src/units/u115a"],
    [
        cite("packages/client/ui-chat/src/client/chat/TurnNavigator.tsx", 28, 39, "pitch, inset, fade, reduced-motion behavior"),
        cite("packages/client/ui-chat/src/client/chat/TurnNavigator.tsx", 110, 177, "virtualizer and focused-range behavior"),
        cite("packages/client/ui-chat/src/client/chat/TurnNavigator.tsx", 212, 225, "active-turn follow unless pointer inside"),
        cite("packages/client/ui-chat/src/client/chat/TurnNavigator.module.css", 21, 57, "frame and scroller overflow rules"),
    ],
    [
        "Turn spacing is fixed at 10px with 6px rail inset and 24px fade padding.",
        "The rail frame max height is the smaller of the visible band minus 64px and 420px.",
        "The inner scroller uses overflow-y auto, `overscroll-behavior: contain`, and hides scrollbars.",
        "The active mark is initially centered and later revealed if needed, except while the pointer is inside the rail.",
        "The rail hides entirely in containers up to 900px wide.",
    ],
    "GPUI should bound large turn counts without compressing marks, keep wheel gestures inside the rail from chaining to the transcript, expose scrollability through fades or equivalent affordance, keep active marks visible without fighting pointer use, and hide the rail in narrow layouts.",
    [
        "Create enough turns to overflow the rail: marks stay fixed pitch and rail scrolls independently.",
        "Wheel over rail at its end: transcript does not unexpectedly scroll due to chaining.",
        "Move pointer into rail while active turn changes: rail does not move under pointer.",
        "Narrow the window below 900px transcript width: rail disappears.",
    ],
))

R.append(row(
    "conv-content-width-resize", "conversation", "resizing",
    "Transcript content width is adaptive by default (64% of column clamped to 680–880px), user-draggable from 640px up to column minus a 176px edge budget, persisted in localStorage, and scaled by one or two depending on end-reserve state.",
    ["rust/crates/client/ui-conversation/src/units/u117c", "rust/crates/client/ui-conversation/src/units/u119c"],
    [
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx", 5, 14, "width preference constants"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx", 23, 44, "resolve width and drag scale"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx", 87, 128, "pointer capture drag lifecycle"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx", 160, 195, "ResizeObserver publication and persistence"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 332, 367, "handle placement and safe zones"),
    ],
    [
        "Default width resolves as `max(680, min(columnWidth * 0.64, 880))`.",
        "Dragged width clamps between 640 and `max(640, columnWidth - 176)`.",
        "Preference key is `dsh.conversation.contentWidth`; corrupt or absent values are ignored.",
        "Handles are active only in active phase; wheel events over handles forward vertical scrolling to the scrollport.",
    ],
    "GPUI should reproduce the same content width axis, drag constraints, persistence semantics, edge safety, and wheel forwarding; if localStorage is absent, an equivalent user preference store is needed.",
    [
        "Drag left/right transcript gutter: width changes symmetrically around center in normal mode.",
        "Shrink window: width clamps instead of overlapping edge safe zones.",
        "Reload app: dragged width persists.",
        "Wheel over the resize strip: transcript scrolls vertically.",
    ],
))

R.append(row(
    "conv-input-autogrow-cap", "conversation/composer", "long content behavior",
    "The composer contenteditable grows in normal flow while exactly one draft scrollport caps at the shared 336px text maximum (14 lines at 24px) and scrolls vertically; text wraps with pre-wrap, break-word, and anywhere.",
    ["rust/crates/client/ui-conversation/src/units/u119c", "rust/crates/client/ui-conversation/src/units/u121c"],
    [
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 431, 444, "shared composer text max height"),
        cite("packages/client/ui-conversation/src/client/skeleton/InputBar.module.css", 142, 159, "single scrollport and cap"),
        cite("packages/client/ui-conversation/src/client/skeleton/InputBar.module.css", 182, 202, "input growth and wrapping"),
        cite("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 231, 239, "draft wheel chaining comment and install"),
    ],
    [
        "The shared `--dsh-composer-text-max-height` is 336px.",
        "`.scroll` is documented as the ONLY scrolling box in the composer.",
        "The contenteditable uses `white-space: pre-wrap`, `word-break: break-word`, and `overflow-wrap: anywhere`.",
        "Wheel chaining forwards delta to conversation only when the capped draft cannot move farther in that direction; short drafts never trap the gesture.",
    ],
    "GPUI composer must auto-grow to the same cap, scroll only inside the draft after that, preserve whitespace and break unbreakable strings rather than overflow horizontally, and chain wheel gestures at draft edges exactly once.",
    [
        "Paste 30 lines: input grows then scrolls internally at cap.",
        "Paste a long token/URL: wraps rather than widening card.",
        "Wheel inside short draft: conversation scrolls.",
        "Wheel inside capped long draft until edge, then conversation scrolls.",
    ],
))

R.append(row(
    "conv-header-truncation", "conversation", "truncation and wrapping",
    "Conversation header breadcrumbs cap segments at 220px with single-line ellipsis; the title cluster clips overflowing actions with a fade instead of becoming scrollable; view tab labels cap at 88px and tabs wrap to additional rows.",
    ["rust/crates/client/ui-conversation/src/units/u119c"],
    [
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 84, 102, "title cluster clipping and fade"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 120, 157, "breadcrumb ellipsis"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 224, 238, "tabs wrap"),
        cite("packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css", 314, 314, "tab label ellipsis"),
    ],
    [
        "Breadcrumb segments use max-width 220px, overflow hidden, text-overflow ellipsis, nowrap.",
        "Title cluster uses `overflow: clip` specifically to avoid becoming a scroll container that focus could scroll.",
        "View tab row and view tabs use flex wrapping.",
        "Tab labels cap at 88px with ellipsis.",
    ],
    "GPUI header overflow should truncate breadcrumbs/tabs rather than push controls away or create accidental horizontal scrolling; overflow actions should be clipped/faded and remain keyboard-safe.",
    [
        "Use very long workspace/session names: breadcrumb truncates with ellipsis.",
        "Narrow header: actions do not overlap or horizontally scroll.",
        "Open many views: tab row wraps and header grows rather than clipping tabs.",
    ],
))

R.append(row(
    "chat-markdown-overflow", "conversation/chat", "overflow wrapping",
    "Markdown body text wraps anywhere; pre blocks scroll internally; KaTeX and tables cap horizontal overflow in wrappers; wide tables may break out to transcript width while retaining horizontal scrolling and cell min/max widths.",
    ["rust/crates/client/ui-primitives/src/units/u133b", "rust/crates/client/ui-chat/src/units/u116b"],
    [
        cite("packages/client/ui-primitives/src/markdown/MarkdownText.module.css", 5, 10, "markdown anywhere wrapping"),
        cite("packages/client/ui-primitives/src/markdown/MarkdownText.module.css", 167, 171, "pre overflow auto"),
        cite("packages/client/ui-primitives/src/markdown/MarkdownText.module.css", 191, 206, "KaTeX/table horizontal scroll"),
        cite("packages/client/ui-primitives/src/markdown/MarkdownText.module.css", 242, 278, "table natural/fill widths and cell bounds"),
        cite("packages/client/ui-chat/src/client/chat/AssistantMarkdown.module.css", 31, 51, "wide-table breakout"),
    ],
    [
        "Markdown root uses `overflow-wrap: anywhere`.",
        "`pre` uses `overflow: auto`.",
        "Table wrappers use max-width 100%, overflow-x auto, and overscroll containment.",
        "Wide tables use width max-content/max-content, cells min-width 100px and max-width min(30vw, 320px).",
        "Assistant wide tables can break out of the message column to use transcript width.",
    ],
    "GPUI markdown must distinguish inline wrapping from block-level horizontal scrolling: prose and inline code should not force horizontal scrolling, while code blocks/tables/math may scroll locally; wide-table breakout must not overflow the whole window.",
    [
        "Paste a long unbroken prose token: wraps.",
        "Paste long code line: code block scrolls horizontally without moving transcript.",
        "Render 6-column table: local horizontal scroll and no window overflow.",
        "Narrow viewport: table cells respect min/max and no sideways shift occurs.",
    ],
))

R.append(row(
    "chat-user-message-bounds", "conversation/chat", "long content behavior",
    "User message stacks are right-aligned and capped to the smaller of 70.2% of the chat content axis and 82% of available width; attachment cards are fixed 240px with ellipsis for filename/metadata.",
    ["rust/crates/client/ui-chat/src/units/u120b"],
    [
        cite("packages/client/ui-chat/src/client/chat/MessageItem.module.css", 3, 21, "user row and width cap"),
        cite("packages/client/ui-chat/src/client/chat/MessageItem.module.css", 306, 358, "attachment row/card and ellipsis"),
    ],
    [
        "The 525px figma cap is expressed as `contentWidth * 0.702`, also capped at 82%.",
        "File cards are fixed 240px wide and use one-line ellipsis for filename and metadata.",
    ],
    "GPUI user bubbles and attachments should preserve proportional width caps and truncate fixed card metadata rather than overflow or resize unpredictably.",
    [
        "Send a long message at default width: bubble is about 525px max on the default 748px axis.",
        "Drag transcript wider/narrower: bubble cap tracks axis but stays within 82%.",
        "Attach a file with a very long name: card remains 240px and ellipsizes.",
    ],
))

R.append(row(
    "workspace-list-scroll", "workspace", "scroll ownership",
    "The expanded workspace section is capped to one shell viewport; after shell navigation scrolls away, the section list becomes its own vertical scroller, with horizontal overflow hidden and stable scrollbar gutter. While the shell can still scroll downward, the nested list disables its own user scrolling.",
    ["rust/crates/client/ui-workspace/src/units/u163b"],
    [
        cite("packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css", 12, 26, "section height cap"),
        cite("packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css", 336, 367, "listArea scroller and container scroll-state rule"),
    ],
    [
        "Expanded root max-height is `100cqh`; search-expanded state is exactly `100cqh`.",
        "List area uses overflow-x hidden, overflow-y auto, and stable gutter in expanded mode.",
        "A container scroll-state rule switches list overflow-y to hidden while the sidebar viewport can still scroll down.",
    ],
    "GPUI workspace/sidebar nesting must prioritize outer navigation scrolling first, then transfer scrolling to the session list, without horizontal leakage or gutter jitter.",
    [
        "Make sidebar content taller than viewport: wheel first moves outer navigation.",
        "Reach the workspace list boundary: list scrolls internally.",
        "Use a short list: no unnecessary inner scrollbar.",
        "Verify no horizontal scrollbar with long row content.",
    ],
))

R.append(row(
    "workspace-row-truncation-marquee", "workspace", "truncation/ellipsis",
    "Workspace/session titles and search rows use single-line ellipsis; hovered session titles marquee the hidden overflow at 30px/s after an 8px minimum threshold, drop the resting ellipsis, fade clipping edges, and reduced motion jumps to the far edge.",
    ["rust/crates/client/ui-workspace/src/units/u163b", "rust/crates/client/ui-workspace/src/units/u165b", "rust/crates/client/ui-primitives/src/units/u131a"],
    [
        cite("packages/client/ui-workspace/src/client/rows/Rows.module.css", 60, 109, "search row ellipsis"),
        cite("packages/client/ui-workspace/src/client/rows/Rows.module.css", 181, 217, "session/project title ellipsis"),
        cite("packages/client/ui-workspace/src/client/rows/Rows.module.css", 299, 324, "hover ellipsis removal"),
        cite("packages/client/ui-primitives/src/Marquee.tsx", 10, 16, "threshold and speed"),
        cite("packages/client/ui-primitives/src/Marquee.tsx", 57, 69, "marquee contract"),
        cite("packages/client/ui-primitives/src/Marquee.module.css", 1, 47, "ellipsis, masks, reduced motion"),
    ],
    [
        "Resting rows use overflow hidden, text-overflow ellipsis, nowrap.",
        "Search workspace names are capped at 40% when a snippet exists and 100% when alone.",
        "Marquee ignores overflow of at most 8px and otherwise travels at 0.03 px/ms (30px/s).",
        "Touch pointer entry does not trigger marquee.",
        "Reduced motion shows the far edge immediately.",
    ],
    "GPUI row truncation should include discoverability for hidden long titles, either exact marquee parity or an approved equivalent; touch/reduced-motion behavior must not rely on animation.",
    [
        "Create long session title: resting row ellipsizes.",
        "Hover with mouse: text reveals to far edge smoothly and returns on leave.",
        "Overflow only 5px: no jitter marquee.",
        "Use touch modality: actions visible but no hover marquee dependency.",
        "Enable reduced motion: far edge appears without animation.",
    ],
))

R.append(row(
    "workspace-search-reveal-scroll", "workspace", "scroll navigation",
    "Search navigation reveals a row with scrollIntoView block nearest, expands ancestor groups first, then acknowledges the reveal request.",
    ["rust/crates/client/ui-workspace/src/units/u165b", "rust/crates/client/ui-workspace/src/units/u165c"],
    [
        cite("packages/client/ui-workspace/src/client/rows/Rows.tsx", 563, 567, "scrollIntoView nearest on reveal"),
        cite("packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx", 379, 385, "expand ancestors for reveal"),
    ],
    [
        "Reveal uses `scrollIntoView({ block: nearest })`.",
        "Workspace expansion state is raised for the reveal group and ancestors before row display.",
    ],
    "GPUI search-to-row navigation should minimally scroll the nested list/shell so the target is visible and must expand containing groups before attempting reveal.",
    [
        "Search for a session inside collapsed workspace groups.",
        "Activate result: groups expand and row becomes visible with minimal scrolling.",
        "Repeat for first/last row in long list: no overscroll jump or hidden target.",
    ],
))

R.append(row(
    "settings-panel-scroll", "settings", "scroll ownership",
    "Settings uses a fixed 824×min(800px, viewport minus air) modal; navigation and options scroll independently, with the panel clipping overflow and the options column owning long section content.",
    ["rust/crates/client/ui-settings-general/src/units/u158b"],
    [
        cite("packages/client/ui-settings-general/src/client/SettingsRoot.module.css", 98, 132, "fixed panel geometry and clipping"),
        cite("packages/client/ui-settings-general/src/client/SettingsRoot.module.css", 162, 169, "nav vertical scrolling"),
        cite("packages/client/ui-settings-general/src/client/SettingsRoot.module.css", 258, 265, "options vertical scrolling"),
    ],
    [
        "Panel width is 824px, max-width viewport minus 48px, height min(800px, viewport minus top/bottom air).",
        "Panel overflow is hidden.",
        "Nav list scrolls vertically; options area scrolls vertically.",
        "The comments state fixed height avoids resizing under the pointer on nav clicks.",
    ],
    "GPUI settings should keep the modal stable across section switches and independently scroll nav/content rather than resizing to content or leaking overflow outside the rounded panel.",
    [
        "Open a long settings section: options scroll while nav remains stable.",
        "Switch sections with different content heights: panel dimensions do not change.",
        "Create many nav entries if possible: nav scrolls independently.",
    ],
))

R.append(row(
    "settings-narrow-nav", "settings", "responsive overflow",
    "Below 768px in browser-like shells, settings becomes full viewport and the vertical nav rail becomes a horizontal strip with hidden scrollbar, no scroll chaining, minimum 108px cells, and focus scrollIntoView nearest in both axes.",
    ["rust/crates/client/ui-settings-general/src/units/u158b"],
    [
        cite("packages/client/ui-settings-general/src/client/SettingsRoot.module.css", 267, 341, "narrow full-viewport panel and horizontal nav"),
        cite("packages/client/ui-settings-general/src/client/SettingsRoot.tsx", 83, 99, "nav focus scrollIntoView nearest"),
    ],
    [
        "The narrow media rule applies below 768px except Windows custom captions and macOS native titlebars.",
        "Horizontal nav uses overflow-x auto, overflow-y hidden, overscroll-behavior none, and hides scrollbars.",
        "Cells have min-width 108px.",
        "Focused nav buttons scroll into view with block/inline nearest.",
    ],
    "GPUI narrow settings must switch geometry rather than squeezing the desktop rail, allow horizontal nav overflow without visual scrollbar noise or chaining, and keep keyboard-focused cells visible.",
    [
        "Resize browser shell below 768px: panel fills viewport and nav is horizontal.",
        "Tab through nav: focused offscreen cell scrolls into view.",
        "Scroll horizontal nav at edge: background/content does not chain-scroll.",
        "On desktop platform chrome: verify platform exception matches product target.",
    ],
))

R.append(row(
    "settings-labels-truncation", "settings", "truncation/ellipsis",
    "Settings navigation labels ellipsize in a flexible min-width-zero cell; narrow title text also ellipsizes; settings document action labels are capped at 180px with ellipsis.",
    ["rust/crates/client/ui-settings-general/src/units/u158b"],
    [
        cite("packages/client/ui-settings-general/src/client/SettingsRoot.module.css", 207, 213, "nav label ellipsis"),
        cite("packages/client/ui-settings-general/src/client/SettingsRoot.module.css", 292, 297, "narrow nav title ellipsis"),
        cite("packages/client/ui-settings-general/src/client/SettingsDocumentAction.module.css", 3, 15, "document action label cap"),
    ],
    [
        "Desktop nav labels are flex 1, min-width 0, nowrap ellipsis.",
        "Narrow nav labels become flex none.",
        "Document action labels cap at 180px.",
    ],
    "GPUI settings labels should prefer truncation over overlapping controls, while keeping flexible layout constraints so close/action controls remain clickable.",
    [
        "Use long localized section labels: nav ellipsizes without widening panel.",
        "Narrow viewport with long Settings title: title truncates rather than pushing close button offscreen.",
    ],
))

R.append(row(
    "layout-sidebar-widths", "layout/sidebar", "sidebar widths and resizing",
    "Left sidebar width defaults to 280px, user drag clamps to 264–420px, collapsed rail is 56px, drawer mode starts below 768px, auto-collapse below 1024px; closing forgets drag width while responsive collapse preserves it.",
    ["rust/crates/client/ui-layout/src/units/u147a"],
    [
        cite("packages/client/ui-layout/src/client/columns.ts", 10, 31, "width constants"),
        cite("packages/client/ui-layout/src/client/stores.ts", 69, 76, "store contract comments"),
        cite("packages/client/ui-layout/src/client/stores.ts", 103, 124, "sidebar actions"),
        cite("packages/client/ui-layout/src/client/AppFrame.tsx", 170, 196, "responsive collapse/drawer state"),
        cite("packages/client/ui-layout/src/client/AppFrame.tsx", 253, 260, "drag base updates"),
    ],
    [
        "Constants: center min 400, sidebar min 264, max 420, default 280, collapsed 56, drawer breakpoint 768, auto-collapse 1024.",
        "Closing through wide toggle forgets custom width and reopening restores default; narrow responsive collapse only flips an override and preserves width.",
        "Crossing auto-collapse/drawer breakpoints clears the narrow override.",
    ],
    "GPUI shell geometry must reproduce these width constraints and responsive state distinctions, especially not losing a user width merely because a window resize temporarily auto-collapses the sidebar.",
    [
        "Drag sidebar below/above bounds: clamps at 264/420.",
        "Close and reopen wide: returns to 280 default.",
        "Narrow below 1024 then re-widen: previous width returns.",
        "Below 768 browser shell: sidebar becomes overlay drawer rather than squeezing center.",
    ],
))

R.append(row(
    "layout-column-competition", "layout/sidebar", "resizing",
    "Column solving protects the center at 400px while a right panel is open; the right panel shrinks or loses its track first, and only without that track may center fall below 400px. Right panel defaults to 45% frame width, min 300px, max 70% frame.",
    ["rust/crates/client/ui-layout/src/units/u147a"],
    [
        cite("packages/client/ui-layout/src/client/columns.ts", 1, 5, "normal column geometry policy"),
        cite("packages/client/ui-layout/src/client/columns.ts", 26, 31, "rightbar constants"),
        cite("packages/client/ui-layout/src/client/columns.ts", 55, 64, "computeColumns algorithm"),
        cite("packages/client/ui-layout/src/client/stores.ts", 125, 138, "rightbar width actions"),
    ],
    [
        "Rightbar minimum is 300px, default ratio .45, max ratio .7.",
        "computeColumns removes the right track when available space after sidebar and center minimum is below 300.",
        "Center width is `max(0, viewport - sidebar - rightbar)`.",
    ],
    "GPUI window resizing must arbitrate columns in the same priority order and never let a right panel preference permanently crush the center when space is insufficient.",
    [
        "Open right panel and narrow window: right track shrinks/disappears before center goes below 400.",
        "Widen again: saved right panel width preference is restored subject to clamps.",
        "Drag right panel: clamps at 300 and 70% viewport.",
    ],
))

R.append(row(
    "layout-drag-and-transitions", "layout/sidebar", "resizing",
    "Frame drag handles are 8px hit strips centered on borders with pointer capture and rAF-throttled updates; drag disables track easing, while discrete open/close transitions are eased and reduced motion disables them.",
    ["rust/crates/client/ui-layout/src/units/u147a"],
    [
        cite("packages/client/ui-layout/src/client/AppFrame.tsx", 62, 126, "DragHandle implementation"),
        cite("packages/client/ui-layout/src/client/AppFrame.tsx", 202, 218, "drag and transition policy comments"),
        cite("packages/client/ui-layout/src/client/AppFrame.module.css", 11, 24, "track transition rules"),
        cite("packages/client/ui-layout/src/client/AppFrame.module.css", 214, 241, "handle geometry and transition suppression"),
    ],
    [
        "Drag updates report dx against a frozen drag-start width and are rAF-throttled.",
        "CSS disables grid/handle transitions while `data-dragging` is present.",
        "Handles are 8px wide, centered with -4px margin, z-index 11, and touch-action none.",
    ],
    "GPUI resizing should track the pointer without animation lag or compounding deltas, preserve touch/pointer capture behavior, and use animation only for discrete open/close rather than live resizing.",
    [
        "Drag either frame divider slowly/quickly: column follows pointer without rubber-banding.",
        "Release outside original hit strip due to capture: final width still commits once.",
        "Toggle sidebar/right panel: transition is smooth unless reduced motion is enabled.",
    ],
))

R.append(row(
    "rightbar-panel-overflow", "sidebar/right panel", "overflow clipping",
    "The right sidebar panel is absolutely positioned at the frame edge with width supplied as a CSS variable; hidden docked items slide off-edge, and overflow is clipped without making the panel a scroll container so fixed floating children escape.",
    ["rust/crates/client/ui-sidebar-right/src/units/u161c"],
    [
        cite("packages/client/ui-sidebar-right/src/client/shell/SidebarRight.module.css", 31, 55, "panel width and overflow clip contract"),
        cite("packages/client/ui-sidebar-right/src/client/shell/SidebarRight.module.css", 69, 99, "docked item slide and starting style"),
    ],
    [
        "The panel width is `--dsh-sidebar-right-panel-width`.",
        "`overflow: clip` prevents hidden docked items widening frame scrollable overflow.",
        "The comment explicitly says clip avoids making the panel a scroll container and does not clip fixed floating children whose containing block is the viewport.",
        "Only docked grid items/dividers translate; the common panel remains untransformed so fixed floating children escape.",
    ],
    "GPUI right-panel hide/show must not create phantom horizontal scrolling, and floating panes/menus must not be clipped merely because docked content is clipped for overflow control.",
    [
        "Open enough right-panel splits to exceed width and hide panel: no horizontal shell scroll appears.",
        "Open a floating pane/menu while docked content is hidden/shown: it remains visible.",
        "Toggle panel repeatedly: slide state does not trap keyboard focus offscreen.",
    ],
))

R.append(row(
    "quote-preview-popover", "conversation/shared primitive", "truncation and overflow",
    "Compact quote previews measure actual inline clipping with ResizeObserver; only clipped excerpts (or summary replacements) open a viewport-fitting scrollable popover.",
    ["rust/crates/client/ui-primitives/src/units/u131a"],
    [
        cite("packages/client/ui-primitives/src/QuotePreview.tsx", 50, 55, "quote preview contract"),
        cite("packages/client/ui-primitives/src/QuotePreview.tsx", 56, 72, "scrollWidth/clientWidth ResizeObserver measurement"),
        cite("packages/client/ui-primitives/src/QuotePreview.tsx", 114, 131, "hover card enablement and popover content"),
    ],
    [
        "Clipping is measured as `source.scrollWidth > source.clientWidth`.",
        "Measurement is repeated with ResizeObserver.",
        "Hover popover is disabled only when there is no summary and no measured truncation.",
    ],
    "GPUI quote/file-reference chips should expose full content only when actually truncated or semantically summarized, and should reevaluate truncation after width/font changes.",
    [
        "Insert short quote: no unnecessary popover.",
        "Insert long quote and resize composer/message width: popover availability updates.",
        "Open popover: full text wraps/scrolls within viewport rather than overflowing.",
    ],
    "P2",
))


def main():
    generated = datetime.datetime.now(datetime.timezone.utc).isoformat()
    data = {
        "schema_version": 1,
        "lane": "ui-scroll-overflow-contract",
        "generated_at": generated,
        "oracle_root": "/Users/devin/repos/deepseek-harness",
        "target_checkout": "/Users/devin/repos/deepseek-harness-gpui",
        "scope_note": "Validation matrix for scroll pinning, virtualization, overflow wrapping/clipping, truncation/ellipsis, resizing, sidebar widths, and long-content behavior across conversation, workspace, settings, layout, and shared primitive UI. It is a contract extraction, not production implementation code.",
        "target_checkout_limitation": "The read-only target checkout currently has exact three-line placeholders in the relevant target scopes, so this lane cannot assess real GPUI implementation behavior there. See target-scope-baseline.json.",
        "entries": R,
    }
    with open(os.path.join(OUT, "scroll-overflow-validation-matrix.json"), "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, ensure_ascii=False)

    with open(os.path.join(OUT, "scroll-overflow-validation-matrix.csv"), "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["id", "surface", "category", "priority", "target_scopes", "oracle_contract_summary", "parity_expectation_inference", "evidence_citations"])
        for r in R:
            w.writerow([
                r["id"], r["surface"], r["category"], r["priority"], ";".join(r["target_scopes"]),
                r["oracle_contract_summary"], r["parity_expectation_inference"],
                "; ".join(f"{c['path']}:{c['line_start']}-{c['line_end']}" for c in r["evidence"]),
            ])

    scopes = sorted({s for r in R for s in r["target_scopes"]})
    base = []
    root = "/Users/devin/repos/deepseek-harness-gpui"
    for s in scopes:
        p = os.path.join(root, s, "mod.rs")
        rec = {"target_scope": s, "path": s + "/mod.rs", "exists": os.path.exists(p)}
        if os.path.exists(p):
            with open(p, encoding="utf-8") as f:
                lines = f.read().splitlines()
            rec.update(
                line_count=len(lines),
                first_lines=lines[:3],
                placeholder_exact=len(lines) == 3 and lines[0].startswith("//! Migration unit `") and "Replace this placeholder" in lines[2],
            )
        base.append(rec)
    with open(os.path.join(OUT, "target-scope-baseline.json"), "w", encoding="utf-8") as f:
        json.dump({
            "generated_at": generated,
            "target_checkout": root,
            "note": "Read-only static observation only; placeholder status does not describe lane worktrees owned by implementation agents.",
            "scopes": base,
        }, f, indent=2)
    print(f"wrote {len(R)} matrix entries and {len(base)} target scope observations")


if __name__ == "__main__":
    main()
