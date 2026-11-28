#!/usr/bin/env python3
"""Build the UI conversation parity matrix artifacts.

The matrix is source-map support data, not production implementation code.
"""
import csv
import json
from pathlib import Path

OUT = Path(__file__).resolve().parent
LANE = "origin/devin/lane-ui-conversation-tools"
SHELL = "origin/gpui-rust-rewrite"


def oc(path, line, symbol, expect):
    return {"system": "oracle", "path": path, "lines": [line, line], "symbol": symbol, "expect": expect}


def ocr(path, start, end, symbol, expect):
    return {"system": "oracle", "path": path, "lines": [start, end], "symbol": symbol, "expect": expect}


def nc(path, line, symbol, expect, ref=LANE):
    return {"system": "native", "ref": ref, "path": path, "lines": [line, line], "symbol": symbol, "expect": expect}


def ncr(path, start, end, symbol, expect, ref=LANE):
    return {"system": "native", "ref": ref, "path": path, "lines": [start, end], "symbol": symbol, "expect": expect}


def row(id, category, control, behavior, oracle, native_state, parity, native=None, gaps=None, integration="lane branch only; not observed wired into the GPUI shell", confidence="parity assessment is inference from cited source; cited lines are verified facts"):
    return {
        "id": id,
        "category": category,
        "screen_control": control,
        "oracle_behavior_fact": behavior,
        "oracle_citations": oracle,
        "native_state": native_state,
        "native_citations": native or [],
        "integration_state": integration,
        "parity": parity,
        "confidence": confidence,
        "gaps": gaps or [],
    }

rows = [
    row(
        "shell-main-composition", "screen/shell", "Main conversation panel composition",
        "The Web shell registers main.conversation beneath main, then separately registers conversation root/content/session/header/composer entries through the slot graph.",
        [ocr("packages/client/ui-conversation/src/client/apply.ts", 337, 342, "registerConversationRoot", "main.conversation"),
         ocr("packages/client/ui-conversation/src/client/apply.ts", 573, 585, "slots.inject main", "registerComposerBar"),
         ocr("packages/client/ui-conversation/src/client/contract/slots.ts", 228, 237, "conversation shell slots", "main.conversation")],
        "shell-fixed-composition", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 681, 690, "conversation shell frame", ".child(header)", SHELL),
         ncr("rust/crates/client/ui-renderer/src/units/u124a/registry.rs", 1, 7, "native slot registry goal", "named slots")],
        ["Native shell uses fixed widget composition rather than the oracle's registered conversation composition graph.", "No evidence that ui-conversation/u117a models are routed into the shell."],
        "split evidence: shell is on origin/gpui-rust-rewrite; lane models are on origin/devin/lane-ui-conversation-tools"
    ),
    row(
        "session-header-chrome", "screen/shell", "Session title, breadcrumb lineage, actions, utilities, corner",
        "ConversationSessionHeader derives subagent ancestry, renders clickable lineage, title-adjacent actions, utilities and a far-right corner slot.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 108, 116, "ConversationSessionHeader inputs", "deriveAncestry"),
         ocr("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 157, 213, "breadcrumb/actions", "renderSlot('conversation.session.header.actions'"),
         oc("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 216, "utilities slot", "conversation.session.header.utilities"),
         oc("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 225, "corner slot", "conversation.session.header.corner")],
        "shell-mock", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 541, 577, "native shell header", "truncated(title)", SHELL)],
        ["Native title is first local mock message or the localized new-session label.", "No breadcrumb, lineage, actions, utilities, corner, context menu, or View tab slots in the shell implementation."],
        "shell branch evidence only"
    ),
    row(
        "conversation-view-tabs", "screen/shell", "Conversation View tabs and overflow menu",
        "When more than one view exists, the header renders role=tablist buttons, width-limited visible tabs and a More menu whose rows can open or pin views.",
        [oc("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 119, "tab visibility", "tabs.length > 1"),
         ocr("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 141, 149, "visible/more partition", "visibleViewLimit"),
         ocr("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 232, 244, "tab buttons", "role=\"tablist\""),
         ocr("packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx", 247, 257, "more menu", "onPinnedChange")],
        "missing-in-lane-and-shell", "none",
        [],
        ["No tab strip, view pinning, or overflow menu found in the inspected native lane or shell sources."],
        "not present in inspected refs"
    ),
    row(
        "active-conversation-view", "screen/shell", "Active conversation view rendering",
        "DefaultConversationViews restores/persists drafts and renders exactly the selected conversation.view entry with owner data.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx", 26, 28, "draft persistence binding", "bindDraftPersistence"),
         oc("packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx", 36, "conversation.view", "renderSlot('conversation.view'")],
        "missing-in-shell", "none",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 525, 535, "fixed conversation fn", "fn conversation", SHELL)],
        ["The native shell has a fixed transcript pane rather than selectable registered Conversation views."],
        "shell branch evidence only"
    ),
    row(
        "blank-hero", "screen/shell", "Blank-session hero",
        "The oracle blank home composes workspace picker, agent preset, hero options, brand mark and a resident composer inside conversation.hero.frame.",
        [oc("packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx", 132, "workspace slot", "conversation.hero.workspace"),
         oc("packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx", 145, "agent preset slot", "conversation.hero.agentPreset"),
         oc("packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx", 146, "hero options slot", "conversation.hero.options"),
         ocr("packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx", 134, 157, "HeroShell", "conversation.hero.brand.mark")],
        "shell-mock-partial", "medium",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 578, 632, "native blank hero", "hero.headline", SHELL)],
        ["Native blank state has fish, headline, preview badge and centered composer.", "No workspace picker, agent preset, hero options, or frame slots."],
        "shell branch evidence only"
    ),
    row(
        "resident-scroll-composer", "screen/shell", "Conversation scrollport and resident composer",
        "ConversationContent measures the composer/viewport, keeps the composer mounted across home/transcript phases and uses data-conversation-scroll as the shared scroll body.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx", 45, 75, "viewport measurements", "--dsh-conversation-viewport-height"),
         ocr("packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx", 187, 215, "composer chain and scroll body", "data-conversation-scroll")],
        "shell-mock-partial", "medium",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 661, 678, "native transcript scroll and composer", "scroll_area", SHELL)],
        ["Native shell has transcript scroll plus docked composer.", "No composer-chain takeover, measured CSS variables, shared scrollport contract, or phase-preserving oracle composition."],
        "shell branch evidence only"
    ),
    row(
        "session-side-panel", "screen/shell", "Session details side panel",
        "The oracle session panel is a header utility plus chat aside; it can dock or overlay, persists dsh.sessionPanel.pinned, returns focus, and renders registered sections.",
        [ocr("packages/client/ui-session-panel/src/client/index.ts", 63, 91, "panel registrations", "conversation.chat.aside"),
         ocr("packages/client/ui-session-panel/src/client/visibility.ts", 19, 23, "presentationOf", "docked"),
         oc("packages/client/ui-session-panel/src/client/visibility.ts", 7, "pinned key", "dsh.sessionPanel.pinned"),
         ocr("packages/client/ui-session-panel/src/client/SessionPanel.tsx", 229, 248, "SessionPanel", "presentationOf"),
         oc("packages/client/ui-session-panel/src/client/SessionPanel.tsx", 300, "panel section slot", "conversation.session.panel.section")],
        "partial-state-only", "low",
        [ncr("rust/crates/client/ui-conversation/src/units/u117a/README.md", 12, 13, "lane mapping", "ui-session-panel/u126b")],
        ["Lane README claims only ui-session-panel visibility as ported; no GPUI panel, toggle, sections, overlay dismissal or focus behavior found in inspected lane output."],
        "lane branch only"
    ),
    row(
        "composer-editor", "composer", "Draft editor surface",
        "The oracle uses a Lexical-backed DraftEditor in one capped scroll surface with chip decorator portals, semantic draft state, placeholder chain and workspace-trigger keyboard behavior.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 484, 505, "DraftEditor composition", "DraftEditor"),
         oc("packages/client/ui-conversation/src/client/input/editor/DraftEditor.tsx", 38, "DraftEditor", "export function DraftEditor"),
         oc("packages/client/ui-conversation/src/client/draft.ts", 1, "semantic drafts", "Semantic draft snapshots")],
        "shell-mock-low", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 419, 460, "native draft display", ".split('\\n')", SHELL),
         ncr("rust/apps/dsh-gpui/src/main.rs", 482, 503, "native composer key handling host", "on_key_down", SHELL)],
        ["Native shell manually stores a String, redraws lines and a fake caret; it is not a text editing control.", "No selection, clipboard, chips/references/quotes, semantic draft spans, composition/IME state, placeholder chain, or attachments editor behavior."],
        "shell branch evidence only"
    ),
    row(
        "composer-keymap", "composer", "Enter/newline/accelerated submit, history, paste, Escape and IME guards",
        "The oracle keymap registers Enter, arrows, Escape and paste at Lexical command priority; plain Enter submits, Ctrl/Cmd Enter selects accelerated delivery, Shift+Enter remains newline, repeat and IME-composing Enter are swallowed.",
        [oc("packages/client/ui-conversation/src/client/input/editor/keymap.ts", 43, "enter contract", "Plain Enter submits"),
         oc("packages/client/ui-conversation/src/client/input/editor/keymap.ts", 219, "registerComposerKeymap", "export function registerComposerKeymap"),
         ocr("packages/client/ui-conversation/src/client/input/editor/keymap.ts", 288, 299, "history and escape commands", "KEY_ARROW_UP_COMMAND"),
         oc("packages/client/ui-conversation/src/client/input/editor/keymap.ts", 337, "repeat guard", "machine-gun sends"),
         oc("packages/client/ui-conversation/src/client/input/editor/keymap.ts", 339, "accelerated submit", "handlers.submit")],
        "shell-mock-low", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 114, 132, "native composer_key", "composer_key", SHELL)],
        ["Native handles Enter/Shift+Enter/backspace/plain key characters only.", "No accelerated submit, history, paste routing, Escape layering, IME composition guard, repeat guard, slash/menu arbitration, or selection-aware behavior."],
        "shell branch evidence only"
    ),
    row(
        "submit-machine", "composer", "Submit plane state machine",
        "SubmitMachine freezes one in-flight slot, adjudicates leading slash drafts, keeps ordinary messages read-only until Host acceptance, clears only after acceptance, and restores editing on refusal/failure.",
        [ocr("packages/client/ui-conversation/src/client/input/machine.ts", 1, 9, "machine contract", "zero React"),
         ocr("packages/client/ui-conversation/src/client/input/machine.ts", 138, 154, "enter handling", "adjudicating"),
         ocr("packages/client/ui-conversation/src/client/input/machine.ts", 205, 216, "sink settlement", "commit-draft")],
        "shell-mock-low", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 100, 112, "native send", "fn send", SHELL)],
        ["Native send appends a local user Message and clears the draft immediately; no Host submission, command adjudication, refusal restore, sending phase, or in-flight slot."],
        "shell branch evidence only"
    ),
    row(
        "queue-steer-policy", "composer", "Busy-send queue/steer policy",
        "ComposerSubmissionPolicy resolves Enter/click delivery into queue versus steer using configurable busyEnter, running state and transport steering support.",
        [oc("packages/client/ui-conversation/src/client/input/submission-policy.ts", 30, "resolveSubmitMode", "export function resolveSubmitMode"),
         ocr("packages/client/ui-conversation/src/client/input/submission-policy.ts", 36, 38, "queue/steer branch", "steeringAvailable"),
         oc("packages/client/ui-conversation/src/client/input/facade.ts", 520, "steerQueue action", "steerQueue")],
        "missing", "none",
        [],
        ["No queue/steer mode or configurable busy-enter behavior found in inspected native lane or shell composer."],
        "not present in inspected refs"
    ),
    row(
        "primary-action-state", "composer", "Primary send/stop/continue control",
        "InputBar computes primaryStops/primaryRetries/primaryDisabled and a mode-sensitive label, then invokes stop, retry or keyboard.submit from one primary button.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 366, 384, "primary state derivation", "primaryStops"),
         ocr("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 395, 407, "primary action", "keyboard.submit"),
         ocr("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 564, 593, "primary button", "aria-busy")],
        "shell-mock-low", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 474, 481, "native send button", "composer-send", SHELL)],
        ["Native has only a dimmed send icon when the draft is empty.", "No stop, retry/continue, sending spinner, owner-blocked, upload-pending or busy queue/steer states."],
        "shell branch evidence only"
    ),
    row(
        "composer-toolbar-slots", "composer", "Composer toolbar controls",
        "The oracle renders command menu, permission and plan controls, left/right extension slots, model selector, expandable activity control, stop and primary submit in one toolbar row.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 506, 547, "toolbar slots", "conversation.input.permission"),
         ocr("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 548, 563, "independent stop", "input.stop"),
         ocr("packages/client/ui-conversation/src/client/contract/slots.ts", 316, 372, "composer slot inventory", "conversation.input.model")],
        "shell-mock-low", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 514, 520, "native plus and send", "composer-add", SHELL)],
        ["Native has an inert plus button and send button only.", "No command menu behavior, permission/plan/model controls, activity expansion, or extension slots."],
        "shell branch evidence only"
    ),
    row(
        "attachments-intake", "composer", "Attachment rail, file pick/paste/drop and uploads",
        "The oracle file action picks files, document-level paste routes files to a composer, draft files are staged through ConversationController, upload state retries/errors surface in the attachment slot, and path references use host paths when available.",
        [ocr("packages/client/ui-conversation/src/client/apply.ts", 302, 310, "file command", "input.file"),
         ocr("packages/client/ui-conversation/src/client/apply.ts", 498, 537, "addFiles", "createDrafts"),
         oc("packages/client/ui-conversation/src/client/input/file-intake.ts", 41, "createComposerFileIntake", "export function createComposerFileIntake"),
         oc("packages/client/ui-conversation/src/client/service.ts", 335, "createDrafts", "createDrafts"),
         oc("packages/client/ui-conversation/src/client/service.ts", 360, "retryFileUpload", "retryFileUpload")],
        "missing", "none",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 514, 519, "inert plus visual", "plus-outline", SHELL)],
        ["Native plus button has no click handler in the inspected shell.", "No attachments, upload lifecycle, file references, image limits, paste/drop routing, or attachment rail."],
        "shell branch evidence only"
    ),
    row(
        "draft-persistence", "composer", "Per-session draft persistence and migration",
        "DefaultConversationViews binds draft persistence while a session view is active; apply.moveDraft can move a draft and attachment ids to another session only while no send is in flight.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx", 26, 28, "bind persistence", "persistDraft"),
         ocr("packages/client/ui-conversation/src/client/apply.ts", 367, 390, "moveDraft", "rebindDraftFiles")],
        "missing", "none",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 48, 50, "single draft field", "draft: String", SHELL)],
        ["Native shell has one in-memory draft for one mock session only.", "No per-session persistence, restore, migration, or attachment transfer."],
        "shell branch evidence only"
    ),
    row(
        "queue-dock", "composer", "Queued-message dock",
        "QueueDock renders durable queued rows plus local pending submissions, supports collapse, edit/save/cancel, remove and steer actions with mutable-session and running-state gates.",
        [ocr("packages/client/ui-conversation/src/client/queue/QueueDock.tsx", 103, 124, "queue projection", "pendingSubmissions"),
         ocr("packages/client/ui-conversation/src/client/queue/QueueDock.tsx", 238, 318, "row actions", "queue.steer"),
         ocr("packages/client/ui-conversation/src/client/queue/QueueDock.tsx", 393, 407, "queueDockEntry", "conversation service unavailable")],
        "missing", "none",
        [],
        ["No queued-message dock or queue editing/steering controls found in inspected native lane or shell."],
        "not present in inspected refs"
    ),
    row(
        "context-meter", "composer", "Context occupancy meter",
        "ContextMeter reads contextPressure/contextBreakdown projections, renders a ring/percentage and a click-open composition breakdown with token counts.",
        [ocr("packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx", 1, 4, "meter contract", "contextPressure"),
         ocr("packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx", 56, 63, "projection reads", "contextBreakdown"),
         oc("packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", 602, "meter below composer", "ContextMeter")],
        "missing", "none",
        [],
        ["No context occupancy meter or breakdown panel found in inspected native lane or shell."],
        "not present in inspected refs"
    ),
    row(
        "event-assembler", "transcript/projection", "Conversation event assembly",
        "The oracle UiConversation assembler folds durable Session events into typed nodes through event definitions with stable context identity and live overlays.",
        [ocr("packages/client/ui-conversation/src/client/conversation/assembler.ts", 1, 20, "oracle assembler module", "ConversationLocationIndex"),
         oc("packages/client/ui-chat/src/client/conversation-nodes/assistant.ts", 303, "assistant lifecycle", "Per-step Assistant lifecycle")],
        "implemented-partial", "medium",
        [ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 1, 6, "native assembler contract", "ConversationNode"),
         ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 90, 105, "apply seq gate", "out-of-order"),
         ncr("rust/crates/client/ui-conversation/src/units/u117a/records.rs", 242, 323, "ConversationNode union", "pub enum ConversationNode")],
        ["Native assembler is real and typed, but much smaller than oracle: no location index, group tree, view definitions, paging/window semantics, inherited history, turn-tail/turn-trigger/system-prompt nodes, or publication scheduling."],
    ),
    row(
        "streaming-assistant", "transcript/streaming", "Streaming assistant text/reasoning/tool-call accumulation",
        "Oracle assistant-step state handles block-start, text/reasoning deltas, tool-call deltas, block-end and usage; first visible/token timing and animation-frame publication are explicit.",
        [ocr("packages/client/ui-chat/src/client/conversation-nodes/assistant.ts", 102, 170, "updateChunk", "text-delta"),
         ocr("packages/client/ui-chat/src/client/conversation-nodes/assistant.ts", 332, 337, "publication timing", "animation-frame")],
        "implemented-partial", "medium",
        [ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 407, 475, "native live_chunk", "text-delta"),
         ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 419, 423, "first token", "first_token")],
        ["Native accumulates text/reasoning/tool-call deltas and block-end.", "It ignores usage/finish chunks and has no visibility trimming, first-visible seq, animation-frame batching, interruption evidence synthesis, or retry reset semantics."],
    ),
    row(
        "running-turn-status", "transcript/streaming", "Running status and disconnected/paused state",
        "Oracle ChatFlow appends RunningStatus after local echoes while running or while the latest turn remains open, with paused state from connection status.",
        [ocr("packages/client/ui-chat/src/client/chat/ChatFlow.tsx", 64, 96, "running status placement", "RunningStatus"),
         oc("packages/client/ui-chat/src/client/chat/RunningStatus.tsx", 48, "RunningStatus end", "")],
        "partial-model-only", "low",
        [ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 28, 33, "snapshot running flag", "running"),
         ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 171, 175, "process running title", "running.clone")],
        ["Native snapshot exposes running and process titles can show running activity.", "No dedicated whale/running status row, elapsed time, paused/disconnected state, or placement relative to local echoes."],
    ),
    row(
        "tool-lifecycle", "transcript/tools", "Tool call lifecycle and nested subcalls",
        "Oracle toolDefinition tracks preparing calls from streamed deltas, started and settled calls, results/meta/errors, recursive PTC parent-child dispatch, cycle/depth protection and interruption at closed locations.",
        [ocr("packages/client/ui-chat/src/client/conversation-nodes/tool.ts", 291, 318, "toolDefinition contract", "Root Tool preparation"),
         ocr("packages/client/ui-chat/src/client/conversation-nodes/tool.ts", 173, 222, "nested edge updates", "acceptsEdge"),
         ocr("packages/client/ui-chat/src/client/conversation-nodes/tool.ts", 273, 286, "interruption/fallback", "interruption")],
        "implemented-partial", "medium",
        [ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 206, 265, "tool call/result folding", "tool/result"),
         ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 477, 525, "nested upsert/find", "parent_call_id"),
         ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 527, 551, "settle unfinished", "INTERRUPTED")],
        ["Native has core lifecycle and nesting.", "No evidence of PTC cycle/depth protection equal to oracle, partial-argument lazy views, visibility/location policy, per-tool UI models, or rich result presentation."],
    ),
    row(
        "process-grouping", "transcript/tools", "Step process grouping and live titles",
        "Oracle collapses consecutive tool/context work into process groups, ranks activity categories, tracks latest running activity/detail and uses localized prepare/done titles.",
        [ocr("packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts", 134, 167, "processActivity", "runningDetail"),
         oc("packages/client/ui-chat/src/client/chat/step-process.ts", 28, "step process module", "")],
        "implemented-partial", "high",
        [ncr("rust/crates/client/ui-chat/src/units/u115a/process.rs", 1, 4, "process grouping contract", "process group"),
         ncr("rust/crates/client/ui-chat/src/units/u115a/process.rs", 50, 70, "activity mapping", "pub fn activity"),
         ncr("rust/crates/client/ui-chat/src/units/u115a/process.rs", 153, 179, "summarize", "pub fn summarize"),
         ncr("rust/crates/client/ui-chat/src/units/u115a/process.rs", 181, 238, "titles", "running_title")],
        ["Core category mapping, detail extraction, counting, and localized titles are present.", "UI row is one-line text only; no disclosure, item list, turn folding, motion, or per-call rows."],
    ),
    row(
        "transcript-row-rendering", "transcript/rendering", "Chat transcript rows",
        "Oracle ChatView renders keyed chat nodes/groups through conversation.chat.flow/node slots with group visibility hooks, local echoes, process folding and aside/text-interaction layers.",
        [ocr("packages/client/ui-chat/src/client/chat/ChatView.tsx", 246, 293, "chat frame slots", "conversation.chat.flow"),
         ocr("packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx", 153, 176, "keyed node dispatch", "conversation.chat.node"),
         ocr("packages/client/ui-chat/src/client/chat/ChatFlow.tsx", 25, 78, "node/group seats", "ChatNodeSeat")],
        "implemented-low-fidelity", "low",
        [ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 88, 142, "rows projection", "pub fn rows"),
         ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 144, 198, "render rows/transcript", "render_transcript")],
        ["Native projects user/assistant/reasoning/process/notice/error rows and renders simple GPUI divs.", "No keyed slot dispatch, group disclosure/folding, local echoes, images, commands/compaction/inherited history rows, node anchors, text interaction, aside layer, or process expansion."],
    ),
    row(
        "assistant-markdown", "transcript/markdown", "Assistant Markdown rendering",
        "Oracle MarkdownText renders streaming markdown with localized code/footnote labels, file mentions, local path image resolution and selection sources; unknown blocks use JsonBlock.",
        [ocr("packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx", 84, 95, "MarkdownText call", "streaming={streaming}"),
         ocr("packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx", 138, 145, "unknown JsonBlock", "JsonBlock"),
         ocr("packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx", 23, 28, "localPathMediaUrl", "fileMediaUrl")],
        "missing-renderer", "none",
        [ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 162, 165, "plain assistant text", ".child(text.clone())")],
        ["Native assistant row inserts the string directly as text; no markdown parser, code fences, links, tables, footnotes, file mentions, images or JsonBlock fallback."],
    ),
    row(
        "reasoning-presentation", "transcript/markdown", "Reasoning rows and disclosure",
        "Oracle renders nonblank reasoning blocks as independent disclosures, marks the running last block, can hide reasoning inside turn-process folding and provides a reasoning.body replacement slot.",
        [ocr("packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx", 97, 109, "reasoning rendering", "ReasoningRow"),
         ocr("packages/client/ui-chat/src/client/contract/slots.ts", 495, 500, "reasoning body slot", "conversation.chat.reasoning.body")],
        "partial-plain-text", "low",
        [ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 166, 170, "plain reasoning row", "Row::Reasoning")],
        ["Native emits secondary-colored plain reasoning text.", "No disclosure, running summary, raw/display-ready body slot, folding integration, markdown rendering or copy behavior."],
    ),
    row(
        "message-images", "transcript/rendering", "User and assistant image galleries",
        "Oracle groups consecutive assistant image blocks into one gallery and renders user images through replaceable conversation.chat.message.images/user.images slots with authorized loaders.",
        [ocr("packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx", 111, 131, "assistant image grouping", "conversation.chat.message.images"),
         ocr("packages/client/ui-chat/src/client/contract/slots.ts", 481, 488, "image slots", "conversation.chat.user.images")],
        "missing", "none",
        [ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 71, 85, "push_blocks ignores images", "AssistantBlock::Text")],
        ["Native push_blocks handles only Text and Reasoning; AssistantBlock::Image is ignored."],
    ),
    row(
        "user-message-rows", "transcript/rendering", "User/steering bubbles and local echoes",
        "Oracle user and steering rows share a right-aligned bubble factory that prepares text/attachments/reference labels, renders source decorations, and uses identical visual language for pending/local echo rows.",
        [ocr("packages/client/ui-chat/src/client/chat/MessageItem.tsx", 179, 235, "UserStyleBubble", "conversation.chat.user.before"),
         ocr("packages/client/ui-chat/src/client/chat/MessageItem.tsx", 270, 323, "PendingSubmissionBubble", "previewAttachments"),
         ocr("packages/client/ui-chat/src/client/chat/MessageItem.tsx", 333, 361, "durable user renderer", "UserMessageNodeView")],
        "partial-plain-text", "low",
        [ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 115, 119, "user rows", "Row::User"),
         ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 148, 160, "user bubble render", "justify_end")],
        ["Native renders right-aligned text-only user/steering bubbles.", "No attachments, previews, references/skills, source decoration chain, interactive user text transforms, icon actions, pending submission echo or steering batch markers."],
    ),
    row(
        "message-actions", "transcript/rendering", "Message copy/branch/time/usage action row",
        "Oracle MessageIconActions supplies copy, optional branch, clock and injected extra/usage actions; TurnTailNodeView renders assistant-actions, feature tail and usage for the closing durable message.",
        [ocr("packages/client/ui-chat/src/client/chat/MessageIconActions.tsx", 45, 88, "MessageIconActions", "useClipboardCopy"),
         ocr("packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx", 48, 76, "turn tail action row", "assistant-actions")],
        "missing", "none",
        [],
        ["No copy, branch/fork, timestamp, usage pill, feature tail or assistant action row found in native transcript renderer."],
        "not present in inspected refs"
    ),
    row(
        "retry-error-notices", "transcript/rendering", "Retry, turn error, max-token notices",
        "Oracle renders retry countdown details, terminal turn errors with failure-code mapping, and max-token warnings as persistent turn-positioned rows.",
        [ocr("packages/client/ui-chat/src/client/chat/MessageItem.tsx", 64, 129, "ModelRetryItem", "setInterval"),
         ocr("packages/client/ui-chat/src/client/chat/MessageItem.tsx", 132, 161, "TurnError/MaxTokens", "failureMessage")],
        "partial-static", "low",
        [ncr("rust/crates/client/ui-chat/src/units/u115a/transcript.rs", 120, 131, "notice/error rows", "TurnMaxTokens"),
         ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 297, 327, "retry folding", "RetryState")],
        ["Native folds retry state and emits static notice/error rows.", "No countdown, failure detail expansion, localized failure-code mapping, warning icons, or persistent turn-positioned rich rows."],
    ),
    row(
        "commands-compaction-history", "transcript/rendering", "Command, compaction, inherited-history rows",
        "Oracle registers keyed renderers for commands, manual/automatic compaction, inherited history, turn trigger/system prompt, retry/error/max-token/process/unknown node kinds.",
        [ocr("packages/client/ui-chat/src/client/chat/register-node-renderers.ts", 72, 103, "node renderer registrations", "manual-compaction"),
         ocr("packages/client/ui-chat/src/client/chat/MessageItem.tsx", 378, 405, "compaction/inherited", "InheritedHistoryNodeView")],
        "partial-model-only", "low",
        [ncr("rust/crates/client/ui-conversation/src/units/u117a/assembler.rs", 329, 381, "command/compaction folding", "command/run"),
         ncr("rust/crates/client/ui-conversation/src/units/u117a/records.rs", 302, 316, "command/compaction variants", "Compaction")],
        ["Native assembler folds command/compaction data but transcript rows ignore these variants.", "No inherited history, command-specific cards, manual compaction, system prompt or turn trigger presentation."],
    ),
    row(
        "scroll-navigation", "transcript/interaction", "Scrollback loading, tail following, return-to-bottom, turn navigation",
        "Oracle ChatView wires useChatScroll/useChatNavigation into older-history edge loading, tail-following, return-to-bottom and a TurnNavigator rail.",
        [ocr("packages/client/ui-chat/src/client/chat/ChatView.tsx", 219, 243, "scroll/navigation wiring", "useChatScroll"),
         ocr("packages/client/ui-chat/src/client/chat/ChatView.tsx", 259, 312, "history and bottom controls", "returnToBottom"),
         oc("packages/client/ui-chat/src/client/chat/use-chat-navigation.ts", 300, "useChatNavigation", "export function useChatNavigation")],
        "shell-scroll-only", "low",
        [ncr("rust/apps/dsh-gpui/src/main.rs", 666, 670, "native transcript scroll_area", "transcript_scroll", SHELL),
         ncr("rust/apps/dsh-gpui/src/main.rs", 109, 111, "scroll bottom after mock send", "scroll_to_bottom", SHELL)],
        ["Native has a scroll area and scrolls to bottom after local send.", "No paging/load older, active/busy turn rail, turn navigation, follow/unfollow logic, return-to-bottom pill, or viewport/fold interaction."],
        "shell branch evidence only"
    ),
    row(
        "text-interaction", "transcript/interaction", "Transcript text selection interactions",
        "Oracle tracks area-local text selections and renders keyed conversation.chat.text-interaction surfaces for selected finalized assistant content.",
        [oc("packages/client/ui-chat/src/client/chat/text-interaction.ts", 89, "useTextInteraction", "export function useTextInteraction"),
         ocr("packages/client/ui-chat/src/client/contract/slots.ts", 430, 431, "text interaction slot", "conversation.chat.text-interaction"),
         oc("packages/client/ui-chat/src/client/chat/AssistantNodeView.tsx", 55, "selection source gate", "textInteractionSource")],
        "missing", "none",
        [],
        ["No selection tracking, quote/copy surface, or text-interaction slot found in inspected native transcript renderer."],
        "not present in inspected refs"
    ),
    row(
        "tool-card-tree-ui", "transcript/tools", "Per-tool card tree and built-in toolviews",
        "Oracle ui-tool registers ToolCallTree as the tool-call chat node and built-in atomic toolviews for bash, read, image, office, mutation, search, web, todo, details and question rows.",
        [ocr("packages/client/ui-tool/src/client/apply.ts", 37, 56, "ui-tool registrations", "ToolCallTree"),
         ocr("packages/client/ui-tool/src/client/tool/components/ToolRow.tsx", 213, 225, "tool card selection", "terminalBody"),
         ocr("packages/client/ui-tool/src/client/tool/components/ToolRow.tsx", 443, 450, "inspect control", "row.inspect")],
        "placeholder-and-metadata-only", "low",
        [nc("rust/crates/client/ui-tool/src/units/u127a/mod.rs", 3, "placeholder", "Replace this placeholder"),
         ncr("rust/crates/web/tool-web/src/units/u114c/fetch.rs", 33, 40, "web fetch presentation metadata", "present_result"),
         ncr("rust/crates/web/tool-web/src/units/u114c/search.rs", 48, 64, "web search presentation metadata", "present_result")],
        ["Native ui-tool units remain placeholders; web tools produce card metadata but no GPUI card/tree/rows consume it.", "No detailed diff/terminal/read/search/image/todo/question UI, expansion, inspect button, or subcall tree rendering."],
    ),
    row(
        "approval-takeover", "approvals", "Approval request composer takeover",
        "Oracle consumes approval/request through a scoped waterfall, registers pending interaction state, and selector-routes conversation.composer to ApprovalPanel.",
        [ocr("packages/client/ui-approval/src/client/index.ts", 90, 108, "approval registration", "conversation.composer"),
         ocr("packages/client/ui-approval/src/client/ApprovalPanel.tsx", 9, 19, "ApprovalPanel", "allowed-once"),
         ocr("packages/client/ui-approval/src/client/contract/slots.ts", 83, 152, "PendingApproval", "answerable")],
        "implemented-partial-not-wired", "medium",
        [ncr("rust/crates/client/ui-approval/src/units/u124a/card.rs", 31, 44, "PendingApproval", "can_always"),
         ncr("rust/crates/client/ui-approval/src/units/u124a/card.rs", 68, 105, "ApprovalFlow answer state", "send_failed")],
        ["Native models a pending approval and answer flow.", "No remote waterfall listener, pending-interaction registry, composer chain selector, localized displayReason resolution, abort/delegate lifecycle, or shell wiring observed."],
    ),
    row(
        "approval-card-ui", "approvals", "Approval card controls and keyboard",
        "Oracle card shows waiting strip, subject/title/warning/description/detail, Reject/Allow once/optional Always buttons, disables after answer, re-enables after send failure, and guards Enter/Escape from modifiers, repeats, IME and editable controls.",
        [ocr("packages/client/ui-approval/src/client/ApprovalCard.tsx", 30, 51, "answer and keyboard guards", "isComposing"),
         ocr("packages/client/ui-approval/src/client/ApprovalCard.tsx", 53, 89, "card layout/actions", "allowAlways")],
        "implemented-partial", "high",
        [ncr("rust/crates/client/ui-approval/src/units/u124a/card.rs", 107, 124, "keyboard state machine", "Escape rejects"),
         ncr("rust/crates/client/ui-approval/src/units/u124a/card.rs", 159, 205, "render actions", "approval-always"),
         ncr("rust/crates/client/ui-approval/src/units/u124a/card.rs", 226, 290, "render card", "waiting")],
        ["Native GPUI card closely matches core layout/actions and keyboard state machine.", "GPUI click buttons are wired, but key events are not wired inside render_card; warning is a plain string chip rather than oracle's structured warning popover/body; subject icon absent; detail is caller-supplied but no approval.detail slot."],
    ),
    row(
        "feedback-entrypoints", "feedback", "Feedback entry points",
        "Oracle registers like/dislike controls in conversation.chat.assistant-actions, a dialog in conversation.input.overlay, feedbackUi.openSession, and a /feedback command decoration.",
        [ocr("packages/client/ui-message-feedback/src/client/index.ts", 1, 8, "surface inventory", "conversation.chat.assistant-actions"),
         ocr("packages/client/ui-message-feedback/src/client/index.ts", 98, 131, "slot registrations", "FeedbackDialog"),
         ocr("packages/client/ui-message-feedback/src/client/index.ts", 133, 140, "feedback command", "commandUi.decorate")],
        "missing-ui", "none",
        [ncr("rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs", 1, 6, "controller-only port", "messageFeedback")],
        ["Only the object-layer controller is visible in the lane output.", "No like/dislike buttons, feedback dialog, toasts, overlay entry, feedbackUi service, command decoration, or transcript action wiring."],
    ),
    row(
        "feedback-controller", "feedback", "Versioned feedback mutations",
        "Oracle controller seeds once, serializes mutations per session, compares observed versions, reconciles version conflicts, resyncs behind queued mutations after reconnect, and publishes immutable snapshots to subscribers.",
        [ocr("packages/client/ui-message-feedback/src/client/controller.ts", 118, 149, "ensure/refresh/resync", "in-flight mutation"),
         ocr("packages/client/ui-message-feedback/src/client/controller.ts", 161, 187, "rate/retract", "observed"),
         ocr("packages/client/ui-message-feedback/src/client/controller.ts", 260, 284, "serialized mutations", "operationTail")],
        "implemented-partial", "medium",
        [ncr("rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs", 1, 6, "native controller contract", "serialize"),
         ncr("rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs", 64, 75, "FeedbackRemote", "if_version"),
         ncr("rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs", 216, 249, "rate/retract", "observed"),
         ncr("rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs", 252, 277, "conflict commit", "version-conflict")],
        ["Core versioned put/delete and conflict reconciliation are present.", "Synchronous narrow trait does not expose oracle's observable subscription, concurrent load coalescing, async serialized operation tail, immutable snapshot identity, or reconnection-aware ordering evidence."],
    ),
    row(
        "question-entrypoints", "user questions", "Question request composer/card entry points",
        "Oracle mirrors answerable calls onto cards, selector-routes conversation.composer to QuestionComposer, renders answered-question chat nodes, and hands live waterfalls back at teardown.",
        [ocr("packages/client/ui-user-questions/src/client/index.ts", 283, 328, "publishContinuedQuestions", "user-question-reply"),
         ocr("packages/client/ui-user-questions/src/client/index.ts", 382, 401, "composer/chat registrations", "conversation.composer"),
         oc("packages/client/ui-user-questions/src/client/index.ts", 195, "teardown settlement", "Hand every live waterfall")],
        "partial-model-only", "low",
        [ncr("rust/crates/client/ui-user-questions/src/units/u123a/draft.rs", 173, 180, "QuestionFlow model", "Composer navigation"),
         ncr("rust/crates/client/ui-user-questions/src/units/u123a/reply.rs", 121, 138, "reply projection", "reply_from_event")],
        ["Native has draft-flow and reply projection models only.", "No remote request waterfall, pending card registry, composer takeover, chat-node registration, dismissal lifecycle, or GPUI question UI."],
    ),
    row(
        "question-composer-flow", "user questions", "Question composer options/custom/navigation/submission",
        "Oracle generic flow restores drafts, auto-selects recommended options, advances single-select answers, supports multi-select/custom text/skip/pager, validates incomplete or unavailable submissions and submits id-keyed answers.",
        [ocr("packages/client/ui-user-questions/src/client/QuestionComposer.tsx", 173, 203, "draft restore", "storedProgress"),
         ocr("packages/client/ui-user-questions/src/client/QuestionComposer.tsx", 357, 367, "choose behavior", "multiSelect"),
         ocr("packages/client/ui-user-questions/src/client/QuestionComposer.tsx", 374, 416, "submitDrafts", "QuestionAnswer"),
         ocr("packages/client/ui-user-questions/src/client/QuestionComposer.tsx", 685, 721, "pager/actions", "action.skip")],
        "implemented-state-machine", "medium",
        [ncr("rust/crates/client/ui-user-questions/src/units/u123a/draft.rs", 53, 84, "recommended defaults", "parse_recommended_label"),
         ncr("rust/crates/client/ui-user-questions/src/units/u123a/draft.rs", 200, 269, "flow navigation/submission", "continue_flow"),
         ncr("rust/crates/client/ui-user-questions/src/units/u123a/draft.rs", 293, 309, "DraftStore", "valid")],
        ["Core draft/navigation/submit validation logic is present.", "No GPUI presentation, option descriptions/expansion, focus/countdown integration, review locking, dismiss/cancel channel, busy/error rendering, minimize/maximize, or answer field keyboard behavior."],
    ),
    row(
        "question-wait-review", "user questions", "Question countdown/take-time/review/minimize controls",
        "Oracle header exposes countdown, Take time, continued/held/review status, minimize and close/cancel; focus and visibility events engage/hold/release the pending carrier.",
        [ocr("packages/client/ui-user-questions/src/client/QuestionComposer.tsx", 235, 323, "wait/focus lifecycle", "takeTime"),
         ocr("packages/client/ui-user-questions/src/client/QuestionComposer.tsx", 480, 518, "header controls", "nav.minimize"),
         oc("packages/client/ui-user-questions/src/client/QuestionComposer.tsx", 153, "plan-review routing", "export function QuestionComposer")],
        "missing-ui", "none",
        [ncr("rust/crates/client/ui-user-questions/src/units/u123a/draft.rs", 20, 34, "wait draft enum only", "pub enum Wait")],
        ["Native serializes editing/waiting in drafts but no countdown carrier integration, focus holds, review mode, plan review panel, minimize/close UI, or cancel behavior is implemented in the inspected lane."],
    ),
    row(
        "question-reply-presentation", "user questions", "Answered-question transcript reply",
        "Oracle question-reply definitions project answered user-message replies and support question/answer values plus clipboard text.",
        [oc("packages/client/ui-user-questions/src/client/question-reply.ts", 56, "replyPairsOf", "export function replyPairsOf"),
         oc("packages/client/ui-user-questions/src/client/question-reply.ts", 109, "replyClipboardText", "replyClipboardText"),
         oc("packages/client/ui-user-questions/src/client/question-reply.ts", 247, "questionReplyDefinition", "questionReplyDefinition")],
        "implemented-model-not-ui", "medium",
        [ncr("rust/crates/client/ui-user-questions/src/units/u123a/reply.rs", 34, 72, "reply_pairs_of", "malformed entries"),
         ncr("rust/crates/client/ui-user-questions/src/units/u123a/reply.rs", 89, 113, "clipboard projection", "reply_clipboard_text"),
         ncr("rust/crates/client/ui-user-questions/src/units/u123a/reply.rs", 121, 138, "event projection", "reply_from_event")],
        ["Data projection is close.", "No chat node definition integration or visual reply card in native transcript."],
    ),
    row(
        "slot-registry", "composition machinery", "Slot ownership/render authorization",
        "Oracle SlotRegistry enforces root-only ctx rendering, boot order, registered root presence, keyed/list/chain composition, scoped stores, subscriptions and entry-error supervision.",
        [ocr("packages/client/ui-renderer/src/client/registry.ts", 398, 420, "renderSlot root guards", "root"),
         ocr("packages/client/ui-renderer/src/client/registry.ts", 431, 468, "entries/error supervision", "onEntryError"),
         ocr("packages/client/ui-renderer/src/client/registry.ts", 481, 496, "subscriptions/version", "getVersion")],
        "implemented-simplified", "medium",
        [ncr("rust/crates/client/ui-renderer/src/units/u124a/registry.rs", 1, 7, "native slot registry contract", "undeclared slot"),
         ncr("rust/crates/client/ui-renderer/src/units/u124a/registry.rs", 50, 93, "register/unregister", "DuplicateChild"),
         ncr("rust/crates/client/ui-renderer/src/units/u124a/registry.rs", 110, 133, "root/child render authorization", "Undeclared")],
        ["Core ownership/disposal/root/child authorization exists.", "No component rendering, keyed/list/chain/factory semantics, scoped stores, hooks, subscriptions, error supervision, HMR or snapshot/export machinery."],
    ),
    row(
        "localization", "composition machinery", "Conversation/question/approval/feedback localization",
        "Oracle registers zh/en/ja/es/fr/de/ru/pt dictionaries for conversation, chat, approval, feedback and questions; UI copy is locale-owned.",
        [oc("packages/client/ui-conversation/src/client/apply.ts", 186, "conversation locales", "zh, en, ja, es, fr, de, ru, pt"),
         oc("packages/client/ui-message-feedback/src/client/index.ts", 69, "feedback locales", "zh, en, ja, es, fr, de, ru, pt"),
         oc("packages/client/ui-approval/src/client/index.ts", 80, "approval locales", "zh, en, ja, es, fr, de, ru, pt")],
        "implemented-data", "high",
        [ncr("rust/crates/client/ui-conversation/src/units/u117a/README.md", 16, 17, "locale table contract", "language → en → zh"),
         nc("rust/crates/client/ui-approval/src/units/u124a/l10n.rs", 1, "approval l10n", ""),
         nc("rust/crates/client/ui-message-feedback/src/units/u125c/l10n.rs", 1, "feedback l10n", "")],
        ["Locale tables are generated and lookup fallback is documented.", "Coverage correctness of every dictionary key is outside this matrix; see the ui-l10n-coverage-diff lane."],
    ),
]

matrix = {
    "schema_version": 1,
    "lane": "ui-conversation-matrix",
    "generated_by": "build_matrix.py",
    "scope": "Source-map inventory of chat/conversation/session panels, approvals, feedback, user questions, streaming states, markdown/tool rendering, and composer behavior.",
    "refs": {
        "oracle_checkout": "/Users/devin/repos/deepseek-harness",
        "native_repository_for_readonly_git_show": "/Users/devin/repos/deepseek-harness-gpui",
        "native_lane_ref": LANE,
        "native_shell_ref": SHELL,
        "ownership_snapshot": "rust/migration/vm3-support/ownership/dsh-ownership-report.md",
    },
    "status_definitions": {
        "parity": {
            "high": "core behavior is recognizably ported though minor UI/integration gaps remain",
            "medium": "meaningful state/data/model port exists, but substantial behavior or presentation is absent",
            "low": "only a small fragment, fixed shell analogue, or unintegrated model exists",
            "none": "no implementation evidence in inspected refs",
        },
        "fact_confidence": "Oracle and native citations are verified source facts; parity/gap wording is inference from direct source comparison.",
    },
    "rows": rows,
}

OUT.joinpath("conversation_matrix.json").write_text(json.dumps(matrix, indent=2, ensure_ascii=False) + "\n")
with OUT.joinpath("conversation_matrix.csv").open("w", newline="") as f:
    writer = csv.DictWriter(f, fieldnames=["id", "category", "screen_control", "native_state", "parity", "integration_state", "gap_count", "oracle_citations", "native_citations"])
    writer.writeheader()
    for r in rows:
        writer.writerow({
            "id": r["id"], "category": r["category"], "screen_control": r["screen_control"],
            "native_state": r["native_state"], "parity": r["parity"], "integration_state": r["integration_state"],
            "gap_count": len(r["gaps"]), "oracle_citations": len(r["oracle_citations"]), "native_citations": len(r["native_citations"]),
        })
print(f"wrote {len(rows)} rows")
