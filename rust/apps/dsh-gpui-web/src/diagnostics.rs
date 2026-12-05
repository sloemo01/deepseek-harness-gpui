//! Console logging and the `window.dshGpui` diagnostics hook.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

/// Current wasm linear-memory size in bytes.
pub(crate) fn linear_memory_bytes() -> usize {
    crate::platform::memory_bytes()
}

thread_local! {
    static TURN_RAIL: RefCell<String> = const { RefCell::new(String::new()) };
    static BACKEND_READY: Cell<bool> = const { Cell::new(false) };
    static PRESETS_LOADED: Cell<bool> = const { Cell::new(false) };
    pub(crate) static TEXT_PAGE: Cell<u32> = const { Cell::new(0) };
    static DRAFT_BYTES: Cell<usize> = const { Cell::new(0) };
    static ASSISTANT_BYTES: Cell<usize> = const { Cell::new(0) };
    static COMPLETED_TURNS: Cell<u32> = const { Cell::new(0) };
    static TURN_USAGE_TOKENS: Cell<u64> = const { Cell::new(0) };
    static RUNNING_STATUS_LABEL: RefCell<String> = const { RefCell::new(String::new()) };
    static RUNNING_SHIMMER_STEP: Cell<u8> = const { Cell::new(0) };
    static RUNNING_WHALE_FRAME: Cell<Option<usize>> = const { Cell::new(None) };
    static VOICE_CONTROL_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static VOICE_SETUP_DETAILS_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static VOICE_SETTINGS_BOUNDS: Cell<[Option<gpui::Bounds<gpui::Pixels>>; 3]> = const { Cell::new([None; 3]) };
    static VOICE_SETTINGS_VALUES: RefCell<[String; 3]> = const { RefCell::new([String::new(), String::new(), String::new()]) };
    static PLUGINS_LAUNCHER_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static VOICE_SWITCH_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static SESSION_SEARCH_HIT: RefCell<Option<(String, gpui::Bounds<gpui::Pixels>)>> = const { RefCell::new(None) };
    static TRANSCRIPT_SCROLL: RefCell<Option<gpui::ListState>> = const { RefCell::new(None) };
    static SETTINGS_EDITABLE: Cell<bool> = const { Cell::new(false) };
    static SETTINGS_OPEN: Cell<bool> = const { Cell::new(false) };
    static THEME_PREFERENCE: Cell<dsh_ui_prelude::ThemePreference> = const { Cell::new(dsh_ui_prelude::ThemePreference::System) };
    static FILE_ROWS: Cell<usize> = const { Cell::new(0) };
    static FILE_GUIDE_CENTER: Cell<Option<[f32; 2]>> = const { Cell::new(None) };
    static FILE_ROW_CENTERS: RefCell<std::collections::BTreeMap<String, [f32; 2]>> = const { RefCell::new(std::collections::BTreeMap::new()) };
    static PREVIEW_BYTES: Cell<usize> = const { Cell::new(0) };
    static PRESENTED_CARD_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static CHANGES_CARD_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static BRANCH_BUTTON_BOUNDS: Cell<Option<(i64, gpui::Bounds<gpui::Pixels>)>> = const { Cell::new(None) };
    static FLOAT_MENU_ROW_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static DOCK_DIVIDER_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static DOCK_TAB_CENTERS: RefCell<[Vec<Option<[f32; 2]>>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
    static DOCK_TAB_WIDTHS: RefCell<[Vec<Option<f32>>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
    static PAIRING_DENY_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static PLAN_REVIEW_BOUNDS: Cell<[Option<gpui::Bounds<gpui::Pixels>>; 2]> = const { Cell::new([None; 2]) };
    static COMPOSER_STAT_BOUNDS: Cell<[Option<gpui::Bounds<gpui::Pixels>>; 2]> = const { Cell::new([None; 2]) };
    static DOCK_SLIDE: Cell<(f32, bool)> = const { Cell::new((0.0, false)) };
    static SESSION_PANEL_FRAME: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
    static SESSION_PANEL_TOGGLE_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static HEADER_MENU_TRIGGER_BOUNDS: Cell<[Option<gpui::Bounds<gpui::Pixels>>; 2]> = const { Cell::new([None; 2]) };
    static HEADER_MENU_FRAME: Cell<(&'static str, f32)> = const { Cell::new(("closed", 0.0)) };
    static FOOTER_COPY_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static CHANGES_PREVIEW_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static GOAL_TOGGLE: RefCell<Option<(String, bool, gpui::Bounds<gpui::Pixels>, u64)>> = const { RefCell::new(None) };
    static COMMAND_DISCLOSURE: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static COMPACTION_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static INJECTED_CONTEXT: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static ENVIRONMENT_OVERLAY_OPACITY: Cell<f32> = const { Cell::new(0.0) };
    static SIDEBAR_SLIDE: Cell<(f32, bool, f32)> = const { Cell::new((0.0, true, 1.0)) };
    static WORKSPACE_LIST_FRAME: Cell<(&'static str, f32)> = const { Cell::new(("", 1.0)) };
    static SESSION_ROWS: Cell<usize> = const { Cell::new(0) };
    static PENDING_APPROVALS: Cell<usize> = const { Cell::new(0) };
    static TRIGGER_ROWS: Cell<usize> = const { Cell::new(0) };
    static TRIGGER_MENU_BOUNDS: Cell<Option<[f32; 4]>> = const { Cell::new(None) };
    static TRAJECTORY_RECORDS: Cell<usize> = const { Cell::new(0) };
    static WORKSPACES_LOADED: Cell<bool> = const { Cell::new(false) };
    static CARDS: RefCell<std::collections::BTreeMap<&'static str, usize>> = const { RefCell::new(std::collections::BTreeMap::new()) };
}

pub(crate) fn mark_backend_ready() {
    BACKEND_READY.set(true);
}

pub(crate) fn set_voice_control_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    VOICE_CONTROL_BOUNDS.set(Some(bounds));
}

pub(crate) fn set_voice_setup_details_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    VOICE_SETUP_DETAILS_BOUNDS.set(Some(bounds));
}

pub(crate) fn voice_settings_bounds(index: usize, bounds: gpui::Bounds<gpui::Pixels>, value: &str) {
    let mut fields = VOICE_SETTINGS_BOUNDS.get();
    fields[index] = Some(bounds);
    VOICE_SETTINGS_BOUNDS.set(fields);
    VOICE_SETTINGS_VALUES.with_borrow_mut(|values| values[index].replace_range(.., value));
}

pub(crate) fn plugins_launcher_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    PLUGINS_LAUNCHER_BOUNDS.set(Some(bounds));
}

pub(crate) fn voice_switch_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    VOICE_SWITCH_BOUNDS.set(Some(bounds));
}

pub(crate) fn search_hit_bounds(hit: Option<(String, gpui::Bounds<gpui::Pixels>)>) {
    SESSION_SEARCH_HIT.replace(hit);
}

pub(crate) fn mark_presets_loaded() {
    PRESETS_LOADED.set(true);
}

pub(crate) fn mark_workspaces_loaded() {
    WORKSPACES_LOADED.set(true);
}

/// Ledger records in the open Trajectory tab; zero while it is closed.
pub(crate) fn set_trajectory_records(records: usize) {
    TRAJECTORY_RECORDS.set(records);
}

/// Rows in the open composer trigger menu; zero while it is closed.
pub(crate) fn set_trigger_rows(rows: usize) {
    TRIGGER_ROWS.set(rows);
    if rows == 0 {
        TRIGGER_MENU_BOUNDS.set(None);
    }
}

pub(crate) fn set_trigger_menu_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    TRIGGER_MENU_BOUNDS.set(Some([
        bounds.origin.x.into(),
        bounds.origin.y.into(),
        bounds.size.width.into(),
        bounds.size.height.into(),
    ]));
}

pub(crate) fn set_draft_bytes(bytes: usize) {
    DRAFT_BYTES.set(bytes);
}

pub(crate) fn set_assistant_bytes(bytes: usize) {
    ASSISTANT_BYTES.set(bytes);
}

pub(crate) fn mark_turn_completed() {
    COMPLETED_TURNS.set(COMPLETED_TURNS.get().saturating_add(1));
}

pub(crate) fn set_running_status_label(label: &str) {
    RUNNING_STATUS_LABEL.with_borrow_mut(|stored| {
        stored.clear();
        stored.push_str(label);
    });
}

pub(crate) fn set_running_shimmer_step(step: u8) {
    RUNNING_SHIMMER_STEP.set(step);
}

pub(crate) fn set_running_whale_frame(frame: usize) {
    RUNNING_WHALE_FRAME.set(Some(frame));
}

pub(crate) fn set_turn_usage_tokens(tokens: u64) {
    TURN_USAGE_TOKENS.set(tokens);
}

pub(crate) fn set_settings_editable(editable: bool) {
    SETTINGS_EDITABLE.set(editable);
}

pub(crate) fn set_settings_open(open: bool) {
    SETTINGS_OPEN.set(open);
    if !open {
        clear_pairing_deny_bounds();
    }
}

pub(crate) fn set_theme_preference(preference: dsh_ui_prelude::ThemePreference) {
    THEME_PREFERENCE.set(preference);
}

pub(crate) fn set_file_rows(rows: usize) {
    FILE_ROWS.set(rows);
}

pub(crate) fn set_panel_data(preview_bytes: usize) {
    PREVIEW_BYTES.set(preview_bytes);
}

pub(crate) fn clear_file_targets() {
    FILE_GUIDE_CENTER.set(None);
    FILE_ROW_CENTERS.with_borrow_mut(|rows| rows.clear());
}

pub(crate) fn set_file_target(path: Option<&str>, bounds: gpui::Bounds<gpui::Pixels>) {
    let point = bounds.center();
    let center = [f32::from(point.x), f32::from(point.y)];
    if let Some(path) = path {
        FILE_ROW_CENTERS.with_borrow_mut(|rows| rows.insert(path.to_owned(), center));
    } else {
        FILE_GUIDE_CENTER.set(Some(center));
    }
}

pub(crate) fn set_session_rows(rows: usize) {
    SESSION_ROWS.set(rows);
}

/// Records one in-chat card counter reported under `cards`.
pub(crate) fn set_card_count(name: &'static str, count: usize) {
    CARDS.with_borrow_mut(|cards| {
        cards.insert(name, count);
    });
}

pub(crate) fn clear_composer_stat_bounds() {
    COMPOSER_STAT_BOUNDS.set([None; 2]);
}

pub(crate) fn composer_stat_bounds(index: usize, rect: gpui::Bounds<gpui::Pixels>) {
    let mut bounds = COMPOSER_STAT_BOUNDS.get();
    bounds[index] = Some(rect);
    COMPOSER_STAT_BOUNDS.set(bounds);
}

pub(crate) fn set_pending_approvals(count: usize) {
    PENDING_APPROVALS.set(count);
}

pub(crate) fn reset_transcript() {
    ASSISTANT_BYTES.set(0);
    COMPLETED_TURNS.set(0);
}

pub(crate) fn set_transcript_scroll(scroll: gpui::ListState) {
    TRANSCRIPT_SCROLL.replace(Some(scroll));
}

struct ConsoleLogger;

impl log::Log for ConsoleLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = JsValue::from_str(&format!("[{}] {}", record.target(), record.args()));
        match record.level() {
            log::Level::Error => web_sys::console::error_1(&message),
            log::Level::Warn => web_sys::console::warn_1(&message),
            _ => web_sys::console::log_1(&message),
        }
    }

    fn flush(&self) {}
}

static LOGGER: ConsoleLogger = ConsoleLogger;

/// Routes `log` records to the browser console and panics to `console.error`.
#[cfg(not(target_arch = "wasm32"))]
struct StderrLogger;

#[cfg(not(target_arch = "wasm32"))]
impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("[{}] {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn init_logging() {
    if log::set_logger(&StderrLogger).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn init_logging() {
    console_error_panic_hook::set_once();
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

pub(crate) fn presented_card_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    PRESENTED_CARD_BOUNDS.set(Some(bounds));
}

pub(crate) fn float_menu_row_bounds(bounds: Option<gpui::Bounds<gpui::Pixels>>) {
    FLOAT_MENU_ROW_BOUNDS.set(bounds);
}

pub(crate) fn dock_divider_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    DOCK_DIVIDER_BOUNDS.set(Some(bounds));
}

pub(crate) fn clear_dock_tab_bounds() {
    DOCK_TAB_CENTERS.with_borrow_mut(|panes| panes.iter_mut().for_each(Vec::clear));
    DOCK_TAB_WIDTHS.with_borrow_mut(|panes| panes.iter_mut().for_each(Vec::clear));
}

pub(crate) fn changes_card_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    CHANGES_CARD_BOUNDS.set(Some(bounds));
}

pub(crate) fn branch_button_bounds(seq: i64, bounds: gpui::Bounds<gpui::Pixels>) {
    BRANCH_BUTTON_BOUNDS.set(Some((seq, bounds)));
}

pub(crate) fn dock_tab_bounds(pane: usize, tab: usize, bounds: gpui::Bounds<gpui::Pixels>) {
    DOCK_TAB_WIDTHS.with_borrow_mut(|panes| {
        let tabs = &mut panes[pane];
        if tabs.len() <= tab {
            tabs.resize(tab + 1, None);
        }
        tabs[tab] = Some(f32::from(bounds.size.width));
    });
    let point = bounds.center();
    DOCK_TAB_CENTERS.with_borrow_mut(|panes| {
        let tabs = &mut panes[pane];
        if tabs.len() <= tab {
            tabs.resize(tab + 1, None);
        }
        tabs[tab] = Some([f32::from(point.x), f32::from(point.y)]);
    });
}

pub(crate) fn pairing_deny_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    PAIRING_DENY_BOUNDS.set(Some(bounds));
}

pub(crate) fn clear_pairing_deny_bounds() {
    PAIRING_DENY_BOUNDS.set(None);
}

pub(crate) fn clear_plan_review_bounds() {
    PLAN_REVIEW_BOUNDS.set([None; 2]);
}

pub(crate) fn plan_review_bounds(approve: bool, bounds: gpui::Bounds<gpui::Pixels>) {
    let mut actions = PLAN_REVIEW_BOUNDS.get();
    actions[usize::from(approve)] = Some(bounds);
    PLAN_REVIEW_BOUNDS.set(actions);
}

pub(crate) fn set_dock_slide(width: f32, sliding: bool) {
    DOCK_SLIDE.set((width, sliding));
}

pub(crate) fn set_session_panel_frame(inset: f32, opacity: f32) {
    SESSION_PANEL_FRAME.set([inset, opacity]);
}

pub(crate) fn set_session_panel_toggle_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    SESSION_PANEL_TOGGLE_BOUNDS.set(Some(bounds));
}

pub(crate) fn set_header_menu_trigger_bounds(index: usize, bounds: gpui::Bounds<gpui::Pixels>) {
    let mut triggers = HEADER_MENU_TRIGGER_BOUNDS.get();
    triggers[index] = Some(bounds);
    HEADER_MENU_TRIGGER_BOUNDS.set(triggers);
}

pub(crate) fn header_menu_trigger_contains(point: &gpui::Point<gpui::Pixels>) -> bool {
    HEADER_MENU_TRIGGER_BOUNDS
        .get()
        .into_iter()
        .flatten()
        .any(|bounds| bounds.contains(point))
}

pub(crate) fn set_header_menu_frame(phase: &'static str, opacity: f32) {
    HEADER_MENU_FRAME.set((phase, opacity));
}

pub(crate) fn set_footer_copy_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    FOOTER_COPY_BOUNDS.set(Some(bounds));
}

pub(crate) fn set_changes_preview_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    CHANGES_PREVIEW_BOUNDS.set(Some(bounds));
}

pub(crate) fn set_goal_toggle(toggle: Option<(String, bool, gpui::Bounds<gpui::Pixels>, u64)>) {
    GOAL_TOGGLE.replace(toggle);
}

pub(crate) fn set_command_disclosure_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    COMMAND_DISCLOSURE.set(Some(bounds));
}

pub(crate) fn set_compaction_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    COMPACTION_BOUNDS.set(Some(bounds));
}

pub(crate) fn set_injected_context_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    INJECTED_CONTEXT.set(Some(bounds));
}

pub(crate) fn session_panel_toggle_contains(point: &gpui::Point<gpui::Pixels>) -> bool {
    SESSION_PANEL_TOGGLE_BOUNDS
        .get()
        .is_some_and(|bounds| bounds.contains(point))
}

pub(crate) fn set_environment_overlay_opacity(opacity: f32) {
    ENVIRONMENT_OVERLAY_OPACITY.set(opacity);
}

pub(crate) fn set_sidebar_slide(width: f32, wide: bool, opacity: f32) {
    SIDEBAR_SLIDE.set((width, wide, opacity));
}

pub(crate) fn set_workspace_list_frame(id: &'static str, opacity: f32) {
    WORKSPACE_LIST_FRAME.set((id, opacity));
}

/// JSON report of linear memory and renderer counters, in bytes.
pub(crate) fn report() -> String {
    let stats = crate::platform::renderer_stats();
    let (dock_width, dock_sliding) = DOCK_SLIDE.get();
    let (sidebar_width, sidebar_wide, sidebar_opacity) = SIDEBAR_SLIDE.get();
    let mut json = String::with_capacity(512);
    let center = |bounds: Option<gpui::Bounds<gpui::Pixels>>| {
        bounds.map(|bounds| {
            let point = bounds.center();
            [f32::from(point.x), f32::from(point.y)]
        })
    };
    write!(
        json,
        "{{\"linearMemoryBytes\":{},\"frames\":{},\"drawCalls\":{},\"uploadedBytes\":{},\
         \"gpuBufferBytes\":{},\"gpuAtlasTextureBytes\":{},\"gpuPathTargetBytes\":{},\"gpuBackdropTargetBytes\":{},\
         \"scratchCapacityBytes\":{},\"atlasTextures\":[{},{}],\"atlasTiles\":{},\
         \"atlasEvictedTiles\":{},\"backendReady\":{},\"presetsLoaded\":{},\"workspacesLoaded\":{},\"draftBytes\":{},\"assistantBytes\":{},\"completedTurns\":{},\"turnUsageTokens\":{},\"sessionRows\":{},\"pendingApprovals\":{},\"triggerRows\":{},\"trajectoryRecords\":{},\"fileRows\":{},\"previewBytes\":{},\"settingsOpen\":{},\"settingsEditable\":{},\"themePreference\":\"{}\",\"transcriptScrollY\":{},\"presentedCardCenter\":{},\"floatMenuRowCenter\":{},\"pairingDenyCenter\":{},\"dockDividerCenter\":{},\"dockVisibleWidth\":{dock_width},\"dockSliding\":{dock_sliding},\"sidebarWidth\":{sidebar_width},\"sidebarWide\":{sidebar_wide},\"sidebarOpacity\":{sidebar_opacity},\"cards\":{{{}}}}}",
        linear_memory_bytes(),
        stats.frames,
        stats.draw_calls,
        stats.uploaded_bytes,
        stats.gpu_buffer_bytes,
        stats.gpu_atlas_texture_bytes,
        stats.gpu_path_target_bytes,
        stats.gpu_backdrop_target_bytes,
        stats.scratch_capacity_bytes,
        stats.atlas_textures[0],
        stats.atlas_textures[1],
        stats.atlas_tiles,
        stats.atlas_evicted_tiles,
        BACKEND_READY.get(),
        PRESETS_LOADED.get(),
        WORKSPACES_LOADED.get(),
        DRAFT_BYTES.get(),
        ASSISTANT_BYTES.get(),
        COMPLETED_TURNS.get(),
        TURN_USAGE_TOKENS.get(),
        SESSION_ROWS.get(),
        PENDING_APPROVALS.get(),
        TRIGGER_ROWS.get(),
        TRAJECTORY_RECORDS.get(),
        FILE_ROWS.get(),
        PREVIEW_BYTES.get(),
        SETTINGS_OPEN.get(),
        SETTINGS_EDITABLE.get(),
        THEME_PREFERENCE.get().as_str(),
        TRANSCRIPT_SCROLL.with_borrow(|scroll| {
            scroll.as_ref().map_or(0, |scroll| f32::from(scroll.scroll_px_offset_for_scrollbar().y) as i32)
        }),
        serde_json::json!(center(PRESENTED_CARD_BOUNDS.get())),
        serde_json::json!(center(FLOAT_MENU_ROW_BOUNDS.get())),
        serde_json::json!(center(PAIRING_DENY_BOUNDS.get())),
        serde_json::json!(center(DOCK_DIVIDER_BOUNDS.get()).filter(|_| CARDS.with_borrow(|cards| cards.get("dockPanes") == Some(&2)))),
        CARDS.with_borrow(|cards| {
            cards
                .iter()
                .map(|(name, count)| format!("\"{name}\":{count}"))
                .collect::<Vec<_>>()
                .join(",")
        }),
    )
    .expect("writing to a String cannot fail");
    json.pop();
    write!(
        json,
        ",\"compactionCenter\":{},\"triggerMenuBounds\":{}",
        serde_json::json!(center(COMPACTION_BOUNDS.get())),
        serde_json::json!(TRIGGER_MENU_BOUNDS.get()),
    )
    .expect("writing to a String cannot fail");
    write!(
        json,
        ",\"changesCardCenter\":{},\"branchButton\":{},\"headerMenuTriggers\":{},\"headerMenuFrame\":{},\"footerCopyCenter\":{},\"changesPreviewCenter\":{},\"changesPreviewHeight\":{},\"workspaceListFrame\":{}",
        serde_json::json!(center(CHANGES_CARD_BOUNDS.get())),
        serde_json::json!(
            BRANCH_BUTTON_BOUNDS
                .get()
                .map(|(seq, bounds)| (seq, center(Some(bounds))))
        ),
        serde_json::json!(HEADER_MENU_TRIGGER_BOUNDS.get().map(center)),
        serde_json::json!(HEADER_MENU_FRAME.get()),
        serde_json::json!(center(FOOTER_COPY_BOUNDS.get())),
        serde_json::json!(center(CHANGES_PREVIEW_BOUNDS.get())),
        serde_json::json!(CHANGES_PREVIEW_BOUNDS.get().map(|bounds| f32::from(bounds.size.height))),
        serde_json::json!(WORKSPACE_LIST_FRAME.get()),
    )
    .expect("writing to a String cannot fail");
    write!(
        json,
        ",\"injectedContextCenter\":{},\"commandDisclosureCenter\":{},\"planReviewCenters\":{},\"composerStatCenters\":{},\"dockTabCenters\":{},\"dockTabWidths\":{},\"sessionPanelFrame\":{},\"sessionPanelToggleCenter\":{},\"environmentOverlayOpacity\":{},\"runningStatusLabel\":{},\"runningShimmerStep\":{},\"runningWhaleFrame\":{},\"voiceControlCenter\":{},\"voiceSetupDetailsCenter\":{},\"voiceSettingsCenters\":{},\"voiceSettingsValues\":{},\"pluginsLauncherCenter\":{},\"voiceSwitchCenter\":{},\"firstSearchHit\":{},\"goalToggle\":{}}}",
        serde_json::json!(center(INJECTED_CONTEXT.get())),
        serde_json::json!(center(COMMAND_DISCLOSURE.get())),
        serde_json::json!(PLAN_REVIEW_BOUNDS.get().map(center)),
        serde_json::json!(COMPOSER_STAT_BOUNDS.get().map(center)),
        DOCK_TAB_CENTERS.with_borrow(|panes| serde_json::json!(panes)),
        DOCK_TAB_WIDTHS.with_borrow(|panes| serde_json::json!(panes)),
        serde_json::json!(SESSION_PANEL_FRAME.get()),
        serde_json::json!(center(SESSION_PANEL_TOGGLE_BOUNDS.get())),
        serde_json::json!(ENVIRONMENT_OVERLAY_OPACITY.get()),
        RUNNING_STATUS_LABEL.with_borrow(|label| serde_json::json!(label)),
        RUNNING_SHIMMER_STEP.get(),
        serde_json::json!(RUNNING_WHALE_FRAME.get()),
        serde_json::json!(center(VOICE_CONTROL_BOUNDS.get())),
        serde_json::json!(center(VOICE_SETUP_DETAILS_BOUNDS.get())),
        serde_json::json!(VOICE_SETTINGS_BOUNDS.get().map(center)),
        VOICE_SETTINGS_VALUES.with_borrow(|values| serde_json::json!(values)),
        serde_json::json!(center(PLUGINS_LAUNCHER_BOUNDS.get())),
        serde_json::json!(center(VOICE_SWITCH_BOUNDS.get())),
        SESSION_SEARCH_HIT.with_borrow(|hit| serde_json::json!(hit.as_ref().map(|(id, bounds)| (id, center(Some(*bounds)))))),
        GOAL_TOGGLE.with_borrow(|toggle| serde_json::json!(toggle.as_ref().map(|(label, resume, bounds, revision)| (label, resume, center(Some(*bounds)), revision)))),
    )
    .expect("writing to a String cannot fail");
    json.pop();
    write!(
        json,
        ",\"fileGuideCenter\":{},\"fileRowCenters\":{}}}",
        serde_json::json!(FILE_GUIDE_CENTER.get()),
        FILE_ROW_CENTERS.with_borrow(|rows| serde_json::json!(rows)),
    )
    .expect("writing to a String cannot fail");
    json
}

thread_local! {
    static PROJECTION_REFRESHES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn note_projection_refresh(result: Result<(), &str>) {
    PROJECTION_REFRESHES.with_borrow_mut(|log| log.push(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => error.chars().take(300).collect(),
    }));
}

/// Publish the turn rail's state for `window.dshGpui.turnRail()`.
pub(crate) fn set_turn_rail(state: serde_json::Value) {
    let mut state = state;
    state["refreshes"] = PROJECTION_REFRESHES.with_borrow(|log| serde_json::json!(log));
    TURN_RAIL.set(state.to_string());
}

/// Installs `window.dshGpui.report()`, which smoke tests poll.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn install_global_hook(_: gpui::AsyncWindowContext) {}

#[cfg(target_arch = "wasm32")]
pub(crate) fn install_global_hook(window_handle: gpui::AsyncWindowContext) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let hook = js_sys::Object::new();
    let report = Closure::<dyn Fn() -> String>::new(report);
    js_sys::Reflect::set(&hook, &"report".into(), report.as_ref().unchecked_ref())
        .expect("setting a property on a fresh object cannot fail");
    let repaint = Closure::<dyn FnMut()>::new(move || {
        let _ = window_handle.clone().update(|window, _| window.refresh());
    });
    js_sys::Reflect::set(&hook, &"repaint".into(), repaint.as_ref().unchecked_ref())
        .expect("setting a property on a fresh object cannot fail");
    let text_page = Closure::<dyn Fn(u32)>::new(|page| TEXT_PAGE.set(page));
    js_sys::Reflect::set(
        &hook,
        &"setTextPage".into(),
        text_page.as_ref().unchecked_ref(),
    )
    .expect("setting a property on a fresh object cannot fail");
    let turn_rail = Closure::<dyn Fn() -> String>::new(|| {
        TURN_RAIL.with_borrow(|state| if state.is_empty() { "null".to_owned() } else { state.clone() })
    });
    js_sys::Reflect::set(&hook, &"turnRail".into(), turn_rail.as_ref().unchecked_ref())
        .expect("setting a property on a fresh object cannot fail");
    turn_rail.forget();
    // The diagnostics hooks live for the page.
    report.forget();
    repaint.forget();
    text_page.forget();
    js_sys::Reflect::set(&window, &"dshGpui".into(), &hook)
        .expect("setting window.dshGpui cannot fail");
}
