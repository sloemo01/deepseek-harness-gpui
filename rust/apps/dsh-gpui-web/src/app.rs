//! Application entry point and blank-session hero.

use std::rc::Rc;

use dsh_client_ui_agent_preset::browser_model::{
    AGENT_PRESETS_LIST_ENDPOINT, BrowserAgentPresetRoster, MAX_AGENT_PRESETS,
};
use dsh_client_ui_agent_preset::units::u154a::{
    AgentPresetCopy, AgentPresetOption, AgentPresetSeatState, AgentPresetSeatView, SeatActions,
    SeatError,
};
use dsh_client_ui_conversation::units::u117c::{
    render_workspace_chip, workspace_display_title, workspace_label,
};
use dsh_client_ui_conversation::units::u119c::{
    InputBar, InputBarFacts, InputBarProps, InputBarVariant,
};
use dsh_ui_prelude::locale::ns;
use dsh_ui_prelude::metrics::{composer as cm, conversation as conv, radius};
use dsh_ui_prelude::{ActiveTheme, Appearance, DshAssets, InputModality, Locale, Localize, Theme};
use gpui::{
    App, AppContext as _, Application, Context, Entity, FontWeight, IntoElement, ParentElement,
    Render, SharedString, Styled, Window, WindowOptions, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::transport::{self, Mux};

mod account;
mod activity;
mod add_workspace;
mod approval;
mod attachments;
mod image_viewer;
mod message_images;
mod open_target;
mod automation_page;
mod browser;
mod cards;
mod chat;
mod clip;
mod composer;
mod composer_files;
mod connection;
mod context_row;
mod dock;
mod feedback;
mod file_html;
mod file_image;
mod file_pdf;
mod file_read;
mod file_sheet;
mod files_panel;
mod file_view;
mod fish;
mod fixture;
mod follow;
mod header_menus;
mod highlight;
mod home_whale;
mod image_limits;
mod jobs;
mod md;
mod mentions;
mod menu;
mod mic;
mod more_menu;
mod model_menu;
mod motion;
mod object_menu;
pub(crate) mod pages;
mod trash;
mod panels;
mod permission;
mod plugin_document;
mod plugin_market;
mod plugin_mechanisms;
mod plugins_page;
mod presented;
mod presets_section;
mod press;
mod qr;
mod queue;
mod selection;
mod session_apps;
mod session_menu;
mod session_order;
mod session_select;
mod sessions;
pub(crate) mod plugin_bridge;
mod settings;
mod settings_host;
mod settings_remote;
mod shell;
mod shell_keys;
mod shortcuts_web;
mod side_chat;
mod sidebar_view;
mod steps;
mod sticky;
mod subagents;
mod suggestion;
mod team;
mod terminal;
mod toast;
mod tool_call;
mod tool_cards;
mod trajectory;
mod trajectory_feed;
#[cfg(all(target_os = "macos", feature = "agentation"))]
mod ui_feedback;
#[cfg(target_os = "macos")]
mod floating_toolbar;
mod trigger;
mod turn_rail;
mod voice;
mod voice_settings;
mod wheel;

use self::{composer::Turn, panels::Panels, sessions::Sessions, settings::Settings};
use dsh_client_ui_conversation::units::u119c::InputBarEvent;

const CANVAS_ID: &str = "dsh-gpui";
const EVENTS: &str = "$events";
const WORKSPACES: &str = "workspace/follow";
const SESSION_STATUS: &str = "sessionStatus/follow";
const MAX_WORKSPACES: usize = 256;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Workspace {
    workspace_id: String,
    path: String,
    #[serde(default)]
    title: String,
    /// ISO-8601 creation time from the workspace feed.
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    session_ids: Vec<String>,
}

impl Workspace {
    fn display_title(&self, localized_default: &str) -> String {
        if self.title.is_empty() {
            workspace_label(&self.path)
        } else {
            workspace_display_title(&self.title, localized_default)
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceSnapshot {
    items: Vec<Workspace>,
    #[serde(default)]
    archived_session_ids: Vec<String>,
    #[serde(default)]
    pinned_session_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WorkspaceFrame {
    Baseline {
        value: WorkspaceSnapshot,
    },
    Replace {
        value: WorkspaceSnapshot,
    },
    Upsert {
        workspace: Workspace,
    },
    Remove {
        workspace_id: String,
    },
    Order {
        workspace_ids: Vec<String>,
    },
    Archived {
        archived_session_ids: Vec<String>,
    },
    Pinned {
        pinned_session_ids: Vec<String>,
    },
    #[serde(other)]
    Other,
}

/// Press-guard id of the home screen's workspace menu.
const WORKSPACE_MENU: &str = "hero-workspaces";

pub(crate) struct Hero {
    host_home: Option<String>,
    account: account::Account,
    composer: Entity<InputBar>,
    voice: voice::Voice,
    /// Active state a plugin `conversation.input.activity` entry reports.
    plugin_activity: std::rc::Rc<std::cell::Cell<bool>>,
    /// Activity state the composer was last synced with.
    plugin_activity_shown: bool,
    /// Composer text layout a composer seat plugin set, as last synced.
    composer_restyle: Option<plugin_bridge::ComposerStyle>,
    /// Where the reader left each session that was not following its floor.
    reading_positions: std::collections::HashMap<String, gpui::ListOffset>,
    /// Latest next-prompt suggestion per session, until the user sends.
    prompt_suggestions: std::collections::HashMap<String, String>,
    /// Unsent messages of the conversations that are not open, by session;
    /// the empty key is the next new conversation's.
    drafts: std::collections::HashMap<String, (String, Vec<attachments::Attachment>)>,
    turn: Turn,
    sessions: Sessions,
    settings: Settings,
    shortcuts: shortcuts_web::Shortcuts,
    panels: Panels,
    /// Right-sidebar state of the Sessions not on screen.
    parked_panels: std::collections::HashMap<String, Panels>,
    /// Navigation requests queued by mirrored right-sidebar plugin surfaces.
    plugin_sidebar_actions: Vec<panels::PluginSidebarAction>,
    panel_focus: [gpui::FocusHandle; 2],
    floating_focus: gpui::FocusHandle,
    preset: Entity<AgentPresetSeatView>,
    presets: AgentPresetSeatState,
    preset_loading: bool,
    workspaces: Vec<Workspace>,
    workspace_baseline_ready: bool,
    default_workspace_checked: bool,
    selected_workspace: Option<String>,
    workspace_open: bool,
    more_open: bool,
    presets_section: presets_section::PresetsSection,
    approvals: approval::Approvals,
    questions: cards::Questions,
    dock: dock::Dock,
    feedback: Option<feedback::FeedbackDialog>,
    trigger: trigger::Trigger,
    permission: permission::Picker,
    directory: Entity<dsh_client_ui_directory_picker_browse::units::u145b::DirectoryDialog>,
    adding_workspace: bool,
    workspace_search: Entity<dsh_client_ui_primitives::units::u146c::TextInput>,
    /// Open Trajectory tab state; `None` shows the Chat tab.
    trajectory: Option<trajectory::Trajectory>,
    /// Id of the plugin Conversation View shown instead of Chat.
    plugin_view: Option<String>,
    header_menu: Option<header_menus::HeaderMenu>,
    /// Row menu the latest press outside it closed.
    dismissed_row: Option<header_menus::HeaderMenu>,
    session_apps: session_apps::SessionApps,
    header_menu_exit: Option<(header_menus::HeaderMenu, f64, f64)>,
    header_menu_occurrence: u64,
    object_menu: Option<object_menu::ObjectMenu>,
    object_menu_occurrence: u64,
    header_menu_ready_at: f64,
    session_panel_pinned: bool,
    session_panel_motion: Option<(f64, f32)>,
    session_panel_overlay_motion: Option<(f64, f32)>,
    jobs: Option<jobs::Jobs>,
    subagents: subagents::Subagents,
    team_board: team::TeamBoard,
    lightbox: Option<message_images::Lightbox>,
    file_events: composer_files::FileEvents,
    _copy_shortcut: gpui::Subscription,
    /// Global panels the sidebar selects, and the sidebar's More menus.
    pages: pages::Pages,
    /// Trashed sessions, the Trash page selection and its focus.
    trash: trash::TrashState,
    toast: Option<toast::Toast>,
    toast_seq: u64,
    /// Pointer over the hero fish; it swims while hovered.
    fish_hover: bool,
    whale: home_whale::HomeWhale,
    /// First Escape of a pending double-Escape stop.
    stop_press: Option<shell_keys::StopPress>,
    _shell_keys: gpui::Subscription,
    model_catalog_pending: bool,
    model_catalog: Rc<std::cell::RefCell<Option<model_menu::ModelCatalog>>>,
    model_menu: model_menu::ModelMenu,
    sidebar_slide: Option<shell::SidebarSlide>,
    text_fixture: bool,
    host_error: Option<SharedString>,
    startup_submit: Option<(String, bool)>,
    startup_composer: bool,
    link: connection::Link,
    link_gen: u64,
    link_attempt: u32,
    link_shown_at: f64,
    _mux: Option<Mux>,
    /// Set when this is a chat in a right-sidebar tab.
    embedding: Option<side_chat::Embedding>,
    /// The drop target under a dragged session: a docked pane, or `None` for
    /// the closed sidebar.
    aside_over: Option<Option<usize>>,
}

fn appearance(value: gpui::WindowAppearance) -> Appearance {
    match value {
        gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark => Appearance::Dark,
        _ => Appearance::Light,
    }
}

/// Oracle blank conversation header above the hero body.
const HERO_HEADER_HEIGHT: f32 = 40.0;
/// Oracle `composerSeat` height for the blank hero.
const HERO_SEAT_HEIGHT: f32 = 240.0;
/// Oracle stack plus body gaps between the headline and the chip row.
const HERO_HEADLINE_TO_CHIPS: f32 = 24.0;
/// Oracle foot that floats the hero a little above the center.
const HERO_SEAT_PADDING_BOTTOM: f32 = 32.0;
/// Oracle body gap between the chip row and the composer card.
const HERO_CHIPS_TO_CARD: f32 = 8.0;
/// Oracle scroll body leaves this gutter beside the composer seat.
const HERO_SCROLL_GUTTER: f32 = 7.0;

thread_local! {
    static SIDEBAR_WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(shell::SIDEBAR_WIDTH) };
}

fn set_sidebar_width(width: f32) {
    SIDEBAR_WIDTH.set(width);
}

thread_local! {
    static RIGHT_WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

fn set_right_width(width: f32) {
    RIGHT_WIDTH.set(width);
}

/// Width of the main column beside the left sidebar.
fn column_width(window: &Window) -> f32 {
    (f32::from(window.viewport_size().width) - SIDEBAR_WIDTH.get() - RIGHT_WIDTH.get()).max(0.0)
}

impl Hero {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(None, None, window, cx)
    }

    /// The main view before the supervised Host is ready: the composer
    /// accepts a draft and holds its submission until the session and
    /// workspace baselines arrive.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new_before_host(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut hero = Self::build(None, None, window, cx);
        hero.startup_composer = true;
        hero.sync_composer(window, cx);
        hero
    }

    fn new_composer(
        column: f32,
        main: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<InputBar> {
        #[cfg(not(target_arch = "wasm32"))]
        crate::mark("input.construct.start");
        let composer = cx.new(|cx| InputBar::new(Self::composer_props(column, cx), window, cx));
        #[cfg(not(target_arch = "wasm32"))]
        {
            crate::mark("input.ready");
            if main && crate::launch_trace::enabled() {
                let editor = composer.read(cx).editor();
                let focus = gpui::Focusable::focus_handle(editor.read(cx), cx);
                window
                    .on_focus_in(&focus, cx, |_, _| crate::launch_trace::composer_focused())
                    .detach();
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = main;
        composer
    }

    fn build(
        embedding: Option<side_chat::Embedding>,
        composer: Option<Entity<InputBar>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let main = embedding.is_none();
        let column = match &embedding {
            Some(embedding) => embedding.width,
            None => column_width(window),
        };
        let composer = composer.unwrap_or_else(|| Self::new_composer(column, main, window, cx));
        #[cfg(not(target_arch = "wasm32"))]
        crate::mark("hero.composer.ready");
        if main {
            plugin_bridge::probe_after_input();
        }
        #[cfg(not(target_arch = "wasm32"))]
        crate::mark("hero.plugin.probed");
        let hero = cx.entity().downgrade();
        #[cfg(all(target_os = "macos", feature = "agentation"))]
        if main {
            ui_feedback::install(hero.clone(), cx);
        }
        composer.read(cx).editor().update(cx, |input, _| {
            input.set_paste_hook(move |window, cx| {
                let files = crate::platform::clipboard_files(cx);
                if files.is_empty() {
                    return false;
                }
                let hero = hero.clone();
                window.defer(cx, move |window, cx| {
                    let _ = hero.update(cx, |hero, cx| hero.add_files(files, window, cx));
                });
                true
            });
        });
        cx.subscribe_in(
            &composer,
            window,
            |this, _, event, window, cx| match event {
                InputBarEvent::DraftChanged(draft) => {
                    this.voice.note_draft_edit();
                    if this.turn.draft != *draft {
                        this.turn.draft.clone_from(draft);
                        if !this.startup_composer_waiting() {
                            this.track_trigger(window, cx);
                        }
                        this.sync_composer(window, cx);
                    }
                }
                InputBarEvent::Submit { draft, mode, .. } => this.submit(
                    draft,
                    *mode == dsh_client_ui_core::composer::InputSubmitMode::Steer,
                    window,
                    cx,
                ),
                InputBarEvent::SteerQueue => this.steer_queue(window, cx),
                InputBarEvent::UploadsHeld(text) => {
                    this.show_composer_toast(text.clone(), window, cx)
                }
                InputBarEvent::Stop => this.cancel_turn(window, cx),
                InputBarEvent::RetryContinuation => this.retry_continuation(window, cx),
                InputBarEvent::ToggleCommandMenu => this.toggle_plus_menu(window, cx),
                InputBarEvent::CommandMenuKey(key) => this.trigger_key(key, window, cx),
                InputBarEvent::AcceptSuggestion(text) => {
                    this.accept_prompt_suggestion(text.to_string(), window, cx)
                }
                InputBarEvent::RequestWorkspace => {
                    this.workspace_open = !this.workspaces.is_empty();
                    this.sync_composer(window, cx);
                    cx.notify();
                }
                _ => {}
            },
        )
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.voice_blurred(window, cx);
            }
        })
        .detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            if !this.embedded() {
                this.sync_viewport(window);
            }
            this.sync_composer(window, cx);
            cx.notify();
        })
        .detach();

        cx.observe_window_appearance(window, |_, window, cx| {
            cx.update_global::<Theme, _>(|theme, _| {
                theme.set_system_appearance(appearance(window.appearance()));
            });
            cx.notify();
        })
        .detach();

        let select = cx.weak_entity();
        let load = cx.weak_entity();
        let introduced = cx.weak_entity();
        let preset = cx.new(|cx| {
            AgentPresetSeatView::new(
                AgentPresetCopy::new(Locale::En),
                SeatActions {
                    // The initial load starts after this entity is installed.
                    load: Rc::new(move |window, cx| {
                        let load = load.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = load.update(cx, |this, cx| this.load_presets(window, cx));
                        });
                    }),
                    select: Rc::new(move |id, window, cx| {
                        let select = select.clone();
                        let id = id.to_owned();
                        window.defer(cx, move |window, cx| {
                            let _ = select.update(cx, |this, cx| {
                                this.presets.current = id.clone();
                                this.publish_presets(window, cx);
                                this.flush_startup_submit(window, cx);
                                // A blank session created early (e.g. by a
                                // permission pick) adopts the newly chosen preset.
                                if let Some(session) = this.turn.session.clone()
                                    && !this.turn.has_rows()
                                {
                                    cx.spawn_in(window, async move |_, _| {
                                        let args = serde_json::json!({ "agent": session, "agentPreset": id });
                                        if let Err(error) = transport::call("agentPresets/select", args).await {
                                            log::warn!("{error}");
                                        }
                                    })
                                    .detach();
                                }
                            });
                        });
                    }),
                    dismiss_refusal: Rc::new(|_, _, _| {}),
                    // The chip played its one-shot introduction; clear the
                    // cue so the next publish does not replay it.
                    introduced: Rc::new(move |window, cx| {
                        let introduced = introduced.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = introduced.update(cx, |this, cx| {
                                if std::mem::take(&mut this.presets.introduce) {
                                    this.publish_presets(window, cx);
                                }
                            });
                        });
                    }),
                },
                window,
                cx,
            )
        });

        #[cfg(not(target_arch = "wasm32"))]
        crate::mark("hero.composer.wired");
        let mux = Self::open_mux(window, cx);
        let (mux, host_error) = match mux {
            Ok(mux) => (Some(mux), None),
            Err(error) => {
                log::warn!("{error}");
                (None, Some(cx.t("settings", "connection.error")))
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        crate::mark("hero.mux.ready");
        cx.defer_in(window, |this, window, cx| {
            this.focus_composer(window, cx);
            this.refresh_sessions(window, cx);
            if this.startup_submit.is_some() {
                this.load_presets(window, cx);
            }
        });
        if main && fixture::requested() {
            cx.defer_in(window, |this, window, cx| this.load_fixture(window, cx));
        }
        let directory = Self::directory_dialog(window, cx);
        let shell_keys = Self::shell_keys(window, cx);
        if main {
            object_menu::install(cx);
        }
        let account = account::Account::new(cx);
        cx.subscribe_in(&account.ui, window, |this, _, command, window, cx| {
            this.account_command(command.clone(), window, cx);
        })
        .detach();
        if main {
            cx.defer_in(window, |this, _, cx| this.refresh_account(cx));
        }
        let workspace_search = cx.new(|cx| {
            let mut input =
                dsh_client_ui_primitives::units::u146c::TextInput::new("", 13.0, window, cx);
            input.placeholder = cx.t(ns::WORKSPACE, "picker.search").to_string();
            input
        });
        cx.observe(&workspace_search, |_, _, cx| cx.notify())
            .detach();
        let shortcuts = Self::new_shortcuts(window, cx);
        let voice = Self::new_voice(window, cx);
        #[cfg(not(target_arch = "wasm32"))]
        crate::mark("hero.controls.ready");
        Self {
            account,
            shortcuts,
            composer,
            voice,
            plugin_activity: Default::default(),
            plugin_activity_shown: false,
            composer_restyle: None,
            reading_positions: Default::default(),
            prompt_suggestions: Default::default(),
            drafts: Default::default(),
            turn: Turn::new(),
            sessions: Sessions::new(window, cx),
            settings: Settings::new(window, cx),
            panels: Panels::default(),
            parked_panels: Default::default(),
            plugin_sidebar_actions: Vec::new(),
            panel_focus: [cx.focus_handle(), cx.focus_handle()],
            floating_focus: cx.focus_handle(),
            preset,
            presets: AgentPresetSeatState::default(),
            preset_loading: false,
            host_home: None,
            workspaces: Vec::new(),
            workspace_baseline_ready: false,
            default_workspace_checked: !main,
            selected_workspace: None,
            workspace_open: false,
            more_open: false,
            presets_section: presets_section::PresetsSection::default(),
            approvals: approval::Approvals::default(),
            questions: cards::Questions::default(),
            dock: dock::Dock::default(),
            feedback: None,
            trigger: trigger::Trigger::new(cx),
            permission: permission::Picker::default(),
            directory,
            adding_workspace: false,
            workspace_search,
            trajectory: None,
            plugin_view: None,
            header_menu: None,
            dismissed_row: None,
            session_apps: Default::default(),
            header_menu_exit: None,
            header_menu_occurrence: 0,
            object_menu: None,
            object_menu_occurrence: 0,
            header_menu_ready_at: 0.0,
            session_panel_pinned: true,
            session_panel_motion: None,
            session_panel_overlay_motion: None,
            jobs: None,
            subagents: Default::default(),
            team_board: Default::default(),
            lightbox: None,
            file_events: composer_files::FileEvents::install(main, window, cx),
            _copy_shortcut: selection::copy_shortcut(cx),
            pages: pages::Pages::default(),
            trash: trash::TrashState::default(),
            toast: None,
            toast_seq: 0,
            fish_hover: false,
            whale: Default::default(),
            stop_press: None,
            _shell_keys: shell_keys,
            model_catalog_pending: false,
            model_catalog: Rc::default(),
            model_menu: Default::default(),
            sidebar_slide: None,
            text_fixture: crate::platform::page_query() == "?gpui-text-test",
            host_error,
            startup_submit: None,
            startup_composer: false,
            link: connection::Link::Connected,
            link_gen: 0,
            link_attempt: 0,
            link_shown_at: 0.0,
            _mux: mux,
            embedding,
            aside_over: None,
        }
    }

    /// Opens the main Host event stream: workspaces, session status and events.
    fn open_mux(window: &mut Window, cx: &mut Context<Self>) -> Result<Mux, String> {
        let item_owner = cx.weak_entity();
        let error_owner = item_owner.clone();
        let item_window = window.to_async(cx);
        let error_window = item_window.clone();
        Mux::open(
            &[
                (EVENTS, json!({})),
                (WORKSPACES, json!({})),
                (SESSION_STATUS, json!({})),
            ],
            move |endpoint, value| {
                let _ = item_window.clone().update(|window, cx| {
                    let _ = item_owner.update(cx, |this, cx| match endpoint {
                        WORKSPACES => this.update_workspaces(value, window, cx),
                        SESSION_STATUS => this.update_reads(value, window, cx),
                        EVENTS => match value.get("type").and_then(Value::as_str) {
                            Some("waterfall" | "cancel") => {
                                this.receive_remote_event(&value, window, cx);
                                this.publish_sessions(window, cx);
                            }
                            Some("ready") => {
                                this.host_home = value
                                    .pointer("/host/home")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned);
                                tool_call::set_home(this.host_home.clone());
                                this.receive_remote_event(&value, window, cx);
                                this.publish_sessions(window, cx);
                                crate::diagnostics::mark_backend_ready();
                                this.mux_ready(window, cx);
                                this.load_settings(window, cx);
                                this.flush_startup_submit(window, cx);
                            }
                            Some("emit") => {
                                this.session_event(&value, window, cx);
                                this.prompt_suggestion_event(&value, window, cx);
                                this.invalidate(&value, window, cx);
                                this.forward_page_event(&value, cx);
                            }
                            _ => {}
                        },
                        _ => {}
                    });
                });
            },
            move |error| {
                log::warn!("{error}");
                let _ = error_window.clone().update(|window, cx| {
                    let _ = error_owner.update(cx, |this, cx| this.mux_lost(window, cx));
                });
            },
        )
    }

    pub(crate) fn composer_props(column: f32, cx: &App) -> InputBarProps {
        InputBarProps {
            facts: InputBarFacts {
                live_input: true,
                live_keyboard: true,
                live_actions: true,
                owner_placeholder: Some(cx.t(ns::CONVERSATION, "placeholder.hero")),
                uploads_held_text: cx.t(ns::CONVERSATION, "file.stillUploading"),
                column_width: column,
                ..InputBarFacts::default()
            },
            variant: InputBarVariant::Hero,
            language: Locale::En.code().into(),
            render_slot: None,
        }
    }

    pub(super) fn load_presets(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.preset_loading {
            return;
        }
        self.preset_loading = true;
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<BrowserAgentPresetRoster>(
                AGENT_PRESETS_LIST_ENDPOINT,
                json!({}),
            )
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.preset_loading = false;
                match result {
                    Ok(roster) if roster.presets.len() <= MAX_AGENT_PRESETS => {
                        this.presets_section.set_rows(
                            roster
                                .presets
                                .iter()
                                .map(|row| dsh_client_ui_agent_preset::units::u154a::model::AgentPresetRow {
                                    id: row.id.clone(),
                                    is_default: row.is_default,
                                    name: row.name.clone(),
                                    description: row.description.clone(),
                                    broken: row.broken.clone(),
                                })
                                .collect(),
                        );
                        this.presets.options = roster
                            .presets
                            .into_iter()
                            .filter(|row| !row.id.is_empty() && row.broken.is_none())
                            .map(|row| {
                                if row.is_default && this.presets.current.is_empty() {
                                    this.presets.current.clone_from(&row.id);
                                }
                                AgentPresetOption {
                                    id: row.id,
                                    name: row.name,
                                    description: row.description,
                                }
                            })
                            .collect();
                        if !this
                            .presets
                            .options
                            .iter()
                            .any(|row| row.id == this.presets.current)
                        {
                            this.presets.current = this
                                .presets
                                .options
                                .first()
                                .map(|row| row.id.clone())
                                .unwrap_or_default();
                        }
                        this.presets.error = None;
                        crate::diagnostics::mark_presets_loaded();
                    }
                    Ok(_) => {
                        log::warn!("preset roster exceeded {MAX_AGENT_PRESETS} entries");
                        this.presets.error = Some(SeatError::Message(
                            AgentPresetCopy::new(Locale::En)
                                .t("standardUnavailable")
                                .to_string(),
                        ));
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        this.presets.error = Some(SeatError::Message(
                            AgentPresetCopy::new(Locale::En)
                                .t("standardUnavailable")
                                .to_string(),
                        ));
                    }
                }
                this.publish_presets(window, cx);
                this.flush_startup_submit(window, cx);
            });
        })
        .detach();
    }

    fn publish_presets(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.preset.update(cx, |preset, cx| {
            preset.update(self.presets.clone(), true, window, cx);
        });
        if let Some(plugins) = self.pages.plugins() {
            plugins.update(cx, |plugins, cx| {
                plugins.set_presets(self.presets.options.clone(), cx);
            });
        }
    }

    fn workspace_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        let localized_default = cx.t(ns::COMMON, "workspace.defaultName");
        let close = cx.weak_entity();
        let needle = self.workspace_search.read(cx).value().to_lowercase();
        let rows: Vec<_> = self
            .workspaces
            .iter()
            .filter(|row| {
                needle.is_empty()
                    || row
                        .display_title(&localized_default)
                        .to_lowercase()
                        .contains(&needle)
            })
            .collect();
        let add_owner = cx.weak_entity();
        div()
            .id("hero-workspaces")
            .absolute()
            .top(px(31.0))
            .left(px(20.0))
            .occlude()
            .w(px(256.0))
            .flex()
            .flex_col()
            .p(px(4.0))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(palette.alias_border_l2)
            .bg(palette.alias_bg_layer_2)
            .text_color(palette.alias_label_primary)
            .shadow_lg()
            .on_mouse_down_out(move |event, _, cx| {
                press::dismissed(WORKSPACE_MENU, event.position);
                let _ = close.update(cx, |this, cx| {
                    this.workspace_open = false;
                    cx.notify();
                });
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(37.0))
                    .px(px(8.0))
                    .text_size(px(13.0))
                    .child(
                        dsh_ui_prelude::icons::icon("search-outline")
                            .size(14.0)
                            .color(palette.alias_label_secondary),
                    )
                    .child(
                        dsh_client_ui_primitives::units::u146c::text_input_mouse_handlers(
                            div(),
                            self.workspace_search.clone(),
                        )
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .child(self.workspace_search.clone()),
                    ),
            )
            .child(
                div()
                    .h(px(1.0))
                    .mx(px(4.0))
                    .my(px(2.0))
                    .bg(palette.alias_border_l2),
            )
            .child(
                div()
                    .id("hero-workspaces-list")
                    .flex()
                    .flex_col()
                    .max_h(px(206.0))
                    .overflow_y_scroll()
                    .children(rows.into_iter().map(|row| {
                        let owner = cx.weak_entity();
                        let id = row.workspace_id.clone();
                        let current = self.selected_workspace.as_ref() == Some(&id);
                        div()
                            .id(SharedString::from(id.clone()))
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(34.0))
                            .px(px(8.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .text_size(px(13.0))
                            .hover(move |style| style.bg(palette.alias_interactive_bg_hover))
                            .on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.select_workspace(Some(id.clone()), window, cx);
                                });
                            })
                            .child(
                                dsh_ui_prelude::icons::icon("folder-close")
                                    .size(14.0)
                                    .color(palette.alias_label_secondary),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(row.display_title(&localized_default)),
                            )
                            .when(current, |item| {
                                item.child(
                                    dsh_ui_prelude::icons::icon("check-outline")
                                        .size(14.0)
                                        .color(palette.alias_label_primary),
                                )
                            })
                    })),
            )
            .child(
                div()
                    .h(px(1.0))
                    .mx(px(4.0))
                    .my(px(2.0))
                    .bg(palette.alias_border_l2),
            )
            .child(
                div()
                    .id("hero-workspaces-add")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(34.0))
                    .px(px(8.0))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .hover(move |style| style.bg(palette.alias_interactive_bg_hover))
                    .on_click(move |_, window, cx| {
                        let _ = add_owner.update(cx, |this, cx| {
                            this.workspace_open = false;
                            this.open_add_workspace(window, cx);
                        });
                    })
                    .child(
                        dsh_ui_prelude::icons::icon("plus-outline")
                            .size(14.0)
                            .color(palette.alias_label_secondary),
                    )
                    .child(cx.t(ns::WORKSPACE, "menu.addWorkspace")),
            )
    }

    fn host_failed(&mut self, error: String, cx: &mut Context<Self>) {
        log::warn!("{error}");
        self.host_error = Some(cx.t("settings", "connection.error"));
        cx.notify();
    }

    fn update_workspaces(&mut self, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let frame = match serde_json::from_value::<WorkspaceFrame>(value) {
            Ok(frame) => frame,
            Err(error) => {
                self.host_failed(format!("{WORKSPACES}: {error}"), cx);
                return;
            }
        };
        match frame {
            WorkspaceFrame::Baseline { value } | WorkspaceFrame::Replace { value } => {
                self.sessions.archived = value.archived_session_ids.into_iter().collect();
                self.sessions.pinned = value.pinned_session_ids.into_iter().collect();
                self.workspaces = value.items.into_iter().take(MAX_WORKSPACES).collect();
                self.workspace_baseline_ready = true;
                crate::diagnostics::mark_workspaces_loaded();
                self.prepare_directory_apps(cx);
            }
            WorkspaceFrame::Upsert { workspace } => {
                if let Some(previous) = self
                    .workspaces
                    .iter_mut()
                    .find(|row| row.workspace_id == workspace.workspace_id)
                {
                    *previous = workspace;
                } else if self.workspaces.len() < MAX_WORKSPACES {
                    self.workspaces.insert(0, workspace);
                }
            }
            WorkspaceFrame::Remove { workspace_id } => {
                self.workspaces
                    .retain(|row| row.workspace_id != workspace_id);
            }
            WorkspaceFrame::Order { workspace_ids } => {
                self.workspaces
                    .sort_by_key(|row| workspace_ids.iter().position(|id| *id == row.workspace_id));
            }
            WorkspaceFrame::Archived {
                archived_session_ids,
            } => self.sessions.archived = archived_session_ids.into_iter().collect(),
            WorkspaceFrame::Pinned { pinned_session_ids } => {
                self.sessions.pinned = pinned_session_ids.into_iter().collect();
            }
            WorkspaceFrame::Other => return,
        }
        if !self
            .workspaces
            .iter()
            .any(|row| Some(&row.workspace_id) == self.selected_workspace.as_ref())
        {
            self.select_workspace(
                self.workspaces.first().map(|row| row.workspace_id.clone()),
                window,
                cx,
            );
        } else {
            self.publish_sessions(window, cx);
        }
        self.maybe_initialize_default_workspace(window, cx);
        self.reconcile_startup_composer(window, cx);
        cx.notify();
    }
}

impl Hero {
    fn maybe_initialize_default_workspace(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.default_workspace_checked
            || !self.workspace_baseline_ready
            || !self.sessions.baseline_ready
        {
            return;
        }
        self.default_workspace_checked = true;
        if !self.workspaces.is_empty()
            || !self.sessions.items.is_empty()
            || self.turn.session.is_some()
        {
            return;
        }
        cx.spawn_in(window, async move |_, _| {
            if let Err(error) = transport::call("workspace/initializeDefault", json!({})).await {
                log::warn!("workspace/initializeDefault: {error}");
            }
        })
        .detach();
    }

    fn select_workspace(
        &mut self,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace_open = false;
        self.selected_workspace = id;
        self.publish_sessions(window, cx);
        self.sync_composer(window, cx);
        self.flush_startup_submit(window, cx);
    }
}

impl Render for Hero {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.text_fixture {
            return crate::text_fixture::screen(crate::diagnostics::TEXT_PAGE.get())
                .into_any_element();
        }
        dsh_ui_prelude::components::set_hairline_scale(window.scale_factor());
        #[cfg(not(target_arch = "wasm32"))]
        plugin_bridge::observe_first_frame(window);
        // The genuine Web client paints and takes input for the whole window;
        // the native shell keeps its state but draws nothing beneath it.
        if plugin_bridge::full_client_active() {
            plugin_bridge::sync_fullscreen(window.is_fullscreen());
            // The top strip outside the client's controls falls through the
            // web view's hit test; it moves and zooms the window as a title bar.
            return div()
                .size_full()
                .relative()
                .when(!window.is_fullscreen(), |root| root.child(shell::window_drag_band(shell::FRAME_TOP_CLEARANCE)))
                .child(div().absolute().inset_0().child(plugin_bridge::shared_overlay()))
                .into_any_element();
        }
        self.probe_mentions(window, cx);
        self.sync_composer_plugins(window, cx);
        if self.embedded() {
            return self.side_chat_body(window, cx);
        }
        composer_files::begin_native_drag_frame();
        self.reset_file_target();
        self.sweep_image_files(cx);
        self.store_panels(cx);
        self.open_pending_plan_review(window, cx);
        self.focus_pending_answer(window, cx);
        self.flush_plugin_sidebar_actions(window, cx);
        let floating_left = !self.drawer() && shell::pill_frame(window).is_some();
        let sidebar_inset = if floating_left { self.sidebar_width() } else { 0.0 };
        let left = self.left_sidebar(window, cx);
        let right = self.right_sidebar(window, cx);
        let body = if let Some(page) = self.panel_body(cx) {
            self.whale.leave_page();
            page
        } else if self.turn.has_rows() {
            self.whale.leave_page();
            self.conversation(window, cx).into_any_element()
        } else {
            self.home(window, cx).into_any_element()
        };
        // A full-width dock leaves the main column no width; clip it so its
        // centred content does not paint beside the dock.
        let main = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .ml(px(sidebar_inset))
            .when(!uses_shell_background(cx), |main| {
                main.bg(cx.theme().palette.alias_bg_base)
            })
            .when(self.dock_covers_main(), |main| main.overflow_hidden())
            .child(body);
        // A narrow window's sidebar covers the main column instead of sharing
        // the row with it. On the macOS frame the docked pill floats over the
        // full-width main column so its backdrop filter has content to sample.
        let (column, floating, drawer) = if self.drawer() {
            (None, None, Some(left))
        } else if floating_left {
            (None, Some(left), None)
        } else {
            (Some(left), None, None)
        };
        // The original's full-width bottom row below all three columns: its
        // content height comes out of theirs, and a plugin that renders
        // nothing reserves a 1px row.
        let bottom = plugin_bridge::has_slot("shell.bottom")
            .then(|| plugin_bridge::measure("shell-bottom").map_or(1.0, |(_, height)| height.max(1.0)));
        #[cfg(target_os = "macos")]
        let wallpaper = crate::platform::plugin_theme_native::wallpaper(cx);
        #[cfg(not(target_os = "macos"))]
        let wallpaper = None::<gpui::AnyElement>;
        {
            let hero = cx.weak_entity();
            div()
            .relative()
            .flex()
            .size_full()
            .when_some(cx.theme().background_override(), |root, color| root.bg(color))
            .children(wallpaper)
            .drag_over::<gpui::ExternalPaths>(|style, _, window, _cx| {
                composer_files::note_native_drag(window);
                style
            })
            .on_drop::<gpui::ExternalPaths>(move |paths, window, cx| {
                let paths = paths.paths().to_vec();
                let _ = hero.update(cx, |hero, cx| {
                    hero.drop_external_paths(paths, window, cx);
                });
            })
            .capture_any_mouse_down(|_, window, cx| {
                if InputModality::set(cx, InputModality::Pointer) {
                    window.refresh();
                }
            })
            .capture_key_down(|event, window, cx| {
                // Typing does not move the focus, so it shows no ring.
                let moves = matches!(
                    event.keystroke.key.as_str(),
                    "tab" | "up" | "down" | "left" | "right" | "home" | "end"
                );
                if moves && InputModality::set(cx, InputModality::Keyboard) {
                    window.refresh();
                }
            })
            .children(column)
            .child(main)
            .children(floating)
            .children(right)
            .children(drawer)
            .when_some(bottom, |root, height| {
                root.pb(px(height)).child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(height))
                        .child(plugin_bridge::surface(
                            "shell-bottom".to_owned(),
                            serde_json::json!({ "kind": "slot", "slot": "shell.bottom" }).to_string(),
                        )),
                )
            })
            .children(self.closed_aside_target(window, cx))
            .children(self.voice_setup_over_page())
            .children(self.rename_dialog(cx))
            .children(self.view_menu(cx))
            .children(self.floating_panel(window, cx))
            .children(self.add_workspace_dialog(cx))
            .children(self.header_popover(window, cx))
            .children(self.feedback_dialog(window, cx))
            .children(self.toast_overlay(window, cx))
            .children(self.presented_menu(cx))
            .children(self.object_menu(cx))
            .child(self.account.overlay.clone())
            .when(self.settings.open, |shell| {
                plugin_bridge::set_modal(true);
                shell.child(
                    gpui::deferred(motion::modal_enter(
                        "settings-motion",
                        div()
                            .absolute()
                            .inset_0()
                            .child(self.settings_modal(window, cx)),
                    ))
                    .with_priority(2),
                )
            })
            .when_some(self.team_confirmation(cx), |root, confirmation| {
                root.child(
                    gpui::deferred(div().absolute().inset_0().pt(px(shell::overlay_top_inset(window))).child(confirmation)).with_priority(3),
                )
            })
            .when_some(self.permission_confirmation(cx), |root, confirmation| {
                root.child(
                    gpui::deferred(div().absolute().inset_0().pt(px(shell::overlay_top_inset(window))).child(confirmation)).with_priority(3),
                )
            })
            .when_some(
                self.settings_full_access_confirmation(cx),
                |root, confirmation| {
                    root.child(
                        gpui::deferred(
                            div()
                                .absolute()
                                .inset_0()
                                .pt(px(shell::overlay_top_inset(window)))
                                .child(confirmation),
                        )
                        .with_priority(3),
                    )
                },
            )
            .child(
                gpui::deferred(
                    div()
                        .absolute()
                        .inset_0()
                        .pt(px(shell::overlay_top_inset(window)))
                        .child(self.shortcuts.view.clone()),
                )
                .with_priority(3),
            )
            .children(
                self.lightbox(window, cx)
                    .map(|lightbox| gpui::deferred(lightbox).with_priority(3)),
            )
            .children(
                self.drop_overlay(cx)
                    .map(|overlay| gpui::deferred(overlay).with_priority(4)),
            )
            .child({
                let reduced = motion::reduced();
                dsh_ui_prelude::hover_fade::set_reduced_motion(reduced);
                dsh_ui_prelude::hint::overlay(reduced)
            })
            .child(browser::sweep())
            .child(div().absolute().inset_0().child(plugin_bridge::shared_overlay()))
            // Child views render during layout, after this root; a prepaint
            // canvas reads their pending fades once every view has drawn.
            .child(
                gpui::canvas(|_, window, _| dsh_ui_prelude::hover_fade::pump(window), |_, _, _, _| {})
                    .absolute()
                    .size_0(),
            )
            // The original mounts input overlays with the conversation, so a
            // panel page (Plugins, Automation, a plugin panel) hides them.
            .when(self.pages.active.is_none() && plugin_bridge::has_slot("conversation.input.overlay"), |root| {
                root.child(plugin_bridge::overlay("overlay-input", "conversation.input.overlay"))
            })
            .when(plugin_bridge::has_slot("shell.overlay"), |root| {
                root.child(plugin_bridge::overlay("overlay-shell", "shell.overlay"))
            })
            .child(plugin_bridge::sweep())
            .into_any_element()
        }
    }
}

impl Hero {
    fn home(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let typography = theme.typography.clone();
        let column = self.column_width(window);
        let workspace = self
            .workspaces
            .iter()
            .find(|row| Some(&row.workspace_id) == self.selected_workspace.as_ref());
        let localized_default = cx.t(ns::COMMON, "workspace.defaultName");
        let label = workspace.map(|row| row.display_title(&localized_default));
        let toggle = cx.weak_entity();
        let search_focus = self.workspace_search.read(cx).focus.clone();
        let dispatch = Rc::new(move |_, window: &mut Window, cx: &mut App| {
            if press::closed_at(WORKSPACE_MENU, window.mouse_position()) {
                return;
            }
            let _ = toggle.update(cx, |this, cx| {
                if this.workspaces.is_empty() {
                    this.workspace_open = false;
                    this.open_add_workspace(window, cx);
                    return;
                }
                this.workspace_open = !this.workspace_open;
                this.workspace_search
                    .update(cx, |search, cx| search.set_value("", cx));
                cx.notify();
            });
            window.focus(&search_focus);
        }) as dsh_client_ui_conversation::units::u117c::hero::HeroDispatch;
        let workspace_chip = render_workspace_chip(
            label.as_deref(),
            self.workspace_open,
            Locale::En.code(),
            &dispatch,
            cx,
        );

        let seat_width = (cm::card_max_width(column) + 2.0 * cm::SIDE_CLEARANCE)
            .min((column - HERO_SCROLL_GUTTER).max(0.0));
        let toggle_right = cx.weak_entity();
        let right_open = self.panels.is_open();
        self.whale.begin_page();
        div()
            .id("home")
            .on_click(cx.listener(|hero, event, _, cx| hero.home_clicked(event, cx)))
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .min_w_0()
            .when(!uses_shell_background(cx), |home| home.bg(p.alias_bg_base))
            .font_family(typography.text_family.clone())
            .pt(px(HERO_HEADER_HEIGHT))
            .child(self.whale.layer())
            .when(!right_open, |root| {
                // Oracle home header: the right-sidebar expand control sits at
                // the header's right inset.
                let hover = p.alias_interactive_bg_hover;
                root.child(
                    div().absolute().top(px(10.0)).right(px(12.0)).child(self.whale.control()).child(
                        div()
                            .id("toggle-right-sidebar")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .on_click(move |_, window, cx| {
                                let _ = toggle_right
                                    .update(cx, |hero, cx| hero.toggle_right(window, cx));
                            })
                            .child(
                                dsh_ui_prelude::icons::icon("panel-right-outline")
                                    .size(15.0)
                                    .color(p.alias_label_secondary),
                            ),
                    ),
                )
            })
            .pr(px(HERO_SCROLL_GUTTER))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .min_h(px(HERO_SEAT_HEIGHT))
                    .pb(px(HERO_SEAT_PADDING_BOTTOM))
                    // Definite widths: the headline and the toolbar wrap, and an
                    // unknown width would reserve a second line for each.
                    .w(px(seat_width))
                    .flex_none()
                    .child(
                        div()
                            .w(px(seat_width))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_center()
                            .gap(px(conv::HERO_HEADLINE_GAP))
                            .text_size(px(conv::HERO_HEADLINE_SIZE))
                            .line_height(px(conv::HERO_HEADLINE_LINE_HEIGHT))
                            .font_weight(FontWeight(conv::HERO_HEADLINE_WEIGHT))
                            .text_color(p.alias_label_primary)
                            .child(self.hero_fish(34.0, cx))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(conv::HERO_TITLE_GAP))
                                    .child(cx.t(ns::CONVERSATION, "hero.headline"))
                                    .child(
                                        div()
                                            .map(|mut badge| {
                                                badge.style().align_self =
                                                    Some(gpui::AlignItems::FlexStart);
                                                badge
                                            })
                                            .mt(px(2.0))
                                            .pt(px(1.0))
                                            .px(px(7.0))
                                            .border(dsh_ui_prelude::components::hairline())
                                            .border_color(p.alias_interactive_bg_hover)
                                            .rounded(px(radius::PILL))
                                            .bg(p.alias_state_business_tertiary)
                                            .text_color(p.alias_label_primary_bluish)
                                            .font_family(typography.code_family)
                                            .text_size(px(12.0))
                                            .line_height(px(18.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .whitespace_nowrap()
                                            .child(cx.t(ns::CONVERSATION, "hero.preview")),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .w_full()
                            .mt(px(HERO_HEADLINE_TO_CHIPS))
                            .mb(px(HERO_CHIPS_TO_CARD))
                            .pl(px(20.0))
                            .pr(px(16.0))
                            .child(
                                div()
                                    .relative()
                                    .min_w_0()
                                    .child(self.whale.control())
                                    .child(workspace_chip),
                            )
                            .child(
                                div()
                                    .relative()
                                    .flex_none()
                                    .child(self.whale.control())
                                    .child(self.preset.clone()),
                            )
                            .when(self.workspace_open, |row| {
                                row.child(gpui::deferred(self.workspace_menu(cx)).with_priority(1))
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .child(self.whale.control())
                            .children(self.composer_dock(window, cx))
                            .child(self.file_target()),
                    )
                    .when_some(self.host_error.clone(), |root, error| {
                        root.child(div().text_color(p.alias_state_error_primary).child(error))
                    }),
            )
            .into_any_element()
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn start_web() {
    crate::diagnostics::init_logging();
    gpui::web::set_launch_options(gpui::web::WebLaunchOptions {
        canvas_id: Some(CANVAS_ID.into()),
        default_font_family: Some(crate::fonts::TEXT_FAMILY.into()),
    });
    Application::new()
        .with_assets(DshAssets::new())
        .run(|cx: &mut App| boot(cx, WindowOptions::default()));
}

/// Native entry: the same `Hero` as the browser, talking to an owned Host.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native(
    base_url: String,
    cookie: String,
    runtime: tokio::runtime::Handle,
    on_quit: impl FnOnce() + 'static,
) {
    Application::new()
        .with_assets(DshAssets::new())
        .run(move |cx: &mut App| {
            crate::diagnostics::init_logging();
            crate::platform::install(cx);
            crate::transport::connect(
                crate::transport::Connection { base_url, cookie, runtime },
                cx.foreground_executor().clone(),
            );
            let on_quit = std::cell::RefCell::new(Some(on_quit));
            cx.on_app_quit(move |_| {
                if let Some(on_quit) = on_quit.borrow_mut().take() {
                    on_quit();
                }
                async {}
            })
            .detach();
            let options = main_window_options(cx);
            boot(cx, options);
            cx.activate(true);
        });
}

fn uses_shell_background(cx: &App) -> bool {
    #[cfg(target_os = "macos")]
    if crate::platform::plugin_theme_native::has_wallpaper(cx) {
        return true;
    }
    cx.theme().background_override().is_some()
}

pub(crate) fn init_ui(cx: &mut App) {
    gpui::set_dump_shaped_lines(crate::platform::dump_shaped_lines());
    crate::fonts::register(cx);
    dsh_ui_prelude::init(cx, appearance(cx.window_appearance()), Locale::En);
    cx.update_global::<Theme, _>(|theme, _| {
        theme.typography.text_family = crate::fonts::TEXT_FAMILY.into();
        theme.typography.code_family = crate::fonts::CODE_FAMILY.into();
    });
}

fn open_main_window(cx: &mut App, options: WindowOptions) {
    cx.open_window(options, |window, cx| {
        crate::diagnostics::install_global_hook(window.to_async(cx));
        pages::install_pages_hook();
        cx.new(|cx| Hero::new(window, cx))
    })
    .expect("opening the window failed");
}

fn boot(cx: &mut App, options: WindowOptions) {
    init_ui(cx);
    open_main_window(cx, options);
}

pub(crate) fn main_window_options(cx: &mut App) -> WindowOptions {
    let bounds = gpui::Bounds::centered(None, gpui::size(gpui::px(1440.0), gpui::px(900.0)), cx);
    let mut options = WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
        window_min_size: Some(gpui::size(gpui::px(440.0), gpui::px(420.0))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("DSH".into()),
            appears_transparent: true,
            traffic_light_position: Some(gpui::point(gpui::px(16.0), gpui::px(18.0))),
        }),
        ..WindowOptions::default()
    };
    #[cfg(target_os = "macos")]
    if !crate::platform::reduced_motion() {
        options.window_background = gpui::WindowBackgroundAppearance::Blurred;
    }
    options
}
