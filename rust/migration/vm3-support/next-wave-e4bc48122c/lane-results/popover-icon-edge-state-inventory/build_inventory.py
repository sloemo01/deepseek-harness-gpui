#!/usr/bin/env python3
import json, os, re, hashlib, subprocess, datetime
from pathlib import Path

ORACLE=Path('/Users/devin/repos/deepseek-harness')
WT=Path('/Users/devin/dsh11-lane-popover-icon-edge-state-inventory')
CENTRAL=Path('/Users/devin/repos/deepseek-harness-gpui')
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-e4bc48122c/lane-results/popover-icon-edge-state-inventory')
BASE='e4bc48122cb24464695cfa5e338dfab7e208a617'
CENTRAL_ADVANCED='cad18ccf'
PACKAGES='''ui-primitives ui-layout ui-sidebar ui-entry-customization ui-workspace ui-conversation ui-chat ui-settings ui-settings-general ui-settings-account ui-settings-models ui-settings-session-log ui-settings-shell ui-settings-subagent ui-settings-web-search ui-settings-agent-loop ui-model-selection ui-permission-presets ui-agent-preset ui-attachment ui-file-drag ui-context-menu ui-approval ui-user-questions ui-plan ui-message-feedback ui-session-status ui-session-panel ui-sidebar-right ui-sidebar-files ui-sidebar-documentpreview ui-sidebar-terminal ui-sidebar-browser'''.split()

def reloracle(p): return str(Path(p).relative_to(ORACLE)) if str(p).startswith(str(ORACLE)) else str(p)
def relrust(p): return str(Path(p).relative_to(WT)) if str(p).startswith(str(WT)) else str(p)
def read(p):
    try: return Path(p).read_text(errors='ignore')
    except Exception: return ''
def find_line(path, pattern, occurrence=1, regex=False):
    text=read(path)
    n=0
    for i,line in enumerate(text.splitlines(),1):
        hit=(re.search(pattern,line) is not None) if regex else pattern in line
        if hit:
            n+=1
            if n==occurrence: return {'path':reloracle(path) if str(path).startswith(str(ORACLE)) else relrust(path),'line':i,'text':line.strip()[:500]}
    return None

def gitshow(rev,path):
    r=subprocess.run(['git','-C',str(CENTRAL),'show',f'{rev}:{path}'],text=True,capture_output=True)
    return r.stdout if r.returncode==0 else ''
def git_line(rev,path,pattern,occurrence=1):
    n=0
    for i,line in enumerate(gitshow(rev,path).splitlines(),1):
        if pattern in line:
            n+=1
            if n==occurrence: return {'path':path,'line':i,'text':line.strip()[:500],'revision':rev}
    return None

def sha(s): return hashlib.sha256(s.encode()).hexdigest()

# Curated matrix. line references are resolved mechanically from exact source patterns.
def R(id,surface,category,oracle_file,oracle_pattern,rust_status,rust_file=None,rust_pattern=None,web_status='missing',web_file=None,web_pattern=None,conversion_status='missing',conversion_file=None,conversion_pattern=None,notes='',routing=''):
    return locals()

matrix_specs=[
R('primitive.menu.core','shared primitives','menu','packages/client/ui-primitives/src/Menu.tsx','export function Menu(', 'behaviorally-divergent','rust/crates/client/ui-primitives/src/units/u133a/menu.rs','pub struct MenuKeyboardModel', 'hand-approximated','rust/crates/client/web/src/browser_app.rs','fn menu_keydown','mechanically-converted','rust/crates/client/ui-primitives/src/units/u133a/menu.rs','pub struct MenuKeyboardModel','Menu keyboard wrapping/Tab/Escape semantics are represented in the conversion crate, but the module itself documents cross-lane submenu/modal facades; the GPUI shell does not mount this as a common Menu primitive and hand-builds menu chrome.','primitive-menu-integration'),
R('primitive.menu.disabled_reason','shared primitives','menu disabled state','packages/client/ui-primitives/src/Menu.tsx','disabledReason?: string', 'behaviorally-divergent','rust/crates/client/ui-primitives/src/units/u133a/menu.rs','pub disabled_reason', 'missing',None,None,'mechanically-converted','rust/crates/client/ui-primitives/src/units/u133a/menu.rs','pub disabled_reason','The data field exists; the oracle behavior keeps disabled rows focusable/hoverable and explains them in a tooltip. No active GPUI menu path was found rendering that reason.','primitive-menu-integration'),
R('primitive.menu.search_empty','shared primitives','menu empty state','packages/client/ui-primitives/src/Menu.tsx','search.emptyMessage', 'missing',None,None,'hand-approximated','rust/crates/client/web/src/browser_app.rs','ms-empty','mechanically-converted','rust/crates/client/ui-primitives/src/units/u133a/menu.rs','pub empty_message','Oracle search ownership includes controlled query, clear, focus restoration, empty role=status, and filtered keyboard walk. Browser WASM has a local model empty row only; no shared GPUI menu search UI is mounted.','primitive-menu-integration'),
R('primitive.menu.surface_motion','shared primitives','menu motion','packages/client/ui-primitives/src/MenuSurface.tsx','MENU_TRANSITION_MS', 'missing',None,None,'mechanically-converted','rust/crates/client/web/src/browser_shell.css','data-menu-phase','missing',None,None,'Browser stylesheet carries menu phase styling; GPUI menu panels are instant custom divs with no 40/80/10/20 ms enter/dismiss/replace lifecycle.','primitive-menu-integration'),
R('primitive.tooltip.interaction','shared primitives','tooltip','packages/client/ui-primitives/src/Tooltip.tsx','export function Tooltip(', 'behaviorally-divergent','rust/apps/dsh-gpui/src/main.rs','struct Tooltip(SharedString)','hand-approximated','rust/crates/client/web/src/browser_app.rs','title=','mechanically-converted','rust/crates/client/ui-primitives/src/units/u129b/tooltip.rs','pub struct TooltipModel','Conversion has hover/focus independent triggers, suppression, pinning and placement. Active GPUI uses simple tooltip views at call sites; Browser/WASM largely uses native title or omits delay/pin/portal behavior.','primitive-tooltip-integration'),
R('primitive.tooltip.placement','shared primitives','tooltip geometry','packages/client/ui-primitives/src/tooltip-placement.ts','export', 'mechanically-converted','rust/crates/client/ui-primitives/src/units/u129b/tooltip.rs','pub fn place_tooltip', 'missing',None,None,'mechanically-converted','rust/crates/client/ui-primitives/src/units/u129b/tooltip.rs','pub fn place_tooltip','The deterministic placement arithmetic is a direct Rust port with margins/flipping/clamping. Runtime adoption is partial.','primitive-tooltip-integration'),
R('primitive.tooltip.reduced_motion','shared primitives','reduced motion','packages/client/ui-primitives/src/Tooltip.module.css','prefers-reduced-motion', 'missing',None,None,'mechanically-converted','rust/crates/client/web/src/browser_shell.css','prefers-reduced-motion','missing',None,None,'Browser stylesheet extraction preserves reduced-motion CSS. GPUI has no platform reduced-motion environment feed for tooltip transitions.','primitive-tooltip-integration'),
R('primitive.hovercard.core','shared primitives','hovercard','packages/client/ui-primitives/src/HoverCard.tsx','export function HoverCard', 'missing',None,None,'missing',None,None,'mechanically-converted','rust/crates/client/ui-primitives/src/units/u129a/hover.rs','pub struct HoverCardModel','Hover-card state, grouping, copy feedback, pointer grace and placement exist in the conversion crate, but no active GPUI shell usage was found.','primitive-hovercard-integration'),
R('primitive.modal.core','shared primitives','dialog','packages/client/ui-primitives/src/Modal.tsx','export function Modal', 'behaviorally-divergent','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','pub fn render_settings_panel','mechanically-converted','rust/crates/client/web/src/browser_app.rs','role="dialog"','mechanically-converted','rust/crates/client/ui-primitives/src/units/u131b/overlays.rs','pub struct ModalLayerModel','Settings modal uses converted geometry and focus lifetime, but Rust GPUI explicitly lacks ARIA role primitives; Browser/WASM emits role=dialog/aria-modal on local dialogs.','accessibility-adapter'),
R('primitive.modal.focus','shared primitives','focus keyboard','packages/client/ui-primitives/src/useModalLayer.ts','export function useModalLayer', 'mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','cycle_modal_focus','hand-approximated','rust/crates/client/web/src/browser_app.rs','on:keydown','mechanically-converted','rust/crates/client/ui-primitives/src/units/u131b/overlays.rs','pub struct ModalLayerModel','Modal top-layer ownership and focus restoration are mechanically modeled; active settings focus cycling is integrated, but screen-reader/ARIA semantics are not.','accessibility-adapter'),
R('primitive.outside_dismiss','shared primitives','popover dismissal','packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts','export function useDismissOnOutsidePointer', 'mechanically-converted','rust/apps/dsh-gpui/src/main.rs','on_mouse_down_out','mechanically-converted','rust/crates/client/web/src/browser_app.rs','install_menu_lifecycle','mechanically-converted','rust/crates/client/ui-primitives/src/units/u146c/input_state.rs','outside','GPUI sidebar More and browser menu lifecycle both implement outside dismissal; generalized layer ordering/inert hidden dismissal remains incomplete.','primitive-menu-integration'),

R('composer.editor','composer','composer editor','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','<DraftEditor', 'hand-approximated','rust/crates/ui-prelude/src/composer_view.rs','pub struct ComposerInput','hand-approximated','rust/crates/client/web/src/browser_app.rs','contenteditable=','mechanically-converted','rust/crates/client/ui-conversation/src/units/u117b/mod.rs','','Oracle is a Lexical rich text surface with chips/decorator portals/reference nodes. GPUI ComposerInput is a plain-text input; Browser/WASM uses a bare contenteditable div.','composer-editor'),
R('composer.keyboard','composer','focus keyboard','packages/client/ui-conversation/src/client/input/editor/keymap.ts','installDraftKeymap', 'behaviorally-divergent','rust/crates/ui-prelude/src/composer_view.rs','fn key_down','hand-approximated','rust/crates/client/web/src/browser_app.rs','on:keydown','mechanically-converted','rust/crates/client/ui-conversation/src/units/u121b/mod.rs','','GPUI implements ordinary editing/Enter/clipboard keys but not the oracle command layer, menu arbitration, paste/file gestures, busy-enter delivery modes, or focus restoration.','composer-editor'),
R('composer.branch_logic','composer','edge states','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','const primaryStops', 'behaviorally-divergent','rust/apps/dsh-gpui/src/main.rs','let send = round(','mechanically-converted','rust/crates/client/web/src/browser_app.rs','if running && empty() && !sending','mechanically-converted','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','pub fn derive_input_bar','derive_input_bar is a close mechanical branch port. Active GPUI discards it and only dims send when empty; cad18 browser implements only the narrow running+empty stop branch.','composer-primary-state'),
R('composer.send_icon','composer','icon','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','M8.3125 0.980183', 'behaviorally-divergent','rust/apps/dsh-gpui/src/main.rs','"send-outline"','mechanically-converted','rust/crates/client/web/src/browser_app.rs','fn send_icon','behaviorally-divergent','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','icon("send-outline")','Oracle send is inline filled arrow path M8.3125... in InputBar, not the product send-outline glyph. cad18 browser copies the inline path exactly; GPUI and conversion renderer substitute send-outline.','composer-icons'),
R('composer.stop_icon','composer','icon','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','<rect x="3" y="3" width="10" height="10" rx="3"', 'missing','rust/apps/dsh-gpui/src/main.rs','fn send(&mut self','mechanically-converted','rust/crates/client/web/src/browser_app.rs','fn stop_icon','behaviorally-divergent','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','icon("stop-fill")','Oracle stop is inline rounded rect x=3 y=3 width=10 rx=3. cad18 browser copies it exactly; GPUI active composer has no running/stop branch, and conversion renderer substitutes stop-fill (different x=2.5 contour).','composer-icons'),
R('composer.sending_spinner','composer','loading state','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','sendingSpinner', 'missing','rust/apps/dsh-gpui/src/main.rs','"send-outline"','missing','rust/crates/client/web/src/browser_app.rs','input.sending','behaviorally-divergent','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','composer-send-spin','Oracle uses inline circle+arc spinner and aria-busy. Conversion substitutes loading-outline rotation; active GPUI has no sending representation.','composer-primary-state'),
R('composer.command_menu','composer','menu','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','onToggleCommandMenu', 'missing','rust/apps/dsh-gpui/src/main.rs','"composer-add"','missing','rust/crates/client/web/src/browser_app.rs','conversation:input.commands','mechanically-converted','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','ToggleCommandMenu','Conversion emits ToggleCommandMenu; active GPUI composer-add has no click listener or command completion menu, browser button is decorative in the inspected shell.','composer-command-menu'),
R('composer.attachments','composer','composer attachments','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','conversation.input.attachments', 'missing','rust/apps/dsh-gpui/src/main.rs','fn composer(','missing','rust/crates/client/web/src/browser_app.rs','dsh-attachments','mechanically-converted','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','InputBarSlot::Permission','GPUI active composer has no attachment rail/upload retry/drop state. Browser/Leptos has a simplified list; conversion has slots and helper semantics but not active GPUI wiring.','composer-attachments'),
R('composer.slots','composer','composer slots','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','conversation.input.permission', 'missing','rust/apps/dsh-gpui/src/main.rs','fn composer(','hand-approximated','rust/crates/client/web/src/browser_app.rs','ps-trigger','mechanically-converted','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','InputBarSlot::Permission','Permission/plan/model/activity/left/right/overlay slots are absent from active GPUI composer. Browser implements a few hardcoded permission/model menus.','composer-slots'),
R('composer.workspace_trigger','composer','empty state','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','workspaceTrigger', 'missing','rust/apps/dsh-gpui/src/main.rs','fn composer(','hand-approximated','rust/crates/client/web/src/browser_app.rs','hero.chooseWorkspace','mechanically-converted','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','workspace_trigger','No-session same-DOM inert workspace trigger and dashed card treatment are absent from active GPUI. Browser has a hero workspace chip but not the complete resident-composer state machine.','composer-workspace-trigger'),
R('composer.geometry','composer','geometry','packages/client/ui-conversation/src/client/skeleton/InputBar.module.css','.card {', 'mechanically-converted','rust/crates/ui-prelude/src/composer_view.rs','composer_metrics','mechanically-converted','rust/crates/client/web/src/browser_shell.css','.ib-card','mechanically-converted','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','composer_metrics','The core card metrics were ported into composer metrics and browser CSS. Structure/controls around those metrics remain incomplete, so geometry preservation does not imply surface parity.','composer-geometry'),
R('composer.queue','composer','composer queue','packages/client/ui-conversation/src/client/queue/QueueDock.tsx','export', 'missing','rust/apps/dsh-gpui/src/main.rs','fn composer(','missing','rust/crates/client/web/src/browser_app.rs','queue','mechanically-converted','rust/crates/client/ui-conversation/src/units/u125a/queue_view.rs','pub','Queue dock conversion exists, including send icons in queue rows, but is not mounted in active GPUI composer evidence.','composer-queue'),

R('transcript.projection','transcript','transcript','packages/client/ui-chat/src/client/chat/ChatView.tsx','export', 'mechanically-converted','rust/apps/dsh-gpui/src/main.rs','render_row_with_interactions','hand-approximated','rust/crates/client/web/src/browser_app.rs','TranscriptMessage','mechanically-converted','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','pub fn render_row_with_interactions','GPUI uses the native transcript row renderer and durable browser-row projections. Browser/WASM uses a simplified Vec<TranscriptMessage>.','transcript-runtime'),
R('transcript.turn_tail_actions','transcript','transcript actions','packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx','export', 'mechanically-converted','rust/apps/dsh-gpui/src/main.rs','TurnTailInteraction','missing','rust/crates/client/web/src/browser_app.rs','TranscriptMessage','mechanically-converted','rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs','pub','Copy/fork/usage toggle interactions are wired in GPUI through TurnTailInteraction. Browser/WASM transcript lacks these row actions.','transcript-actions'),
R('transcript.message_actions','transcript','transcript actions','packages/client/ui-chat/src/client/chat/MessageActions.tsx','export', 'missing','rust/apps/dsh-gpui/src/main.rs','render_row_with_interactions','missing','rust/crates/client/web/src/browser_app.rs','TranscriptMessage','mechanically-converted','rust/crates/client/ui-chat/src/units/u116b/message_actions.rs','pub','Message action conversion exists, but active GPUI row integration evidence only covers turn-tail copy/fork/usage and compaction, not the full hover action menu.','transcript-actions'),
R('transcript.approval_question_plan','transcript','dialogs interactions','packages/client/ui-chat/src/client/chat/interactions.ts','export', 'missing','rust/apps/dsh-gpui/src/main.rs','workflow_panels','missing','rust/crates/client/web/src/browser_app.rs','TranscriptMessage','mechanically-converted','rust/crates/client/ui-chat/src/units/u125d/interactions.rs','pub','Approval/question/plan-review/queue-editing state machines are converted in u125d, but active shell evidence does not mount the complete interaction cards/dialogs.','transcript-interactions'),
R('transcript.error_empty_loading','transcript','empty loading error','packages/client/ui-chat/src/client/chat/ChatView.tsx','Empty', 'behaviorally-divergent','rust/apps/dsh-gpui/src/main.rs','Row::Error','hand-approximated','rust/crates/client/web/src/browser_app.rs','transcript.get().is_empty','mechanically-converted','rust/crates/client/ui-chat/src/units/u115a/view.rs','render','GPUI handles blank hero and appends a simple error row. The oracle has richer empty/loading/streaming/failure/recovery edge states throughout row types.','transcript-edge-states'),
R('transcript.reduced_motion','transcript','reduced motion','packages/client/ui-chat/src/client/chat/flow-motion.ts','prefers-reduced-motion', 'missing','rust/apps/dsh-gpui/src/main.rs','gpui::list','missing','rust/crates/client/web/src/browser_shell.css','prefers-reduced-motion','mechanically-converted','rust/crates/client/ui-chat/src/units/u120c/motion.rs','reduced_motion','The conversion exposes reduced-motion inputs, but active GPUI has no platform media-query/environment feed supplying them. Browser CSS preserves static reduced-motion rules.','reduced-motion-host-feed'),
R('transcript.scroll_navigation','transcript','focus keyboard scroll','packages/client/ui-chat/src/client/chat/TurnNavigator.tsx','export', 'missing','rust/apps/dsh-gpui/src/main.rs','list_scroll_area','missing','rust/crates/client/web/src/browser_app.rs','transcript','mechanically-converted','rust/crates/client/ui-chat/src/units/u115a/turn_navigator.rs','preferred_scroll_behavior','Turn navigation and scroll-follow policy are converted but not surfaced in active GPUI/Browser transcript evidence.','transcript-scroll'),
R('transcript.markdown','transcript','markdown','packages/client/ui-primitives/src/markdown/render.tsx','export', 'mechanically-converted','rust/crates/client/ui-primitives/src/units/u133c/render.rs','pub','hand-approximated','rust/crates/client/ui-leptos/src/markdown.rs','pub','mechanically-converted','rust/crates/client/ui-primitives/src/units/u133c/render.rs','pub','Direct Markdown-to-GPUI renderer is a major mechanical conversion and is consumed by transcript rows. Browser/Leptos markdown is a separate narrower adapter.','markdown-integration'),
R('transcript.text_selection','transcript','text interaction','packages/client/ui-chat/src/client/chat/text-interaction.ts','export', 'missing','rust/apps/dsh-gpui/src/main.rs','gpui::list','missing','rust/crates/client/web/src/browser_app.rs','TranscriptMessage','mechanically-converted','rust/crates/client/ui-chat/src/units/u115b/text_interaction.rs','pub','Text selection geometry/interaction core is converted in u115b but no active native adapter evidence was found in the shell.','transcript-text-interaction'),

R('sidebar.shell','sidebar','sidebar','packages/client/ui-sidebar/src/client/SidebarRoot.tsx','export function SidebarRoot', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','fn sidebar(','mechanically-converted','rust/crates/client/web/src/browser_app.rs','sb-panelEntry','mechanically-converted','rust/crates/client/ui-sidebar/src/units/u168a/mod.rs','','GPUI sidebar is a hand-integrated native reproduction using oracle metrics and some converted units; Browser/WASM statically mirrors important first-run classes.','sidebar-shell'),
R('sidebar.toggle','sidebar','sidebar icon','packages/client/ui-sidebar/src/client/HeaderLeadingControls.tsx','IconPanelLeftOutlineRegular', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','fn sidebar_toggle','mechanically-converted','rust/crates/client/web/src/browser_app.rs','fn panel_icon','mechanically-converted','rust/crates/client/ui-sidebar/src/units/u168a/mod.rs','','GPUI implements wide icon and collapsed fish-to-panel hover swap manually. Icon geometry itself is preserved through the generated product glyph.','sidebar-shell'),
R('sidebar.more.launcher','sidebar','menu icon','packages/client/ui-sidebar/src/client/SidebarRoot.tsx','aria-haspopup="menu"', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','sidebar-more','hand-approximated','rust/crates/client/web/src/browser_app.rs','sidebar:panels.more','mechanically-converted','rust/crates/client/ui-entry-customization/src/units/u139c/mod.rs','menu_content','Launcher/open state/apps-add glyph exist in GPUI/browser. GPUI does not use the shared Tooltip+Menu primitive and lacks aria-expanded/controls semantics because GPUI accessibility adapters are absent.','sidebar-more-menu'),
R('sidebar.more.content','sidebar','menu','packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx','export', 'mechanically-converted','rust/apps/dsh-gpui/src/main.rs','menu_content_with_focus','hand-approximated','rust/crates/client/web/src/browser_app.rs','dsh-workspace-menu','mechanically-converted','rust/crates/client/ui-entry-customization/src/units/u139c/mod.rs','menu_content_with_focus','Entry rows, pin actions, browse/create rows, icons and focus handles are generated by the converted entry-customization unit and mounted by GPUI.','sidebar-more-menu'),
R('sidebar.more.keyboard','sidebar','focus keyboard','packages/client/ui-primitives/src/Menu.tsx','Escape first returns', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','focus_walk','hand-approximated','rust/crates/client/web/src/browser_app.rs','fn menu_keydown','mechanically-converted','rust/crates/client/ui-primitives/src/units/u133a/menu.rs','pub fn step','GPUI implements arrow/home/end/tab/escape focus walking manually for sidebar More. It is behaviorally close but not the shared converted Menu primitive.','sidebar-more-menu'),
R('sidebar.more.position','sidebar','popover geometry','packages/client/ui-sidebar/src/client/SidebarRoot.tsx','listClassName={css.moreMenu}', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','snap_to_window_with_margin','hand-approximated','rust/crates/client/web/src/browser_shell.css','dsh-menu','mechanically-converted','rust/crates/client/ui-primitives/src/units/u133a/menu.rs','MenuSide','GPUI positions the More menu with explicit x/y arithmetic and snap margin rather than CSS anchor/portal placement. Geometry needs screenshot validation.','sidebar-more-menu'),
R('sidebar.workspace_browser','sidebar','sidebar workspace','packages/client/ui-workspace/src/client/WorkspaceBrowser.tsx','export', 'mechanically-converted','rust/apps/dsh-gpui/src/main.rs','workspace_browser','hand-approximated','rust/crates/client/web/src/browser_app.rs','WorkspaceRow','mechanically-converted','rust/crates/client/ui-workspace/src/units/u163a/mod.rs','','Workspace state/tree/store conversion is wired into GPUI browser, while browser WASM uses simplified rows. Detailed menus/search/filter edge states require follow-up validation.','sidebar-workspace'),
R('sidebar.drawer_resize','sidebar','sidebar edge states','packages/client/ui-layout/src/client/AppFrame.tsx','export', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','left-panel-resize','mechanically-converted','rust/crates/client/web/src/browser_shell.css','resize','mechanically-converted','rust/crates/client/ui-layout/src/units/u147a/mod.rs','','GPUI manually implements columns, auto-collapse, drawer mask, mouse drag and keyboard resize. Browser CSS extraction carries responsive rules.','sidebar-layout'),

R('settings.trigger','settings','settings icon','packages/client/ui-settings-general/src/client/chrome.tsx','IconSettingsOutlineMedium', 'mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158b/mod.rs','render_trigger','hand-approximated','rust/crates/client/web/src/browser_app.rs','settings','mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158b/mod.rs','render_trigger','GPUI mounts the converted settings trigger renderer. Exact glyph artwork is generated from oracle.','settings-shell'),
R('settings.dialog_shell','settings','dialog','packages/client/ui-settings-general/src/client/SettingsRoot.tsx','export', 'mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','pub fn render_settings_panel','hand-approximated','rust/crates/client/web/src/browser_app.rs','role="dialog"','mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','pub fn render_settings_panel','Responsive settings dialog geometry/nav/scroll/focus behavior is mechanically converted and mounted in GPUI.','settings-shell'),
R('settings.dialog_aria','settings','accessibility','packages/client/ui-primitives/src/Modal.tsx','aria-modal="true"', 'behaviorally-divergent','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','GPUI does not yet expose ARIA','mechanically-converted','rust/crates/client/web/src/browser_app.rs','aria-modal="true"','missing',None,None,'Rust settings source explicitly says GPUI does not expose ARIA role primitives; visually hidden close copy alone does not preserve the oracle accessibility contract.','accessibility-adapter'),
R('settings.language_menu','settings','menu','packages/client/ui-settings-general/src/client/LanguageRow.tsx','export', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','language_menu_open','missing','rust/crates/client/web/src/browser_app.rs','language','mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158a/mod.rs','','GPUI implements a local language menu open boolean/custom UI rather than the shared Menu primitive.','settings-general'),
R('settings.remote_connection','settings','settings edge states','packages/client/ui-settings-account/src/client/RemoteConnectionSection.tsx','export', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','remote_connection_settings_body','missing','rust/crates/client/web/src/browser_app.rs','connection_error','mechanically-converted','rust/crates/client/ui-settings-account/src/units/u152b/mod.rs','','Remote connection state machines are converted, but the visible section body in GPUI is hand-composed; dialogs/QR/pairing edge states need dedicated validation.','settings-account'),
R('settings.model_management','settings','settings edge states','packages/client/ui-settings-models/src/client/ModelSettings.tsx','export', 'hand-approximated','rust/apps/dsh-gpui/src/models_settings.rs','pub','missing','rust/crates/client/web/src/browser_app.rs','ModelRow','mechanically-converted','rust/crates/client/ui-settings-models/src/units/u155b/mod.rs','','models_settings.rs is a large hand/native integration. Converted business logic exists in ui-settings-models units, but form validation/error/loading/disabled states require row-level audit.','settings-models'),
R('settings.signin_dialog','settings','dialog','packages/client/ui-settings-account/src/client/SignInDialog.tsx','export', 'behaviorally-divergent','rust/apps/dsh-gpui/src/main.rs','render_shell_overlay','missing','rust/crates/client/web/src/browser_app.rs','Sign','mechanically-converted','rust/crates/client/ui-settings-account/src/units/u152c/mod.rs','','SignInDialog.tsx has no direct converted stem in the scan. Account shell overlay exists in GPUI, but oracle dialog parity is not established.','settings-account'),
R('settings.document_error','settings','error state','packages/client/ui-settings-general/src/client/SettingsRoot.tsx','error', 'mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','doc.error','missing','rust/crates/client/web/src/browser_app.rs','settings','mechanically-converted','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','doc.error','Settings document open error/opening disabled state is mechanically rendered in the GPUI settings header.','settings-shell'),

R('right_sidebar.expand','sidebar right','sidebar icon','packages/client/ui-sidebar-right/src/client/RightSidebarRoot.tsx','export', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','expand-right-sidebar','missing','rust/crates/client/web/src/browser_app.rs','rightbar','mechanically-converted','rust/crates/client/ui-sidebar-right/src/units/u161a/mod.rs','','GPUI right sidebar controller/panels are integrated, but expand/collapse chrome is hand-written and uses panel-left-outline; exact oracle icon/state evidence needs correction if directional artwork differs.','sidebar-right'),
R('files.panel','sidebar files','sidebar edge states','packages/client/ui-sidebar-files/src/client/FilesRoot.tsx','export', 'hand-approximated','rust/apps/dsh-gpui/src/main.rs','fn workspace_panel','missing','rust/crates/client/web/src/browser_app.rs','Workspace files','mechanically-converted','rust/crates/client/ui-sidebar-files/src/units/u162a/mod.rs','','GPUI files panel is hand-composed, including text × close and static truncation/drop hint; conversion units own parts of files behavior.','sidebar-files'),
R('document_preview.states','sidebar document preview','empty loading error','packages/client/ui-sidebar-documentpreview/src/client/LoadingIndicator.tsx','export', 'mechanically-converted','rust/apps/dsh-gpui/src/main.rs','document_preview','missing','rust/crates/client/web/src/browser_app.rs','preview','mechanically-converted','rust/crates/client/ui-sidebar-documentpreview/src/units/u164a/mod.rs','','Document preview conversion is mounted as an entity in GPUI. Loading/error/empty renderers exist in units, but detailed UI-state parity needs dedicated screenshot/probe evidence.','sidebar-documentpreview'),
R('terminal.sidebar','sidebar terminal','terminal states','packages/client/ui-sidebar-terminal/src/client/terminal.tsx','export', 'behaviorally-divergent','rust/apps/dsh-gpui/src/terminal.rs','pub','missing','rust/crates/client/web/src/browser_app.rs','terminal','mechanically-converted','rust/crates/client/ui-sidebar-terminal/src/units/u168c/mod.rs','','Native terminal is integrated but several oracle auxiliary surfaces (LazyTerminalBody, TerminalCleanup, TerminalGuide, AgentTerminalOpener) had no direct conversion stem in the scan.','sidebar-terminal'),
R('browser.sidebar','sidebar browser','browser states','packages/client/ui-sidebar-browser/src/client/BrowserPanel.tsx','export', 'missing','rust/apps/dsh-gpui/src/main.rs','browser','missing','rust/crates/client/web/src/browser_app.rs','browser','mechanically-converted','rust/crates/client/ui-sidebar-browser/src/units/mod.rs','','Multiple oracle browser panel files lack direct conversion stems; active GPUI browser panel evidence was not found.','sidebar-browser'),

R('icons.product_artwork','icons','icon assets','packages/client/ui-primitives/src/icons/artwork.ts','ICON_ARTWORK', 'preserved','rust/crates/ui-prelude/src/generated/icons.rs','pub const ICON_ARTWORK','hand-approximated','rust/crates/client/web/src/browser_app.rs','fn panel_icon','mechanically-converted','rust/crates/ui-prelude/src/generated/icons.rs','pub const ICON_ARTWORK','Generated Rust table is marked mechanical from artwork.ts and carries 106 glyphs/212 weight variants. Browser/WASM hand-inlines only the subset needed by first-run chrome.','icons'),
R('icons.runtime_rendering','icons','icon rendering','packages/client/ui-primitives/src/icons/index.tsx','function productIcon', 'behaviorally-divergent','rust/crates/ui-prelude/src/icons.rs','impl RenderOnce for Icon','hand-approximated','rust/crates/client/web/src/browser_app.rs','fn send_icon','mechanically-converted','rust/crates/ui-prelude/src/icons.rs','impl RenderOnce for Icon','Oracle renders SVG use references into a replaceable sprite. Rust embeds/generated-serves SVG assets through DshAssets; geometry is preserved, but sprite DOM/theme replacement behavior differs.','icons-runtime'),
R('icons.preset_control','icons','icon preset','packages/client/ui-agent-preset/src/client/AgentPresetSeat.tsx','IconAgentPresetOutlineRegular', 'mechanically-converted','rust/crates/client/ui-agent-preset/src/units/u154a/views.rs','agent-preset-outline','mechanically-converted','rust/crates/client/web/src/browser_app.rs','fn agent_preset_icon','mechanically-converted','rust/crates/client/ui-agent-preset/src/units/u154a/views.rs','pub struct AgentPresetSeatView','Preset seat/menu is implemented in the conversion unit and mounted in GPUI; exact introduce reduced-motion host feed remains unresolved. Browser copies the glyph in first-run hero.','agent-preset'),
R('accessibility.focus_rings','accessibility','focus keyboard','packages/client/ui-primitives/src/focus.ts','focusWithoutRing', 'behaviorally-divergent','rust/crates/ui-prelude/src/components.rs','focus_ring','hand-approximated','rust/crates/client/web/src/browser_shell.css','focus-visible','mechanically-converted','rust/crates/client/ui-primitives/src/units/u146c/input_state.rs','focus','GPUI has focus ring helpers and keyboard modality tracking, but oracle focusWithoutRing semantics are DOM-specific and incomplete across hand-built controls.','accessibility-adapter'),
R('accessibility.aria_roles','accessibility','accessibility','packages/client/ui-primitives/src/Menu.tsx','role={visible', 'behaviorally-divergent','rust/crates/client/ui-settings-general/src/units/u158b/views.rs','ARIA','mechanically-converted','rust/crates/client/web/src/browser_app.rs','role="menu"','missing',None,None,'Browser/WASM can emit DOM roles. GPUI currently lacks equivalent accessibility primitives for menu/menuitem/dialog/tooltip.','accessibility-adapter'),
]

# resolve matrix references
matrix=[]
for spec in matrix_specs:
    spec=dict(spec)
    # locals from R include all keys; remove weird none? no
    op=ORACLE/spec['oracle_file']
    spec['oracle']={'component_file':spec['oracle_file'],'reference':find_line(op,spec['oracle_pattern'],regex=False)}
    rp=WT/spec['rust_file'] if spec.get('rust_file') else None
    spec['rust_gpui']={'component_file':spec['rust_file'],'reference':find_line(rp,spec['rust_pattern']) if rp and spec.get('rust_pattern') else None} if rp else {'component_file':None,'reference':None}
    wp=WT/spec['web_file'] if spec.get('web_file') else None
    spec['rust_web']={'component_file':spec['web_file'],'reference':find_line(wp,spec['web_pattern']) if wp and spec.get('web_pattern') else None} if wp else {'component_file':None,'reference':None}
    cp=WT/spec['conversion_file'] if spec.get('conversion_file') else None
    spec['mechanical_conversion']={'component_file':spec['conversion_file'],'reference':find_line(cp,spec['conversion_pattern']) if cp and spec.get('conversion_pattern') else None} if cp else {'component_file':None,'reference':None}
    # normalize hyphenated enum requested words
    spec['status']=spec['rust_status'].replace('-','_')
    spec['web_status']=spec['web_status'].replace('-','_')
    spec['conversion_status']=spec['conversion_status'].replace('-','_')
    for k in ['rust_status','rust_file','rust_pattern','web_file','web_pattern','conversion_file','conversion_pattern']:
        spec.pop(k,None)
    matrix.append(spec)

# cad18 evidence overlay
cad_overlay={
 'note':'Central advanced after the assigned base. These rows are current evidence only; absence in the assigned e4bc base is not counted as a current defect.',
 'revision': CENTRAL_ADVANCED,
 'rows':[
  {'id':'cad18.browser.stop_icon','oracle':find_line(ORACLE/'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','<rect x="3" y="3" width="10" height="10" rx="3"'), 'central':git_line(CENTRAL_ADVANCED,'rust/crates/client/web/src/browser_app.rs','fn stop_icon'), 'status':'mechanically_converted','evidence':'cad18 stop_icon copies oracle inline geometry exactly: viewBox 0 0 16 16, rect x=3 y=3 width=10 height=10 rx=3 fill=currentColor.'},
  {'id':'cad18.browser.stop_cancellation','oracle':find_line(ORACLE/'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','primaryStops'), 'central':git_line(CENTRAL_ADVANCED,'rust/crates/client/web/src/browser_app.rs','async fn cancel_turn'), 'status':'hand_approximated','evidence':'cad18 adds session/cancel and refresh polling, but only for running && empty && !sending; oracle primary stop also covers blocked sessions and independent continuable-child stop paths.'},
  {'id':'cad18.browser.send_icon','oracle':find_line(ORACLE/'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','M8.3125 0.980183'), 'central':git_line(CENTRAL_ADVANCED,'rust/crates/client/web/src/browser_app.rs','fn send_icon'), 'status':'mechanically_converted','evidence':'cad18 send_icon copies the oracle inline arrow path exactly.'},
  {'id':'cad18.browser.live_running','oracle':find_line(ORACLE/'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','const running'), 'central':git_line(CENTRAL_ADVANCED,'rust/crates/client/web/src/browser_app.rs','running: RwSignal'), 'status':'hand_approximated','evidence':'cad18 tracks row.running and any-session running state; it is not the full oracle session running/pendingSubmission/continuation state machine.'},
 ]
}

# icon evidence exact comparison for selected controls
product=json.loads((Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ui-font-icon-extraction/product-icons.json')).read_text())
rust_icons_text=read(WT/'rust/crates/ui-prelude/src/generated/icons.rs')
selected=['stop-fill','send-outline','agent-preset-outline','apps-add-outline','apps-add-compact-outline','settings-outline','panel-left-outline','ellipsis-outline','plus-outline']
icon_rows=[]
for item in product['icons']:
    if item['glyph'] not in selected: continue
    glyph=item['glyph']
    # generated rust glyph line
    gl=None
    for i,l in enumerate(rust_icons_text.splitlines(),1):
        if f'glyph: "{glyph}"' in l:
            gl=i; break
    row={'glyph':glyph,'oracle_source':item['source'],'default_height_px':item['default_height_px'],'rust_generated_file':'rust/crates/ui-prelude/src/generated/icons.rs','rust_line':gl,'weights':{},'rendering_contract':item.get('rendering_contract')}
    for weight,win in item['weights'].items():
        exact=win['svg_exact']
        row['weights'][weight]={
          'oracle_sha256':sha(exact), 'exact_svg_present_in_generated_rust': exact in rust_icons_text,
          'symbol_id':win.get('symbol_id'), 'viewBox':win.get('svg_analysis',{}).get('viewBox'),
          'root_stroke_width':win.get('svg_analysis',{}).get('root_stroke_width'),
          'tag_counts':win.get('svg_analysis',{}).get('tag_counts'),
        }
    icon_rows.append(row)
# Inline non-product composer icon geometry evidence
icon_rows.append({'glyph':'composer-send-inline-arrow','oracle_source':find_line(ORACLE/'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','M8.3125 0.980183'),'oracle_exact_path':'M8.3125 0.980183C8.66767 1.0531 8.97902 1.20418 9.2627 1.43233C9.48724 1.61297 9.73029 1.85793 9.97949 2.10714L14.707 6.83468L13.293 8.24874L9 3.95577V15.0417H7V3.95577L2.70703 8.24874L1.29297 6.83468L6.02051 2.10714C6.26971 1.85793 6.51277 1.61297 6.7373 1.43233C6.97662 1.23986 7.28445 1.04402 7.6875 0.980183C7.8973 0.947006 8.1031 0.95516 8.3125 0.980183Z','gpui_runtime_evidence':find_line(WT/'rust/apps/dsh-gpui/src/main.rs','"send-outline"'),'cad18_web_evidence':git_line(CENTRAL_ADVANCED,'rust/crates/client/web/src/browser_app.rs','fn send_icon'),'status':'gpui_behaviorally_divergent_web_cad18_preserved'})
icon_rows.append({'glyph':'composer-stop-inline-rounded-rect','oracle_source':find_line(ORACLE/'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx','<rect x="3" y="3" width="10" height="10" rx="3"'),'oracle_exact_geometry':{'viewBox':'0 0 16 16','x':3,'y':3,'width':10,'height':10,'rx':3,'fill':'currentColor'},'gpui_runtime_evidence':None,'conversion_substitution':find_line(WT/'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','icon("stop-fill")'),'cad18_web_evidence':git_line(CENTRAL_ADVANCED,'rust/crates/client/web/src/browser_app.rs','fn stop_icon'),'status':'gpui_missing_web_cad18_preserved_conversion_behaviorally_divergent'})

# exhaustive lexical inventory grouped by oracle file/component/category
cat_patterns={
 'popover':r'popover|popup|aria-haspopup|aria-expanded',
 'menu':r'\bMenu\b|menuitem|role="menu"|contextmenu|submenu|dropdown',
 'dialog':r'\bModal\b|\bDialog\b|role="dialog"|aria-modal|confirm',
 'hovercard':r'HoverCard',
 'tooltip':r'\bTooltip\b|role="tooltip"',
 'sidebar':r'\bSidebar\b|sidebar|panel',
 'icon':r'\bIcon[A-Z]|<svg|iconSymbolId|data-icon',
 'disabled':r'\bdisabled\b|aria-disabled|readOnly|readonly|inert',
 'focus_keyboard':r'focus|Focus|keyboard|keyDown|onKeyDown|tabIndex|shortcut|Escape|Arrow|Home|End|\bTab\b|Enter',
 'reduced_motion':r'prefers-reduced-motion|reducedMotion|reduced motion|no-preference',
 'empty':r'\bempty\b|Empty|no[A-Z][A-Za-z]*|zero',
 'loading':r'\bloading\b|Loading|pending|Pending|spinner|progress|busy',
 'error':r'\berror\b|Error|failure|Failure|failed|Failed|retry|Retry|warning|Warning',
}
compiled={k:re.compile(v) for k,v in cat_patterns.items()}
inventory=[]
files_scanned=0
for pkg in PACKAGES:
    src=ORACLE/'packages/client'/pkg/'src'
    if not src.is_dir(): continue
    for path in sorted(src.rglob('*')):
        if path.suffix not in ['.ts','.tsx','.css'] or path.name.endswith('.d.ts'): continue
        files_scanned+=1
        lines=read(path).splitlines()
        hits={}
        component='(file)'
        for i,line in enumerate(lines,1):
            m=re.search(r'(?:export\s+)?(?:function|const|class)\s+([A-Z][A-Za-z0-9_]*)',line)
            if m: component=m.group(1)
            for cat,rx in compiled.items():
                if rx.search(line):
                    key=(component,cat)
                    if key not in hits:
                        hits[key]={'first_line':i,'count':0,'samples':[]}
                    hits[key]['count']+=1
                    if len(hits[key]['samples'])<3: hits[key]['samples'].append({'line':i,'text':line.strip()[:240]})
        for (component,cat),h in sorted(hits.items(),key=lambda x:(x[0][1],x[0][0])):
            relpath=reloracle(path)
            stem=re.sub(r'[^a-z0-9]','',path.stem.lower())
            # find plausible conversion file by stem exact/substring in same package
            rustroot=WT/'rust/crates/client'/pkg/'src'
            matches=[]
            if rustroot.is_dir():
                for rp in rustroot.rglob('*.rs'):
                    rstem=re.sub(r'[^a-z0-9]','',rp.stem.lower())
                    if stem and (stem==rstem or (len(stem)>5 and stem in rstem) or (len(stem)>5 and rstem in stem)):
                        matches.append(relrust(rp))
            inventory.append({'oracle_package':pkg,'oracle_file':relpath,'oracle_component':component,'category':cat,'oracle_line':h['first_line'],'occurrences_in_file_component_category':h['count'],'samples':h['samples'],'conversion_file_candidates':matches[:4],'conversion_match_method':'normalized filename stem heuristic; see curated matrix for reviewed high-priority status'})

summary_status={}
for row in matrix: summary_status[row['status']]=summary_status.get(row['status'],0)+1
categories={}
for row in inventory: categories[row['category']]=categories.get(row['category'],0)+1

output={
 'schema':'dsh-vm3-popover-icon-edge-state-inventory-v1',
 'generated_at':datetime.datetime.utcnow().isoformat()+'Z',
 'lane':'popover-icon-edge-state-inventory',
 'branch':'vm3rem11/popover-icon-edge-state-inventory',
 'worktree':str(WT),
 'base_commit':BASE,
 'oracle':{'repo':str(ORACLE),'head':subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip()},
 'rust':{'repo_worktree':str(WT),'head':subprocess.check_output(['git','-C',str(WT),'rev-parse','HEAD'],text=True).strip(),'central_advanced_evidence_revision':CENTRAL_ADVANCED},
 'scope':{'packages':PACKAGES,'surfaces':['chat','composer','settings','transcript','sidebar','shared popover/menu/dialog/hovercard/tooltip primitives','icons','edge/disabled/focus/keyboard/reduced-motion/empty/loading/error states'],'exclusions':'Evidence-only. No production UI implementation and no cargo compilation.'},
 'status_legend':{
  'preserved':'exact oracle asset/geometry/behavior is present in active Rust evidence',
  'mechanically_converted':'Rust behavior/render path is a traceable native conversion and is used or directly available as cited',
  'hand_approximated':'Rust recreates the surface manually rather than preserving the oracle implementation/structure',
  'missing':'no active Rust user-visible implementation evidence in the assigned base',
  'behaviorally_divergent':'an implementation exists, but a material oracle behavior, asset, accessibility contract, or edge state differs',
 },
 'matrix':matrix,
 'cad18_central_overlay':cad_overlay,
 'icon_evidence':{'source_extraction':'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ui-font-icon-extraction/product-icons.json','rows':icon_rows},
 'scan':{'oracle_files_scanned':files_scanned,'grouped_feature_entries':len(inventory),'entries_by_category':categories,'method':'lexical exhaustive scan of production TS/TSX/CSS source under scoped packages, grouped by nearest preceding capitalized component/function and feature category; not a substitute for the reviewed curated matrix','inventory':inventory},
 'screenshot_evidence':{'screenshots':[],'blocking_evidence':'Shared-VM lane instructions prohibit cargo compile/build/test unless explicitly allowed. No compiled GPUI or WASM executable was produced in this evidence-only lane, so screenshot capture was blocked by absence of a runnable artifact rather than skipped. Static oracle/Rust line evidence is machine-readable in this JSON.'},
 'commands':['git worktree add -b vm3rem11/popover-icon-edge-state-inventory /Users/devin/dsh11-lane-popover-icon-edge-state-inventory e4bc48122c','grep/find/sed read-only source inspection commands over oracle and Rust worktree','git -C /Users/devin/repos/deepseek-harness-gpui show cad18ccf:rust/crates/client/web/src/browser_app.rs','python3 build_inventory.py'],
 'validation':{'commands_run':['python3 build_inventory.py'],'cargo':'not run (shared disk constraint/no compilation lane)','oracle_repo':'read-only','production_changes':'none'},
 'routing_summary':{
  'highest_priority_gaps':['active GPUI composer is a hand-approximated plain-text subset: no attachments, command menu, slot occupants, rich editor, stop/sending branches, or exact send/stop inline artwork','shared menu/tooltip/modal/hovercard conversions exist but are not consistently mounted as active primitives; several menus are hand-built one-offs','GPUI accessibility role/description/focus semantics are explicitly incomplete','reduced-motion inputs exist in conversion units but no active host environment feed wires them through chat/composer/settings','browser cad18 now preserves inline send/stop geometry and narrow cancellation, but remains a narrow hand-assembled first-run shell rather than full oracle parity'],
  'status_counts_curated_matrix':summary_status,
 }
}
(OUT/'inventory-matrix.json').write_text(json.dumps(output,indent=2,ensure_ascii=False))
# compact csv-ish machine summary
with (OUT/'matrix-summary.csv').open('w') as f:
    f.write('id,surface,category,status,web_status,conversion_status,oracle_file,oracle_line,rust_file,rust_line\n')
    for r in matrix:
        o=(r['oracle']['reference'] or {}); rr=(r['rust_gpui']['reference'] or {})
        f.write(','.join('"'+str(x).replace('"','""')+'"' for x in [r['id'],r['surface'],r['category'],r['status'],r['web_status'],r['conversion_status'],r['oracle_file'],o.get('line',''),r['rust_gpui']['component_file'] or '',rr.get('line','')])+'\n')
print(json.dumps({'out':str(OUT/'inventory-matrix.json'),'matrix_rows':len(matrix),'inventory_entries':len(inventory),'files_scanned':files_scanned,'status_counts':summary_status},indent=2))
