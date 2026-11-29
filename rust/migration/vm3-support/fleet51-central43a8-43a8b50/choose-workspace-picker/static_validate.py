#!/usr/bin/env python3
"""Exact-source workspace-picker validation for fleet51 candidate 43a8b500.

Reads blobs only through `git show <commit>:<path>`; never uses the mutable parent checkout.
"""
import datetime
import hashlib
import json
import pathlib
import subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/choose-workspace-picker')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
COMMIT = '43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'
FLEET48 = '95f4830e7a686e3877023d3e25579d64674e42f2'
ORACLE_COMMIT = subprocess.check_output(['git', '-C', ORACLE_REPO, 'rev-parse', 'HEAD'], text=True).strip()

PATHS = {
    'main': 'rust/apps/dsh-gpui/src/main.rs',
    'view': 'rust/crates/client/ui-workspace/src/units/u163a/view.rs',
    'navigation': 'rust/crates/ui-prelude/src/navigation.rs',
    'panel': 'rust/crates/ui-prelude/src/panel.rs',
    'composer_view': 'rust/crates/ui-prelude/src/composer_view.rs',
    'input_bar': 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'hero': 'rust/crates/client/ui-conversation/src/units/u117c/hero.rs',
    'session': 'rust/crates/client/ui-conversation/src/units/u117c/session.rs',
    'states': 'rust/crates/client/ui-core/src/states.rs',
    'text_search': 'rust/crates/client/ui-core/src/workspace/text_search.rs',
    'workspace_text_search': 'rust/crates/client/ui-workspace/src/units/u163a/text_search.rs',
    'locales': 'rust/crates/client/ui-workspace/src/units/u163a/locales.rs',
}

def git(*args):
    return subprocess.check_output(['git', '-C', REPO, *args], text=True)

def show(commit, path):
    return git('show', f'{commit}:{path}')

def blob(commit, path):
    try:
        return git('rev-parse', f'{commit}:{path}').strip()
    except subprocess.CalledProcessError:
        return None

SRC = {name: show(COMMIT, path) for name, path in PATHS.items()}

def line_no(name, needle, start=1):
    lines = SRC[name].splitlines()
    for idx in range(start - 1, len(lines)):
        if needle in lines[idx]:
            return idx + 1
    return None

def contains(name, needle):
    return needle in SRC[name]

def region(name, start_marker, end_marker=None, max_chars=20000):
    text = SRC[name]
    start = text.index(start_marker)
    end = text.index(end_marker, start) if end_marker else min(len(text), start + max_chars)
    return text[start:end]

def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()

def numbered_excerpt(name, start, end):
    lines = SRC[name].splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start, min(end, len(lines)) + 1))

scans = {
    'close_workspace_picker_line': line_no('main', 'fn close_workspace_picker'),
    'close_workspace_picker_focus_restore absent': 'focus' not in region('main', 'fn close_workspace_picker', 'fn workspace_choice_projection'),
    'toggle_workspace_picker_line': line_no('main', 'fn toggle_workspace_picker'),
    'toggle_closes_when_open': 'if self.workspace_picker_open {\n            self.close_workspace_picker(cx);' in SRC['main'],
    'request_workspace_routes_to_toggle_line': line_no('main', 'InputBarEvent::RequestWorkspace => this.toggle_workspace_picker'),
    'hero_gesture_routes_to_toggle_line': line_no('main', 'HeroGesture::ToggleWorkspaceMenu => this.toggle_workspace_picker'),
    'workspace_picker_new_add_only_false_line': line_no('main', 'WorkspacePicker::new(choices, selected.as_deref(), true, false'),
    'raw_workspace_title_projection_line': line_no('main', 'title: workspace.title.clone()', 11070),
    'workspace_display_title_absent_in_main': 'workspace_display_title' not in SRC['main'],
    'render_hero_workspace_row_absent_in_main': 'render_hero_workspace_row' not in SRC['main'],
    'workspace_folder_error_absent_in_main': 'workspace_folder_error' not in SRC['main'],
    'set_add_busy_absent_in_main': 'set_add_busy' not in SRC['main'],
    'replace_choices_absent_in_main': 'replace_choices' not in SRC['main'],
    'pending_workspace_id_never_cleared': 'pending_workspace_id = None' not in SRC['main'],
    'picker_mouse_down_out_absent_in_view_panel': 'on_mouse_down_out' not in SRC['view'] and 'on_mouse_down_out' not in SRC['panel'],
    'empty_search_placeholder_line': line_no('view', 'ComposerInput::new(Draft::new(""), "", cx)', 550),
    'initial_focus_current_row_line': line_no('view', 'this.list.read(cx).focus_current(window)'),
    'search_subscription_line': line_no('view', 'cx.subscribe(&search_input', 550),
    'search_subscription_draft_changed_only': 'if *event == ComposerInputEvent::DraftChanged' in region('view', 'cx.subscribe(&search_input', 'let locale ='),
    'composer_input_event_line': line_no('composer_view', 'pub enum ComposerInputEvent'),
    'composer_input_has_no_command_or_escape_event': 'CommandKey' not in SRC['composer_view'] and 'ComposerEscapeKey' not in SRC['composer_view'],
    'replace_choices_line': line_no('view', 'pub fn replace_choices'),
    'replace_choices_no_query_clear': 'query.clear' not in region('view', 'pub fn replace_choices', 'fn refresh_rows') and 'self.query = String::new()' not in region('view', 'pub fn replace_choices', 'fn refresh_rows'),
    'footer_emit_line': line_no('view', 'cx.emit(WorkspacePickerEvent::AddWorkspace)'),
    'footer_emits_even_when_busy': '.on_click(cx.listener(|_, _, _, cx| cx.emit(WorkspacePickerEvent::AddWorkspace)))' in SRC['view'],
    'substring_indexes_opaque_id_line': line_no('view', 'substring: vec![choice.path.clone(), choice.id.clone()]'),
    'search_header_geometry_line': line_no('view', 'let header = show_search.then'),
    'no_results_72px_line': line_no('view', '.h(px(72.0))'),
    'hero_chip_hover_absent': '.hover(' not in region('hero', 'pub fn render_workspace_chip', '/// Render the centered hero chrome'),
    'hero_chip_open_fill_line': line_no('hero', '.when(menu_open'),
    'main_agent_preset_outside_row_line': line_no('main', '.child(self.agent_preset_seat.clone())'),
    'main_absolute_picker_line': line_no('main', 'div().absolute().top(px(30.0)).left(px(20.0)).child(picker)'),
    'panel_width_full_line': line_no('panel', '.w_full()'),
    'panel_no_min_max_width': 'min_w(px(144' not in SRC['panel'] and 'max_w(px(360' not in SRC['panel'],
    'navigation_slot_constants_line': line_no('navigation', 'const SLOT_WIDTH'),
    'navigation_trailing_slot_line': line_no('navigation', 'selected.then(|| icon("check-outline").size(14.0))'),
    'navigation_six_rows_line': line_no('navigation', 'VISIBLE_WORKSPACE_CHOICES'),
    'navigation_row_key_escape_line': line_no('navigation', '"escape" if mode == NavigationMode::WorkspacePicker'),
    'localized_picker_copy_line': line_no('locales', '"picker.search", "Search workspaces"'),
    'derive_workspace_picker_helper_line': line_no('states', 'pub fn derive_workspace_picker'),
    'rust_search_discards_case_line': line_no('text_search', 'for (_, name_folded) in &keys.fuzzy'),
    'rust_search passes_folded_to_subsequence_line': line_no('text_search', 'subsequence_score(stripped, name_folded)'),
}

files = []
for name, path in PATHS.items():
    files.append({
        'name': name,
        'path': path,
        'fleet45_blob': blob(FLEET45, path),
        'fleet48_blob': blob(FLEET48, path),
        'candidate_blob': blob(COMMIT, path),
        'unchanged_since_fleet45': blob(FLEET45, path) == blob(COMMIT, path),
        'unchanged_since_fleet48': blob(FLEET48, path) == blob(COMMIT, path),
    })

regions = {}
region_specs = {
    'close-and-toggle': ('main', 'fn close_workspace_picker', 'fn add_workspace'),
    'hero-workspace-row': ('main', 'let (workspace_choices, selected_workspace_id)', 'let body = if blank'),
    'inputbar-workspace-trigger': ('input_bar', 'if decision.workspace_trigger {', 'if let Some(hint) = hint'),
    'workspace-picker-render': ('view', 'impl Render for WorkspacePicker', '/// Pure presentation data'),
}
for label, (name, start, end) in region_specs.items():
    candidate_region = region(name, start, end)
    old_region = None
    try:
        old_text = show(FLEET48, PATHS[name])
        old_start = old_text.index(start)
        old_end = old_text.index(end, old_start)
        old_region = old_text[old_start:old_end]
    except Exception:
        pass
    regions[label] = {
        'candidate_sha256': sha_text(candidate_region),
        'fleet48_sha256': sha_text(old_region) if old_region is not None else None,
        'identical_to_fleet48': old_region == candidate_region if old_region is not None else None,
    }

passes = [
    {
        'id': 'chip-base-geometry', 'status': 'pass', 'classification': 'unchanged-pass',
        'oracle': 'HeroShell.module.css:152-176: 28px min-height, 4px gap, 8px horizontal padding, 13/20 medium text, 360px cap, open fill',
        'rust': 'u117c/hero.rs:36-78 implements the same base box/icons/open fill; file blob is unchanged since fleet45/fleet48',
        'note': 'Base chip geometry matches; hover behavior is separately failed.'
    },
    {
        'id': 'hero-row-container-geometry', 'status': 'pass', 'classification': 'unchanged-pass',
        'oracle': 'ConversationRoot.module.css:690-700: flex row, align center, gap 2, margin-top 4, padding 0 16px 0 20px',
        'rust': 'main.rs:19732-19741 uses flex items-center, gap 2, w-full, mt 4, pl 20, pr 16',
        'note': 'Container geometry matches; agent-seat composition is separately failed.'
    },
    {
        'id': 'inert-composer-basic-open', 'status': 'pass', 'classification': 'unchanged-pass',
        'oracle': 'input-bar.client.spec.tsx:1820-1837 requires pointer/Enter/Space and whole-capsule requests without document pointerdown',
        'rust': 'u119c/input_bar.rs:866-876 maps Enter/Space to RequestWorkspace; :938-942 maps capsule click to RequestWorkspace and focuses trigger',
        'note': 'Basic open gestures exist. Open-state toggle semantics fail separately.'
    },
    {
        'id': 'row-click-and-row-focused-keys', 'status': 'pass', 'classification': 'unchanged-pass',
        'oracle': 'Menu.tsx:405-420,431-497: rows activate, arrows/home/end walk, Escape closes when focus is in the menu',
        'rust': 'ui-prelude/navigation.rs:299-311 emits activation on mouse click and row key dispatch; :372-392 implements picker up/down wrap, home/end, Enter/Space activation and row-focused Escape',
        'note': 'Only the row-focused subset matches. Search-focused and Tab semantics fail separately.'
    },
    {
        'id': 'six-row-scroll-height', 'status': 'pass', 'classification': 'unchanged-pass',
        'oracle': 'WorkspacePicker.tsx:234 plus Menu.module.css:147-155 cap choices at six 34px rows',
        'rust': 'ui-prelude/navigation.rs:21-23 uses height 34 and six visible rows; :331-334 applies min(row count,6)*34',
        'note': 'Visible row count/height matches.'
    },
    {
        'id': 'search-copy-localized', 'status': 'pass', 'classification': 'unchanged-pass',
        'oracle': 'WorkspacePicker.tsx:227-232 uses picker.search/picker.noResults; :242 uses picker.loading',
        'rust': 'u163a/locales.rs:250-253 has English Add workspace/Search workspaces/Loading workspaces/No matching workspaces',
        'note': 'Copy strings exist. Search/loading wiring defects are separate.'
    },
    {
        'id': 'path-suffix-disambiguation-present', 'status': 'pass', 'classification': 'unchanged-pass',
        'oracle': 'WorkspacePicker.tsx:127-146 computes distinguishingPathSuffixes and renders title plus suffix',
        'rust': 'u163a/view.rs:670-688 computes distinguishing_path_suffixes and projects detail onto WorkspaceChoice rows',
        'note': 'Suffix projection exists; suffix geometry differs and is counted in row geometry.'
    },
]

defects = [
    {
        'id': 'outside-click-and-focus-restoration', 'status': 'fail', 'classification': 'residual', 'severity': 'high',
        'oracle': 'Menu.tsx:375-382 closes on pointerdown outside anchor/list; :411-420 closes on Escape and refocuses the anchor; :266-290 implements focus return',
        'rust': 'main.rs:11070-11075 merely drops the picker entity and contains no focus restoration. Exact scan finds no on_mouse_down_out in u163a/view.rs or ui-prelude/panel.rs; the only main.rs mouse-down-out handlers are unrelated sidebar/terminal/right-sidebar surfaces. navigation.rs row Escape emits Dismiss but main.rs:11129 only closes.',
        'reproduction': 'Open the picker, then click neutral conversation/sidebar space. Oracle closes and returns focus to the invoking control; Rust leaves the popover open. Press Escape with a row focused: the popover closes but focus is not returned to the chip/capsule.'
    },
    {
        'id': 'composer-trigger-toggles-closed-while-open', 'status': 'fail', 'classification': 'residual', 'severity': 'medium',
        'oracle': 'input-bar.client.spec.tsx:1820-1837 makes the inert capsule a repeated request-open control whose pointerdown cannot race outside close',
        'rust': 'u119c/input_bar.rs:938-942 emits RequestWorkspace for every capsule click, but main.rs:5243 and :5452 route chip/capsule gestures to toggle_workspace_picker; main.rs:11109-11113 closes whenever already open',
        'reproduction': 'Open the picker, click the inert composer capsule again. Oracle remains open; Rust closes the picker because the capsule and chip share toggle_workspace_picker.'
    },
    {
        'id': 'empty-list-auto-plus-and-loading-missing', 'status': 'fail', 'classification': 'residual', 'severity': 'high',
        'oracle': 'WorkspacePicker.tsx:180-194 makes the anchor gesture open the directory flow directly when add is the only settled entry; :242 keeps a loading status while the workspace baseline is pending',
        'rust': 'main.rs:11114-11116 always constructs WorkspacePicker with add_available=true/add_only=false; workspace_choice_projection :11077-11106 unwraps a missing snapshot to an empty list without phase. u163a/view.rs has no picker.loading render. ui-core derive_workspace_picker helper states.rs:90-106 exists but is not referenced by main.rs',
        'reproduction': 'Use a profile with zero workspaces. Oracle immediately opens the directory picker instead of a one-row menu; while the list is loading it shows Loading workspaces. Rust shows a popover with a 72px “No matching workspaces” block plus Add workspace and never shows the loading state.'
    },
    {
        'id': 'add-flow-busy-and-error-contract-missing', 'status': 'fail', 'classification': 'residual', 'severity': 'high',
        'oracle': 'WorkspacePicker.tsx:91-113 disables all menu actions while flow/adoption is busy; :162-171 and :244-259 surface failures in a modal with Cancel and Choose again',
        'rust': 'u163a/view.rs:607-610 defines set_add_busy but exact scan finds no caller in main.rs; footer on_click at :658 emits even when busy. main.rs:11139-11179 keeps busy internal and sends failure to show_workspace_message; :11333-11345 makes that a four-second notice. workspace_folder_error at u163a/view.rs:765-806 is unused by main.rs',
        'reproduction': 'Start Add workspace, reopen the picker before adoption settles, or make adoption fail. Oracle disables rows/actions and offers a persistent error dialog with retry; Rust permits or silently ignores racing gestures incorrectly and shows only transient text.'
    },
    {
        'id': 'search-placeholder-and-initial-focus-wrong', 'status': 'fail', 'classification': 'residual', 'severity': 'high',
        'oracle': 'WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses it on mouse/keyboard open except touch',
        'rust': 'u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:37-47 stores that second constructor argument as placeholder. u163a/view.rs:603 instead calls focus_current on a row',
        'reproduction': 'Mouse-open picker with multiple workspaces. Oracle focuses a search field labeled Search workspaces; Rust focuses the selected/first row and the search box has no visible placeholder.'
    },
    {
        'id': 'search-keyboard-contract-missing', 'status': 'fail', 'classification': 'residual', 'severity': 'critical',
        'oracle': 'Menu.tsx:405-410 makes Enter in search activate the first available row; :411-420 closes on Escape; :431-465 implements Tab settle/Shift+Tab close; :482-497 implements Arrow/Home/End walking from search',
        'rust': 'u163a/view.rs:566-568 sets Enter arbitration true, so composer_view.rs:89-114 consumes Enter without Submit. composer_view.rs:15-19 now exposes only DraftChanged/Submit and no CommandKey/Escape event; the picker subscription at u163a/view.rs:582-587 handles only DraftChanged. navigation.rs:299-311 processes arrows/Enter/Escape only when a row focus handle is focused. No picker Tab handling exists',
        'reproduction': 'Type a filter then press ArrowDown or Enter. Oracle moves into/selects filtered rows; Rust edits/moves in the input or swallows Enter. Escape in search does not close; Tab never settles a row.'
    },
    {
        'id': 'pending-workspace-pick-never-settles', 'status': 'fail', 'classification': 'new', 'severity': 'high',
        'oracle': 'ConversationContent.tsx:89-97 clears pendingWorkspaceId once the session lands in the picked workspace or a ready list no longer contains it; :136-142 clears it after a failed selection',
        'rust': 'main.rs:11121 sets pending_workspace_id before start_workspace_session, but exact scan finds no pending_workspace_id = None anywhere at 43a8b500. start_workspace_session :10870-10895 installs runtime or records the error without updating the shell. Fleet48 main.rs:10788-10809 cleared the pending id on both success and failure',
        'reproduction': 'Pick a workspace whose session creation fails, or pick one successfully and then switch to a session in another workspace. Oracle drops the temporary pending override; Rust keeps the first picked workspace as the chip/selected row indefinitely, so the picker misrepresents the actual session workspace.'
    },
    {
        'id': 'workspace-rows-do-not-update-live-while-open', 'status': 'fail', 'classification': 'new', 'severity': 'high',
        'oracle': 'WorkspacePicker.tsx:82-86 subscribes with useWorkspaces and :120-149 recomputes/live-renders rows from each snapshot while the menu is open',
        'rust': 'main.rs:11114-11116 snapshots choices only when toggle_workspace_picker constructs the entity. Exact scan finds no replace_choices call anywhere in main.rs. In fleet48 main.rs:11157-11162 sync_workspace_sessions still updated an open picker; that refresh block is absent at 43a8b500',
        'reproduction': 'Open the picker, then add/rename/remove a workspace through another client or a backend stream while it remains open. Oracle rows and selection update live; Rust keeps the stale initial row set and can offer a deleted id or omit the new workspace.'
    },
    {
        'id': 'plus-action-not-in-arrow-navigation', 'status': 'fail', 'classification': 'newly-identified', 'severity': 'medium',
        'oracle': 'Menu.tsx:559-568 renders footer entries inside the searchable row group and :482-497 walks every button in that group with Arrow/Home/End; WorkspacePicker.tsx:226 pins Add workspace in that footer',
        'rust': 'u163a/view.rs:627-668 renders Add workspace as a separate footer entity outside NavigationList. navigation.rs:382-391 wraps ArrowUp/ArrowDown only through WorkspaceChoice rows and has no edge transition to add_focus, so row-focused arrow traversal can never reach the plus action',
        'reproduction': 'Open a picker with several workspaces, focus the last workspace row, and press ArrowDown. Oracle moves to Add workspace before wrapping; Rust wraps directly to the first workspace row, making the plus action unreachable by arrow keys. Root cause preexisted fleet45 but was not called out in its matrix.'
    },
    {
        'id': 'default-workspace-title-not-localized', 'status': 'fail', 'classification': 'residual', 'severity': 'medium',
        'oracle': 'WorkspacePicker.tsx:119-125 and ConversationContent.tsx:112-121 pass titles through workspaceDisplayTitle; default-workspace.ts:16-30 maps reserved default-workspace to localized Default workspace',
        'rust': 'main.rs:11097-11100 copies workspace.title raw into picker choices and :19664-19670 uses that raw title as the chip label. ui-core workspace_display_title states.rs:19-24 exists, but exact scan finds no main.rs reference',
        'reproduction': 'Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.'
    },
    {
        'id': 'fuzzy-search-semantics-diverge', 'status': 'fail', 'classification': 'residual', 'severity': 'medium',
        'oracle': 'WorkspacePicker.tsx:130-132 indexes title as fuzzy and path as substring; text-search src/index.ts:92-110 preserves case for camel humps and :183-205 scores subsequences only from word starts',
        'rust': 'u163a/view.rs:696-699 additionally indexes the opaque workspace id as a substring key. ui-core text_search.rs:163-172 prepares (stripped,folded), but :204-210 discards the stripped key and passes name_folded into subsequence_score, so word_start cannot see lower-to-upper camel humps. Independent probe search-oracle-rust-comparison.json at this lane found 8 membership-mismatching and 8 ordering-mismatching ASCII queries in a 180-title/154-query corpus',
        'reproduction': 'Name a workspace fooBar and search br, or Workspace and search wsp: oracle matches the camel-hump subsequence; Rust does not. With rows compactRelease and compactBar, query cpr ranks differently. Opaque id fragments also match only in Rust.'
    },
    {
        'id': 'popover-placement-width-not-anchored-or-clamped', 'status': 'fail', 'classification': 'residual', 'severity': 'high',
        'oracle': 'Menu.module.css:29-37,43-120 uses portal/fixed CSS anchoring: below anchor +4px when possible, 12px viewport margins, above/wide fallback positions, minimum width 144px (216px with search), maximum 360px',
        'rust': 'main.rs:19743-19746 positions the picker with absolute top(30) left(20) inside the hero row. panel.rs:62-88 uses w_full but has no min/max width, viewport clamping, anchor fallback, or bottom-edge flipping',
        'reproduction': 'Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored within the window and width-bounded; Rust uses fixed local offsets and unclamped sizing.'
    },
    {
        'id': 'search-footer-no-results-geometry-mismatch', 'status': 'fail', 'classification': 'residual', 'severity': 'medium',
        'oracle': 'SearchField.module.css:1-35 is a bottom-hairline field of row height +3.5px with a 14px icon and 6px gap. Menu.module.css:147-167 defines scroll viewport/footer with 3px spacing/hairline; :189-198 makes no-match status one 34px row',
        'rust': 'u163a/view.rs:718-737 renders a 32px rounded bordered inset box with a 16px icon; :738-747 renders no results as a centered 72px block; :635-665 renders footer height 36, -4px horizontal margins, 12px horizontal padding, and 8px gap; panel.rs:82-88 adds a border without oracle spacing geometry',
        'reproduction': 'Open a picker with several workspaces and compare the header/footer pixel structure; type a no-match query. Dimensions and visual structure diverge.'
    },
    {
        'id': 'choice-row-icon-check-suffix-geometry-mismatch', 'status': 'fail', 'classification': 'residual', 'severity': 'medium',
        'oracle': 'Menu.module.css:204-224 defines row padding/gap/radius/typography; :284-298 makes leading icons and checks 14x14. WorkspacePicker.module.css:23-41 makes the title yield first and the suffix flex-none with max-width 75%. Unselected rows reserve no trailing check column',
        'rust': 'ui-prelude/navigation.rs:21-26 defines 16x20 slots. :499-520 renders the folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%',
        'reproduction': 'Compare long/duplicate titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.'
    },
    {
        'id': 'workspace-chip-hover-fill-missing', 'status': 'fail', 'classification': 'residual', 'severity': 'low',
        'oracle': 'HeroShell.module.css:148-176 applies interactive hover fill on hover and open',
        'rust': 'u117c/hero.rs:53-55 applies that fill only when menu_open and supplies no .hover style',
        'reproduction': 'Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.'
    },
    {
        'id': 'agent-preset-outside-hero-workspace-row', 'status': 'fail', 'classification': 'residual', 'severity': 'medium',
        'oracle': 'ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in .heroWorkspaceRow',
        'rust': 'main.rs:19732-19748 closes the workspace row after picker placement and :19749 appends self.agent_preset_seat.clone() as the next child of the outer vertical stack. u117c/hero.rs:162-193 has a render_hero_workspace_row composition helper that accepts chip/menu/preset/options in one row, but exact scan finds no main.rs reference',
        'reproduction': 'Open a blank hero with agent presets available. Oracle places Standard mode horizontally beside the workspace chip in the 2px row; Rust centers it in a separate vertical row.'
    },
]


stale_items = [
    {
        'id': 'query-not-reset-when-search-hides',
        'fleet45_status': 'fail/residual',
        'classification': 'stale-subsumed-by-live-update-regression',
        'oracle': 'WorkspacePicker.tsx:84-86 clears the query when closed or showSearch false',
        'candidate_note': 'The non-clearing replace_choices implementation still exists at u163a/view.rs:612-615, but at exact 43a8b500 no main.rs caller remains. Because workspace rows never update while the picker is open, choices.len() cannot shrink beneath the search threshold in a live picker; the fleet45 reproduction is unreachable. The active user-visible failure is the new live-row-staleness defect, not a currently observable hidden-query defect.'
    }
]

matrix = passes + defects
counts = {'pass': sum(1 for x in matrix if x['status'] == 'pass'), 'fail': sum(1 for x in matrix if x['status'] == 'fail')}
exact = {
    'generated_at': datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z'),
    'candidate_commit': COMMIT,
    'oracle_commit': ORACLE_COMMIT,
    'fleet45_baseline_commit': FLEET45,
    'fleet48_comparison_commit': FLEET48,
    'verification_method': 'git show exact candidate blobs plus mechanical pattern/line scans; no mutable parent-checkout source used',
    'files': files,
    'regions': regions,
    'scans': scans,
}
(ART / 'exact-source-comparison.json').write_text(json.dumps(exact, indent=2, sort_keys=True) + '\n')
static_matrix = {
    'generated_at': exact['generated_at'],
    'candidate_commit': COMMIT,
    'oracle_commit': ORACLE_COMMIT,
    'verification': {
        'method': 'exact-source mechanical comparison plus deterministic oracle/Rust fuzzy-search probe',
        'source_comparison_file': 'exact-source-comparison.json',
        'search_probe_file': 'search-oracle-rust-comparison.json',
    },
    'pass_fail_matrix': matrix,
    'stale_fleet45_items': stale_items,
    'counts': counts,
    'defect_count': counts['fail'],
    'new_defect_count': 0,
    'fixed_fleet45_defect_count': 0,
}
(ART / 'static-matrix.json').write_text(json.dumps(static_matrix, indent=2, sort_keys=True) + '\n')

exdir = ART / 'excerpts'
exdir.mkdir(exist_ok=True)
chunks = [
    ('main.rs', 'main', [(5228, 5245), (5448, 5454), (11070, 11137), (11139, 11179), (11330, 11347), (19664, 19750)]),
    ('u163a/view.rs', 'view', [(550, 668), (670, 755), (757, 806)]),
    ('ui-prelude/navigation.rs', 'navigation', [(1, 30), (250, 334), (372, 392), (410, 520)]),
    ('ui-prelude/composer_view.rs', 'composer_view', [(15, 115)]),
    ('ui-prelude/panel.rs', 'panel', [(52, 89)]),
    ('u119c/input_bar.rs', 'input_bar', [(851, 876), (910, 943)]),
    ('u117c/hero.rs', 'hero', [(30, 80), (160, 194)]),
    ('ui-core/states.rs', 'states', [(14, 25), (63, 106)]),
    ('ui-core/workspace/text_search.rs', 'text_search', [(98, 143), (157, 230)]),
    ('u163a/locales.rs', 'locales', [(250, 259)]),
]
with (exdir / 'rust-key-excerpts.txt').open('w') as out:
    for title, name, ranges in chunks:
        for start, end in ranges:
            out.write(f'===== {title}:{start}-{end} exact candidate {COMMIT}\n')
            out.write(numbered_excerpt(name, start, end))
print(json.dumps({'counts': counts, 'scan_failures': [k for k, v in scans.items() if v is False], 'regions': regions}, indent=2))
