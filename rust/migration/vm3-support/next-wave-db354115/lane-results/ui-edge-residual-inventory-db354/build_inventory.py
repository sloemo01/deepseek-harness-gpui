#!/usr/bin/env python3
"""Build the validation-only UI residual inventory for central db354115."""
import json
from datetime import datetime, timezone
from pathlib import Path

OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-db354115/lane-results/ui-edge-residual-inventory-db354')

def ref(root, path, a, b, note, expect):
    return {"root": root, "path": path, "line_start": a, "line_end": b, "note": note, "expect_any": expect}

def item(id, priority, category, title, oracle_refs, rust_refs, evidence, candidates, confidence='high'):
    return {
        "id": id,
        "priority": priority,
        "category": category,
        "title": title,
        "status": "residual-open-on-central-db354115",
        "confidence": confidence,
        "oracle_refs": oracle_refs,
        "rust_refs": rust_refs,
        "evidence": evidence,
        "candidate_fix_branches": candidates,
        "central_duplication_check": "Central db354115 was inspected first; no active production integration already supplies the oracle behavior at the cited render path. Do not duplicate central-owned implementations; forward-port/integrate the cited candidate only after reconciling central drift.",
    }

C_INPUT = 'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx'
C_CHAT = 'packages/client/ui-chat/src/client/chat/ChatView.tsx'
R_MAIN = 'rust/apps/dsh-gpui/src/main.rs'
R_TRANSCRIPT = 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs'

input_candidate = [
    {"branch": "vm3rem15/inputbar-action-glyph-exactness", "candidate_commits": ["e40945dc", "84591ae3", "1abe03bc"], "coverage": "exact input glyphs plus inherited native stop/cancel and composer-contract conversion; partial, requires active-shell integration/forward-port"},
    {"branch": "vm3rem13/inputbar-action-glyph-exactness", "candidate_commits": ["d401e134", "84591ae3", "1abe03bc"], "coverage": "earlier generation of same candidate stack"},
]
transcript_candidate = [
    {"branch": "vm3rem15/transcript-thinking-process-tool-actions", "candidate_commits": ["7ea6d355"], "coverage": "browser transcript tool/reasoning projection improvements; partial because active GPUI renderer remains plain text"},
    {"branch": "vm3rem13/transcript-thinking-process-tool-actions", "candidate_commits": ["b3fea87f", "30176394"], "coverage": "earlier reasoning/tool-row candidate stack"},
    {"branch": "vm3rem14/transcript-process-group-residual-deep", "candidate_commits": ["b579299c", "36613982"], "coverage": "process-group reconstruction and scroll-state candidate"},
]
menu_candidate = [
    {"branch": "vm3rem15/menu-surface-motion-host-parity", "candidate_commits": ["a1701907", "334c73db"], "coverage": "menu/tooltip surface animation and host fact seams"},
    {"branch": "vm3rem13/menu-surface-motion-host-parity", "candidate_commits": ["e64a300d", "ab49916f", "cde22c24"], "coverage": "earlier primitive menu/overlay/motion stack"},
]
settings_candidate = [
    {"branch": "vm3rem14/settings-general-copy-order-parity", "candidate_commits": ["ebaf3a5e", "c2c6b387"], "coverage": "settings row ordering/copy/color projection only; does not implement chat behavior effects"},
]
clock_candidate = [
    {"branch": "vm3rem15/elapsed-paused-clock-parity", "candidate_commits": ["3bcee555"], "coverage": "paused running-clock seeds"},
    {"branch": "vm3rem13/elapsed-paused-clock-parity", "candidate_commits": ["bf248ce7"], "coverage": "earlier paused-clock candidate"},
]
composer_failure_candidate = [
    {"branch": "vm3rem14/composer-failure-draft-preservation", "candidate_commits": ["daccf838"], "coverage": "draft preservation after failed submission"},
]

items = [
item('UIEDGE-DB354-P0-001','P0','stop/cancel control','Active GPUI composer has no square stop/cancel branch: it always renders the send-outline control even while a session is running',
 [ref('oracle',C_INPUT,366,407,'oracle primaryStops/interruptible/retry/sending decision facts','primaryStops'),ref('oracle',C_INPUT,548,593,'oracle independent stop and primary square/spinner/retry/inline-arrow precedence','<rect x="3" y="3"')],
 [ref('rust',R_MAIN,11986,12006,'active round helper and send button always choose send-outline','send-outline'),ref('rust',R_MAIN,12041,12057,'active bottom row contains only plus and send','"composer-add"')],
 'Central integrated live streaming, but the native GPUI render path has no stop visual or click path. This is not a small glyph mismatch: users cannot cancel from the composer.',input_candidate),
item('UIEDGE-DB354-P0-002','P0','Escape double-press cancellation','Escape double-press cancellation is absent; native Escape is consumed as a generic drawer close',
 [ref('oracle','packages/client/ui-conversation/src/client/stop-sequence.ts',15,52,'two independent presses against same session/turn/generation/region','target.cancel()'),ref('oracle','packages/client/ui-conversation/src/client/stop-shortcut.ts',31,64,'fixed Escape routing filters repeat/composing/modal/terminal and watches invalidation','sequence.press')],
 [ref('rust',R_MAIN,6283,6292,'native shell handles Escape only by closing the drawer surface','close_drawer_surface')],
 'The oracle requires two non-repeated Escapes within the validated interval and invalidates the first press on turn/binding/region changes. Central main.rs contains no StopSequence equivalent.',input_candidate),
item('UIEDGE-DB354-P0-003','P0','composer rich-text composition','Active composer bypasses DraftEditor: decorator chips, claim hints, placeholder chain, workspace-trigger keyboard surface, accessory and overlay slots are absent',
 [ref('oracle',C_INPUT,467,505,'oracle overlay/accessory/attachment/DraftEditor composition','<DraftEditor'),ref('oracle','packages/client/ui-conversation/src/client/input/editor/DraftEditor.tsx',38,69,'one editable scroll surface with placeholder/hint/decorator portals','DecoratorPortals')],
 [ref('rust',R_MAIN,11971,11985,'native input is a plain div containing ComposerInput only','child(self.composer.clone())'),ref('rust','rust/crates/client/ui-conversation/src/units/u125b/draft_editor.rs',90,155,'converted draft editor exists but has no production caller found by grep','pub fn draft_editor')],
 'Repository grep still finds no production caller of draft_editor(. The active shell therefore cannot represent exact chip/caret/placeholder geometry.',input_candidate),
item('UIEDGE-DB354-P0-004','P0','composer attachments','Attachment rail, picker, paste/drop intake, upload retry/removal, image-limit precheck and hidden file input are absent',
 [ref('oracle',C_INPUT,241,322,'oracle intake precheck, paste/drop registration and file picking','registerFileIntake'),ref('oracle',C_INPUT,470,529,'oracle attachment slot and hidden multiple file input','type="file"')],
 [ref('rust',R_MAIN,11971,12057,'active composer card contains only input plus bottom row','composer-card')],
 'No attachment UI is mounted in the active composer, so a core oracle workflow is unreachable.',input_candidate),
item('UIEDGE-DB354-P0-005','P0','composer primary state machine','Sending, retry/continue, queue-vs-steer labels, upload holds, access denial and exact state precedence are missing from the active primary action',
 [ref('oracle',C_INPUT,376,407,'oracle primaryStops/primaryRetries/disabled/label/action state machine','primaryRetries'),ref('oracle',C_INPUT,564,593,'oracle spinner, retry triangle and exact inline send arrow precedence','sendingSpinner')],
 [ref('rust',R_MAIN,11999,12006,'native primary is always send and merely fades when text is empty','composer-send')],
 'Wave input-glyph branches contain exact glyph geometry in a conversion unit, but central active main.rs neither mounts that unit nor implements the behavioral state machine.',input_candidate),
item('UIEDGE-DB354-P0-006','P0','composer slots/menus','Permission, plan, left/right, model, activity and overlay extension seats are absent; the plus command control is decorative dead UI',
 [ref('oracle',C_INPUT,506,547,'oracle tools/modes/trailing/activity slot order and command button','renderSlot'),ref('oracle',C_INPUT,346,354,'command button focuses editor and toggles menu at caret span','onToggleCommandMenu')],
 [ref('rust',R_MAIN,12041,12057,'active row renders composer-add without click handler or tooltip','"composer-add"')],
 'Oracle-visible control seats have no render position in the active shell; users cannot open command, permission, plan, model, or activity UI from the composer.',input_candidate),
item('UIEDGE-DB354-P0-007','P0','composer focus/scroll edges','Focus restoration, selection reveal, busy-focus recovery, restored-draft reveal, long-draft scrolling and wheel chaining are missing',
 [ref('oracle',C_INPUT,183,239,'oracle focus/reveal/busy recovery/wheel chaining effects','installDraftWheel'),ref('oracle',C_INPUT,324,344,'mousedown focus preservation and card hit rules','keepDraftFocus')],
 [ref('rust',R_MAIN,12032,12039,'active card mouse-down only focuses ComposerInput','window.focus(&focus)'),ref('rust',R_MAIN,11971,11985,'input wrapper has max height but no scrollport contract','max_h(px(cm::TEXT_MAX_HEIGHT))')],
 'No active equivalent of focusDraftEditor, revealDraftSelection, installDraftWheel, busyPhaseSeen, or keyboard dismissal exists. Long drafts and session switches will diverge visibly and interactively.',[]),
item('UIEDGE-DB354-P0-008','P0','tool rows/states','Tool calls render as flattened phase/name/args/result text instead of keyed tool cards with disclosures, specialized bodies, state labels, nested-call chrome, file/link actions, inspect and context menus',
 [ref('oracle','packages/client/ui-tool/src/client/tool/ToolCallTree.tsx',19,60,'oracle keyed atomic toolview dispatch','tool.call.toolview'),ref('oracle','packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',149,230,'oracle localized state/status/disclosure/card model','stateStatus')],
 [ref('rust',R_TRANSCRIPT,1218,1247,'native renderer joins phase, name, raw args, result and metadata into one plain text blob','args_raw')],
 'Central improved projection facts, but the product renderer discards their oracle presentation by serializing them into plain lines. Specialized read/diff/search/terminal/web/question cards are entirely absent.',transcript_candidate),
item('UIEDGE-DB354-P0-009','P0','thinking rows','Reasoning rows are plain secondary text; oracle disclosure, think icon, streaming shimmer/preview, expandable markdown body slot, state data and accessible running announcement are absent',
 [ref('oracle','packages/client/ui-chat/src/client/chat/ReasoningRow.tsx',49,103,'oracle reasoning disclosure composition','DisclosureRow'),ref('oracle','packages/client/ui-chat/src/client/chat/ReasoningRow.tsx',63,83,'streaming first-line summary and TextShimmer','TextShimmer')],
 [ref('rust',R_TRANSCRIPT,1208,1212,'native reasoning row is only text_size/color plus raw text','Row::Reasoning')],
 'The conversion branch improved projection but not the active row presentation. Hidden/redacted reasoning handling and expanded body slot behavior are also missing.',transcript_candidate),
item('UIEDGE-DB354-P0-010','P0','process group rows','Turn process/worked rows are plain text; oracle settled duration, stop/failure labels, foldability, chevron, content-aware disabled state, accessible live announcement and process scrolling are absent',
 [ref('oracle','packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx',10,60,'oracle process button state/duration/chevron composition','formatRunDuration')],
 [ref('rust',R_TRANSCRIPT,1213,1217,'native process row emits only running or title text','Row::Process')],
 'Wave14 reconstructs process-group data in candidate branches, but central active render still cannot collapse/expand or present the exact terminal state.',transcript_candidate),
item('UIEDGE-DB354-P0-011','P0','assistant markdown/content','Assistant content is unformatted plain text; oracle Markdown, code fences, math/assets, file/link gestures, copy actions, interaction sources and slot delegates are absent',
 [ref('oracle','packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx',19,70,'oracle markdown destination/file handling','Markdown'),ref('oracle','packages/client/ui-chat/src/client/chat/MessageItem.tsx',250,360,'oracle assistant actions and markdown/message chrome','MessageIconActions')],
 [ref('rust',R_TRANSCRIPT,1195,1207,'native assistant row prints text plus raw metadata JSON lines','metadata.clone()')],
 'This is a central parity defect, not a styling difference: structured markdown and provider/tool metadata are exposed as raw text rather than oracle UI.',[]),
item('UIEDGE-DB354-P0-012','P0','live/queued input projection','Pending submissions, queued/steering inbox inputs and their visible pending rows are not projected into the active transcript',
 [ref('oracle',C_CHAT,180,216,'oracle inbox steering/pending input projection','pendingInputs'),ref('oracle',C_CHAT,280,310,'oracle renders pending input waits without double rendering','conversation.chat.flow')],
 [ref('rust',R_MAIN,12441,12458,'native transcript uses only browser rows, terminal rows and one running status','browser_rows_tail_within')],
 'Live streaming exists centrally, but the UI does not show the oracle queue/steering states that explain what will happen while a turn is busy.',[]),
item('UIEDGE-DB354-P0-013','P0','history loading/error states','Session loading-history, open-error, partial-history and load-earlier controls are absent from active transcript chrome',
 [ref('oracle',C_CHAT,139,145,'oracle openState/openError/hasMore/loadingOlder/history status subscriptions','openError'),ref('oracle',C_CHAT,252,278,'oracle loading/open-error rows and width-stable older-history control','chat.loadingHistory')],
 [ref('rust',R_MAIN,12589,12732,'active list goes directly into rows with no history/open-state chrome','gpui::list')],
 'Negative grep on central main.rs found no LoadEarlier/loadingHistory/openError render path. Backend open state may exist, but users receive no visible loading/failure/pagination UI.',[]),
item('UIEDGE-DB354-P0-014','P0','settings effects on chat','Transcript-view, collapse-timing and folded-replies settings are editable but have no effect on the active transcript render',
 [ref('oracle','packages/client/ui-chat/src/client/settings/TranscriptViewRow.tsx',57,94,'oracle independent work-details/collapse/folded-replies selectors','setCollapseTiming'),ref('oracle',C_CHAT,83,95,'oracle ChatView subscribes to presentation mode/collapse policy','transcriptView')],
 [ref('rust',R_MAIN,4656,4683,'native settings rows are synchronized from Host values','sync_chat_preference_rows'),ref('rust',R_MAIN,12572,12589,'active transcript reads only performanceUsage before rendering rows','performanceUsage')],
 'The active conversation never reads transcriptView, collapseTiming or foldedReplies when projecting/rendering rows. This is a user-visible no-op setting, worse than a copy mismatch.',settings_candidate),
item('UIEDGE-DB354-P0-015','P0','sidebar workspace session rows','Workspace/session browser lacks oracle row action slots, context menus, hover/pin/archive/rename flows, watermarks, drag ordering, reveal semantics and animated row insertion',
 [ref('oracle','packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx',253,324,'oracle SessionTree owner includes row slots, access, rename, reveal, watermarks and drag state','function SessionTree'),ref('oracle','packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx',55,106,'oracle watermark/required-watermark model','SESSION_WATERMARK_BASE')],
 [ref('rust','rust/crates/client/ui-workspace/src/units/u163a/view.rs',395,458,'native projects static NavigationRow trees and mounts NavigationList directly','browser_rows')],
 'The converted NavigationList may render basic rows, but central has no oracle workspace-row interaction surface. This is a broad behavioral hole in the most-used sidebar surface.',[]),
item('UIEDGE-DB354-P0-016','P0','sidebar workspace header/search/view options','Workspace browser header uses the wrong controls and omits grouping/order/archive view-options menu and exact expanding search behavior',
 [ref('oracle','packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx',142,203,'oracle view options menu items/selection/portal/tooltip','function ViewOptionsMenu'),ref('oracle','packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx',1232,1325,'oracle section header search and project-add buttons','IconProjectAddOutlineRegular')],
 [ref('rust','rust/crates/client/ui-workspace/src/units/u163a/view.rs',422,493,'native header is a label plus New/Add buttons, then a simple search field','children([new, add])')],
 'There is no control to switch workspace/tree/flat grouping, manual/updated ordering, or archived filtering; the visible iconography also diverges.',[]),
item('UIEDGE-DB354-P0-017','P0','terminal composition','Terminal panel is a hand-drawn grid approximation rather than oracle terminal surface semantics',
 [ref('oracle','packages/client/ui-sidebar-terminal/src/client/terminal.tsx',1,120,'oracle xterm-backed terminal surface','xterm'),ref('oracle','packages/client/ui-sidebar-terminal/src/client/TerminalTitle.tsx',1,100,'oracle terminal title/control surface','TerminalTitle')],
 [ref('rust',R_MAIN,9631,9668,'native derives cell width/line height manually and resizes host grid','terminal_cell_width'),ref('rust',R_MAIN,9691,9807,'native hand-builds tab strip and close/new controls','terminal-tab')],
 'Central preserves a terminal composition of some kind, but exact terminal rendering/copy/scrollback/selection/tab behavior is not oracle-derived. This needs a dedicated deep terminal parity lane rather than cosmetic patching.',[], 'medium-high'),

item('UIEDGE-DB354-P1-000','P1','settings options affecting chat','Oracle busy-state Enter preference row is absent from active Settings even though submission code can consume a persisted busyEnter value',
 [ref('oracle','packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx',39,78,'oracle busyEnter selector with queue/steer shared Menu','selectedId')],
 [ref('rust',R_MAIN,11268,11277,'active General settings composition jumps from language/appearance/font directly to transcript preferences','transcript_preferences'),ref('rust','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs',34,94,'converted EnterBehaviorRow exists but is not referenced by active main.rs','pub struct EnterBehaviorRow')],
 'Central submission logic reads ui-conversation.busyEnter, but users cannot discover or change the preference in the active Settings UI. This is separate from the missing queued-input transcript projection.',settings_candidate+menu_candidate),

item('UIEDGE-DB354-P1-001','P1','turn usage/actions popover','TurnUsagePanel is close in data projection but uses a local absolute panel without oracle portal anchoring, fallback placement, outside/Escape ownership or action hover reveal semantics',
 [ref('oracle','packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx',31,100,'oracle trigger plus portaled anchored dialog','positionAnchor')],
 [ref('rust','rust/crates/client/ui-chat/src/units/u116b/usage.rs',195,252,'native deferred panel fixed bottom-left','bottom(px(36.0))'),ref('rust',R_MAIN,12641,12683,'shell toggles usage state but has no dialog dismissal integration','usage_toggle')],
 'Data rows are mostly projected, but viewport clipping/focus/dismissal/hover visibility remain divergent. Main close_stats_popover_on_escape only handles composer stats, not turn usage panels.',[]),
item('UIEDGE-DB354-P1-002','P1','StatsPills dialogs/tooltips','StatsPills dialogs and tooltips ignore oracle anchoring fallbacks, viewport clamps, scrolling/backdrop, clipped-only tooltip behavior and content font-size settings',
 [ref('oracle','packages/client/ui-chat/src/client/chat/StatsPills.tsx',174,242,'oracle clipped tooltip and portaled anchored dialog','onlyWhenClipped'),ref('oracle','packages/client/ui-chat/src/client/chat/stat-dialog.module.css',3,40,'oracle viewport/max-height/overflow/backdrop/position-try contract','position-try-fallbacks')],
 [ref('rust','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',660,708,'native fixed above-left dialog/tooltip without clamping/scrolling/backdrop','bottom(relative(1.0))'),ref('rust','rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs',729,784,'native fixed 12px/20px pill and unconditional tooltip','text_size(px(12.0))')],
 'This prior-wave finding remains open at db354115 with updated line references. Narrow/short viewports can clip dialogs and content-font adjustments do not affect pills.',menu_candidate),
item('UIEDGE-DB354-P1-003','P1','turn navigation/scroll policy','TurnNavigator rail, active/busy/preview/focus/click turn marks, unloaded-turn paging and oracle scroll-follow policy are not surfaced',
 [ref('oracle',C_CHAT,219,245,'oracle useChatScroll and TurnNavigator composition','TurnNavigator'),ref('oracle','packages/client/ui-chat/src/client/chat/TurnNavigator.tsx',81,145,'oracle virtualized interactive turn rail','onNavigate')],
 [ref('rust',R_MAIN,12589,12732,'active transcript is only a virtual list inside list_scroll_area','list_scroll_area')],
 'Central contains converted navigator model code in ui-chat, but main.rs has no TurnNavigator reference. Users cannot scan/jump turns as in the oracle.',[]),
item('UIEDGE-DB354-P1-004','P1','text selection interaction','Transcript text-selection interaction surface/gesture dispatch is absent',
 [ref('oracle',C_CHAT,230,233,'oracle interaction surface and useTextInteraction binding','useTextInteraction'),ref('oracle','packages/client/ui-chat/src/client/chat/text-interaction.ts',89,180,'oracle selection geometry/placement/dispatch','dispatchInteraction')],
 [ref('rust',R_MAIN,12687,12718,'active rows render without an interaction surface wrapper','render_row_with_interactions')],
 'Selection-dependent plugin surfaces cannot appear. The function name render_row_with_interactions is compaction/turn-tail interaction plumbing, not oracle text-selection interaction.',[]),
item('UIEDGE-DB354-P1-005','P1','running status accessibility/motion','Running whale uses the raster animation unconditionally; oracle capability/reduced-motion static SVG fallback and motion tail policy are not integrated',
 [ref('oracle','packages/client/ui-chat/src/client/chat/RunningWhaleTail.tsx',10,18,'oracle animated mask plus static SVG fallback','runningWhaleStill'),ref('oracle','packages/client/ui-chat/src/client/chat/ChatView.module.css',281,316,'oracle reduced-motion/capability selectors','prefers-reduced-motion')],
 [ref('rust','rust/crates/client/ui-chat/src/units/u126a/running.rs',27,38,'native always images the APNG asset','img(RUNNING_WHALE_ASSET)'),ref('rust','rust/crates/client/ui-chat/src/units/u126a/running.rs',41,84,'native running status has no reduced-motion branch','render_running_status')],
 'The exported rest path is not used by an active fallback. Paused-clock branches contain candidate timing fixes, but not the platform reduced-motion feed.',clock_candidate),
item('UIEDGE-DB354-P1-006','P1','reduced motion host feed','Reduced-motion is a dead converted input across transcript, hero, toast, menus and scroll behavior',
 [ref('oracle','packages/client/ui-chat/src/client/chat/flow-motion.ts',88,100,'oracle motionEnabled consults prefers-reduced-motion','prefers-reduced-motion'),ref('oracle','packages/client/ui-chat/src/client/chat/use-scroll-follow.ts',145,152,'oracle scroll follow consults reduced motion','prefers-reduced-motion')],
 [ref('rust','rust/crates/client/ui-chat/src/units/u120c/motion.rs',60,75,'converted surface trait requires reduced_motion input','reduced_motion'),ref('rust',R_MAIN,11957,12123,'active composer render has no reduced-motion branch','fn composer')],
 'Negative central grep found no reduced_motion/prefers-reduced-motion in main.rs or ui-prelude active integration. Future native animations will be inaccessible unless this feed is implemented first.',menu_candidate),
item('UIEDGE-DB354-P1-007','P1','hero empty state','Blank-session hero fish is static and workspace chip/picker miss oracle hover, swim morph, pointer-type and reduced-motion behavior',
 [ref('oracle','packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx',76,154,'oracle generated swim morph and reduced-motion/pointer gates','HERO_SWIM_UP_PATH'),ref('oracle','packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css',97,177,'oracle swim keyframes and workspace hover fill','workspace:not(:disabled):hover')],
 [ref('rust',R_MAIN,12358,12430,'active blank hero inserts FishLogo and chip/picker statically','FishLogo::new(34.0)')],
 'A recognizable hero exists centrally, but oracle motion and interactive chip feedback do not. This remains visual parity defect even though it is not a core workflow blocker.',[]),
item('UIEDGE-DB354-P1-008','P1','workspace picker popover','Hero workspace picker is fixed absolute content rather than oracle flow/menu: direct-add, loading status, adoption-error modal, anchoring, measurement and viewport clamping are missing',
 [ref('oracle','packages/client/ui-workspace/src/client/WorkspacePicker.tsx',180,259,'oracle direct action, Menu, loading row and folder-error modal','folderError.retry')],
 [ref('rust',R_MAIN,12412,12427,'active picker is absolute at fixed top/left','absolute().top(px(30.0))'),ref('rust','rust/crates/client/ui-workspace/src/units/u163a/view.rs',536,806,'native picker content has no flow-state modal ownership','WorkspacePicker')],
 'The oracle recovery and error states are flattened. This is especially visible on first-run/blank sessions.',[]),
item('UIEDGE-DB354-P1-009','P1','composer toast/menu motion','Composer error toast and menu surfaces lack oracle phaseful entry/exit motion, anchor measurement, delay/placement/disabled-close tooltip contracts and reduced-motion variants',
 [ref('oracle','packages/client/ui-primitives/src/Toast.tsx',7,83,'oracle toast lifecycle/portal/anchor measurement','getBoundingClientRect'),ref('oracle',C_INPUT,508,565,'oracle 500ms portal/top tooltips with shortcut and disabled behavior','delayMs={500}')],
 [ref('rust',R_MAIN,12041,12057,'command control has no tooltip; primary controls are hand-composed','composer-add'),ref('rust','rust/crates/client/ui-primitives/src/units/u129b/tooltip.rs',1,120,'converted tooltip primitive exists but active main does not express oracle consumer contract','Tooltip')],
 'Wave menu/motion branches contain primitive candidates, but central integration does not mount/express them at composer consumers.',menu_candidate),
item('UIEDGE-DB354-P1-010','P1','sidebar shell slots/chrome','Sidebar shell misses oracle brand-as-new-session/copy-version behavior, panel tooltips, panel trailing factories, footer action slots, new-session shortcut echo and exact collapse fade sequencing',
 [ref('oracle','packages/client/ui-sidebar/src/client/SidebarRoot.tsx',239,376,'oracle brand/local-build/new-session/shortcut composition','localBuildVersion'),ref('oracle','packages/client/ui-sidebar/src/client/SidebarRoot.tsx',66,108,'oracle panel row factory icon/trailing/unpin tooltip composition','sidebar.panel.icon')],
 [ref('rust',R_MAIN,9076,9094,'native brand is static FishLogo plus text','fn brand'),ref('rust',R_MAIN,9128,9204,'native manually paints panel rows with metadata glyph and no trailing factory/tooltip','sidebar-panel-row')],
 'Main duplicates pieces of the converted sidebar rather than composing the oracle slot/factory surface. Candidate fixes should extend the central u168b adapter instead of adding more hand-built rows.',[]),
item('UIEDGE-DB354-P1-011','P1','sidebar scrolling geometry','Sidebar wheel handoff, momentum, drag-edge autoscroll, quiet scrollbar fade and scroll fade mask are not integrated',
 [ref('oracle','packages/client/ui-sidebar/src/client/SidebarRoot.tsx',379,430,'oracle scroll region/workspace slot/scroll fade','scrollFade'),ref('oracle','packages/client/ui-sidebar/src/client/SidebarRoot.tsx',209,237,'oracle pointer-box quiet scrollbar tracking','quietBars'),ref('oracle','packages/client/ui-sidebar/src/client/scroll-handoff.ts',108,190,'oracle scroll handoff implementation','bindViewport')],
 [ref('rust',R_MAIN,9574,9593,'active wide sidebar directly mounts workspace browser without handoff/quiet state','workspace_browser'),ref('rust','rust/crates/client/ui-sidebar/src/units/u168b/scroll.rs',273,391,'converted wheel/drag model exists but is not wired in active shell','handle_wheel')],
 'This prior-wave finding remains valid. It affects every long workspace/session list and makes scrollbar visibility/geometry visibly divergent.',[]),
item('UIEDGE-DB354-P1-012','P1','global scrollbars','Shared native scrollbar thumbs are painted overlays without oracle UA-operable hit/drag/hover behavior',
 [ref('oracle','packages/client/ui-theme/src/styles/scrollbar.css',71,105,'oracle thin/native scrollbar and hover thumb pseudo-element','webkit-scrollbar-thumb:hover')],
 [ref('rust','rust/crates/ui-prelude/src/components.rs',155,214,'scroll_area paints thumb overlay over separate scrolling region','thumb_color'),ref('rust','rust/crates/ui-prelude/src/components.rs',220,252,'list_scroll_area repeats visual-only thumb','list_scroll_area')],
 'Every scroll consumer inherits this mismatch. A color-only fix would still be a defect because hit testing and drag behavior are absent.',[]),
item('UIEDGE-DB354-P1-013','P1','locale copy','Visible English-only hardcoded copy remains in workspace file/status surfaces and structured turn notices instead of locale dictionaries',
 [ref('oracle','packages/client/ui-workspace/src/client/locales.ts',145,278,'oracle workspace English dictionary is complete localizable copy','en'),ref('oracle','packages/client/ui-chat/src/client/locale.ts',1,120,'oracle chat locale dictionary','settings.performance.title')],
 [ref('rust',R_MAIN,11775,11820,'native workspace file operation labels are hardcoded English','New file'),ref('rust',R_MAIN,11942,11953,'native truncation/drop hint strings are hardcoded English','Drop files here'),ref('rust',R_TRANSCRIPT,520,526,'native turn notice interpolates hardcoded English','Turn {}')],
 'Locale switching cannot affect these user-visible strings. This is a copy-source defect, not merely missing translation entries.',settings_candidate),
item('UIEDGE-DB354-P1-014','P1','assets/icons/fonts','Five Rust icon glyph references are absent from generated ICON_ARTWORK, so those controls render blank or debug-assert; markdown/math font pipelines are also absent with markdown',
 [ref('oracle','packages/client/ui-primitives/src/icons/artwork.ts',1,24,'oracle publishes every glyph/weight in one sprite artwork table','ICON_ARTWORK')],
 [ref('rust','rust/crates/ui-prelude/src/icons.rs',60,83,'native artwork lookup and debug assertion','pub fn artwork'),ref('rust','rust/crates/client/ui-chat/src/units/u126a/user_content.rs',150,160,'file-outline consumer missing from generated artwork','file-outline'),ref('rust','rust/crates/client/ui-approval/src/units/u124a/card.rs',292,300,'puzzle-outline consumer missing from generated artwork','puzzle-outline')],
 'Static scan: generated artwork has 109 glyphs; Rust references 81 distinct glyph literals, of which external-link, file-outline, git-pull-request-outline, more-outline and puzzle-outline are absent. Montserrat/running-whale/onboarding assets are present, but icon coverage is incomplete.',[]),
item('UIEDGE-DB354-P1-015','P1','message action visibility/copy','Turn-tail actions are always composed in a static row without oracle hover/always reveal semantics, exact async clipboard interaction or plugin assistant-actions chain',
 [ref('oracle','packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx',55,86,'oracle data-actions-reveal hover/always and slot composition','data-actions-reveal'),ref('oracle','packages/client/ui-chat/src/client/chat/MessageIconActions.tsx',1,180,'oracle message action/copy/branch/clock composition','useClipboardCopy')],
 [ref('rust','rust/crates/client/ui-chat/src/units/u116b/message_actions.rs',191,280,'native static action row','render_message_icon_actions'),ref('rust',R_MAIN,12614,12683,'shell supplies only copy/branch/usage callbacks; no assistant-actions chain','copy_action')],
 'Usage facts are projected, but the oracle interaction chrome remains divergent. Interrupted partials and plugin actions need exact identity rules.',[]),

item('UIEDGE-DB354-P2-001','P2','composer menu/tooltips microstates','Command/panel/sidebar buttons lack exact tooltip delay/side/portal/disabled semantics and aria-equivalent expanded/haspopup state exposure',
 [ref('oracle',C_INPUT,508,520,'oracle commands tooltip listbox state','aria-haspopup="listbox"'),ref('oracle','packages/client/ui-sidebar/src/client/SidebarRoot.tsx',71,108,'oracle panel row and unpin tooltip behavior','delayMs={500}')],
 [ref('rust',R_MAIN,9128,9251,'native panel/more rows have click/hover but no tooltip state','sidebar-more'),ref('rust',R_MAIN,12050,12056,'native command control has no handler/tooltip','composer-add')],
 'This is grouped as P2 only where the underlying control exists; the dead command control itself remains P0 in UIEDGE-DB354-P0-006.',menu_candidate),
item('UIEDGE-DB354-P2-002','P2','workspace/search microstates','Workspace search lacks exact expansion animation, outside-dismissal timing, remote debounce/hasMore rendering and rail expansion handoff details',
 [ref('oracle','packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx',1087,1210,'oracle search expansion, debounce and remote state','searchExpanded')],
 [ref('rust','rust/crates/client/ui-workspace/src/units/u163a/view.rs',328,369,'native render_search is a simple input row','fn render_search')],
 'Basic search exists centrally, so this is not grouped with the P0 missing header/view-options surface; exact gesture/motion/remote states remain open.',[]),
item('UIEDGE-DB354-P2-003','P2','settings selector menu primitive','Transcript preference selector/menu remains hand-rolled relative to oracle shared Menu selected-check/focus/keyboard behavior even though wave14 corrected copy/order',
 [ref('oracle','packages/client/ui-chat/src/client/settings/PreferenceRow.tsx',22,56,'oracle shared Menu with selectedId/focus restoration','selectedId'),ref('oracle','packages/client/ui-primitives/src/MenuRow.tsx',36,52,'oracle selected trailing check','selected')],
 [ref('rust','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs',170,274,'native manual selector/popup rows','is_selected')],
 'Wave14 fixed copy/order/color, not the shared menu interaction primitive. The visible delta is smaller than the no-op transcript settings defect tracked as P0-014.',settings_candidate+menu_candidate),
]

artifact = {
  "artifact": "ui-edge-residual-inventory-db354",
  "schema_version": 3,
  "generated_at": datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
  "lane": "ui-edge-residual-inventory-db354",
  "evidence_only": True,
  "production_files_edited": False,
  "base_requested": "db354115d3efc0d2b3d24f993323c0195cd8a73a",
  "branch": "vm3rem16/ui-edge-residual-inventory-db354",
  "worktree": "/Users/devin/dsh16-lane-ui-edge-residual-inventory-db354",
  "head": "db354115d3efc0d2b3d24f993323c0195cd8a73a",
  "oracle_checkout": "/Users/devin/repos/deepseek-harness",
  "oracle_head": "4b399c39a6d1479cd84ca591b4d7c88e24d38a96",
  "method": "fresh static validation-only inventory of active central GPUI render paths against the TypeScript oracle at the cited checkout; prior wave13-15 branches were inspected with git log/show to identify candidate fixes, then central was checked for existing integration before retaining each item",
  "scope_notes": [
    "The active product surface audited here is rust/apps/dsh-gpui/src/main.rs plus the units it mounts. Converted units that are not called by the active shell are evidence of candidate work, not parity.",
    "The Leptos/WASM browser_app received central live-turn work, but it is not evidence that the native GPUI composer/cancel surface is fixed. WASM dependency isolation was not disturbed; no production files were edited.",
    "No broad cargo build was run because this is validation-only and the shared VM has limited disk. Exact static positive and negative integration evidence is supplied instead.",
    "Inventory is deduplicated by user-visible surface. Broad rows may list multiple missing substates when one owner seam must implement them together; separate P0/P1/P2 entries are used where ownership or severity differs."
  ],
  "commands_executed": [
    "git -C /Users/devin/repos/deepseek-harness-gpui worktree add -b vm3rem16/ui-edge-residual-inventory-db354 /Users/devin/dsh16-lane-ui-edge-residual-inventory-db354 db354115d3efc0d2b3d24f993323c0195cd8a73a",
    "git -C /Users/devin/dsh16-lane-ui-edge-residual-inventory-db354 rev-parse HEAD",
    "git -C /Users/devin/repos/deepseek-harness rev-parse HEAD",
    "grep -RIn 'draft_editor(' rust/crates rust/apps/dsh-gpui/src | grep -v 'pub fn draft_editor'",
    "grep -nE 'LoadEarlier|loadingHistory|openError|open_error|hasMore|loadingOlder' rust/apps/dsh-gpui/src/main.rs",
    "grep -nE 'TurnNavigator|TextInteractionState|useTextInteraction' rust/apps/dsh-gpui/src/main.rs",
    "grep -RInE 'reduced_motion|prefers-reduced-motion' rust/apps/dsh-gpui/src/main.rs rust/crates/ui-prelude/src",
    "python3 static icon glyph scan comparing icon(\"...\") references with generated ICON_ARTWORK",
    "git log/show inspections of vm3rem13/14/15 candidate branches and central db354115 history"
  ],
  "negative_scan_results": {
    "draft_editor_active_callers": "none (grep exit 1 outside definition/exports)",
    "history_chrome_symbols_in_main": "none for LoadEarlier/loadingHistory/openError/hasMore/loadingOlder",
    "navigator_or_text_interaction_in_main": "none",
    "reduced_motion_in_active_main_or_ui_prelude": "none",
    "missing_icon_glyph_literals": ["external-link", "file-outline", "git-pull-request-outline", "more-outline", "puzzle-outline"],
    "icon_scan_counts": {"generated_artwork_glyphs": 109, "referenced_distinct_glyph_literals": 81, "missing": 5}
  },
  "inventory": items,
  "counts": {
    "total": len(items),
    "P0": sum(1 for x in items if x['priority']=='P0'),
    "P1": sum(1 for x in items if x['priority']=='P1'),
    "P2": sum(1 for x in items if x['priority']=='P2')
  },
  "screenshots": [],
  "screenshot_note": "No screenshots captured: validation-only shared-VM lane; launching Oracle/Rust applications would violate the no-broad-validation constraint and risk the shared host. File/line evidence is exact and current.",
  "validation": []
}
(OUT/'ui-edge-residual-inventory-db354.json').write_text(json.dumps(artifact, indent=2) + '\n')
print(OUT/'ui-edge-residual-inventory-db354.json')
