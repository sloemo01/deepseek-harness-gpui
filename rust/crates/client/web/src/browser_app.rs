//! Rust/WASM first-run browser application shell.
//!
//! The DOM structure, class geometry, artwork, copy, and stylesheet inputs in
//! this module are mechanically derived from the TypeScript oracle files named
//! by VIS-WEB-001 (`AppFrame`, `SidebarRoot`, `ConversationRoot`, `HeroShell`,
//! and `InputBar`). Rendered classes keep the oracle CSS-module key text with a
//! module prefix because CSS Modules hashing is a bundler artifact rather than
//! product behavior.

#![cfg(target_arch = "wasm32")]

use crate::browser_settings::{
    welcome_acknowledge_args, welcome_acknowledgement_persisted, welcome_projection,
};
use dsh_client_ui_agent_preset::browser::AgentPresetSettingsCards;
use dsh_client_ui_agent_preset::browser_model::{
    BrowserAgentPresetDocument, BrowserAgentPresetRow,
};
use dsh_client_ui_core::chat::browser_transcript::{
    BrowserAssistantRow, BrowserChatRow, BrowserSurfaceRow, BrowserToolPhase, BrowserToolRow,
    BrowserTranscriptBudget, BrowserTranscriptProjection, BrowserTurnEndKind, BrowserTurnRow,
    BrowserTurnUsage, browser_running_status_label, browser_turn_status_content,
    project_browser_transcript,
};
use dsh_client_ui_core::chat::format::{
    format_cache_hit_percent, format_exact_tokens, format_tokens,
};
use dsh_client_ui_core::chat::locale::{t as chat_t, t_with as chat_t_with};
use dsh_client_ui_core::chat::model::{
    ProcessActivity, ProcessActivityCount, ProcessActivitySummary,
};
use dsh_client_ui_core::chat::process::{
    activity as process_activity_kind, process_title as process_group_title,
};
use dsh_client_ui_core::chat::settings::{
    ChatSettings, StepGrouping, TranscriptViewMode, presentation_policy_for,
};
use dsh_client_ui_core::composer::input_machine::{
    ComposerSubmitGesture, InputSubmitMode, resolve_submit_mode,
};
use dsh_client_ui_core::conversation::{
    SessionFollowFrame, SessionWireEvent, TranscriptProjection, TranscriptRow,
    TranscriptRowContent, TranscriptRowKind,
};
use dsh_client_ui_core::interaction::{
    ASK_CANCELLED_MESSAGE, ASK_TIMED_OUT_MESSAGE, ApprovalDecision, MAX_PENDING_INTERACTIONS,
    PlanReview, QuestionCountdownAction, QuestionDraftAnswer, QuestionItem,
    UserQuestionProjectionView, UserQuestionState, choose_option, edit_custom,
    fold_user_question_events_with_baseline, initial_question_drafts, localized_text,
    markdown_plain_text, parse_approval_request, parse_question_items, parse_remote_event_downlink,
    parse_user_questions_view, plan_review_of, question_answer_value, question_attach_deadline,
    question_countdown_action, question_custom_enter_continues, question_engage_countdown,
    question_hold_focus_countdown, question_release_focus_countdown, question_reply_pairs,
    question_reply_values, remote_event_rejection_args, remote_event_result_args, skip_draft,
};
use dsh_client_ui_core::layout::{RightbarPresentation, ShellLayout, ShellPlatform};
use dsh_client_ui_core::locale::{BrowserChromeCopy, Locale, MessageCatalog};
use dsh_client_ui_core::shortcuts::binding::{
    ShortcutBinding, ShortcutCommandId, ShortcutModifier, ShortcutPlatform, ShortcutRuntime,
    normalize_binding, present_binding, shortcut_profile,
};
use dsh_client_ui_core::shortcuts::configuration::{
    ShortcutDefinition, ShortcutDocument, ShortcutEdit, effective_shortcuts,
};
use dsh_client_ui_core::theme::ThemePreference;
use dsh_client_ui_core::theme::settings::{
    FontRole, ThemeSettings, is_font_size, normalize_font_family,
};
use dsh_client_ui_leptos::markdown::Markdown;
use dsh_client_ui_leptos::platform::CompositionGuard;
use dsh_client_ui_leptos::shell::AppFrame as OracleAppFrame;
use futures::channel::mpsc;
use gloo_net::http::Request;
use leptos::portal::Portal;
use leptos::prelude::*;
use serde_json::{Value, json};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    rc::Rc,
};
use uuid::Uuid;
use wasm_bindgen::{JsCast, closure::Closure, prelude::wasm_bindgen};

use crate::webclient::settings::{
    BrowserSettingsSnapshot, ModelCatalogModel, SettingsPathOp, SettingsSectionId,
    credential_refs_for_snapshot,
};
use crate::webclient::settings_leptos::BrowserWebSettingsController;
use crate::webclient::transport::websocket::BrowserWebSocketMux;

const FISH_PATH: &str = "M22.9168 1.43018C22.6713 1.31018 22.5658 1.53918 22.4223 1.65519C22.3733 1.69269 22.3318 1.74169 22.2903 1.78669C21.9317 2.1697 21.5127 2.42121 20.9657 2.39121C20.1657 2.34621 19.4827 2.59771 18.8787 3.20973C18.7502 2.45521 18.3236 2.0047 17.6746 1.71569C17.3351 1.56568 16.9916 1.41518 16.7536 1.08867C16.5876 0.856163 16.5421 0.597155 16.4591 0.341647C16.4061 0.187643 16.3536 0.0301382 16.1761 0.00363739C15.9836 -0.0263635 15.9081 0.135141 15.8326 0.270145C15.5306 0.822162 15.4136 1.43018 15.4251 2.0462C15.4516 3.43174 16.0366 4.53527 17.1991 5.3203C17.3311 5.4103 17.3651 5.5003 17.3236 5.63181C17.2441 5.90231 17.1501 6.16482 17.0671 6.43533C17.0141 6.60784 16.9351 6.64584 16.7501 6.57033C16.1121 6.30383 15.5611 5.90931 15.074 5.4328C14.2475 4.63328 13.5 3.75075 12.568 3.05973C12.349 2.89822 12.13 2.74822 11.9034 2.60522C10.9524 1.68169 12.028 0.923165 12.277 0.833162C12.5375 0.739159 12.3675 0.41615 11.5259 0.42015C10.6844 0.42365 9.91439 0.705658 8.93286 1.08117C8.78935 1.13767 8.63835 1.17867 8.48384 1.21267C7.59332 1.04367 6.66829 1.00617 5.70226 1.11517C3.88321 1.31768 2.43016 2.1777 1.36213 3.64575C0.0790928 5.4103 -0.222916 7.41536 0.146595 9.50642C0.535106 11.7105 1.66014 13.535 3.38869 14.9616C5.18125 16.4406 7.24581 17.1657 9.60138 17.0266C11.0319 16.9441 12.6245 16.7526 14.421 15.2321C14.874 15.4576 15.3496 15.5476 16.1381 15.6151C16.7456 15.6716 17.3306 15.5851 17.7836 15.4911C18.4931 15.3411 18.4441 14.6841 18.1876 14.5636C16.1081 13.595 16.5646 13.9891 16.1496 13.67C17.2061 12.42 18.8202 10.1979 19.3182 7.17235C19.3672 6.83834 19.4297 6.36783 19.4222 6.09732C19.4182 5.93231 19.4562 5.86831 19.6447 5.84931C20.1657 5.78931 20.6712 5.64681 21.1357 5.3913C22.4833 4.65528 23.0268 3.44624 23.1548 1.9972C23.1738 1.77569 23.1508 1.54668 22.9168 1.43018ZM11.1749 14.4736C9.15936 12.889 8.18184 12.3675 7.77832 12.39C7.40081 12.4125 7.46881 12.8445 7.55182 13.126C7.63882 13.404 7.75182 13.5955 7.91033 13.8396C8.01983 14.0011 8.09533 14.2411 7.80083 14.4216C7.15181 14.8231 6.02327 14.2866 5.97027 14.2601C4.65673 13.4865 3.5587 12.4655 2.78467 11.069C2.03715 9.72493 1.60314 8.28289 1.53164 6.74384C1.51264 6.37233 1.62214 6.24082 1.99215 6.17332C2.47916 6.08332 2.98118 6.06432 3.46769 6.13582C5.52476 6.43633 7.27581 7.35586 8.74385 8.8129C9.58188 9.64243 10.2159 10.634 10.8689 11.6025C11.5634 12.631 12.3105 13.611 13.262 14.4146C13.598 14.6961 13.866 14.9101 14.1225 15.0681C13.349 15.1546 12.058 15.1731 11.1749 14.4746L11.1749 14.4736ZM12.141 8.25988C12.141 8.09488 12.273 7.96338 12.439 7.96338C12.4765 7.96338 12.5105 7.97088 12.541 7.98188C12.5825 7.99688 12.6205 8.01938 12.6505 8.05338C12.7035 8.10588 12.7335 8.18088 12.7335 8.25988C12.7335 8.42489 12.6015 8.55639 12.4355 8.55639C12.2695 8.55639 12.141 8.42489 12.141 8.25988ZM15.1415 9.79893C14.949 9.87793 14.7565 9.94544 14.5715 9.95294C14.2845 9.96794 13.9715 9.85143 13.8015 9.70893C13.5375 9.48742 13.3485 9.36342 13.2695 8.97691C13.2355 8.8119 13.2545 8.55639 13.2845 8.40989C13.3525 8.09438 13.277 7.89187 13.0545 7.70787C12.8735 7.55786 12.643 7.51636 12.39 7.51636C12.2955 7.51636 12.209 7.47486 12.1445 7.44136C12.039 7.38886 11.9519 7.25735 12.035 7.09585C12.0615 7.04335 12.19 6.91584 12.22 6.89334C12.5635 6.69784 12.9595 6.76184 13.326 6.90834C13.6655 7.04735 13.9225 7.30236 14.292 7.66287C14.6695 8.09838 14.7375 8.21838 14.9525 8.54539C15.1225 8.8009 15.277 9.06341 15.3831 9.36392C15.4471 9.55142 15.3641 9.70493 15.1415 9.79893Z";

fn panel_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M13.5 1.5H2.5C1.94772 1.5 1.5 1.94772 1.5 2.5V13.5C1.5 14.0523 1.94772 14.5 2.5 14.5H13.5C14.0523 14.5 14.5 14.0523 14.5 13.5V2.5C14.5 1.94772 14.0523 1.5 13.5 1.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5.5 1.5V14.5" stroke="currentColor"></path></svg> }
}
fn plus_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8 2V14" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2 8H14" stroke="currentColor"></path></svg> }
}
fn new_chat_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M2.37091 11.2501C1.58745 9.89288 1.32067 8.29835 1.61969 6.76006C1.91872 5.22177 2.76342 3.8433 3.99826 2.87846C5.2331 1.91362 6.77494 1.42737 8.33988 1.50925C9.90482 1.59113 11.3875 2.23562 12.5149 3.32406C13.6425 4.41269 14.3387 5.87206 14.4754 7.4334C14.612 8.99474 14.18 10.5529 13.2587 11.8209C12.3375 13.0888 10.9891 13.9813 9.46194 14.3337C8.18691 14.628 6.85895 14.5294 5.64989 14.0605C5.1712 13.8748 4.76962 13.4932 4.26534 13.3967C3.67413 13.2835 2.95257 13.5598 2.03794 14.3337" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 5V11" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5 8H11" stroke="currentColor"></path></svg> }
}
fn reference_session_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M5 6.75H11" stroke="currentColor"/><path vector-effect="non-scaling-stroke" d="M5 9H8" stroke="currentColor"/><path vector-effect="non-scaling-stroke" d="M2.37067 11.2497C1.5872 9.89252 1.32042 8.29798 1.61945 6.7597C1.91847 5.22141 2.76317 3.84293 3.99801 2.87809C5.23285 1.91325 6.7747 1.427 8.33964 1.50888C9.90458 1.59076 11.3873 2.23526 12.5147 3.32369C13.6422 4.41232 14.3384 5.8717 14.4751 7.43304C14.6118 8.99438 14.1797 10.5525 13.2585 11.8205C12.3372 13.0885 10.9889 13.9809 9.4617 14.3334C8.18666 14.6277 6.8587 14.529 5.64964 14.0601C5.17095 13.8745 4.76937 13.4929 4.26509 13.3963C3.67389 13.2832 2.95232 13.5595 2.0377 14.3334" stroke="currentColor"/></svg> }
}

fn search_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6.58727 11.8586C9.55061 11.8586 11.9529 9.45637 11.9529 6.49304C11.9529 3.5297 9.55061 1.12744 6.58727 1.12744C3.62394 1.12744 1.22168 3.5297 1.22168 6.49304C1.22168 9.45637 3.62394 11.8586 6.58727 11.8586Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.2991 10.3933L14.7783 14.8725" stroke="currentColor"></path></svg> }
}
fn project_add_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path d="M5.54492 2.06738C5.91034 2.06754 6.26318 2.20149 6.53711 2.44336L7.94043 3.68164V4.7998C7.71462 4.74105 7.50367 4.63139 7.32617 4.47461L5.87598 3.19238C5.78477 3.11185 5.66658 3.06754 5.54492 3.06738H2.94922C2.67322 3.06738 2.44946 3.29145 2.44922 3.56738V12.4326C2.44927 12.7087 2.67311 12.9326 2.94922 12.9326H12.9326C13.2086 12.9325 13.4326 12.7086 13.4326 12.4326V8.53613H14.4326V12.4326C14.4326 13.2609 13.7609 13.9325 12.9326 13.9326H2.94922C2.12083 13.9326 1.44927 13.261 1.44922 12.4326V3.56738C1.44946 2.73916 2.12094 2.06738 2.94922 2.06738H5.54492Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M9.75977 4.50208H14.5509" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.1492 6.89758L12.1492 2.10642" stroke="currentColor"></path></svg> }
}
fn sliders_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M1.5 5H8.5M11.5 5H14.5M1.5 11H4.5M7.5 11H14.5" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="10" cy="5" r="1.5" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="6" cy="11" r="1.5" stroke="currentColor"></circle></svg> }
}
fn plugin_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="-.5 -.5 17 17" fill="none" stroke-width="1" aria-hidden="true"><path d="M3.16143 6.59068L1.75205 8.00006L3.10619 9.35419L2.39908 10.0613L0.832948 8.49517C0.559581 8.2218 0.559582 7.77831 0.832948 7.50494L2.45432 5.88357L3.16143 6.59068ZM8.49511 15.1671C8.22176 15.4405 7.77826 15.4404 7.50489 15.1671L5.93461 13.5968L6.64172 12.8897L8 14.248L9.40938 12.8386L10.1165 13.5457L8.49511 15.1671ZM15.1671 7.50494C15.4403 7.7782 15.4401 8.22179 15.1671 8.49517L13.652 10.0102L12.9449 9.30309L14.248 8.00006L12.8897 6.64178L13.5968 5.93467L15.1671 7.50494ZM9.35414 3.10624L8 1.7521L6.69696 3.05514L5.98986 2.34803L7.50489 0.833003C7.77828 0.559981 8.22186 0.559752 8.49511 0.833003L10.0612 2.39913L9.35414 3.10624Z" fill="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="8" cy="8" r="1.76221" stroke="currentColor"></circle></svg> }
}
fn plugin_builtin_artwork(id: &str, size: u32) -> AnyView {
    match id {
        "shell" => view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><path d="M10 11L16.606 17.606C16.6841 17.6841 16.6841 17.8107 16.606 17.8888L10 24.4948" stroke="#679EFE" stroke-width="3.5"/><path d="M20.1211 24.4946H26.8685" stroke="#679EFE" stroke-width="3.5"/></svg> }.into_any(),
        "agent-loop" => view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><path d="M18.0486 28.4901C12.0858 28.4901 7.25195 23.6562 7.25195 17.6934C13.2148 17.6934 18.0486 22.5272 18.0486 28.4901Z" fill="#A797FC"/><path d="M18.0486 6.89667C12.0858 6.89667 7.25195 11.7305 7.25195 17.6934C13.2148 17.6934 18.0486 12.8595 18.0486 6.89667Z" fill="#C08BED"/><path d="M18.0485 28.4901C24.0114 28.4901 28.8452 23.6562 28.8452 17.6934C22.8824 17.6934 18.0485 22.5272 18.0485 28.4901Z" fill="#4561EE"/><path d="M18.0485 6.89667C24.0114 6.89667 28.8452 11.7305 28.8452 17.6934C22.8824 17.6934 18.0485 12.8595 18.0485 6.89667Z" fill="#658EFF"/></svg> }.into_any(),
        "subagent" => view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><rect x="14.9893" y="15.1877" width="12.2365" height="12.2365" rx="2" fill="#24BBA1" fill-opacity=".8"/><rect x="8.87109" y="9.0697" width="12.2365" height="12.2365" rx="2" fill="#4D83F0" fill-opacity=".8"/></svg> }.into_any(),
        "web-search" => view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><path d="M26.5362 26.9865L22.3813 22.8317" stroke="#658EFF" stroke-width="3"/><circle cx="15.7661" cy="16.2159" r="6.2055" stroke="#41E1AC" stroke-width="4"/></svg> }.into_any(),
        _ => plugin_icon(size).into_any(),
    }
}

/// Exact oracle `personalization-outline` medium artwork used for the Settings Plugins nav row.
fn personalization_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path d="M3.25 7.16357C3.20417 7.32247 3.17778 7.48993 3.17773 7.66357C3.17773 7.83698 3.20336 8.00486 3.24902 8.16357H1.85742V7.16357H3.25ZM14.1426 8.16357H6.71484C6.76052 8.00485 6.78613 7.837 6.78613 7.66357C6.78609 7.48991 6.75971 7.32249 6.71387 7.16357H14.1426V8.16357Z" fill="currentColor"></path><path d="M9.1377 11.9092C9.08596 12.0666 9.05668 12.2344 9.05664 12.4092C9.05664 12.5838 9.08606 12.7518 9.1377 12.9092H1.85742V11.9092H9.1377ZM14.1426 12.9092H12.1816C12.2332 12.7519 12.2617 12.5838 12.2617 12.4092C12.2617 12.2345 12.2333 12.0666 12.1816 11.9092H14.1426V12.9092Z" fill="currentColor"></path><path d="M9.1123 3.09106C9.06138 3.24865 9.03324 3.41653 9.0332 3.59106C9.0332 3.76549 9.06148 3.93355 9.1123 4.09106H1.85742V3.09106H9.1123ZM14.1426 4.09106H12.207C12.2578 3.93358 12.2861 3.76545 12.2861 3.59106C12.2861 3.41657 12.2579 3.24862 12.207 3.09106H14.1426V4.09106Z" fill="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="4.97065" cy="7.66401" r="1.35151" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="10.6596" cy="12.4091" r="1.35151" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="10.6596" cy="3.59101" r="1.35151" stroke="currentColor"></circle></svg> }
}
/// Exact oracle `remote-connection-outline` medium artwork (fill-only phone glyph).
fn remote_connection_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 14 14" fill="none" aria-hidden="true"><path d="M10.3574 5.02295C10.3574 4.18592 10.3566 3.60598 10.3086 3.16162C10.2617 2.72854 10.1758 2.49535 10.0527 2.32568C9.95376 2.18922 9.83369 2.06924 9.69727 1.97022C9.5276 1.84716 9.29444 1.76026 8.86133 1.71338C8.41698 1.6653 7.83709 1.66455 7 1.66455C6.16301 1.66455 5.58302 1.66533 5.13867 1.71338C4.70548 1.76026 4.47242 1.84714 4.30274 1.97022C4.16621 2.06926 4.04631 2.18916 3.94727 2.32568C3.82419 2.49537 3.73731 2.72843 3.69043 3.16162C3.64238 3.60597 3.6416 4.18596 3.6416 5.02295V8.97705C3.6416 9.814 3.64239 10.394 3.69043 10.8384C3.73731 11.2716 3.82419 11.5046 3.94727 11.6743C4.04634 11.8109 4.16615 11.9317 4.30274 12.0308C4.47239 12.1537 4.70575 12.2398 5.13867 12.2866C5.58302 12.3347 6.163 12.3355 7 12.3355C7.83709 12.3355 8.41698 12.3347 8.86133 12.2866C9.29443 12.2397 9.5276 12.1538 9.69727 12.0308C9.83387 11.9317 9.95365 11.8109 10.0527 11.6743C10.1757 11.5047 10.2617 11.2714 10.3086 10.8384C10.3566 10.394 10.3574 9.81403 10.3574 8.97705V5.02295ZM11.5576 8.97705C11.5576 9.78758 11.5586 10.4443 11.502 10.9683C11.444 11.5033 11.3204 11.9713 11.0244 12.3794C10.851 12.6184 10.6404 12.8281 10.4014 13.0015C9.9932 13.2975 9.52537 13.4211 8.99024 13.479C8.46635 13.5357 7.81041 13.5347 7 13.5347C6.18948 13.5347 5.53273 13.5357 5.00879 13.479C4.47385 13.4211 4.0057 13.2974 3.59766 13.0015C3.35882 12.8282 3.14886 12.6182 2.97559 12.3794C2.67961 11.9713 2.55597 11.5032 2.49805 10.9683C2.44135 10.4443 2.44238 9.78758 2.44238 8.97705V5.02295C2.44238 4.21243 2.44135 3.55568 2.49805 3.03174C2.55598 2.4968 2.67962 2.02866 2.97559 1.62061C3.14887 1.38177 3.35883 1.17182 3.59766 0.998536C4.00571 0.70257 4.47385 0.578927 5.00879 0.520997C5.53273 0.464302 6.18948 0.465333 7 0.465333C7.81041 0.465333 8.46635 0.464308 8.99024 0.520997C9.52537 0.578905 9.9932 0.702489 10.4014 0.998536C10.6404 1.17191 10.851 1.38158 11.0244 1.62061C11.3204 2.02867 11.444 2.49678 11.502 3.03174C11.5586 3.55568 11.5576 4.21243 11.5576 5.02295V8.97705Z" fill="currentColor"></path><path d="M8.75829 10.2657V11.3653H5.24071V10.2657H8.75829Z" fill="currentColor"></path></svg> }
}
fn clock_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><circle vector-effect="non-scaling-stroke" cx="8" cy="8" r="6.5" stroke="currentColor"></circle><path vector-effect="non-scaling-stroke" d="M8 4V8.5L11 10" stroke="currentColor"></path></svg> }
}
fn apps_add_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><rect x="2.25" y="2.25" width="4" height="4" rx="1"></rect><rect x="2.25" y="9.75" width="4" height="4" rx="1"></rect><rect x="9.75" y="9.75" width="4" height="4" rx="1"></rect><path d="M11.75 1.75v5M9.25 4.25h5"></path></svg> }
}
fn agent_preset_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path d="M6.51867 12.3282C7.29816 12.6011 8.16475 12.6514 9.02269 12.4216C9.57879 12.2726 10.0784 12.0185 10.5087 11.6888C10.7819 12.0555 11.1606 12.3304 11.5913 12.4805C10.9688 13.029 10.2149 13.4478 9.35911 13.6771C8.13946 14.0038 6.90632 13.8971 5.82126 13.4533C6.15821 13.1562 6.4021 12.7652 6.51867 12.3282ZM9.17629 2.89409C11.1101 3.34433 12.739 4.81872 13.2889 6.87043C13.4219 7.3665 13.4811 7.8649 13.4774 8.35466C13.0924 8.13213 12.6422 8.01837 12.1741 8.05276L12.1711 8.05257C12.1539 7.77199 12.109 7.48889 12.0334 7.20684C11.6363 5.72533 10.5048 4.6372 9.13549 4.22844C9.25559 3.87667 9.29214 3.49087 9.22309 3.09892C9.2108 3.02922 9.19451 2.96108 9.17629 2.89409ZM4.7311 3.89107L4.78302 4.11879C4.87648 4.4488 5.04146 4.74263 5.25579 4.98896C3.98078 6.01355 3.35848 7.72904 3.8089 9.41059C3.81828 9.44559 3.82866 9.48025 3.83885 9.51479C3.38217 9.61268 2.98548 9.84137 2.68107 10.1556C2.63414 10.022 2.5897 9.88632 2.55244 9.74726C1.93301 7.43489 2.86717 5.07173 4.71504 3.76697L4.7311 3.89107Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M7.99136 5.28105C8.87501 5.28105 9.59136 4.56471 9.59136 3.68105C9.59136 2.7974 8.87501 2.08105 7.99136 2.08105C7.1077 2.08105 6.39136 2.7974 6.39136 3.68105C6.39136 4.56471 7.1077 5.28105 7.99136 5.28105Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M3.94009 12.9417C4.82374 12.9417 5.54009 12.2254 5.54009 11.3417C5.54009 10.458 4.82374 9.7417 3.94009 9.7417C3.05643 9.7417 2.34009 10.458 2.34009 11.3417C2.34009 12.2254 3.05643 12.9417 3.94009 12.9417Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.0851 12.9417C12.9688 12.9417 13.6851 12.2254 13.6851 11.3417C13.6851 10.458 12.9688 9.7417 12.0851 9.7417C11.2015 9.7417 10.4851 10.458 10.4851 11.3417C10.4851 12.2254 11.2015 12.9417 12.0851 12.9417Z" stroke="currentColor"></path></svg> }
}
fn finder_app_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 14 14" fill="none" aria-hidden="true"><rect x="0.5" y="0.5" width="13" height="13" rx="3" fill="#2f7df6"></rect><path d="M7 1.7v10.6" stroke="#76b7ff" stroke-width="1.1"></path><path d="M4.35 4.1c.68 0 1.02.34 1.02 1.02 0 .68-.34 1.02-1.02 1.02S3.33 5.8 3.33 5.12c0-.68.34-1.02 1.02-1.02Zm5.3 0c.68 0 1.02.34 1.02 1.02 0 .68-.34 1.02-1.02 1.02s-1.02-.34-1.02-1.02c0-.68.34-1.02 1.02-1.02Z" fill="white"></path><path d="M4.1 8.9c1.02 1.02 2.24 1.02 3.68 0M9.9 8.9c-1.02 1.02-2.24 1.02-3.68 0" stroke="white" stroke-width=".9" stroke-linecap="round"></path></svg> }
}

fn workspace_write_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M14 6.68994V4L9.40444 2.14859C8.49914 1.80919 7.50155 1.80917 6.59624 2.14853L2 4V7.11961C2 11.6089 5.44423 13.5975 8.00035 14.5779C8.404 14.4231 8.8303 14.2432 9.264 14.035" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M5.5 6.5H10.5M5.5 10H8.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.37865 13.47795L14.23015 8.23882M12.5 13H15.5" stroke="currentColor"></path></svg> }
}

fn read_only_permission_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M5.08545 8.13775L7.18455 10.2368C7.26636 10.3187 7.4003 10.3142 7.47649 10.2271L11.5148 5.61194" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path></svg> }
}

fn workspace_write_menu_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M14 6.68994V4L9.40444 2.14859C8.49914 1.80919 7.50155 1.80917 6.59624 2.14853L2 4V7.11961C2 11.6089 5.44423 13.5975 8.00035 14.5779C8.404 14.4231 8.8303 14.2432 9.264 14.035" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M5.5 6.5H10.5M5.5 10H8.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.37865 13.47795L14.23015 8.23882M12.5 13H15.5" stroke="currentColor"></path></svg> }
}

fn full_access_permission_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M8 4.5V10" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 11V12" stroke="currentColor"></path></svg> }
}

fn permission_menu_icon(value: &str, size: u32) -> AnyView {
    match value {
        "read-only" => read_only_permission_icon(size).into_any(),
        "danger-full-access" => full_access_permission_icon(size).into_any(),
        _ => workspace_write_menu_icon(size).into_any(),
    }
}
fn data_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><ellipse vector-effect="non-scaling-stroke" cx="7" cy="4" rx="5.5" ry="2" stroke="currentColor"></ellipse><path vector-effect="non-scaling-stroke" d="M1.5 4V12C1.5 13.1 4 14 7 14H8.5M12.5 4V8M1.5 8C1.5 9.1 4 10 7 10H8.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.8936 10.0361L13.2061 10.5566C13.2296 10.5959 13.2651 10.6562 13.3027 10.707C13.3469 10.7666 13.4148 10.8431 13.5195 10.9023C13.6244 10.9617 13.725 10.9801 13.7988 10.9873C13.8619 10.9934 13.9318 10.9932 13.9775 10.9932H14.6162L14.8896 11.4502L14.5947 11.9443C14.5698 11.9859 14.5312 12.0483 14.5029 12.1084C14.4781 12.1611 14.4514 12.2312 14.4395 12.3164L14.4326 12.4072L14.4395 12.4971C14.4514 12.5825 14.4781 12.6532 14.5029 12.7061C14.5312 12.7661 14.5689 12.8287 14.5938 12.8701L14.8896 13.3633L14.6162 13.8213H13.9775C13.9318 13.8213 13.8619 13.821 13.7988 13.8271C13.7433 13.8326 13.6728 13.8442 13.5967 13.875L13.5195 13.9121C13.4148 13.9714 13.3469 14.0478 13.3027 14.1074C13.265 14.1583 13.2296 14.2186 13.2061 14.2578L12.8936 14.7783H12.3115L11.999 14.2578C11.9755 14.2186 11.9401 14.1583 11.9023 14.1074C11.8693 14.0628 11.823 14.0083 11.7578 13.959L11.6855 13.9121L11.6074 13.875C11.5316 13.8445 11.4615 13.8325 11.4062 13.8271C11.3432 13.821 11.2733 13.8213 11.2275 13.8213H10.5889L10.3135 13.3633L10.6104 12.8701C10.6352 12.8287 10.6739 12.7661 10.7021 12.7061C10.7352 12.6357 10.7724 12.534 10.7725 12.4072C10.7724 12.2804 10.7352 12.1788 10.7021 12.1084C10.6739 12.0483 10.6353 11.9859 10.6104 11.9443L10.3135 11.4502L10.5889 10.9932H11.2275C11.2733 10.9932 11.3432 10.9934 11.4062 10.9873C11.4801 10.9801 11.5808 10.9616 11.6855 10.9023C11.7903 10.843 11.8582 10.7666 11.9023 10.707C11.94 10.6562 11.9755 10.5959 11.999 10.5566L12.3115 10.0361H12.8936Z" stroke="currentColor" stroke-miterlimit="10"></path></svg> }
}
fn flat_list_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1" aria-hidden="true"><path d="M6 3.5h7.5M6 8h7.5M6 12.5h7.5"></path><path d="M2.6 3.5h.01M2.6 8h.01M2.6 12.5h.01"></path></svg> }
}

fn gauge_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M3.4041 13.096C2.49514 12.187 1.87614 11.0288 1.62537 9.76798C1.37459 8.50716 1.50331 7.20028 1.99525 6.01261C2.48719 4.82494 3.32025 3.80981 4.3891 3.09557C5.45795 2.38134 6.71458 2.00008 8.0001 2C9.28563 2.00008 10.5423 2.38134 11.6111 3.09557C12.68 3.80981 13.513 4.82494 14.005 6.01261C14.4969 7.20028 14.6256 8.50716 14.3748 9.76798C14.1241 11.0288 13.5051 12.187 12.5961 13.096" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 8.49994L11.6114 4.88855" stroke="currentColor"></path><path d="M8 9.75C8.69036 9.75 9.25 9.19036 9.25 8.5C9.25 7.80964 8.69036 7.25 8 7.25C7.30964 7.25 6.75 7.80964 6.75 8.5C6.75 9.19036 7.30964 9.75 8 9.75Z" fill="currentColor"></path></svg> }
}

/// Exact oracle `ellipsis-outline` artwork (packages/client/ui-primitives/src/icons/artwork.ts):
/// fill-only geometry, weight-independent, circles of radius 1 at x = 3/8/13.
fn more_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M3 9C3.55228 9 4 8.55228 4 8C4 7.44772 3.55228 7 3 7C2.44772 7 2 7.44772 2 8C2 8.55228 2.44772 9 3 9Z" fill="currentColor"></path><path d="M8 9C8.55228 9 9 8.55228 9 8C9 7.44772 8.55228 7 8 7C7.44772 7 7 7.44772 7 8C7 8.55228 7.44772 9 8 9Z" fill="currentColor"></path><path d="M13 9C13.5523 9 14 8.55228 14 8C14 7.44772 13.5523 7 13 7C12.4477 7 12 7.44772 12 8C12 8.55228 12.4477 9 13 9Z" fill="currentColor"></path></svg> }
}

/// Exact oracle `paper-plane-outline` regular artwork (ui-primitives icons/artwork.ts),
/// used by the account menu's Contact us row in AccountMenu.tsx.
fn paper_plane_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 .5 15 15" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4.74024 9.11029L1.82882 7.79865C1.75022 7.76323 1.75026 7.65161 1.82889 7.61626L12.9665 2.60943C13.0354 2.57846 13.1125 2.63213 13.1073 2.70749L12.3914 13.1388C12.3864 13.2117 12.3073 13.2548 12.2433 13.2194L6.12677 9.83657" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8.44336 11.0825L6.2832 13.2843C6.22048 13.3482 6.11182 13.3038 6.11182 13.2143V9.86772C6.11182 9.84165 6.122 9.8166 6.1402 9.79793L12.972 2.78748" stroke="currentColor"></path></svg> }
}

/// Exact oracle `user-outline` regular artwork (ui-primitives icons/artwork.ts),
/// used by the account menu's Sign in row in AccountMenu.tsx.
fn user_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><circle vector-effect="non-scaling-stroke" cx="8" cy="4.5" r="2.75" stroke="currentColor"></circle><path vector-effect="non-scaling-stroke" d="M1.5 14C1.5 10.75 4.75 9.5 8 9.5C11.25 9.5 14.5 10.75 14.5 14" stroke="currentColor"></path></svg> }
}
/// Exact FileTypeIcon document artwork shared with the native u146b port; coordinates
/// are the primitive SVG data (packages/client/ui-primitives FileTypeIcon, 28px box).
const PLAN_FILE_BODY: &str = "M8.48924 28H19.5108C21.6479 28 22.7165 28 23.5594 27.6509C24.6833 27.1853 25.5762 26.2924 26.0417 25.1685C26.3909 24.3256 26.3909 23.257 26.3909 21.1199V8.79443C26.3909 8.32877 26.3909 8.09593 26.3471 7.87507C26.2887 7.58058 26.173 7.30042 26.0067 7.05048C25.882 6.86303 25.7177 6.69799 25.3893 6.36792L20.0611 1.01354C19.7304 0.681235 19.5651 0.515081 19.3769 0.38885C19.126 0.220541 18.8443 0.103463 18.5481 0.0443412C18.3259 0 18.0915 0 17.6226 0H8.48924C6.35209 0 5.28351 0 4.4406 0.349145C3.31672 0.814671 2.4238 1.70759 1.95828 2.83147C1.60913 3.67438 1.60913 4.74296 1.60913 6.88011V21.1199C1.60913 23.257 1.60913 24.3256 1.95828 25.1685C2.4238 26.2924 3.31672 27.1853 4.4406 27.6509C5.28351 28 6.35209 28 8.48924 28Z";
const PLAN_FILE_FOLD: &str = "M26.3909 7.37445L19.0525 0V3.77445C19.0525 4.89271 19.0525 5.45184 19.2352 5.89289C19.4788 6.48096 19.946 6.94818 20.5341 7.19176C20.9751 7.37445 21.5342 7.37445 22.6525 7.37445H26.3909Z";

/// Oracle PlanTitle tab glyph: FileTypeIcon kind="other" — neutral-bluish-300 body,
/// neutral-400 fold, no mark.
fn plan_file_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 28 28" fill="none" aria-hidden="true"><path d=PLAN_FILE_BODY fill="var(--dsw-static-neutral-bluish-300)"></path><path d=PLAN_FILE_FOLD fill="var(--dsw-static-neutral-400)"></path></svg> }
}

const PLAN_MARKDOWN_MARK: &str = "M8.7588 19.5V14.6H9.8998L11.9298 17.932H11.3278L13.3018 14.6H14.4428L14.4568 19.5H13.1828L13.1688 16.539H13.3858L11.9088 19.017H11.2928L9.7738 16.539H10.0398V19.5H8.7588ZM15.4375 19.5V14.6H17.7545C18.2958 14.6 18.7718 14.7003 19.1825 14.901C19.5932 15.1017 19.9128 15.384 20.1415 15.748C20.3748 16.112 20.4915 16.546 20.4915 17.05C20.4915 17.5493 20.3748 17.9833 20.1415 18.352C19.9128 18.716 19.5932 18.9983 19.1825 19.199C18.7718 19.3997 18.2958 19.5 17.7545 19.5H15.4375ZM16.8235 18.394H17.6985C17.9785 18.394 18.2212 18.3427 18.4265 18.24C18.6365 18.1327 18.7998 17.9787 18.9165 17.778C19.0332 17.5727 19.0915 17.33 19.0915 17.05C19.0915 16.7653 19.0332 16.5227 18.9165 16.322C18.7998 16.1213 18.6365 15.9697 18.4265 15.867C18.2212 15.7597 17.9785 15.706 17.6985 15.706H16.8235V18.394Z";

/// Oracle transcript plan-card glyph: FileTypeIcon kind="markdown" — deepseek-500 body,
/// white 70% fold, white mark scaled 1.22 about the (14, 16) origin exactly as the
/// primitive SVG transform composes it (matrix(1.22,0,0,1.22,-3.08,-3.52)).
fn markdown_file_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 28 28" fill="none" aria-hidden="true"><path d=PLAN_FILE_BODY fill="var(--dsw-static-deepseek-500)"></path><path d=PLAN_FILE_FOLD fill="var(--dsw-static-neutral-00)" fill-opacity="0.7"></path><g transform="matrix(1.22,0,0,1.22,-3.08,-3.52)"><path d=PLAN_MARKDOWN_MARK fill="var(--dsw-static-neutral-00)"></path></g></svg> }
}

/// Exact oracle `triangle-right-fill` artwork (ui-primitives icons/artwork.ts);
/// workspace rows rotate it open through `.wr-arrowOpen`.
fn triangle_right_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M5.5 4.5C5.5 4.40714 5.52586 4.31612 5.57467 4.23713C5.62349 4.15815 5.69334 4.09431 5.77639 4.05279C5.85945 4.01126 5.95242 3.99368 6.0449 4.00202C6.13738 4.01036 6.22572 4.04429 6.3 4.1L10.967 7.6C11.0291 7.64657 11.0795 7.70697 11.1142 7.77639C11.1489 7.84582 11.167 7.92238 11.167 8C11.167 8.07762 11.1489 8.15418 11.1142 8.22361C11.0795 8.29303 11.0291 8.35343 10.967 8.4L6.3 11.9C6.22572 11.9557 6.13738 11.9896 6.0449 11.998C5.95242 12.0063 5.85945 11.9887 5.77639 11.9472C5.69334 11.9057 5.62349 11.8419 5.57467 11.7629C5.52586 11.6839 5.5 11.5929 5.5 11.5V4.5Z" fill="currentColor"></path></svg> }
}

fn pin_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M9.96976 1.70572L13.1554 3.93629L10.9019 8.12317L11.5158 11.605L10.7192 12.7427L2.52767 7.00693L3.3243 5.86922L6.80612 5.25528L9.96976 1.70572Z" fill="currentColor" stroke="currentColor" stroke-linejoin="round"></path><path d="M6.05285 9.47511C6.27284 9.16094 6.70586 9.08458 7.02003 9.30457C7.3342 9.52455 7.41055 9.95757 7.19057 10.2717L3.98587 14.4708L3.21223 13.9291L6.05285 9.47511Z" fill="currentColor"></path></svg> }
}
fn archive_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M13.5 2.5H2.5C1.94772 2.5 1.5 2.94772 1.5 3.5V4.5C1.5 5.05228 1.94772 5.5 2.5 5.5H13.5C14.0523 5.5 14.5 5.05228 14.5 4.5V3.5C14.5 2.94772 14.0523 2.5 13.5 2.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.5 5.5V13.5C2.5 13.7652 2.60536 14.0196 2.79289 14.2071C2.98043 14.3946 3.23478 14.5 3.5 14.5H12.5C12.7652 14.5 13.0196 14.3946 13.2071 14.2071C13.3946 14.0196 13.5 13.7652 13.5 13.5V5.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M6.5 9.5H9.5" stroke="currentColor"></path></svg> }
}
fn edit_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8.85596 2.19971H4.19971C3.09514 2.19971 2.19971 3.09514 2.19971 4.19971V11.8003C2.19971 12.9049 3.09514 13.8003 4.19971 13.8003H11.8003C12.9049 13.8003 13.8003 12.9049 13.8003 11.8003V7.89893" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M7.7849 8.23878L13.888 2.13574" stroke="currentColor"></path></svg> }
}

fn calendar_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 14 14" fill="none" stroke-width="1" aria-hidden="true"><rect x="1.4" y="2.6" width="11.2" height="10" rx="1.6" stroke="currentColor"/><path d="M1.4 5.6H12.6" stroke="currentColor"/><path d="M4.4 1.4V3.6M9.6 1.4V3.6" stroke="currentColor"/></svg> }
}
fn copy_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><rect vector-effect="non-scaling-stroke" x="1.52075" y="4.07373" width="10.3932" height="10.3932" rx="2" stroke="currentColor"></rect><path d="M11.9792 1.53296C13.36 1.53296 14.4792 2.65225 14.4792 4.03296V9.42847C14.4792 10.3756 13.9521 11.1987 13.1755 11.6228V10.3298C13.3652 10.0787 13.4792 9.7674 13.4792 9.42847V4.03296C13.4792 3.20453 12.8077 2.53296 11.9792 2.53296H6.58374C6.27966 2.53301 5.99684 2.6235 5.7605 2.77905H4.42358C4.85652 2.03463 5.66056 1.53304 6.58374 1.53296H11.9792Z" fill="currentColor"></path></svg> }
}
fn like_icon(size: u32, filled: bool) -> impl IntoView {
    let fill = if filled { "currentColor" } else { "none" };
    view! { <svg width=size height=size viewBox="0 0 16 16" fill=fill stroke="currentColor" stroke-width="1" stroke-linejoin="round" aria-hidden="true"><path d="M4.7 13.5H2.8c-.7 0-1.3-.6-1.3-1.3V7.4c0-.7.6-1.3 1.3-1.3h1.9m0 7.4V6.1m0 7.4h6.1c1.3 0 2.4-.9 2.7-2.2l.7-3c.3-1.4-.7-2.7-2.1-2.7H9.4l.7-2.7c.2-.9-.4-1.8-1.3-2-.8-.2-1.7.3-2 1.1L5.5 6.1"/></svg> }
}
fn dislike_icon(size: u32, filled: bool) -> impl IntoView {
    let fill = if filled { "currentColor" } else { "none" };
    view! { <svg width=size height=size viewBox="0 0 16 16" fill=fill stroke="currentColor" stroke-width="1" stroke-linejoin="round" aria-hidden="true"><path d="M11.3 2.5h1.9c.7 0 1.3.6 1.3 1.3v4.8c0 .7-.6 1.3-1.3 1.3h-1.9m0-7.4v7.4m0-7.4H5.2c-1.3 0-2.4.9-2.7 2.2l-.7 3c-.3 1.4.7 2.7 2.1 2.7h2.7l-.7 2.7c-.2.9.4 1.8 1.3 2 .8.2 1.7-.3 2-1.1l1.3-3.9"/></svg> }
}
/// Exact oracle `mail-unread-outline` regular artwork (ui-primitives icons/artwork.ts).
fn mail_unread_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8.5 3.5H3C2.44772 3.5 2 3.94772 2 4.5V11.5C2 12.0523 2.44772 12.5 3 12.5H13C13.5523 12.5 14 12.0523 14 11.5V7" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.5 4.5L8 8.5L10.5 6.7" stroke="currentColor"></path><circle cx="12.5" cy="3.5" r="1.5" fill="currentColor"></circle></svg> }
}
/// Exact oracle `mail-read-outline` regular artwork (ui-primitives icons/artwork.ts).
fn mail_read_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M2 6.5L7.4 2.45C7.75556 2.18333 8.24444 2.18333 8.6 2.45L14 6.5V12.5C14 13.0523 13.5523 13.5 13 13.5H3C2.44772 13.5 2 13.0523 2 12.5V6.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.5 7L8 10.5L13.5 7M2.5 13L6 9.5M13.5 13L10 9.5" stroke="currentColor"></path></svg> }
}
fn inspect_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M2.5 2.5h11v8h-11z"/><path vector-effect="non-scaling-stroke" d="M5.5 13.5h5M8 10.5v3M5 5l2 2-2 2M8.5 9H11"/></svg> }
}
fn info_context_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="8" cy="8" r="6.7"></circle><circle cx="8" cy="5.5" r=".85" fill="currentColor" stroke="none"></circle><path d="M8 7.75v3.4" stroke-width="1.8"></path></svg> }
}
/// Exact oracle `branch-outline` regular artwork (ui-primitives icons/artwork.ts).
fn fork_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M1.01503 8.0001L5.6964 8.0001C6.41913 8.0001 6.78049 8.0001 7.12115 7.91951C7.4232 7.84804 7.71233 7.73014 7.97821 7.57C8.27809 7.38939 8.5364 7.13669 9.05303 6.63129L11.3281 4.40564" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M1.01221 7.9999L5.6964 7.9999C6.41913 7.9999 6.78049 7.9999 7.12115 8.08049C7.4232 8.15196 7.71233 8.26986 7.97821 8.43C8.27809 8.61061 8.5364 8.86331 9.05303 9.36871L11.3281 11.5944" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="12.4502" cy="3.3079" r="1.56962" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="12.4502" cy="12.6921" r="1.56962" stroke="currentColor"></circle></svg> }
}
/// Exact oracle `trash-outline` regular artwork (ui-primitives icons/artwork.ts).
fn trash_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M1.28149 3.88831H14.7187" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5.41602 3.88833V2.47962C5.41602 2.29282 5.52492 2.11366 5.71876 1.98157C5.9126 1.84948 6.17551 1.77527 6.44964 1.77527H9.55053C9.82466 1.77527 10.0876 1.84948 10.2814 1.98157C10.4753 2.11366 10.5842 2.29282 10.5842 2.47962V3.88833" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.57349 3.88831L3.19366 13.2943C3.21937 13.5502 3.33952 13.7872 3.53065 13.9593C3.72178 14.1313 3.97016 14.2259 4.22729 14.2246H11.7728C12.0299 14.2259 12.2783 14.1313 12.4694 13.9593C12.6605 13.7872 12.7807 13.5502 12.8064 13.2943L13.4266 3.88831" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M6.44946 6.98926V11.1238" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M9.55054 6.98926V11.1238" stroke="currentColor"></path></svg> }
}

fn paperclip_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M12.75 4.5V9.5C12.75 10.7598 12.2496 11.968 11.3588 12.8588C10.468 13.7496 9.25978 14.25 8 14.25C6.74022 14.25 5.53204 13.7496 4.64124 12.8588C3.75045 11.968 3.25 10.7598 3.25 9.5V5C3.25 4.13805 3.59241 3.3114 4.2019 2.7019C4.8114 2.09241 5.63805 1.75 6.5 1.75C7.36195 1.75 8.1886 2.09241 8.7981 2.7019C9.40759 3.3114 9.75 4.13805 9.75 5V9.5C9.75 9.96413 9.56563 10.4092 9.23744 10.7374C8.90925 11.0656 8.46413 11.25 8 11.25C7.53587 11.25 7.09075 11.0656 6.76256 10.7374C6.43437 10.4092 6.25 9.96413 6.25 9.5V5.5" stroke="currentColor"></path></svg> }
}
fn compact_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" opacity="0.35" d="M8 14.5C11.5899 14.5 14.5 11.5899 14.5 8C14.5 4.41015 11.5899 1.5 8 1.5C4.41015 1.5 1.5 4.41015 1.5 8C1.5 11.5899 4.41015 14.5 8 14.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 1.5C8.85359 1.5 9.69883 1.66813 10.4874 1.99478C11.2761 2.32144 11.9926 2.80022 12.5962 3.40381C13.1998 4.00739 13.6786 4.72394 14.0052 5.51256C14.3319 6.30117 14.5 7.14641 14.5 8" stroke="currentColor"></path></svg> }
}
fn download_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8 1.95317V10.0469" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.25 6.29688L8 10.0469L11.75 6.29688" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M1.5 10.0469V13.158C1.5 13.3937 1.60536 13.6198 1.79289 13.7865C1.98043 13.9532 2.23478 14.0469 2.5 14.0469H13.5C13.7652 14.0469 14.0196 13.9532 14.2071 13.7865C14.3946 13.6198 14.5 13.3937 14.5 13.158V10.0469" stroke="currentColor"></path></svg> }
}
fn close_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M3.5 3.5L12.5 12.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.5 3.5L3.5 12.5" stroke="currentColor"></path></svg> }
}

fn question_icon(size: u32) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path vector-effect="non-scaling-stroke" d="M8 14.5C11.5899 14.5 14.5 11.5899 14.5 8C14.5 4.41015 11.5899 1.5 8 1.5C4.41015 1.5 1.5 4.41015 1.5 8C1.5 11.5899 4.41015 14.5 8 14.5Z" stroke="currentColor"></path>
            <path vector-effect="non-scaling-stroke" d="M5.75 6.69646C5.75 6.29865 5.88196 5.90976 6.12919 5.57899C6.37643 5.24821 6.72783 4.99041 7.13896 4.83817C7.5501 4.68593 8.0025 4.6461 8.43895 4.72371C8.87541 4.80132 9.27632 4.99289 9.59099 5.27419C9.90566 5.55549 10.12 5.91388 10.2068 6.30406C10.2936 6.69423 10.249 7.09866 10.0787 7.4662C9.90843 7.83373 9.62004 8.14787 9.25003 8.36889C9.19476 8.4019 9.13803 8.43262 9.08004 8.46099C8.52566 8.73217 8 9.20817 8 9.82532" stroke="currentColor"></path>
            <path vector-effect="non-scaling-stroke" d="M8 10.7416V11.7416" stroke="currentColor"></path>
        </svg>
    }
}

fn list_icon(size: u32) -> impl IntoView {
    flat_list_icon(size)
}
fn chevron_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6" stroke="currentColor"></path></svg> }
}
fn selector_chevron_icon(size: u32) -> impl IntoView {
    view! { <svg class="st-selectorChevron" width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6" stroke="currentColor"></path></svg> }
}
fn settings_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><circle cx="8" cy="8" r="2.1"/><path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M12.4 3.6l-1.2 1.2M4.8 11.2l-1.2 1.2"/></svg> }
}
fn check_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M2.25 8.5L5.49732 11.7473C5.90519 12.1552 6.57263 12.1344 6.95426 11.7018L13.75 4" stroke="currentColor"></path></svg> }
}
fn light_theme_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8.00007 11.8117C10.1052 11.8117 11.8117 10.1052 11.8117 8.00007C11.8117 5.89499 10.1052 4.18848 8.00007 4.18848C5.89499 4.18848 4.18848 5.89499 4.18848 8.00007C4.18848 10.1052 5.89499 11.8117 8.00007 11.8117Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M13.3899 8H15.1499" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.8115 11.8115L13.0556 13.0556" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 13.3901V15.1501" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.18868 11.8115L2.94458 13.0556" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.6101 8H0.850098" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.18868 4.18856L2.94458 2.94446" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 2.6101V0.850098" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.8115 4.18856L13.0556 2.94446" stroke="currentColor"></path></svg> }
}
fn dark_theme_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M14.1127 8.70663C14.2576 8.60602 14.4627 8.71355 14.4386 8.88834C14.2901 9.96567 13.8731 10.9912 13.2229 11.8692C12.479 12.8735 11.4613 13.6421 10.2917 14.0829C9.1222 14.5236 7.85038 14.6179 6.62865 14.3543C5.40692 14.0907 4.28709 13.4805 3.40332 12.5967C2.51955 11.7129 1.90931 10.5931 1.64572 9.37135C1.38212 8.14962 1.47635 6.87779 1.91711 5.70825C2.35787 4.5387 3.12647 3.52103 4.13083 2.77714C5.00878 2.12689 6.03433 1.70994 7.11166 1.5614C7.28645 1.5373 7.39397 1.74238 7.29337 1.88734C6.68703 2.76099 6.37885 3.81241 6.42313 4.88345C6.47392 6.11194 6.98471 7.27645 7.85413 8.14587C8.72355 9.01529 9.88805 9.52608 11.1166 9.57687C12.1876 9.62114 13.239 9.31296 14.1127 8.70663Z" stroke="currentColor"></path></svg> }
}
fn system_theme_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1.3" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M13.5 2.5H2.5C1.94772 2.5 1.5 2.94772 1.5 3.5V11.5C1.5 12.0523 1.94772 12.5 2.5 12.5H13.5C14.0523 12.5 14.5 12.0523 14.5 11.5V3.5C14.5 2.94772 14.0523 2.5 13.5 2.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5 14.5H11" stroke="currentColor"></path></svg> }
}
fn eye_icon(size: u32, off: bool) -> impl IntoView {
    if off {
        view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path d="M2 8s2.2-4 6-4 6 4 6 4-2.2 4-6 4-6-4-6-4Z"/><circle cx="8" cy="8" r="1.8"/></svg> }.into_any()
    } else {
        view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path d="M2 8s2.2-4 6-4c1 0 1.9.3 2.7.8M14 8s-2.2 4-6 4c-1 0-1.9-.3-2.7-.8M3 13 13 3"/></svg> }.into_any()
    }
}
fn compass_icon(size: u32, class: &'static str) -> impl IntoView {
    view! { <svg class=class width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M8 14C11.3137 14 14 11.3137 14 8C14 4.68629 11.3137 2 8 2C4.68629 2 2 4.68629 2 8C2 11.3137 4.68629 14 8 14Z" stroke="currentColor"/><path d="M10.6101 5.39014L8.99014 8.99014L5.39014 10.6101L7.01014 7.01014L10.6101 5.39014Z" fill="currentColor"/></svg> }
}
fn guide_files_artwork(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><path d="M10.7603 27.922H24.6817C26.3441 27.922 27.1753 27.922 27.8102 27.5984C28.3687 27.3139 28.8228 26.8598 29.1074 26.3012C29.4309 25.6663 29.4309 24.8351 29.4309 23.1727V15.4936" stroke="#FFCD78" stroke-width="1.97886"/><path d="M13.1597 8.07812C13.4182 8.07818 13.6727 8.14336 13.8989 8.26855L16.7554 9.84961C16.9817 9.97485 17.2369 10.041 17.4956 10.041H26.106C26.9492 10.0412 27.6323 10.7251 27.6323 11.5684V24.5371C27.6323 25.3805 26.9483 26.0645 26.105 26.0645H8.09619C7.25281 26.0645 6.56884 25.3805 6.56885 24.5371V9.60449C6.56909 8.76133 7.25297 8.07812 8.09619 8.07812H13.1597ZM9.81592 14.5508V16.5293H24.3999V14.5508H9.81592Z" fill="#FFBC4D"/></svg> }
}
fn guide_terminal_artwork(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><path d="M10 11L16.606 17.606C16.6841 17.6841 16.6841 17.8107 16.606 17.8888L10 24.4948" stroke="#679EFE" stroke-width="3.5"/><path d="M20.1211 24.4946H26.8685" stroke="#679EFE" stroke-width="3.5"/></svg> }
}
fn guide_browser_artwork(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><path d="M17.9995 28.1465C23.6034 28.1465 28.1461 23.6038 28.1461 18C28.1461 12.3963 23.6034 7.85352 17.9995 7.85352C12.3958 7.85352 7.85303 12.3963 7.85303 18C7.85303 23.6038 12.3958 28.1465 17.9995 28.1465Z" stroke="#539CFA" stroke-width="2"/><path d="M8.57764 18H27.4211" stroke="#539CFA" stroke-width="2" stroke-linecap="square"/><path d="M17.999 28.1467C20.0576 28.1467 21.6228 23.6039 21.6228 18C21.6228 12.3963 20.0576 7.85352 17.999 7.85352" stroke="#539CFA" stroke-width="2"/><path d="M17.9992 28.1467C15.9407 28.1467 14.3755 23.6039 14.3755 18C14.3755 12.3963 15.9407 7.85352 17.9992 7.85352" stroke="#539CFA" stroke-width="2"/></svg> }
}
fn guide_more_icon() -> impl IntoView {
    view! { <svg width="22" height="22" viewBox="0 0 22 22" fill="none" stroke="#A6B2C7" stroke-width="1.38181" aria-hidden="true"><path d="M5.45873 5.04102H7.90157C8.57615 5.04102 9.123 5.58787 9.123 6.26244V8.70528C9.123 9.37986 8.57615 9.92671 7.90157 9.92671H5.45873C4.78415 9.92671 4.2373 9.37986 4.2373 8.70528V6.26244C4.2373 5.58787 4.78415 5.04102 5.45873 5.04102Z"/><path d="M5.45873 12.9805H7.90157C8.57615 12.9805 9.123 13.5273 9.123 14.2019V16.6447C9.123 17.3193 8.57615 17.8662 7.90157 17.8662H5.45873C4.78415 17.8662 4.2373 17.3193 4.2373 16.6447V14.2019C4.2373 13.5273 4.78415 12.9805 5.45873 12.9805Z"/><path d="M13.3992 12.9805H15.842C16.5166 12.9805 17.0634 13.5273 17.0634 14.2019V16.6447C17.0634 17.3193 16.5166 17.8662 15.842 17.8662H13.3992C12.7246 17.8662 12.1777 17.3193 12.1777 16.6447V14.2019C12.1777 13.5273 12.7246 12.9805 13.3992 12.9805Z"/><path d="M15.0692 3.86523V6.91879M15.0692 6.91879V9.97235M15.0692 6.91879H12.0156M15.0692 6.91879H18.1227"/></svg> }
}
fn chevron_left_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M10 12 6 8l4-4"/></svg> }
}
/// Exact oracle `think-outline` regular artwork (ui-primitives icons/artwork.ts).
fn think_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox=".75 .75 14.5 14.5" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M10.2854 5.71481C12.9673 8.39663 14.1182 11.5938 12.8562 12.8559C11.5942 14.1179 8.39706 12.9669 5.71518 10.2851C3.03333 7.60323 1.88236 4.40608 3.14441 3.14403C4.40644 1.882 7.6036 3.03297 10.2854 5.71481Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.2854 10.2851C7.6036 12.9669 4.40644 14.1179 3.14441 12.8559C1.88236 11.5938 3.03333 8.39663 5.71518 5.71481C8.39706 3.03297 11.5942 1.882 12.8562 3.14403C14.1182 4.40608 12.9673 7.60323 10.2854 10.2851Z" stroke="currentColor"></path><path d="M8.86291 8.0002C8.86291 8.47549 8.47762 8.86087 8.00224 8.86087C7.52694 8.86087 7.1416 8.47549 7.1416 8.0002C7.1416 7.52485 7.52694 7.13953 8.00224 7.13953C8.47762 7.13953 8.86291 7.52485 8.86291 8.0002Z" fill="currentColor"></path></svg> }
}

/// Exact oracle `chevron-down-outline` artwork.
fn chevron_down_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6" stroke="currentColor"></path></svg> }
}

/// Exact oracle `chevron-up-outline` artwork.
fn chevron_up_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M12 10L8.70711 6.70711C8.31658 6.31658 7.68342 6.31658 7.29289 6.70711L4 10" stroke="currentColor"></path></svg> }
}

/// Exact oracle `sparkle` artwork — the generic (`others`) tool-row glyph.
fn sparkle_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M5.875 3C5.875 6.33333 7.54167 8 10.875 8C7.54167 8 5.875 9.66667 5.875 13C5.875 9.66667 4.20833 8 0.875 8C4.20833 8 5.875 6.33333 5.875 3Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.375 1.55823C12.375 3.39156 13.2917 4.30823 15.125 4.30823C13.2917 4.30823 12.375 5.22489 12.375 7.05823C12.375 5.22489 11.4583 4.30823 9.625 4.30823C11.4583 4.30823 12.375 3.39156 12.375 1.55823Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.375 10.4418C12.375 11.7751 13.0417 12.4418 14.375 12.4418C13.0417 12.4418 12.375 13.1084 12.375 14.4418C12.375 13.1084 11.7083 12.4418 10.375 12.4418C11.7083 12.4418 12.375 11.7751 12.375 10.4418Z" stroke="currentColor"></path></svg> }
}

/// Exact oracle `skill-outline` artwork.
fn skill_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="-.25 -.25 17 17" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4.57788 5.77124H10.7029" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.57788 8.89819H7.91879" stroke="currentColor"></path><path d="M12.1404 1.19446C12.9442 1.19446 13.6404 1.81999 13.6404 2.64465V8.89856H12.6404V2.64465C12.6404 2.42015 12.4411 2.19446 12.1404 2.19446H3.14038C2.83968 2.19446 2.64038 2.42015 2.64038 2.64465V13.0929C2.64082 13.3172 2.84001 13.5421 3.14038 13.5421H8.88159V14.5421H3.14038C2.33675 14.5421 1.6408 13.9172 1.64038 13.0929V2.64465C1.64038 1.81999 2.33651 1.19446 3.14038 1.19446H12.1404Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.0051 15.1056C12.0051 13.6395 10.8166 12.451 9.35059 12.451C10.8166 12.451 12.0051 11.2626 12.0051 9.79651C12.0051 11.2626 13.1936 12.451 14.6597 12.451C13.1936 12.451 12.0051 13.6395 12.0051 15.1056Z" stroke="currentColor"></path></svg> }
}

/// Exact oracle `search-outline` artwork (search tool-row variant glyph).
fn search_variant_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6.58727 11.8586C9.55061 11.8586 11.9529 9.45637 11.9529 6.49304C11.9529 3.5297 9.55061 1.12744 6.58727 1.12744C3.62394 1.12744 1.22168 3.5297 1.22168 6.49304C1.22168 9.45637 3.62394 11.8586 6.58727 11.8586Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.2991 10.3933L14.7783 14.8725" stroke="currentColor"></path></svg> }
}

/// Exact oracle `browse-outline` artwork (read tool-row variant glyph).
fn browse_variant_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4.9375 5.90295H11.0625" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.9375 9.02991H8.27841" stroke="currentColor"></path><path d="M12.5 1.32617C13.3039 1.32617 14 1.95171 14 2.77637V13.2246C13.9996 14.0489 13.3036 14.6738 12.5 14.6738H3.5C2.69637 14.6738 2.00042 14.0489 2 13.2246V2.77637C2 1.95171 2.69613 1.32617 3.5 1.32617H12.5ZM3.5 2.32617C3.1993 2.32617 3 2.55186 3 2.77637V13.2246C3.00044 13.4489 3.19963 13.6738 3.5 13.6738H12.5C12.8004 13.6738 12.9996 13.4489 13 13.2246V2.77637C13 2.55186 12.8007 2.32617 12.5 2.32617H12.5Z" fill="currentColor"></path></svg> }
}

/// Exact oracle `context-injection-outline` artwork (injected-context row glyph).
fn context_injection_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M5 2.5H3.5C3.23478 2.5 2.98043 2.60536 2.79289 2.79289C2.60536 2.98043 2.5 3.23478 2.5 3.5V13.5C2.5 13.7652 2.60536 14.0196 2.79289 14.2071C2.98043 14.3946 3.23478 14.5 3.5 14.5H12.5C12.7652 14.5 13.0196 14.3946 13.2071 14.2071C13.3946 14.0196 13.5 13.7652 13.5 13.5V3.5C13.5 3.23478 13.3946 2.98043 13.2071 2.79289C13.0196 2.60536 12.7652 2.5 12.5 2.5H11" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 0.5V7.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5.5 5L8 7.5L10.5 5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5.5 11H10.5" stroke="currentColor"></path></svg> }
}

/// Exact oracle `api-outline` artwork (bash tool-row variant glyph).
fn api_variant_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M2 3L7 8L2 13" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M9 13H14" stroke="currentColor"></path></svg> }
}

/// Exact oracle `edit-outline` artwork (write/edit tool-row variant glyph).
fn edit_variant_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8.85596 2.19971H4.19971C3.09514 2.19971 2.19971 3.09514 2.19971 4.19971V11.8003C2.19971 12.9049 3.09514 13.8003 4.19971 13.8003H11.8003C12.9049 13.8003 13.8003 12.9049 13.8003 11.8003V7.89893" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M7.7849 8.23878L13.888 2.13574" stroke="currentColor"></path></svg> }
}

/// Exact oracle `code-outline` artwork (code tool-row variant glyph).
fn code_variant_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6.27612 1.5L4.52612 14.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.4739 1.5L9.72388 14.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.39868 5.5H14.0681" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M1.93188 10.5H13.6013" stroke="currentColor"></path></svg> }
}

/// Exact oracle `chevron-right-outline` artwork (ui-primitives icons/artwork.ts).
fn chevron_right_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6 12L9.29289 8.70711C9.68342 8.31658 9.68342 7.68342 9.29289 7.29289L6 4" stroke="currentColor"></path></svg> }
}
fn refresh_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M13.5 8A5.5 5.5 0 1 1 8 2.5c1.8 0 3.4.8 4.4 2.2"/><path vector-effect="non-scaling-stroke" d="M12.7 1.8v3h-3"/></svg> }
}
fn external_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6 3h7v7M13 3 7 9M4 6v7h7"/></svg> }
}
/// Exact ui-dockkit SplitGlyph: a pane frame divided down its centre.
fn split_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M13.5 1.5H2.5C1.94772 1.5 1.5 1.94772 1.5 2.5V13.5C1.5 14.0523 1.94772 14.5 2.5 14.5H13.5C14.0523 14.5 14.5 14.0523 14.5 13.5V2.5C14.5 1.94772 14.0523 1.5 13.5 1.5Z"/><path vector-effect="non-scaling-stroke" d="M8 1.5V14.5"/></svg> }
}
fn link_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6.5 9.5a3 3 0 0 0 4.2.2l2-2a3 3 0 1 0-4.2-4.2l-1 1M9.5 6.5a3 3 0 0 0-4.2-.2l-2 2a3 3 0 1 0 4.2 4.2l1-1"/></svg> }
}
fn sandbox_icon(size: u32, enabled: bool) -> impl IntoView {
    let mark = if enabled {
        "M12.1654 5.7552L8.9447 9.41475C8.73044 9.65816 8.53628 9.8804 8.35774 10.0423C8.1713 10.2114 7.94235 10.3717 7.64016 10.4254C7.48207 10.4535 7.32 10.4552 7.16151 10.4294C6.85843 10.3801 6.62728 10.2223 6.43836 10.0559C6.25752 9.89653 6.06037 9.67732 5.84264 9.43705L4.72925 8.20897L5.63557 7.38707L6.74897 8.61594C6.98603 8.87755 7.12974 9.03533 7.24673 9.13839C7.31033 9.19443 7.34485 9.21476 7.35823 9.22122C7.38068 9.22484 7.40352 9.22515 7.42593 9.22122C7.40522 9.22502 7.42893 9.23294 7.53583 9.136C7.65132 9.03126 7.79316 8.87139 8.02643 8.60638L11.2479 4.94763L12.1654 5.7552Z"
    } else {
        "M10.6074 4.40278L8.00975 6.99973L10.6074 9.59739L9.59736 10.6074L6.9997 8.00978L4.40274 10.6074L3.3927 9.59739L5.98966 6.99973L3.3927 4.40278L4.40274 3.39273L6.9997 5.98969L9.59736 3.39273L10.6074 4.40278Z"
    };
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M6.80132 2.14853C7.70663 1.80917 8.70422 1.80919 9.60952 2.14859L14.1296 3.84317V7.11961C14.1296 11.6089 10.7615 13.5975 8.20543 14.5779C5.64931 13.5975 2.28052 11.6089 2.28052 7.11961V3.84317L6.80132 2.14853Z" stroke="currentColor" stroke-linejoin="round"/><path d=mark fill="currentColor" transform=if enabled { "" } else { "translate(1.2 0.8)" }/></svg> }
}
fn fullscreen_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M2.33203 10.4054V13.1681C2.33229 13.444 2.55605 13.6681 2.83203 13.6681H5.49512V14.6681H2.83203C2.00376 14.6681 1.33229 13.9963 1.33203 13.1681V10.4054H2.33203ZM14.6689 13.1681C14.6687 13.996 13.9968 14.6676 13.1689 14.6681H10.4951V13.6681H13.1689C13.4445 13.6676 13.6687 13.4437 13.6689 13.1681V10.4054H14.6689V13.1681ZM13.1689 1.33118C13.9969 1.33163 14.6688 2.00315 14.6689 2.83118V5.4054H13.6689V2.83118C13.6688 2.55544 13.4446 2.33162 13.1689 2.33118H10.4951V1.33118H13.1689ZM5.49512 2.33118H2.83203C2.55598 2.33118 2.33218 2.55516 2.33203 2.83118V5.4054H1.33203V2.83118C1.33218 2.00288 2.00369 1.33118 2.83203 1.33118H5.49512V2.33118Z" fill="currentColor"/></svg> }
}
fn rs_close_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path d="M4 4L12 12M12 4L4 12"/></svg> }
}
fn file_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path d="M4 1.8H9.2L12.2 4.8V14.2H4V1.8Z"/><path d="M9 2V5H12"/></svg> }
}

/// Numeric-aware ordering approximating the oracle's `Intl.Collator` with
/// `numeric: true, sensitivity: 'base'`: case-insensitive Unicode order with
/// contiguous digit runs compared by value (`file2` before `file10`).
fn natural_name_compare(left: &str, right: &str) -> std::cmp::Ordering {
    let mut left_chars = left.chars().peekable();
    let mut right_chars = right.chars().peekable();
    loop {
        match (left_chars.peek().copied(), right_chars.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let mut av = String::new();
                let mut bv = String::new();
                while left_chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    av.push(left_chars.next().unwrap_or_default());
                }
                while right_chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    bv.push(right_chars.next().unwrap_or_default());
                }
                let an = av.trim_start_matches('0');
                let bn = bv.trim_start_matches('0');
                let ordering = an
                    .len()
                    .cmp(&bn.len())
                    .then_with(|| an.cmp(bn))
                    .then_with(|| av.len().cmp(&bv.len()));
                if ordering != std::cmp::Ordering::Equal {
                    return ordering;
                }
            }
            (Some(a), Some(b)) => {
                let ordering = a.to_lowercase().cmp(b.to_lowercase());
                if ordering != std::cmp::Ordering::Equal {
                    return ordering;
                }
                left_chars.next();
                right_chars.next();
            }
        }
    }
}

/// Exact oracle `FileTypeIcon` mark layer (`packages/client/ui-primitives/src/FileTypeIcon.tsx`).
fn file_type_mark(kind: &str) -> Option<AnyView> {
    let (large, paths) = match kind {
        "code" => (false, vec![
          view! { <path d="M10.0053 13.126L7.0236 16.3788C6.96052 16.4476 6.96052 16.5532 7.0236 16.622L10.0053 19.8748" stroke="currentColor" stroke-width="1.35"/> }.into_any(),
          view! { <path d="M17.9941 13.126L20.9759 16.3788C21.039 16.4476 21.039 16.5532 20.9759 16.622L17.9941 19.8748" stroke="currentColor" stroke-width="1.35"/> }.into_any(),
          view! { <path d="M15.2652 12.957L12.7344 20.0433" stroke="currentColor" stroke-width="1.35"/> }.into_any(),
        ]),
        "excel" => (false, vec![view! { <path d="M14 11.5H11.4C10.5599 11.5 10.1399 11.5 9.81901 11.6635C9.53677 11.8073 9.3073 12.0368 9.16349 12.319C9 12.6399 9 13.0599 9 13.9V16.5M14 11.5H16.6C17.4401 11.5 17.8601 11.5 18.181 11.6635C18.4632 11.8073 18.6927 12.0368 18.8365 12.319C19 12.6399 19 13.0599 19 13.9V16.5M14 11.5V21.5M14 21.5H16.6C17.4401 21.5 17.8601 21.5 18.181 21.3365C18.4632 21.1927 18.6927 20.9632 18.8365 20.681C19 20.3601 19 19.9401 19 19.1V16.5M14 21.5H11.4C10.5599 21.5 10.1399 21.5 9.81901 21.3365C9.53677 21.1927 9.3073 20.9632 9.16349 20.681C9 20.3601 9 19.9401 9 19.1V16.5M19 16.5H9" stroke="currentColor" stroke-width="1.2"/> }.into_any()]),
        "html" => (false, vec![view! { <path fill-rule="evenodd" clip-rule="evenodd" d="M13.9994 9.68298C17.212 9.68298 19.8167 12.2872 19.8168 15.4997C19.8168 18.7123 17.2121 21.3171 13.9994 21.3171C10.7869 21.3169 8.18274 18.7122 8.18274 15.4997C8.1829 12.2873 10.787 9.68315 13.9994 9.68298ZM9.26213 16.0247C9.47025 17.9241 10.7936 19.4876 12.5639 20.0463C12.42 19.7977 12.2952 19.5152 12.1879 19.2116C11.885 18.3541 11.693 17.2434 11.6424 16.0247H9.26213ZM16.3565 16.0247C16.3059 17.2434 16.1145 18.3542 15.8116 19.2116C15.7044 19.5151 15.5788 19.7971 15.435 20.0456C17.2054 19.487 18.5293 17.9242 18.7374 16.0247H16.3565ZM12.6938 16.0247C12.7439 17.1459 12.9212 18.1334 13.1784 18.8616C13.332 19.2962 13.503 19.61 13.6686 19.805C13.834 19.9996 13.9473 20.0256 13.9994 20.0258C14.0514 20.0258 14.1651 20.0002 14.331 19.805C14.4966 19.61 14.6676 19.2962 14.8211 18.8616C15.0784 18.1334 15.2557 17.1459 15.3058 16.0247H12.6938ZM13.9994 10.733C13.9473 10.7331 13.834 10.7598 13.6686 10.9545C13.503 11.1494 13.3319 11.4633 13.1784 11.8978C12.903 12.6777 12.7188 13.7545 12.6849 14.9747H15.3147C15.2808 13.7545 15.0966 12.6777 14.8211 11.8978C14.6676 11.4633 14.4965 11.1494 14.331 10.9545C14.1651 10.7593 14.0514 10.733 13.9994 10.733ZM15.5888 11.0051C15.6701 11.1756 15.7444 11.3576 15.8116 11.5478C16.1343 12.4613 16.3308 13.6619 16.3647 14.9747H18.7374C18.5352 13.1307 17.2817 11.6036 15.5888 11.0051ZM12.4101 11.0051C10.7174 11.6037 9.46428 13.1308 9.26213 14.9747H11.6349C11.6688 13.6619 11.8652 12.4613 12.1879 11.5478C12.2551 11.3577 12.3288 11.1756 12.4101 11.0051Z" fill="currentColor"/> }.into_any()]),
        "image" => (false, vec![
          view! { <path d="M10.4212 15.9204C10.5756 15.6558 10.9579 15.6558 11.1123 15.9204L13.6493 20.2696C13.8048 20.5362 13.6125 20.8711 13.3037 20.8711H8.22974C7.92102 20.8711 7.72868 20.5362 7.88423 20.2696L10.4212 15.9204Z" fill="currentColor"/> }.into_any(),
          view! { <path d="M15.4981 13.186C15.6505 12.9117 16.0451 12.9117 16.1975 13.186L20.1368 20.2769C20.2849 20.5435 20.0922 20.8711 19.7872 20.8711H11.9084C11.6034 20.8711 11.4107 20.5435 11.5588 20.2769L15.4981 13.186Z" fill="currentColor"/> }.into_any(),
          view! { <path d="M11.8603 11.3997C11.8603 12.286 11.1418 13.0045 10.2555 13.0045C9.36924 13.0045 8.65076 12.286 8.65076 11.3997C8.65076 10.5134 9.36924 9.79492 10.2555 9.79492C11.1418 9.79492 11.8603 10.5134 11.8603 11.3997Z" fill="currentColor"/> }.into_any(),
        ]),
        "markdown" => (true, vec![view! { <path d="M8.7588 19.5V14.6H9.8998L11.9298 17.932H11.3278L13.3018 14.6H14.4428L14.4568 19.5H13.1828L13.1688 16.539H13.3858L11.9088 19.017H11.2928L9.7738 16.539H10.0398V19.5H8.7588ZM15.4375 19.5V14.6H17.7545C18.2958 14.6 18.7718 14.7003 19.1825 14.901C19.5932 15.1017 19.9128 15.384 20.1415 15.748C20.3748 16.112 20.4915 16.546 20.4915 17.05C20.4915 17.5493 20.3748 17.9833 20.1415 18.352C19.9128 18.716 19.5932 18.9983 19.1825 19.199C18.7718 19.3997 18.2958 19.5 17.7545 19.5H15.4375ZM16.8235 18.394H17.6985C17.9785 18.394 18.2212 18.3427 18.4265 18.24C18.6365 18.1327 18.7998 17.9787 18.9165 17.778C19.0332 17.5727 19.0915 17.33 19.0915 17.05C19.0915 16.7653 19.0332 16.5227 18.9165 16.322C18.7998 16.1213 18.6365 15.9697 18.4265 15.867C18.2212 15.7597 17.9785 15.706 17.6985 15.706H16.8235V18.394Z" fill="currentColor"/> }.into_any()]),
        "pdf" => (true, vec![view! { <path d="M6.80616 19.5V14.6H9.04616C9.49416 14.6 9.87916 14.6723 10.2012 14.817C10.5278 14.9617 10.7798 15.1717 10.9572 15.447C11.1345 15.7177 11.2232 16.0397 11.2232 16.413C11.2232 16.7817 11.1345 17.1013 10.9572 17.372C10.7798 17.6427 10.5278 17.8527 10.2012 18.002C9.87916 18.1467 9.49416 18.219 9.04616 18.219H7.57616L8.19216 17.617V19.5H6.80616ZM8.19216 17.764L7.57616 17.127H8.96216C9.2515 17.127 9.46616 17.064 9.60616 16.938C9.75083 16.812 9.82316 16.637 9.82316 16.413C9.82316 16.1843 9.75083 16.007 9.60616 15.881C9.46616 15.755 9.2515 15.692 8.96216 15.692H7.57616L8.19216 15.055V17.764ZM11.8989 19.5V14.6H14.2159C14.7573 14.6 15.2333 14.7003 15.6439 14.901C16.0546 15.1017 16.3743 15.384 16.6029 15.748C16.8363 16.112 16.9529 16.546 16.9529 17.05C16.9529 17.5493 16.8363 17.9833 16.6029 18.352C16.3743 18.716 16.0546 18.9983 15.6439 19.199C15.2333 19.3997 14.7573 19.5 14.2159 19.5H11.8989ZM13.2849 18.394H14.1599C14.4399 18.394 14.6826 18.3427 14.8879 18.24C15.0979 18.1327 15.2613 17.9787 15.3779 17.778C15.4946 17.5727 15.5529 17.33 15.5529 17.05C15.5529 16.7653 15.4946 16.5227 15.3779 16.322C15.2613 16.1213 15.0979 15.9697 14.8879 15.867C14.6826 15.7597 14.4399 15.706 14.1599 15.706H13.2849V18.394ZM17.6821 19.5V14.6H21.5251V15.671H19.0681V19.5H17.6821ZM18.9701 17.82V16.749H21.2311V17.82H18.9701Z" fill="currentColor"/> }.into_any()]),
        "ppt" => (true, vec![view! { <path d="M11.0132 20.5V13.5H14.2132C14.8532 13.5 15.4032 13.6033 15.8632 13.81C16.3299 14.0167 16.6899 14.3167 16.9432 14.71C17.1966 15.0967 17.3232 15.5567 17.3232 16.09C17.3232 16.6167 17.1966 17.0733 16.9432 17.46C16.6899 17.8467 16.3299 18.1467 15.8632 18.36C15.4032 18.5667 14.8532 18.67 14.2132 18.67H12.1132L12.9932 17.81V20.5H11.0132ZM12.9932 18.02L12.1132 17.11H14.0932C14.5066 17.11 14.8132 17.02 15.0132 16.84C15.2199 16.66 15.3232 16.41 15.3232 16.09C15.3232 15.7633 15.2199 15.51 15.0132 15.33C14.8132 15.15 14.5066 15.06 14.0932 15.06H12.1132L12.9932 14.15V18.02Z" fill="currentColor"/> }.into_any()]),
        "video" => (false, vec![view! { <path d="M17.5 14.634C18.1667 15.0189 18.1667 15.9811 17.5 16.366L11.5 19.8301C10.8333 20.215 10 19.7339 10 18.9641L10 12.0359C10 11.2661 10.8333 10.785 11.5 11.1699L17.5 14.634Z" fill="currentColor"/> }.into_any()]),
        "word" => (true, vec![view! { <path d="M10.5118 20.5L8.24179 13.5H10.2818L12.1918 19.56H11.1618L13.1718 13.5H14.9918L16.8918 19.56H15.9018L17.8718 13.5H19.7618L17.4918 20.5H15.3718L13.7518 15.35H14.3218L12.6318 20.5H10.5118Z" fill="currentColor"/> }.into_any()]),
        _ => return None,
    };
    let transform = if large {
        "translate(14 16) scale(1.22) translate(-14 -16)"
    } else {
        "translate(14 16) scale(1.12) translate(-14 -16)"
    };
    Some(view! { <g color="var(--dsw-static-neutral-00)" data-file-type-mark transform=transform>{paths.into_iter().collect_view()}</g> }.into_any())
}

fn sidebar_file_type_icon(name: &str, size: u32) -> AnyView {
    let lower = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase();
    let extension = lower
        .rsplit_once('.')
        .map(|(_, extension)| extension)
        .unwrap_or("");
    let kind = if matches!(lower.as_str(), "readme" | "changelog" | "contributing") {
        "markdown"
    } else if matches!(extension, "md" | "mdx" | "markdown") {
        "markdown"
    } else if matches!(
        extension,
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "svg"
            | "webp"
            | "avif"
            | "bmp"
            | "ico"
            | "tif"
            | "tiff"
            | "heic"
            | "heif"
    ) {
        "image"
    } else if matches!(
        extension,
        "xls"
            | "xlsx"
            | "xlsm"
            | "xlsb"
            | "xlt"
            | "xltx"
            | "xltm"
            | "ods"
            | "ots"
            | "fods"
            | "numbers"
            | "csv"
            | "tsv"
    ) {
        "excel"
    } else if matches!(extension, "doc" | "docx" | "rtf" | "odt" | "pages") {
        "word"
    } else if matches!(extension, "ppt" | "pptx" | "key") {
        "ppt"
    } else if extension == "pdf" {
        "pdf"
    } else if matches!(extension, "html" | "htm") {
        "html"
    } else if matches!(
        extension,
        "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" | "mpg" | "mpeg"
    ) {
        "video"
    } else if matches!(
        extension,
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "json"
            | "css"
            | "scss"
            | "sass"
            | "less"
            | "vue"
            | "svelte"
            | "astro"
            | "py"
            | "sh"
            | "bash"
            | "zsh"
            | "bat"
            | "cmd"
            | "toml"
            | "yaml"
            | "yml"
            | "xml"
            | "java"
            | "go"
            | "c"
            | "cc"
            | "cpp"
            | "h"
            | "hpp"
            | "cs"
            | "rb"
            | "php"
            | "swift"
            | "kt"
            | "sql"
    ) {
        "code"
    } else {
        "other"
    };
    let color = match kind {
        "markdown" => "rgb(65,118,230)",
        "image" => "rgb(139,118,246)",
        "excel" => "rgb(34,197,94)",
        "word" => "rgb(86,134,254)",
        "ppt" => "rgb(245,158,11)",
        "pdf" => "rgb(236,19,19)",
        "html" => "rgb(65,118,230)",
        "video" => "rgb(139,118,246)",
        "code" => "rgb(65,118,230)",
        _ => "rgb(207,211,214)",
    };
    view! {
      <svg width=size height=size viewBox="0 0 28 28" fill="none" aria-hidden="true">
        <path d="M8.48924 28H19.5108C21.6479 28 22.7165 28 23.5594 27.6509C24.6833 27.1853 25.5762 26.2924 26.0417 25.1685C26.3909 24.3256 26.3909 23.257 26.3909 21.1199V8.79443C26.3909 8.32877 26.3909 8.09593 26.3471 7.87507C26.2887 7.58058 26.173 7.30042 26.0067 7.05048C25.882 6.86303 25.7177 6.69799 25.3893 6.36792L20.0611 1.01354C19.7304 0.681235 19.5651 0.515081 19.3769 0.38885C19.126 0.220541 18.8443 0.103463 18.5481 0.0443412C18.3259 0 18.0915 0 17.6226 0H8.48924C6.35209 0 5.28351 0 4.4406 0.349145C3.31672 0.814671 2.4238 1.70759 1.95828 2.83147C1.60913 3.67438 1.60913 4.74296 1.60913 6.88011V21.1199C1.60913 23.257 1.60913 24.3256 1.95828 25.1685C2.4238 26.2924 3.31672 27.1853 4.4406 27.6509C5.28351 28 6.35209 28 8.48924 28Z" fill=color/>
        {if kind == "other" {
          view! { <path d="M26.3909 7.37445L19.0525 0V3.77445C19.0525 4.89271 19.0525 5.45184 19.2352 5.89289C19.4788 6.48096 19.946 6.94818 20.5341 7.19176C20.9751 7.37445 21.5342 7.37445 22.6525 7.37445H26.3909Z" fill="var(--dsw-static-neutral-400)"/> }.into_any()
        } else {
          view! { <path d="M26.3909 7.37445L19.0525 0V3.77445C19.0525 4.89271 19.0525 5.45184 19.2352 5.89289C19.4788 6.48096 19.946 6.94818 20.5341 7.19176C20.9751 7.37445 21.5342 7.37445 22.6525 7.37445H26.3909Z" fill="var(--dsw-static-neutral-00)" fill-opacity=".7"/> }.into_any()
        }}
        {file_type_mark(kind)}
      </svg>
    }.into_any()
}
fn state_dot(state: &'static str) -> impl IntoView {
    if state == "ongoing" {
        view! { <svg class="sd-spinner" data-state="ongoing" width="14" height="14" viewBox="0 0 24 24" aria-hidden="true"><g class="sd-spinnerMotion"><circle class="sd-spinnerTrack" cx="12" cy="12" r="9.5"></circle><circle class="sd-spinnerArc" cx="12" cy="12" r="9.5"></circle></g></svg> }.into_any()
    } else {
        view! { <span class="sd-dot" data-state=state aria-hidden="true"></span> }.into_any()
    }
}
/// Exact oracle `folder-open` regular artwork (ui-primitives icons/artwork.ts).
fn folder_open_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M2.55912 7.93683C2.67584 7.49906 3.0723 7.19446 3.52536 7.19446H13.6491C14.3061 7.19446 14.7846 7.81725 14.6153 8.45209L13.4411 12.856C13.3244 13.2938 12.9279 13.5984 12.4748 13.5984H2.35113C1.69411 13.5984 1.21562 12.9756 1.38489 12.3407L2.55912 7.93683Z" fill="currentColor" opacity="0.16"></path><path d="M13.6491 6.69446C14.6346 6.69453 15.3522 7.62895 15.0983 8.58118L13.9245 12.9845C13.7494 13.6412 13.1539 14.0988 12.4743 14.0988H2.35126C1.36574 14.0988 0.648153 13.1643 0.902044 12.212L2.07587 7.80774C2.25102 7.15128 2.84567 6.69455 3.52509 6.69446H13.6491ZM3.52509 7.69446C3.29865 7.69455 3.10004 7.84674 3.04169 8.06555L1.86786 12.4698C1.78345 12.7872 2.02285 13.0988 2.35126 13.0988H12.4743C12.7007 13.0988 12.8992 12.9463 12.9577 12.7277L14.1325 8.32336C14.2171 8.00598 13.9776 7.69453 13.6491 7.69446H3.52509Z" fill="currentColor"></path><path d="M4.7666 1.90137C5.13227 1.90144 5.48571 2.03525 5.75977 2.27734L7.27246 3.61328C7.36379 3.69382 7.48174 3.73828 7.60352 3.73828H12.3994C13.2276 3.73841 13.8993 4.41005 13.8994 5.23828V6.7168C13.8183 6.70327 13.735 6.69436 13.6494 6.69434H12.8994V5.23828C12.8993 4.96233 12.6754 4.73841 12.3994 4.73828H7.60352C7.23781 4.73828 6.88446 4.60438 6.61035 4.3623L5.09766 3.02637C5.00636 2.94576 4.88838 2.90144 4.7666 2.90137H2.0498C1.77366 2.90137 1.5498 3.12523 1.5498 3.40137V9.78223L0.902344 12.2119C0.648452 13.1642 1.36604 14.0986 2.35156 14.0986H2.0498C1.2214 14.0986 0.549838 13.427 0.549805 12.5986V3.40137C0.549805 2.57294 1.22138 1.90137 2.0498 1.90137H4.7666Z" fill="currentColor"></path></svg> }
}

/// Exact oracle `folder-open-outline` regular artwork; ui-open-in-app registers
/// it as the `open-in-app.reveal` context-menu icon.
fn folder_open_outline_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M12.3994 13.5986H2.04956C1.49728 13.5986 1.04956 13.1509 1.04956 12.5986V3.40137C1.04956 2.84908 1.49728 2.40137 2.04956 2.40137H4.76632C5.01016 2.40137 5.24561 2.49046 5.42836 2.6519L6.94088 3.98799C7.12364 4.14943 7.35908 4.23852 7.60293 4.23852H12.3994C12.9517 4.23852 13.3994 4.68624 13.3994 5.23852V7.16991" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.55911 7.93683C2.67584 7.49906 3.07229 7.19446 3.52536 7.19446H13.6491C14.3061 7.19446 14.7846 7.81725 14.6153 8.45209L13.4411 12.856C13.3244 13.2938 12.9279 13.5984 12.4748 13.5984H2.35113C1.69411 13.5984 1.21562 12.9756 1.38489 12.3407L2.55911 7.93683Z" stroke="currentColor"></path></svg> }
}

fn folder_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M1.50439 3.11059C1.50439 2.55831 1.95211 2.1106 2.50439 2.1106H5.43389C5.67773 2.1106 5.91318 2.19969 6.09593 2.36113L7.71649 3.79265C7.89924 3.95409 8.1347 4.04319 8.3785 4.04319H13.4958C14.0481 4.04319 14.4958 4.4909 14.4958 5.04319V12.8894C14.4958 13.4417 14.0481 13.8894 13.4958 13.8894H2.50439C1.95211 13.8894 1.50439 13.4417 1.50439 12.8894V4.04319V3.11059Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M3.63501 7.66614H12.3647" stroke="currentColor"></path></svg> }
}

fn colored_folder_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 28 28" fill="none" aria-hidden="true"><path d="M2.80078 10.2112C2.80078 9.52802 2.80078 9.18642 2.85314 8.866C2.98648 8.05 3.36942 7.29538 3.94925 6.70595C4.17694 6.4745 4.45264 6.2728 5.00404 5.86939C5.29197 5.65874 5.43594 5.55342 5.58711 5.46632C5.97089 5.24521 6.39638 5.10618 6.83667 5.05803C7.01011 5.03906 7.18849 5.03906 7.54524 5.03906H11.6543C12.4669 5.03906 12.8732 5.03906 13.2599 5.13697C13.3882 5.16945 13.5143 5.20986 13.6375 5.25795C14.0091 5.40294 14.3398 5.63902 15.0012 6.1112L16.2632 7.01224C16.5526 7.21881 16.6972 7.3221 16.8598 7.38553C16.9137 7.40657 16.9689 7.42425 17.025 7.43846C17.1942 7.4813 17.372 7.4813 17.7275 7.4813H19.8008C22.0506 7.4813 23.1755 7.4813 23.9641 8.05425C24.2188 8.23928 24.4428 8.46326 24.6278 8.71794C25.2008 9.50654 25.2008 10.6315 25.2008 12.8813V18.7283C25.2008 20.9781 25.2008 22.1031 24.6278 22.8917C24.4428 23.1463 24.2188 23.3703 23.9641 23.5554C23.1755 24.1283 22.0506 24.1283 19.8008 24.1283H8.20077C5.95094 24.1283 4.82602 24.1283 4.03743 23.5554C3.78274 23.3703 3.55877 23.1463 3.37373 22.8917C2.80078 22.1031 2.80078 20.9781 2.80078 18.7283V10.2112Z" fill="rgb(247,173,49)"/><path d="M6.31445 13.0693H21.6893" stroke="white" stroke-width="2.38" transform="translate(14 13.0693) scale(1.12) translate(-14 -13.0693)"/></svg> }
}
fn send_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" aria-hidden="true"><path d="M8.3125 0.980183C8.66767 1.0531 8.97902 1.20418 9.2627 1.43233C9.48724 1.61297 9.73029 1.85793 9.97949 2.10714L14.707 6.83468L13.293 8.24874L9 3.95577V15.0417H7V3.95577L2.70703 8.24874L1.29297 6.83468L6.02051 2.10714C6.26971 1.85793 6.51277 1.61297 6.7373 1.43233C6.97662 1.23986 7.28445 1.04402 7.6875 0.980183C7.8973 0.947006 8.1031 0.95516 8.3125 0.980183Z" fill="currentColor"></path></svg> }
}

fn stop_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M12.5 2.5H3.5C2.94772 2.5 2.5 2.94772 2.5 3.5V12.5C2.5 13.0523 2.94772 13.5 3.5 13.5H12.5C13.0523 13.5 13.5 13.0523 13.5 12.5V3.5C13.5 2.94772 13.0523 2.5 12.5 2.5Z" fill="currentColor"></path></svg> }
}

fn sending_icon(size: u32) -> impl IntoView {
    view! { <svg class="ib-sendingSpinner" width=size height=size viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-opacity="0.35" stroke-width="2"></circle><path d="M8 2a6 6 0 0 1 6 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"></path></svg> }
}
/// Hover swim morph targets from the oracle `EmptyHero.tsx`: the resting
/// FISH_PATH with weighted regional deformation baked in, emitted with the
/// same command structure so SMIL can interpolate `d` between them.
const HERO_SWIM_UP_PATH: &str = "M22.403 0.567C22.145 0.477 22.068 0.718 21.939 0.85C21.895 0.893 21.86 0.947 21.824 0.997C21.515 1.421 21.13 1.721 20.591 1.77C19.829 1.867 19.221 2.244 18.712 2.958C18.535 2.227 18.116 1.839 17.516 1.626C17.203 1.506 16.887 1.379 16.663 1.064C16.508 0.839 16.462 0.581 16.383 0.329C16.332 0.176 16.283 0.02 16.121 -0.002C15.944 -0.029 15.875 0.133 15.805 0.269C15.52 0.822 15.408 1.43 15.42 2.046C15.449 3.432 16.031 4.532 17.202 5.274C17.337 5.356 17.374 5.445 17.335 5.582C17.261 5.862 17.169 6.134 17.086 6.413C17.032 6.59 16.952 6.63 16.764 6.558C16.118 6.301 15.562 5.909 15.074 5.433C14.248 4.633 13.5 3.751 12.568 3.06C12.349 2.898 12.13 2.748 11.903 2.605C10.952 1.682 12.028 0.923 12.277 0.833C12.537 0.739 12.367 0.416 11.526 0.42C10.684 0.424 9.914 0.706 8.933 1.081C8.789 1.138 8.638 1.179 8.484 1.213C7.593 1.044 6.668 1.006 5.702 1.115C3.883 1.318 2.43 2.178 1.362 3.646C0.079 5.41 -0.223 7.415 0.147 9.506C0.535 11.71 1.66 13.535 3.389 14.962C5.181 16.441 7.246 17.166 9.601 17.027C11.032 16.944 12.624 16.753 14.421 15.232C14.874 15.458 15.35 15.548 16.138 15.615C16.746 15.672 17.331 15.585 17.784 15.491C18.493 15.341 18.444 14.684 18.188 14.564C16.108 13.595 16.565 13.989 16.15 13.67C17.206 12.42 18.82 10.198 19.363 7.086C19.421 6.709 19.484 6.171 19.469 5.866C19.458 5.681 19.493 5.604 19.681 5.556C20.199 5.412 20.691 5.172 21.125 4.806C22.366 3.824 22.758 2.554 22.708 1.1C22.7 0.878 22.649 0.654 22.403 0.567ZM11.175 14.451C9.159 12.726 8.182 12.088 7.778 12.067C7.401 12.047 7.469 12.505 7.552 12.807C7.639 13.103 7.752 13.313 7.91 13.581C8.02 13.758 8.095 14.01 7.801 14.16C7.152 14.487 6.023 13.806 5.97 13.772C4.657 12.85 3.559 11.766 2.785 10.369C2.037 9.025 1.603 7.583 1.532 6.044C1.513 5.672 1.622 5.541 1.992 5.473C2.479 5.383 2.981 5.364 3.468 5.436C5.525 5.736 7.276 6.675 8.744 8.323C9.582 9.299 10.216 10.425 10.869 11.496C11.563 12.592 12.31 13.603 13.262 14.414C13.598 14.696 13.866 14.91 14.123 15.068C13.349 15.154 12.058 15.167 11.175 14.452L11.175 14.451ZM12.141 8.26C12.141 8.095 12.273 7.963 12.439 7.963C12.476 7.963 12.511 7.971 12.541 7.982C12.582 7.997 12.62 8.019 12.65 8.053C12.704 8.106 12.733 8.181 12.733 8.26C12.733 8.425 12.601 8.556 12.435 8.556C12.27 8.556 12.141 8.425 12.141 8.26ZM15.142 9.799C14.949 9.878 14.757 9.945 14.572 9.953C14.284 9.968 13.972 9.851 13.802 9.709C13.537 9.487 13.348 9.363 13.27 8.977C13.236 8.812 13.255 8.556 13.284 8.41C13.352 8.094 13.277 7.892 13.055 7.708C12.873 7.558 12.643 7.516 12.39 7.516C12.296 7.516 12.209 7.475 12.145 7.441C12.039 7.389 11.952 7.257 12.035 7.096C12.062 7.043 12.19 6.916 12.22 6.893C12.563 6.698 12.96 6.762 13.326 6.908C13.665 7.047 13.922 7.302 14.292 7.663C14.669 8.098 14.738 8.218 14.953 8.545C15.123 8.801 15.277 9.063 15.383 9.364C15.447 9.551 15.364 9.705 15.142 9.799Z";
const HERO_SWIM_DOWN_PATH: &str = "M23.271 2.216C23.039 2.071 22.91 2.287 22.755 2.388C22.703 2.42 22.656 2.464 22.61 2.505C22.214 2.848 21.771 3.054 21.225 2.956C20.412 2.784 19.68 2.919 19.005 3.435C18.92 2.663 18.493 2.157 17.808 1.798C17.446 1.621 17.08 1.449 16.83 1.111C16.656 0.872 16.611 0.612 16.524 0.354C16.469 0.198 16.414 0.039 16.223 0.009C16.017 -0.024 15.936 0.137 15.856 0.271C15.539 0.822 15.418 1.43 15.429 2.046C15.454 3.432 16.041 4.538 17.196 5.36C17.325 5.456 17.356 5.547 17.312 5.674C17.229 5.936 17.134 6.191 17.051 6.454C16.999 6.623 16.921 6.659 16.738 6.58C16.107 6.306 15.56 5.909 15.074 5.433C14.248 4.633 13.5 3.751 12.568 3.06C12.349 2.898 12.13 2.748 11.903 2.605C10.952 1.682 12.028 0.923 12.277 0.833C12.537 0.739 12.367 0.416 11.526 0.42C10.684 0.424 9.914 0.706 8.933 1.081C8.789 1.138 8.638 1.179 8.484 1.213C7.593 1.044 6.668 1.006 5.702 1.115C3.883 1.318 2.43 2.178 1.362 3.646C0.079 5.41 -0.223 7.415 0.147 9.506C0.535 11.71 1.66 13.535 3.389 14.962C5.181 16.441 7.246 17.166 9.601 17.027C11.032 16.944 12.624 16.753 14.421 15.232C14.874 15.458 15.35 15.548 16.138 15.615C16.746 15.672 17.331 15.585 17.784 15.491C18.493 15.341 18.444 14.684 18.188 14.564C16.108 13.595 16.565 13.989 16.15 13.67C17.206 12.42 18.82 10.198 19.278 7.246C19.318 6.948 19.375 6.534 19.371 6.293C19.371 6.145 19.411 6.092 19.597 6.098C20.113 6.109 20.619 6.051 21.096 5.891C22.503 5.375 23.169 4.232 23.448 2.804C23.49 2.586 23.491 2.356 23.271 2.216ZM11.175 14.49C9.159 13.005 8.182 12.567 7.778 12.621C7.401 12.673 7.469 13.087 7.552 13.354C7.639 13.619 7.752 13.797 7.91 14.024C8.02 14.175 8.095 14.406 7.801 14.609C7.152 15.063 6.023 14.63 5.97 14.609C4.657 13.941 3.559 12.965 2.785 11.569C2.037 10.225 1.603 8.783 1.532 7.244C1.513 6.872 1.622 6.741 1.992 6.673C2.479 6.583 2.981 6.564 3.468 6.636C5.525 6.936 7.276 7.843 8.744 9.163C9.582 9.888 10.216 10.783 10.869 11.679C11.563 12.659 12.31 13.617 13.262 14.415C13.598 14.696 13.866 14.91 14.123 15.068C13.349 15.155 12.058 15.177 11.175 14.491L11.175 14.49ZM12.141 8.26C12.141 8.095 12.273 7.963 12.439 7.963C12.476 7.963 12.511 7.971 12.541 7.982C12.582 7.997 12.62 8.019 12.65 8.053C12.704 8.106 12.733 8.181 12.733 8.26C12.733 8.425 12.601 8.556 12.435 8.556C12.27 8.556 12.141 8.425 12.141 8.26ZM15.142 9.799C14.949 9.878 14.757 9.945 14.572 9.953C14.284 9.968 13.972 9.851 13.802 9.709C13.537 9.487 13.348 9.363 13.27 8.977C13.236 8.812 13.255 8.556 13.284 8.41C13.352 8.094 13.277 7.892 13.055 7.708C12.873 7.558 12.643 7.516 12.39 7.516C12.296 7.516 12.209 7.475 12.145 7.441C12.039 7.389 11.952 7.257 12.035 7.096C12.062 7.043 12.19 6.916 12.22 6.893C12.563 6.698 12.96 6.762 13.326 6.908C13.665 7.047 13.922 7.302 14.292 7.663C14.669 8.098 14.738 8.218 14.953 8.545C15.123 8.801 15.277 9.063 15.383 9.364C15.447 9.551 15.364 9.705 15.142 9.799Z";

fn fish(size: u32, class: &'static str) -> impl IntoView {
    // Oracle FishLogo: viewBox 0 0 23.16 17.04, height = size * 17.04 / 23.16.
    let height = (size as f64 * 17.04) / 23.16;
    view! { <svg class=class width=size height=format!("{height}") viewBox="0 0 23.16 17.04" fill="none" aria-hidden="true"><path d=FISH_PATH fill="currentColor"></path></svg> }
}

/// Oracle `HeroFish`: static at rest; hovering swims the fish in place — the
/// body morphs through the tail-up and tail-down targets on a 1.6s period via
/// SMIL `d` interpolation while CSS sways the whole mark.
fn hero_fish(size: u32, class: &'static str, hovering: bool) -> impl IntoView {
    let height = (size as f64 * 17.04) / 23.16;
    // inner_html: the SMIL `<animate>` must parse in the SVG namespace; the
    // oracle mounts it only for the hover, so the morph restarts per entry.
    let inner = if hovering {
        format!(
            "<path d=\"{FISH_PATH}\" fill=\"currentColor\"><animate attributeName=\"d\" values=\"{FISH_PATH};{HERO_SWIM_UP_PATH};{FISH_PATH};{HERO_SWIM_DOWN_PATH};{FISH_PATH}\" keyTimes=\"0;0.35;0.55;0.75;1\" calcMode=\"spline\" keySplines=\"0.45 0 0.55 1;0.45 0 0.55 1;0.45 0 0.55 1;0.45 0 0.55 1\" dur=\"1.6s\" repeatCount=\"indefinite\"></animate></path>"
        )
    } else {
        format!("<path d=\"{FISH_PATH}\" fill=\"currentColor\"></path>")
    };
    view! {
      <svg class=class width=size height=format!("{height}") viewBox="0 0 23.16 17.04" fill="none" aria-hidden="true" inner_html=inner></svg>
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WorkspaceRow {
    id: String,
    title: String,
    path: String,
    created_at: String,
}

fn workspace_label(row: &WorkspaceRow) -> String {
    if row.title == "default-workspace" {
        return "Default workspace".to_owned();
    }
    if !row.title.is_empty() {
        return row.title.clone();
    }
    row.path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(row.path.as_str())
        .to_owned()
}

async fn unary_call(endpoint: &str, args: Value) -> Result<Value, String> {
    unary_call_with_signal(endpoint, args, None).await
}

async fn unary_call_with_signal(
    endpoint: &str,
    args: Value,
    signal: Option<&web_sys::AbortSignal>,
) -> Result<Value, String> {
    unary_call_detailed(endpoint, args, signal)
        .await
        .map_err(|(_, message)| message)
}

async fn unary_call_detailed(
    endpoint: &str,
    args: Value,
    signal: Option<&web_sys::AbortSignal>,
) -> Result<Value, (Option<String>, String)> {
    let body = json!({
        "type": "client-request",
        "rpcId": format!("browser-{}", Uuid::new_v4()),
        "method": endpoint,
        "payload": { "args": args },
    })
    .to_string();
    let response = Request::post(&format!("/api/{endpoint}"))
        .header("content-type", "application/json")
        .abort_signal(signal)
        .body(body)
        .map_err(|error| (None, error.to_string()))?
        .send()
        .await
        .map_err(|error| (None, error.to_string()))?;
    let text = response
        .text()
        .await
        .map_err(|error| (None, error.to_string()))?;
    let envelope: Value = serde_json::from_str(&text).map_err(|error| (None, error.to_string()))?;
    let result = envelope
        .get("result")
        .ok_or_else(|| (None, "server response omitted result".to_owned()))?;
    if result.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(result.get("value").cloned().unwrap_or(Value::Null))
    } else {
        let error = &result["error"];
        Err((
            error["code"].as_str().map(str::to_owned),
            error["message"]
                .as_str()
                .unwrap_or("Remote invocation failed")
                .to_owned(),
        ))
    }
}

fn parse_workspace_view(workspace: &Value) -> Option<WorkspaceRow> {
    let id = workspace.get("workspaceId")?.as_str()?.to_owned();
    let path = workspace.get("path")?.as_str()?.to_owned();
    let title = workspace
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let created_at = workspace
        .get("createdAt")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some(WorkspaceRow {
        id,
        title,
        path,
        created_at,
    })
}

fn parse_workspace(value: &Value) -> Option<WorkspaceRow> {
    parse_workspace_view(value.get("workspace")?)
}

const WORKSPACE_VIEW_STORAGE_KEY: &str = "dsh.workspace.view.v5";
const TERMINAL_SHELL_STORAGE_KEY: &str = "dsh.terminal.shell";

fn browser_local_storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|window| window.local_storage().ok().flatten())
}

fn load_terminal_shell_preference() -> String {
    browser_local_storage()
        .and_then(|storage| storage.get_item(TERMINAL_SHELL_STORAGE_KEY).ok().flatten())
        .unwrap_or_default()
}

fn remember_terminal_shell_preference(path: &str) {
    if let Some(storage) = browser_local_storage() {
        let _ = storage.set_item(TERMINAL_SHELL_STORAGE_KEY, path);
    }
}

fn load_workspace_expansion() -> Vec<(String, bool)> {
    let Some(text) = browser_local_storage()
        .and_then(|storage| storage.get_item(WORKSPACE_VIEW_STORAGE_KEY).ok().flatten())
    else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    value
        .get("groupExpansion")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(key, expanded)| expanded.as_bool().map(|expanded| (key.clone(), expanded)))
        .take(MAX_WORKSPACES)
        .collect()
}

fn persist_workspace_expansion(rows: &[(String, bool)]) {
    let Some(storage) = browser_local_storage() else {
        return;
    };
    let mut value = storage
        .get_item(WORKSPACE_VIEW_STORAGE_KEY)
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    value["groupBy"] = value
        .get("groupBy")
        .cloned()
        .unwrap_or_else(|| json!("workspace"));
    value["orderBy"] = value
        .get("orderBy")
        .cloned()
        .unwrap_or_else(|| json!("updated"));
    value["sessionOrderByAccount"] = value
        .get("sessionOrderByAccount")
        .cloned()
        .unwrap_or_else(|| json!({}));
    value["archivedFilter"] = value
        .get("archivedFilter")
        .cloned()
        .unwrap_or_else(|| json!("default"));
    value["groupExpansion"] = rows
        .iter()
        .take(MAX_WORKSPACES)
        .map(|(key, expanded)| (key.clone(), Value::Bool(*expanded)))
        .collect::<serde_json::Map<String, Value>>()
        .into();
    let _ = storage.set_item(WORKSPACE_VIEW_STORAGE_KEY, &value.to_string());
}

fn workspace_expanded(rows: &[(String, bool)], workspace_id: &str) -> bool {
    rows.iter()
        .find(|(key, _)| key == workspace_id)
        .is_some_and(|(_, expanded)| *expanded)
}

fn set_workspace_expanded(state: ShellState, workspace_id: String, expanded: bool) {
    state.workspace_expansion.update(|rows| {
        if let Some((_, current)) = rows.iter_mut().find(|(key, _)| key == &workspace_id) {
            *current = expanded;
        } else if rows.len() < MAX_WORKSPACES {
            rows.push((workspace_id, expanded));
        }
        persist_workspace_expansion(rows);
    });
}

fn abbreviated_home_path(path: &str) -> String {
    if let Some(home) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
        .and_then(|element| element.get_attribute("data-home"))
    {
        if path == home {
            return "~".to_owned();
        }
        if let Some(rest) = path.strip_prefix(&format!("{home}/")) {
            return format!("~/{rest}");
        }
    }
    path.to_owned()
}

fn workspace_created_label(created_at: &str, locale: &str) -> String {
    let mut date = created_at.get(..10).unwrap_or(created_at).replace('-', "/");
    if created_at.len() >= 10 {
        let parts = created_at
            .get(..10)
            .unwrap_or_default()
            .split('-')
            .collect::<Vec<_>>();
        if parts.len() == 3 {
            date = copy_value(locale, "workspace:date.ymd")
                .replace("{y}", parts[0])
                .replace("{m}", parts[1].trim_start_matches('0'))
                .replace("{d}", parts[2].trim_start_matches('0'));
        }
    }
    let time = created_at
        .get(11..16)
        .map(|clock| format!("{date} {clock}"))
        .unwrap_or(date);
    copy_value(locale, "workspace:hover.created").replace("{time}", &time)
}

fn parse_string_list(value: &Value, key: &str, cap: usize) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(cap)
        .map(str::to_owned)
        .collect()
}

const COPY_JSON: &str = include_str!("shell_copy.json");
const MAX_WORKSPACES: usize = 256;
const MAX_MODEL_ROWS: usize = 256;
const MAX_PRESETS: usize = 128;
const MAX_DIRECTORY_ENTRIES: usize = 512;
const MAX_SESSION_ROWS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionRow {
    id: String,
    title: String,
    cwd: Option<String>,
    blank: bool,
    running: bool,
    updated_at: u64,
    parent_session_id: Option<String>,
    origin_subagent: bool,
    agent_preset: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct SessionMenuState {
    session_id: String,
    title: String,
    x: f64,
    y: f64,
}

/// Host-confirmed reading state for one Session (oracle `SessionReadState`
/// through the `sessionStatus/follow` baseline and replacement records).
#[derive(Clone, Debug, PartialEq, Eq)]
struct BrowserReadingRow {
    session_id: String,
    completed_turn: i64,
    read_turn: i64,
    manual_unread: bool,
}

impl BrowserReadingRow {
    /// Oracle `completionUnread` derivation: an explicit unread mark or a
    /// completion the read position has not reached.
    fn unread(&self) -> bool {
        self.manual_unread || self.completed_turn > self.read_turn
    }
}

#[derive(Clone, Debug, PartialEq)]
struct WorkspaceMenuState {
    workspace_id: String,
    title: String,
    x: f64,
    y: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct WorkspaceHoverCardState {
    workspace_id: String,
    title: String,
    path: String,
    created_at: String,
    left: f64,
    top: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WorkspaceDialogState {
    workspace_id: String,
    action: &'static str,
    title: String,
    draft: String,
    busy: bool,
    error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RenameDialogState {
    session_id: String,
    draft: String,
    busy: bool,
    error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionSearchHit {
    session_id: String,
    snippet: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ModelRow {
    provider: String,
    model: String,
    label: String,
    group: String,
    effort: Option<String>,
    effort_label: Option<String>,
    efforts: Vec<(String, String)>,
}

const MAX_COMPOSER_ATTACHMENTS: usize = 12;
const MAX_COMPOSER_DRAFT_BYTES: usize = 128 * 1024;
const MAX_COMPOSER_MENU_ITEMS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
enum BrowserAttachmentState {
    Uploading,
    Ready,
    Failed(String),
}

/// Clipboard payload and visual face of one atomic composer reference chip.
/// Only inserted rows are remembered; typed plain text stays plain text, as in
/// the oracle. The vector is session-local and strictly bounded.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ComposerReferenceToken {
    token: String,
    label: String,
    appearance: &'static str,
}

#[derive(Clone, Debug)]
struct BrowserAttachment {
    id: String,
    name: String,
    size: u64,
    image: bool,
    preview_url: Option<String>,
    receipt_id: Option<String>,
    state: BrowserAttachmentState,
    progress: u8,
    retry_file: Option<web_sys::File>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ComposerMenuItem {
    name: String,
    label: String,
    description: String,
    insert: String,
    section: Option<String>,
    kind: &'static str,
    action: &'static str,
}

/// Host-published slash command row (`commands/list`), the dynamic half of
/// the oracle command catalog; built-in faces are localized client-side.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SlashCommandDescriptor {
    name: String,
    description: String,
    has_input: bool,
    hint: Option<String>,
}

/// Host-published user-invocable skill row (`skills/list`). Skills deliberately
/// stay plain-text slash references: the Host pre-step boundary owns expansion.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SkillDescriptor {
    name: String,
    description: String,
    model_invocable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ComposerTriggerMenu {
    trigger: char,
    query: String,
    start: usize,
    items: Vec<ComposerMenuItem>,
    highlight: usize,
    pending: bool,
    generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BrowserModelSelection {
    provider: String,
    model: String,
    effort: Option<String>,
}

/// Wire view of the token-meter `contextPressure` projection. The occupancy
/// numerator is oracle-exact: `projectedTokens ?? pressureTokens`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BrowserContextPressure {
    pressure_tokens: Option<u64>,
    projected_tokens: Option<u64>,
    context_window: Option<u64>,
}

impl BrowserContextPressure {
    fn from_value(value: &Value) -> Option<Self> {
        value.is_object().then(|| Self {
            pressure_tokens: value.get("pressureTokens").and_then(Value::as_u64),
            projected_tokens: value.get("projectedTokens").and_then(Value::as_u64),
            context_window: value.get("contextWindow").and_then(Value::as_u64),
        })
    }

    fn occupancy(self) -> Option<(u64, u64)> {
        let used = self.projected_tokens.or(self.pressure_tokens)?;
        let context_window = self.context_window?;
        (context_window > 0).then_some((used, context_window))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BrowserSessionStats {
    turns: u64,
    steps: u64,
    llm_ms: u64,
    tool_ms: u64,
    ttft_ms: u64,
    ttft_steps: u64,
    decode_ms: u64,
    decode_tokens: u64,
}

impl BrowserSessionStats {
    fn from_value(value: &Value) -> Option<Self> {
        Some(Self {
            turns: value.get("turns")?.as_u64()?,
            steps: value.get("steps")?.as_u64()?,
            llm_ms: value
                .get("llmMs")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            tool_ms: value
                .get("toolMs")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            ttft_ms: value
                .get("ttftMs")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            ttft_steps: value
                .get("ttftSteps")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            decode_ms: value
                .get("decodeMs")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            decode_tokens: value
                .get("decodeTokens")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BrowserOpenStep {
    turn: u64,
    step: u64,
    start_time: i64,
    first_token_time: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct BrowserSessionStatsFold {
    stats: BrowserSessionStats,
    last_turn: Option<u64>,
    open_step: Option<BrowserOpenStep>,
    pending_calls: BTreeMap<String, i64>,
}

impl BrowserSessionStatsFold {
    fn seeded(stats: BrowserSessionStats) -> Self {
        Self {
            stats,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PresetRow {
    id: String,
    label: String,
    description: Option<String>,
    is_default: bool,
    broken: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PermissionRow {
    value: String,
    label: String,
    description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DirectoryEntry {
    name: String,
    path: String,
    hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DirectoryListing {
    path: String,
    crumbs: Vec<DirectoryEntry>,
    entries: Vec<DirectoryEntry>,
    truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SidebarFileEntry {
    name: String,
    kind: String,
    /// Slash-joined workspace-relative path. Root children have no parent prefix.
    path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SidebarFilesState {
    /// Root listing state: loading, ready, or error.
    status: String,
    /// Every listed workspace entry, flattened; hierarchy is derived from paths.
    entries: Vec<SidebarFileEntry>,
    error: Option<String>,
    query: String,
    show_hidden: bool,
    truncated: bool,
    expanded: Vec<String>,
    loaded: Vec<String>,
    loading: Vec<String>,
    directory_errors: Vec<(String, String)>,
    search_bar_open: bool,
    settings_open: bool,
    search_pending: bool,
    search_results: Vec<SidebarFileEntry>,
    search_error: Option<String>,
    search_truncated: bool,
    search_incomplete: bool,
    search_generation: u64,
    respect_gitignore: bool,
    rules: Vec<String>,
}

#[allow(dead_code)]
mod terminal_text {
    /// Whether a buffer is the normal scrollback buffer or the alternate application buffer.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum TerminalBufferKind {
        Normal,
        Alternate,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Cell {
        text: String,
        width: usize,
        continuation: bool,
    }

    impl Default for Cell {
        fn default() -> Self {
            Self {
                text: String::new(),
                width: 1,
                continuation: false,
            }
        }
    }

    /// One rendered terminal row. `wrapped` means this row continues the preceding logical line.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct TerminalBufferRow {
        cells: Vec<Cell>,
        pub wrapped: bool,
    }

    impl TerminalBufferRow {
        fn blank(cols: usize) -> Self {
            Self {
                cells: vec![Cell::default(); cols],
                wrapped: false,
            }
        }

        fn resize(&mut self, cols: usize) {
            self.cells.resize(cols, Cell::default());
        }

        /// Render this row without trimming cell padding.
        pub fn translate_to_string(&self) -> String {
            let mut output = String::new();
            for cell in &self.cells {
                if cell.continuation {
                    continue;
                }
                if cell.text.is_empty() {
                    output.push(' ');
                } else {
                    output.push_str(&cell.text);
                }
            }
            output
        }

        fn blank_text(&self) -> bool {
            self.cells
                .iter()
                .all(|cell| cell.continuation || cell.text.is_empty())
        }

        fn clear(&mut self) {
            for cell in &mut self.cells {
                *cell = Cell::default();
            }
            self.wrapped = false;
        }

        fn clear_range(&mut self, from: usize, to: usize) {
            let end = to.min(self.cells.len());
            for index in from.min(end)..end {
                self.cells[index] = Cell::default();
            }
        }
    }

    /// Dense terminal buffer row access used by the plain-text projection functions.
    pub struct TerminalBuffer<'a> {
        emulator: &'a TerminalEmulator,
        rows: &'a [TerminalBufferRow],
        /// Absolute index of row zero in this dense buffer after scrollback trimming.
        origin: usize,
        /// Number of viewport rows above the cursor viewport represented by `base_y`.
        base_y: usize,
        cursor_y: usize,
        kind: TerminalBufferKind,
    }

    impl TerminalBuffer<'_> {
        pub fn kind(&self) -> TerminalBufferKind {
            self.kind
        }

        pub fn len(&self) -> usize {
            self.rows.len()
        }

        pub fn is_empty(&self) -> bool {
            self.rows.is_empty()
        }

        pub fn base_y(&self) -> usize {
            self.base_y
        }

        pub fn cursor_y(&self) -> usize {
            self.cursor_y
        }

        pub fn row(&self, row: usize) -> Option<&TerminalBufferRow> {
            self.rows.get(row)
        }

        fn absolute_cursor(&self) -> usize {
            self.base_y + self.cursor_y
        }

        /// Private emulator access is held only to keep the buffer's lifetime tied to its terminal.
        #[allow(dead_code)]
        fn owner(&self) -> &TerminalEmulator {
            self.emulator
        }
    }

    /// Last buffer row that carries content: the cursor row or a later non-blank row.
    pub fn last_content_row(buffer: &TerminalBuffer<'_>) -> isize {
        if buffer.len() == 0 {
            return -1;
        }
        let mut row = buffer.len() as isize - 1;
        let cursor = buffer.absolute_cursor() as isize;
        while row > cursor {
            let Some(line) = buffer.row(row as usize) else {
                break;
            };
            if !line.blank_text() {
                break;
            }
            row -= 1;
        }
        row
    }

    /// First row of the logical line that holds the cursor.
    pub fn cursor_line_start(buffer: &TerminalBuffer<'_>) -> usize {
        let mut row = buffer.absolute_cursor();
        while row > 0 && buffer.row(row).is_some_and(|line| line.wrapped) {
            row -= 1;
        }
        row
    }

    /// Join wrapped rows into logical lines and trim each line's trailing cell padding.
    pub fn render_lines(buffer: &TerminalBuffer<'_>, from: usize, to: usize) -> Vec<String> {
        let mut lines = Vec::new();
        let mut current: Option<String> = None;
        let end = to.min(buffer.len());
        for row in from.min(end)..end {
            let Some(line) = buffer.row(row) else {
                continue;
            };
            if current.is_some() && line.wrapped {
                current
                    .as_mut()
                    .expect("current checked")
                    .push_str(&line.translate_to_string());
                continue;
            }
            if let Some(done) = current.replace(line.translate_to_string()) {
                lines.push(trim_terminal_padding(&done));
            }
        }
        if let Some(done) = current {
            lines.push(trim_terminal_padding(&done));
        }
        lines
    }

    fn trim_terminal_padding(text: &str) -> String {
        text.trim_end().to_owned()
    }

    fn is_variation_selector(character: char) -> bool {
        ('\u{fe00}'..='\u{fe0f}').contains(&character)
            || ('\u{e0100}'..='\u{e01ef}').contains(&character)
    }

    fn is_emoji_modifier(character: char) -> bool {
        ('\u{1f3fb}'..='\u{1f3ff}').contains(&character)
    }

    fn is_combining_mark(character: char) -> bool {
        ('\u{0300}'..='\u{036f}').contains(&character)
            || ('\u{1ab0}'..='\u{1aff}').contains(&character)
            || ('\u{1dc0}'..='\u{1dff}').contains(&character)
            || ('\u{20d0}'..='\u{20ff}').contains(&character)
            || ('\u{fe20}'..='\u{fe2f}').contains(&character)
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct BufferState {
        rows: Vec<TerminalBufferRow>,
        origin: usize,
        cursor_x: usize,
        cursor_y: usize,
        scroll_top: usize,
        scroll_bottom: usize,
    }

    impl BufferState {
        fn new(cols: usize, rows: usize) -> Self {
            Self {
                rows: (0..rows).map(|_| TerminalBufferRow::blank(cols)).collect(),
                origin: 0,
                cursor_x: 0,
                cursor_y: 0,
                scroll_top: 0,
                scroll_bottom: rows.saturating_sub(1),
            }
        }

        fn resize(&mut self, cols: usize, rows: usize) {
            for row in &mut self.rows {
                row.resize(cols);
            }
            let viewport = self.rows.len().saturating_sub(rows);
            let row_count = self.rows.len();
            self.rows.rotate_left(viewport.min(row_count));
            while self.rows.len() < rows {
                self.rows.push(TerminalBufferRow::blank(cols));
            }
            if self.rows.len() > rows {
                let remove = self.rows.len() - rows;
                self.rows.drain(..remove);
                self.origin += remove;
            }
            self.cursor_x = self.cursor_x.min(cols.saturating_sub(1));
            self.cursor_y = self.cursor_y.min(rows.saturating_sub(1));
            self.scroll_top = 0;
            self.scroll_bottom = rows.saturating_sub(1);
        }
    }

    /// A native bounded terminal emulator with an xterm-compatible plain-text projection.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct TerminalEmulator {
        cols: usize,
        rows: usize,
        scrollback: usize,
        normal: BufferState,
        alternate: BufferState,
        active: TerminalBufferKind,
        parser: ParserState,
        saved_cursor: Option<(usize, usize)>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum ParserState {
        Ground,
        Escape,
        Csi {
            params: String,
            private: bool,
            intermediate: String,
        },
        Osc {
            terminated_by_escape: bool,
        },
    }

    impl TerminalEmulator {
        pub fn new(cols: usize, rows: usize, scrollback: usize) -> Self {
            Self {
                cols,
                rows,
                scrollback,
                normal: BufferState::new(cols, rows),
                alternate: BufferState::new(cols, rows),
                active: TerminalBufferKind::Normal,
                parser: ParserState::Ground,
                saved_cursor: None,
            }
        }

        pub fn cols(&self) -> usize {
            self.cols
        }

        pub fn rows(&self) -> usize {
            self.rows
        }

        pub fn resize(&mut self, cols: usize, rows: usize) {
            self.cols = cols;
            self.rows = rows;
            self.normal.resize(cols, rows);
            self.alternate.resize(cols, rows);
        }

        pub fn active_kind(&self) -> TerminalBufferKind {
            self.active
        }

        pub fn buffer(&self) -> TerminalBuffer<'_> {
            let state = self.state();
            let base_y = state.rows.len().saturating_sub(self.rows);
            TerminalBuffer {
                emulator: self,
                rows: &state.rows,
                origin: state.origin,
                base_y,
                cursor_y: state.cursor_y,
                kind: self.active,
            }
        }

        /// Write decoded terminal output. The parser is incremental; incomplete sequences remain pending.
        pub fn write(&mut self, data: &str) {
            for character in data.chars() {
                self.feed(character);
            }
        }

        /// Serialize the active buffer in the plain form consumed by this crate's snapshot recovery.
        /// Control attributes are not currently present in the native cell representation, so the exact recovery
        /// payload is the screen text using terminal line separators.
        pub fn serialize(&self) -> String {
            let buffer = self.buffer();
            let end = last_content_row(&buffer);
            if end < 0 {
                return String::new();
            }
            render_lines(&buffer, 0, end as usize + 1).join("\n")
        }

        fn state(&self) -> &BufferState {
            match self.active {
                TerminalBufferKind::Normal => &self.normal,
                TerminalBufferKind::Alternate => &self.alternate,
            }
        }

        fn state_mut(&mut self) -> &mut BufferState {
            match self.active {
                TerminalBufferKind::Normal => &mut self.normal,
                TerminalBufferKind::Alternate => &mut self.alternate,
            }
        }

        fn feed(&mut self, character: char) {
            let state = std::mem::replace(&mut self.parser, ParserState::Ground);
            match (state, character) {
                (ParserState::Ground, '\u{1b}') => self.parser = ParserState::Escape,
                (ParserState::Ground, '\n' | '\u{0b}' | '\u{0c}') => {
                    self.linefeed();
                    self.parser = ParserState::Ground;
                }
                (ParserState::Ground, '\r') => {
                    self.state_mut().cursor_x = 0;
                    self.parser = ParserState::Ground;
                }
                (ParserState::Ground, '\x08') => {
                    let state = self.state_mut();
                    state.cursor_x = state.cursor_x.saturating_sub(1);
                    self.parser = ParserState::Ground;
                }
                (ParserState::Ground, '\t') => {
                    let cols = self.cols;
                    let state = self.state_mut();
                    state.cursor_x = ((state.cursor_x / 8) + 1)
                        .saturating_mul(8)
                        .min(cols.saturating_sub(1));
                    self.parser = ParserState::Ground;
                }
                (ParserState::Ground, character) if character.is_control() => {
                    self.parser = ParserState::Ground
                }
                (ParserState::Ground, character) => {
                    self.print(character);
                    self.parser = ParserState::Ground;
                }
                (ParserState::Escape, '[') => {
                    self.parser = ParserState::Csi {
                        params: String::new(),
                        private: false,
                        intermediate: String::new(),
                    }
                }
                (ParserState::Escape, ']') => {
                    self.parser = ParserState::Osc {
                        terminated_by_escape: false,
                    }
                }
                (ParserState::Escape, '7') => {
                    let state = self.state();
                    self.saved_cursor = Some((state.cursor_x, state.cursor_y));
                    self.parser = ParserState::Ground;
                }
                (ParserState::Escape, '8') => {
                    if let Some((x, y)) = self.saved_cursor {
                        let cols = self.cols;
                        let rows = self.rows;
                        let state = self.state_mut();
                        state.cursor_x = x.min(cols.saturating_sub(1));
                        state.cursor_y = y.min(rows.saturating_sub(1));
                    }
                    self.parser = ParserState::Ground;
                }
                (ParserState::Escape, 'D') => {
                    self.linefeed();
                    self.parser = ParserState::Ground;
                }
                (ParserState::Escape, 'E') => {
                    self.linefeed();
                    self.state_mut().cursor_x = 0;
                    self.parser = ParserState::Ground;
                }
                (ParserState::Escape, 'M') => {
                    self.reverse_index();
                    self.parser = ParserState::Ground;
                }
                (ParserState::Escape, 'c') => {
                    *self = TerminalEmulator::new(self.cols, self.rows, self.scrollback);
                }
                (ParserState::Escape, _) => self.parser = ParserState::Ground,
                (ParserState::Osc { .. }, '\x07') => self.parser = ParserState::Ground,
                (
                    ParserState::Osc {
                        terminated_by_escape: true,
                    },
                    '\\',
                ) => self.parser = ParserState::Ground,
                (ParserState::Osc { .. }, '\u{1b}') => {
                    self.parser = ParserState::Osc {
                        terminated_by_escape: true,
                    }
                }
                (ParserState::Osc { .. }, _) => {
                    self.parser = ParserState::Osc {
                        terminated_by_escape: false,
                    }
                }
                (
                    ParserState::Csi {
                        mut params,
                        mut private,
                        mut intermediate,
                    },
                    character,
                ) => {
                    if params.is_empty() && intermediate.is_empty() && character == '?' {
                        private = true;
                        self.parser = ParserState::Csi {
                            params,
                            private,
                            intermediate,
                        };
                    } else if character.is_ascii_digit() || character == ';' {
                        params.push(character);
                        self.parser = ParserState::Csi {
                            params,
                            private,
                            intermediate,
                        };
                    } else if (' '..='/').contains(&character) {
                        intermediate.push(character);
                        self.parser = ParserState::Csi {
                            params,
                            private,
                            intermediate,
                        };
                    } else {
                        self.apply_csi(&params, private, character);
                        self.parser = ParserState::Ground;
                    }
                }
            }
        }

        fn print(&mut self, character: char) {
            let width = char_width(character);
            let cols = self.cols;
            let rows_count = self.rows;
            if width == 0 {
                let state = self.state_mut();
                let row = state.cursor_y + state.rows.len().saturating_sub(rows_count);
                if state.cursor_x > 0 {
                    let cursor_x = state.cursor_x;
                    if let Some(cell) = state
                        .rows
                        .get_mut(row)
                        .and_then(|line| line.cells.get_mut(cursor_x - 1))
                    {
                        cell.text.push(character);
                    }
                }
                return;
            }
            if cols > 1 && self.state().cursor_x + width > cols {
                self.wrap_linefeed();
            }
            let state = self.state_mut();
            let viewport_start = state.rows.len().saturating_sub(rows_count);
            let row = viewport_start + state.cursor_y;
            if row >= state.rows.len() {
                state.rows.push(TerminalBufferRow::blank(cols));
            }
            let x = state.cursor_x.min(cols.saturating_sub(1));
            state.rows[row].cells[x] = Cell {
                text: character.to_string(),
                width,
                continuation: false,
            };
            if width == 2 && x + 1 < cols {
                state.rows[row].cells[x + 1] = Cell {
                    text: String::new(),
                    width: 0,
                    continuation: true,
                };
            }
            state.cursor_x += width;
        }

        fn wrap_linefeed(&mut self) {
            self.linefeed();
            let viewport_start = self.state().rows.len().saturating_sub(self.rows);
            let row = viewport_start + self.state().cursor_y;
            if let Some(line) = self.state_mut().rows.get_mut(row) {
                line.wrapped = true;
            }
            self.state_mut().cursor_x = 0;
        }

        fn linefeed(&mut self) {
            let bottom = self.state().scroll_bottom;
            if self.state().cursor_y == bottom {
                self.scroll_up(1);
            } else {
                let rows = self.rows;
                let state = self.state_mut();
                state.cursor_y = (state.cursor_y + 1).min(rows.saturating_sub(1));
            }
        }

        fn reverse_index(&mut self) {
            if self.state().cursor_y == self.state().scroll_top {
                self.scroll_down(1);
            } else {
                let state = self.state_mut();
                state.cursor_y = state.cursor_y.saturating_sub(1);
            }
        }

        fn scroll_up(&mut self, count: usize) {
            for _ in 0..count {
                let full_normal_screen = self.active == TerminalBufferKind::Normal
                    && self.state().scroll_top == 0
                    && self.state().scroll_bottom + 1 == self.rows;
                if full_normal_screen {
                    // In the normal buffer a full-screen scroll grows the dense row vector. The viewport is always
                    // the last `rows` rows, so the row leaving the top naturally becomes scrollback.
                    let cols = self.cols;
                    let capacity = self.rows + self.scrollback;
                    let state = self.state_mut();
                    state.rows.push(TerminalBufferRow::blank(cols));
                    let excess = state.rows.len().saturating_sub(capacity);
                    if excess > 0 {
                        state.rows.drain(..excess);
                        state.origin += excess;
                    }
                    continue;
                }
                let cols = self.cols;
                let rows_count = self.rows;
                let state = self.state_mut();
                let viewport_start = state.rows.len().saturating_sub(rows_count);
                let top = viewport_start + state.scroll_top;
                let bottom = viewport_start + state.scroll_bottom;
                if top < state.rows.len() && bottom < state.rows.len() && top <= bottom {
                    let removed = state.rows.remove(top);
                    drop(removed);
                    state.rows.insert(bottom, TerminalBufferRow::blank(cols));
                }
            }
        }

        fn scroll_down(&mut self, count: usize) {
            for _ in 0..count {
                let cols = self.cols;
                let rows_count = self.rows;
                let state = self.state_mut();
                let viewport_start = state.rows.len().saturating_sub(rows_count);
                let top = viewport_start + state.scroll_top;
                let bottom = viewport_start + state.scroll_bottom;
                if top < state.rows.len() && bottom < state.rows.len() && top <= bottom {
                    state.rows.remove(bottom);
                    state.rows.insert(top, TerminalBufferRow::blank(cols));
                }
            }
        }

        fn apply_csi(&mut self, params: &str, private: bool, final_character: char) {
            let values: Vec<usize> = params
                .split(';')
                .map(|part| part.parse::<usize>().unwrap_or(0))
                .collect();
            let at = |index: usize, default: usize| -> usize {
                values
                    .get(index)
                    .copied()
                    .filter(|value| *value != 0)
                    .unwrap_or(default)
            };
            if private {
                for value in values.iter().copied().filter(|value| *value != 0) {
                    if value == 1049 || value == 1047 || value == 1048 {
                        match final_character {
                            'h' => self.enter_alternate(value == 1049),
                            'l' => self.leave_alternate(value == 1049),
                            _ => {}
                        }
                    }
                }
                return;
            }
            match final_character {
                'H' | 'f' => {
                    let row = at(0, 1).saturating_sub(1).min(self.rows.saturating_sub(1));
                    let col = at(1, 1).saturating_sub(1).min(self.cols.saturating_sub(1));
                    let state = self.state_mut();
                    state.cursor_y = row;
                    state.cursor_x = col;
                }
                'A' => {
                    let state = self.state_mut();
                    state.cursor_y = state.cursor_y.saturating_sub(at(0, 1));
                }
                'B' => {
                    let rows = self.rows;
                    let state = self.state_mut();
                    state.cursor_y = (state.cursor_y + at(0, 1)).min(rows.saturating_sub(1));
                }
                'C' => {
                    let cols = self.cols;
                    let state = self.state_mut();
                    state.cursor_x = (state.cursor_x + at(0, 1)).min(cols.saturating_sub(1));
                }
                'D' => {
                    let state = self.state_mut();
                    state.cursor_x = state.cursor_x.saturating_sub(at(0, 1));
                }
                'E' => {
                    let rows = self.rows;
                    let state = self.state_mut();
                    state.cursor_y = (state.cursor_y + at(0, 1)).min(rows.saturating_sub(1));
                    state.cursor_x = 0;
                }
                'F' => {
                    let state = self.state_mut();
                    state.cursor_y = state.cursor_y.saturating_sub(at(0, 1));
                    state.cursor_x = 0;
                }
                'G' | '`' => {
                    let cols = self.cols;
                    self.state_mut().cursor_x =
                        at(0, 1).saturating_sub(1).min(cols.saturating_sub(1))
                }
                'd' => {
                    let rows = self.rows;
                    self.state_mut().cursor_y =
                        at(0, 1).saturating_sub(1).min(rows.saturating_sub(1))
                }
                'J' => self.erase_display(at(0, 0)),
                'K' => self.erase_line(at(0, 0)),
                'L' => self.insert_lines(at(0, 1)),
                'M' => self.delete_lines(at(0, 1)),
                'P' => self.delete_chars(at(0, 1)),
                '@' => self.insert_chars(at(0, 1)),
                'X' => self.erase_chars(at(0, 1)),
                'S' => self.scroll_up(at(0, 1)),
                'T' => self.scroll_down(at(0, 1)),
                'r' => {
                    let top = at(0, 1).saturating_sub(1).min(self.rows.saturating_sub(1));
                    let bottom = at(1, self.rows)
                        .saturating_sub(1)
                        .min(self.rows.saturating_sub(1));
                    if top < bottom {
                        let state = self.state_mut();
                        state.scroll_top = top;
                        state.scroll_bottom = bottom;
                        state.cursor_x = 0;
                        state.cursor_y = 0;
                    }
                }
                's' => {
                    let state = self.state();
                    self.saved_cursor = Some((state.cursor_x, state.cursor_y));
                }
                'u' => {
                    if let Some((x, y)) = self.saved_cursor {
                        let cols = self.cols;
                        let rows = self.rows;
                        let state = self.state_mut();
                        state.cursor_x = x.min(cols.saturating_sub(1));
                        state.cursor_y = y.min(rows.saturating_sub(1));
                    }
                }
                _ => {}
            }
        }

        fn erase_display(&mut self, mode: usize) {
            let viewport_start = self.state().rows.len().saturating_sub(self.rows);
            let cursor_row = viewport_start + self.state().cursor_y;
            match mode {
                0 => {
                    self.erase_line_from_cursor(cursor_row);
                    for row in cursor_row + 1..self.state().rows.len() {
                        self.state_mut().rows[row].clear();
                    }
                }
                1 => {
                    for row in viewport_start..cursor_row {
                        self.state_mut().rows[row].clear();
                    }
                    let x = self.state().cursor_x;
                    if let Some(row) = self.state_mut().rows.get_mut(cursor_row) {
                        row.clear_range(0, x + 1);
                    }
                }
                2 | 3 => {
                    let len = self.state().rows.len();
                    for row in viewport_start..len {
                        self.state_mut().rows[row].clear();
                    }
                    if mode == 3 && self.active == TerminalBufferKind::Normal {
                        let rows_count = self.rows;
                        let state = self.state_mut();
                        let remove = state.rows.len().saturating_sub(rows_count);
                        state.rows.drain(..remove);
                        state.origin += remove;
                    }
                }
                _ => {}
            }
        }

        fn erase_line_from_cursor(&mut self, cursor_row: usize) {
            let x = self.state().cursor_x;
            let cols = self.cols;
            if let Some(row) = self.state_mut().rows.get_mut(cursor_row) {
                row.clear_range(x, cols);
            }
        }

        fn erase_line(&mut self, mode: usize) {
            let viewport_start = self.state().rows.len().saturating_sub(self.rows);
            let cursor_row = viewport_start + self.state().cursor_y;
            let x = self.state().cursor_x;
            match mode {
                0 => self.erase_line_from_cursor(cursor_row),
                1 => {
                    if let Some(row) = self.state_mut().rows.get_mut(cursor_row) {
                        row.clear_range(0, x + 1);
                    }
                }
                2 => {
                    if let Some(row) = self.state_mut().rows.get_mut(cursor_row) {
                        row.clear();
                    }
                }
                _ => {}
            }
        }

        fn insert_lines(&mut self, count: usize) {
            let rows_count = self.rows;
            let cols = self.cols;
            let viewport_start = self.state().rows.len().saturating_sub(rows_count);
            let row = viewport_start + self.state().cursor_y;
            let bottom = viewport_start + self.state().scroll_bottom;
            for _ in 0..count {
                if row <= bottom && bottom < self.state().rows.len() {
                    self.state_mut().rows.remove(bottom);
                    self.state_mut()
                        .rows
                        .insert(row, TerminalBufferRow::blank(cols));
                }
            }
        }

        fn delete_lines(&mut self, count: usize) {
            let rows_count = self.rows;
            let cols = self.cols;
            let viewport_start = self.state().rows.len().saturating_sub(rows_count);
            let row = viewport_start + self.state().cursor_y;
            let bottom = viewport_start + self.state().scroll_bottom;
            for _ in 0..count {
                if row <= bottom && bottom < self.state().rows.len() {
                    self.state_mut().rows.remove(row);
                    self.state_mut()
                        .rows
                        .insert(bottom, TerminalBufferRow::blank(cols));
                }
            }
        }

        fn insert_chars(&mut self, count: usize) {
            let rows_count = self.rows;
            let cols = self.cols;
            let viewport_start = self.state().rows.len().saturating_sub(rows_count);
            let row = viewport_start + self.state().cursor_y;
            let x = self.state().cursor_x;
            if let Some(line) = self.state_mut().rows.get_mut(row) {
                for _ in 0..count.min(cols.saturating_sub(x)) {
                    line.cells.insert(x, Cell::default());
                    line.cells.truncate(cols);
                }
            }
        }

        fn delete_chars(&mut self, count: usize) {
            let rows_count = self.rows;
            let cols = self.cols;
            let viewport_start = self.state().rows.len().saturating_sub(rows_count);
            let row = viewport_start + self.state().cursor_y;
            let x = self.state().cursor_x;
            if let Some(line) = self.state_mut().rows.get_mut(row) {
                for _ in 0..count.min(cols.saturating_sub(x)) {
                    if x < line.cells.len() {
                        line.cells.remove(x);
                    }
                    line.cells.push(Cell::default());
                }
            }
        }

        fn erase_chars(&mut self, count: usize) {
            let rows_count = self.rows;
            let viewport_start = self.state().rows.len().saturating_sub(rows_count);
            let row = viewport_start + self.state().cursor_y;
            let x = self.state().cursor_x;
            if let Some(line) = self.state_mut().rows.get_mut(row) {
                line.clear_range(x, x + count);
            }
        }

        fn enter_alternate(&mut self, clear: bool) {
            if self.active == TerminalBufferKind::Alternate {
                return;
            }
            self.saved_cursor = Some((self.normal.cursor_x, self.normal.cursor_y));
            if clear {
                self.alternate = BufferState::new(self.cols, self.rows);
            }
            self.active = TerminalBufferKind::Alternate;
        }

        fn leave_alternate(&mut self, restore_cursor: bool) {
            if self.active == TerminalBufferKind::Normal {
                return;
            }
            self.active = TerminalBufferKind::Normal;
            if restore_cursor {
                if let Some((x, y)) = self.saved_cursor {
                    self.normal.cursor_x = x.min(self.cols.saturating_sub(1));
                    self.normal.cursor_y = y.min(self.rows.saturating_sub(1));
                }
            }
        }
    }

    fn char_width(character: char) -> usize {
        if character == '\0'
            || character.is_control()
            || is_combining_mark(character)
            || is_variation_selector(character)
        {
            0
        } else if ('\u{1100}'..='\u{115f}').contains(&character)
            || ('\u{2e80}'..='\u{a4cf}').contains(&character)
            || ('\u{ac00}'..='\u{d7a3}').contains(&character)
            || ('\u{f900}'..='\u{faff}').contains(&character)
            || ('\u{fe30}'..='\u{fe6f}').contains(&character)
            || ('\u{ff00}'..='\u{ff60}').contains(&character)
            || ('\u{ffe0}'..='\u{ffe6}').contains(&character)
            || ('\u{1f300}'..='\u{1f64f}').contains(&character)
            || ('\u{1f900}'..='\u{1f9ff}').contains(&character)
        {
            2
        } else {
            1
        }
    }
}

#[cfg(test)]
mod terminal_text_tests {
    use super::terminal_text::TerminalEmulator;

    #[test]
    fn zsh_partial_line_redraw_collapses_to_the_full_prompt() {
        let mut terminal = TerminalEmulator::new(80, 24, 100);
        terminal.write("\u{1b}[1m\u{1b}[7m%\u{1b}[27m\u{1b}[1m\u{1b}[0m                                                                               \r \r");
        terminal.write("\r\u{1b}[0m\u{1b}[27m\u{1b}[24m\u{1b}[Jdevin@ip-172-16-4-2 ~ % \u{1b}[K");
        terminal.write("\u{1b}[?2004h");
        assert_eq!(terminal.serialize(), "devin@ip-172-16-4-2 ~ %");
    }

    #[test]
    fn carriage_rewrite_keeps_newest_progress_text() {
        let mut terminal = TerminalEmulator::new(80, 24, 100);
        terminal.write("progress 10%\rprogress 100%");
        assert_eq!(terminal.serialize(), "progress 100%");
    }
}

impl Default for terminal_text::TerminalEmulator {
    fn default() -> Self {
        Self::new(80, 24, 0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SidebarTerminalState {
    status: String,
    terminal_id: Option<String>,
    title: String,
    screen: String,
    emulator: terminal_text::TerminalEmulator,
    error: Option<String>,
    issue: Option<String>,
    writable: bool,
    process_state: String,
    exit_code: Option<i64>,
    max_input_bytes: usize,
    max_buffered_bytes: usize,
    max_cols: usize,
    max_rows: usize,
    scrollback: usize,
    cols: usize,
    rows: usize,
    origin: String,
    control: String,
    sandbox_mode: Option<String>,
    input_window_max_bytes: Option<usize>,
    input_window_frame_overhead_bytes: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SidebarBrowserState {
    address: String,
    sandboxed: bool,
    committed_url: Option<String>,
    status: String,
    error: Option<String>,
    history: Vec<String>,
    history_index: usize,
}

/// Unified typed right-dock tab surfaces. Oracle ui-sidebar-right registers each
/// surface as a keyed contribution to `sidebar.right.pane.tab`; the browser shell
/// keeps the same closed surface set as a typed enum rather than loose strings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RightDockTabKind {
    #[default]
    Guide,
    Files,
    Terminal,
    Browser,
    Plan,
    ChangesReview,
    ReviewFile,
}

impl RightDockTabKind {
    fn as_str(self) -> &'static str {
        match self {
            RightDockTabKind::Guide => "guide",
            RightDockTabKind::Files => "files",
            RightDockTabKind::Terminal => "terminal",
            RightDockTabKind::Browser => "browser",
            RightDockTabKind::Plan => "plan",
            RightDockTabKind::ChangesReview => "changes-review",
            RightDockTabKind::ReviewFile => "file",
        }
    }
}

/// Read-only plan document opened in the right dock. Oracle PlanPreview resolves
/// the submitted plan through the `plan` resource or the temporary review params;
/// the browser shell carries the already projected markdown on the tab itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SidebarPlanState {
    /// Stable seam identity: `call:<callId>` for logged plans, `review:<key>` for
    /// temporary review documents (oracle PlanReviewOpen identity rule).
    identity: String,
    title: String,
    markdown: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RightSidebarTab {
    id: String,
    kind: RightDockTabKind,
    /// Docked column: 0 is the root pane, 1 the split pane to its right.
    pane: u8,
    title: String,
    files: Option<SidebarFilesState>,
    terminal: Option<SidebarTerminalState>,
    browser: Option<SidebarBrowserState>,
    plan: Option<SidebarPlanState>,
    changes_review: Option<SidebarChangesReview>,
    review_file: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SidebarChangesReview {
    session: String,
    seq: i64,
    summary: std::sync::Arc<Value>,
    index: usize,
    split: bool,
    wrap: bool,
}

/// Pointer-opened tab menu state. The oracle context-menu service resolves the
/// same three row identities (`close`, `others`, `right`) against the pane the
/// gesture came from.
#[derive(Clone, Debug, PartialEq)]
struct RightbarTabMenuState {
    tab_id: String,
    pane: u8,
    x: f64,
    y: f64,
}

/// Pointer-opened workspace file/directory menu state. Rows deliberately keep
/// the oracle's boundary semantics: path copying stays available while Host
/// metadata/opening endpoints are absent, and Host-dependent rows are disabled.
#[derive(Clone, Debug, PartialEq)]
struct RightbarFileMenuState {
    tab_id: String,
    path: String,
    kind: String,
    x: f64,
    y: f64,
}

const MAX_SIDEBAR_TABS: usize = 16;
const MAX_SIDEBAR_FILE_ENTRIES: usize = 512;
const MAX_TERMINAL_SCREEN_CHARS: usize = 32_768;

fn terminal_screen_projection(emulator: &terminal_text::TerminalEmulator) -> String {
    let screen = emulator.serialize();
    let len = screen.chars().count();
    if len > MAX_TERMINAL_SCREEN_CHARS {
        screen
            .chars()
            .skip(len - MAX_TERMINAL_SCREEN_CHARS)
            .collect()
    } else {
        screen
    }
}

struct BrowserResizeObservation {
    observer: web_sys::ResizeObserver,
    #[allow(dead_code)]
    callback: Closure<dyn FnMut()>,
}

impl Drop for BrowserResizeObservation {
    fn drop(&mut self) {
        self.observer.disconnect();
    }
}

type BrowserResizeSlot = StoredValue<Vec<BrowserResizeObservation>, LocalStorage>;

// `NodeRef::on_load` cannot be used anywhere an element can re-render: tachys
// consumes the `FnOnce` inside an effect that re-runs on every ref fill, so the
// second fill — which any rebuild or remount of the element triggers — panics
// on the already-taken closure. Browser surfaces rebuild these elements whenever
// their enclosing reactive closure re-evaluates, so mount work must instead watch
// the ref signal and rerun for every distinct element instance it observes.
fn on_browser_element_mount(
    node_ref: NodeRef<leptos::html::Div>,
    mount: impl Fn(web_sys::HtmlElement) + 'static,
) {
    let mut last: Option<web_sys::HtmlElement> = None;
    Effect::new(move |_| {
        let Some(element) = node_ref.get() else {
            return;
        };
        let element = element.unchecked_into::<web_sys::HtmlElement>();
        if last.as_ref() == Some(&element) {
            return;
        }
        last = Some(element.clone());
        mount(element);
    });
}

#[derive(Clone, Debug, PartialEq)]
struct BrowserApprovalInteraction {
    event_id: String,
    agent_id: String,
    key: String,
    tool_name: String,
    call_id: Option<String>,
    reason: Option<String>,
    display_reason: Option<Value>,
    answered: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct BrowserQuestionInteraction {
    event_id: String,
    agent_id: String,
    key: String,
    questions: Vec<QuestionItem>,
    call_id: Option<String>,
    timed: bool,
    hidden: bool,
    minimized: bool,
    busy: Option<&'static str>,
    feedback: Option<String>,
    index: usize,
    drafts: Vec<QuestionDraftAnswer>,
    deadline_ms: Option<i64>,
    remaining_ms: Option<i64>,
    focused: bool,
    engaged: bool,
    held: bool,
    continued: bool,
    settled: bool,
    waterfall: bool,
    projection_state: UserQuestionState,
}

impl BrowserQuestionInteraction {
    fn is_plan_review(&self) -> bool {
        plan_review_of(&self.questions).is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
enum BrowserPendingInteraction {
    Approval(BrowserApprovalInteraction),
    Question(BrowserQuestionInteraction),
}

impl BrowserPendingInteraction {
    fn event_id(&self) -> &str {
        match self {
            Self::Approval(row) => &row.event_id,
            Self::Question(row) => &row.event_id,
        }
    }

    fn agent_id(&self) -> &str {
        match self {
            Self::Approval(row) => &row.agent_id,
            Self::Question(row) => &row.agent_id,
        }
    }

    fn precedence(&self) -> u8 {
        match self {
            Self::Approval(_) => 0,
            Self::Question(row) if row.is_plan_review() => 2,
            Self::Question(_) => 1,
        }
    }

    fn visible(&self) -> bool {
        match self {
            Self::Approval(_) => true,
            Self::Question(row) => !row.hidden,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum BrowserSettingsConnection {
    #[default]
    Connecting,
    Disconnected,
    Recovered,
    Connected,
}

#[derive(Clone, Copy)]
struct ShellState {
    draft: RwSignal<String>,
    attachments: RwSignal<Vec<BrowserAttachment>>,
    composer_menu: RwSignal<Option<ComposerTriggerMenu>>,
    composer_reference_tokens: RwSignal<Vec<ComposerReferenceToken>>,
    /// Active leading-input command claim `(canonical execute token, shown draft token)`.
    composer_command_claim: RwSignal<Option<(String, String, Option<String>)>>,
    composer_menu_generation: RwSignal<u64>,
    /// `(session id, rows)` of the host command catalog once `commands/list`
    /// answered for that session; `None` until the first answer arrives.
    command_catalog: RwSignal<Option<(String, Vec<SlashCommandDescriptor>)>>,
    /// Session identities whose catalog fetch already ran (answered or not);
    /// bounds the lazy fetch to one attempt per session.
    command_catalog_attempted: RwSignal<Vec<String>>,
    /// `(session id, rows)` of the host skill catalog once `skills/list`
    /// answered for that session; `None` until the first answer arrives.
    skill_catalog: RwSignal<Option<(String, Vec<SkillDescriptor>)>>,
    /// Session identity of the most recent skill fetch (answered or not).
    skill_catalog_attempted: RwSignal<Option<String>>,
    workspaces: RwSignal<Vec<WorkspaceRow>>,
    selected_workspace: RwSignal<Option<String>>,
    workspace_expansion: RwSignal<Vec<(String, bool)>>,
    workspace_hover_card: RwSignal<Option<WorkspaceHoverCardState>>,
    workspace_hover_generation: RwSignal<u64>,
    /// Oracle HoverCardGroup warmth: after the first card shows, sibling rows
    /// skip the first-display dwell until a grace close completes.
    workspace_hover_warm: RwSignal<bool>,
    /// Oracle useNewSession draft: the add-session affordance opens a
    /// client-side draft row plus hero instead of creating the session
    /// eagerly; the session materializes on the first prompt. Bounded to one
    /// draft workspace at a time.
    draft_workspace: RwSignal<Option<String>>,
    /// Workspace whose blank session connection is in flight; concurrent New
    /// Session clicks join the same attempt instead of creating duplicates.
    workspace_connecting: RwSignal<Option<String>>,
    active_menu: RwSignal<Option<&'static str>>,
    session_id: RwSignal<Option<String>>,
    sessions: RwSignal<Vec<SessionRow>>,
    pinned_sessions: RwSignal<Vec<String>>,
    archived_sessions: RwSignal<Vec<String>>,
    transcript_rows: RwSignal<Vec<TranscriptRow>>,
    browser_transcript: RwSignal<BrowserTranscriptProjection>,
    transcript_events: RwSignal<Vec<SessionWireEvent>>,
    user_questions_baseline: RwSignal<UserQuestionProjectionView>,
    user_questions: RwSignal<UserQuestionProjectionView>,
    pending_interactions: RwSignal<Vec<BrowserPendingInteraction>>,
    remote_event_client_id: RwSignal<Option<String>>,
    remote_event_generation: RwSignal<u64>,
    clock_ms: RwSignal<i64>,
    search_expanded: RwSignal<bool>,
    search_query: RwSignal<String>,
    search_hits: RwSignal<Vec<SessionSearchHit>>,
    search_has_more: RwSignal<bool>,
    search_pending: RwSignal<bool>,
    session_menu: RwSignal<Option<SessionMenuState>>,
    session_reading: RwSignal<Vec<BrowserReadingRow>>,
    reading_ready: RwSignal<bool>,
    reading_generation: RwSignal<u64>,
    workspace_menu: RwSignal<Option<WorkspaceMenuState>>,
    workspace_dialog: RwSignal<Option<WorkspaceDialogState>>,
    rename_dialog: RwSignal<Option<RenameDialogState>>,
    connection_error: RwSignal<Option<String>>,
    notice: RwSignal<Option<String>>,
    models: RwSignal<Vec<ModelRow>>,
    selected_model: RwSignal<Option<ModelRow>>,
    /// Monotonic catalog generation. Refreshes are bounded to one retained
    /// snapshot and stale overlapping responses are discarded, mirroring the
    /// oracle's invalidate-then-reload behavior.
    model_catalog_generation: RwSignal<u64>,
    conversation_view: RwSignal<String>,
    /// Cross-view Inspect handoff focus (oracle `viewRequest.focus`): the tool
    /// call id the trajectory surface must resolve, expand, and scroll to.
    inspect_focus: RwSignal<Option<String>>,
    session_panel_open: RwSignal<bool>,
    session_panel_overlay: RwSignal<bool>,
    session_stats_baseline: RwSignal<Option<(i64, BrowserSessionStats)>>,
    session_token_baseline: RwSignal<Option<(i64, BrowserTurnUsage)>>,
    /// Host-folded `contextPressure` wire views by Session, seeded from follow
    /// snapshots and advanced by `session/control` projection frames.
    context_pressure_projections: RwSignal<Vec<(String, i64, BrowserContextPressure)>>,
    session_control_generation: RwSignal<u64>,
    session_model_baseline: RwSignal<Option<(i64, BrowserModelSelection)>>,
    optimistic_model_selection: RwSignal<Option<BrowserModelSelection>>,
    session_working_directory: RwSignal<Option<(i64, String)>>,
    permissions: RwSignal<Vec<PermissionRow>>,
    current_permission: RwSignal<String>,
    presets: RwSignal<Vec<PresetRow>>,
    selected_preset: RwSignal<String>,
    sending: RwSignal<bool>,
    performance_usage: RwSignal<String>,
    transcript_mode: RwSignal<TranscriptViewMode>,
    chat_settings: RwSignal<ChatSettings>,
    busy_enter: RwSignal<InputSubmitMode>,
    theme_settings: RwSignal<ThemeSettings>,
    settings_open: RwSignal<bool>,
    shortcuts_open: RwSignal<bool>,
    directory_browse: RwSignal<Option<DirectoryListing>>,
    directory_browse_error: RwSignal<Option<String>>,
    directory_opening: RwSignal<bool>,
    plugins_open: RwSignal<bool>,
    settings_snapshot: RwSignal<BrowserSettingsSnapshot>,
    shortcut_document: RwSignal<ShortcutDocument>,
    settings_connection: RwSignal<BrowserSettingsConnection>,
    settings_connection_generation: RwSignal<u64>,
    settings_controller: StoredValue<BrowserWebSettingsController, LocalStorage>,
    follow_generation: RwSignal<u64>,
    locale: RwSignal<String>,
    welcome_acknowledged: RwSignal<Option<bool>>,
    welcome_revision: RwSignal<Option<u64>>,
    welcome_available: RwSignal<bool>,
    welcome_saving: RwSignal<bool>,
    welcome_error: RwSignal<bool>,
    rightbar_expanded: RwSignal<bool>,
    rightbar_fullscreen: RwSignal<bool>,
    rightbar_split: RwSignal<bool>,
    rightbar_split_ratio: RwSignal<f64>,
    rightbar_tabs: RwSignal<Vec<RightSidebarTab>>,
    rightbar_tab_menu: RwSignal<Option<RightbarTabMenuState>>,
    rightbar_file_menu: RwSignal<Option<RightbarFileMenuState>>,
    terminal_title_editing: RwSignal<Option<String>>,
    guide_unpinned: RwSignal<Vec<String>>,
    terminal_attachments: RwSignal<Vec<(String, String)>>,
    plan_previews_opened: RwSignal<Vec<String>>,
    process_rows_open: RwSignal<Vec<String>>,
    collapsed_turns: RwSignal<Vec<u64>>,
    expanded_turns: RwSignal<Vec<u64>>,
    rightbar_active: RwSignal<Option<String>>,
    rightbar_active_secondary: RwSignal<Option<String>>,
    rightbar_focused_pane: RwSignal<u8>,
    rightbar_more_open: RwSignal<bool>,
    terminal_shell: RwSignal<String>,
    preset_dialog_open: RwSignal<bool>,
    preset_guide: RwSignal<Option<(String, String)>>,
    automation_main_open: RwSignal<bool>,
    automation_tab: RwSignal<String>,
    automation_search: RwSignal<String>,
    automation_records: RwSignal<Vec<Value>>,
    automation_loading: RwSignal<bool>,
    automation_error: RwSignal<bool>,
    automation_create_menu_open: RwSignal<bool>,
    automation_manual_open: RwSignal<bool>,
    automation_selected_id: RwSignal<Option<String>>,
    automation_manual_title: RwSignal<String>,
    automation_manual_prompt: RwSignal<String>,
    automation_manual_frequency: RwSignal<String>,
    automation_action_pending: RwSignal<Option<String>>,
    plugins_main_open: RwSignal<bool>,
    plugins_tab: RwSignal<String>,
    plugins_selected: RwSignal<Option<String>>,
    plugins_more_open: RwSignal<bool>,
    plugins_add_menu_open: RwSignal<bool>,
    plugins_bundles: RwSignal<Option<Vec<Value>>>,
    plugins_entries: RwSignal<Vec<Value>>,
    plugins_agent_presets: RwSignal<Vec<Value>>,
    plugins_management_available: RwSignal<Option<bool>>,
    plugins_loading: RwSignal<bool>,
    plugins_error: RwSignal<bool>,
    plugins_action_pending: RwSignal<Option<String>>,
    plugins_notice: RwSignal<Option<String>>,
    market_indexes: RwSignal<Option<Vec<Value>>>,
    market_entries: RwSignal<Vec<Value>>,
    market_loading: RwSignal<bool>,
    market_error: RwSignal<bool>,
    market_query: RwSignal<String>,
    market_selected: RwSignal<Option<String>>,
    market_total: RwSignal<u64>,
    market_next_offset: RwSignal<Option<u64>>,
    market_installing: RwSignal<Option<String>>,
    plugins_install_open: RwSignal<bool>,
    plugins_install_spec: RwSignal<String>,
    layout: RwSignal<ShellLayout>,
}

fn question_copy(locale: Locale, key: &str) -> String {
    dsh_client_ui_core::locale::MessageCatalog::new(locale)
        .text("question", key)
        .to_owned()
}

fn copy_value(locale: &str, key: &str) -> String {
    static COPY: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let copy = COPY.get_or_init(|| serde_json::from_str(COPY_JSON).unwrap_or_else(|_| json!({})));
    let Some((namespace, item)) = key.split_once(':') else {
        return key.to_owned();
    };
    if let Some(text) = copy
        .get(namespace)
        .and_then(|entries| entries.get(item))
        .and_then(|translations| translations.get(locale).or_else(|| translations.get("en")))
        .and_then(Value::as_str)
    {
        return text.to_owned();
    }
    MessageCatalog::new(locale_value(locale)).text(namespace, item)
}

fn copy_format(locale: &str, key: &str, replacements: &[(&str, String)]) -> String {
    let mut text = copy_value(locale, key);
    for (name, value) in replacements {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

fn supported_locale(tag: &str) -> Option<String> {
    let normalized = tag.trim().replace('_', "-").to_ascii_lowercase();
    for candidate in ["zh", "ja", "es", "fr", "de", "ru", "pt", "en"] {
        if normalized == candidate || normalized.starts_with(&format!("{candidate}-")) {
            return Some(candidate.to_owned());
        }
    }
    None
}

/// Apply the durable ui-theme fields exactly where the TypeScript boot script
/// and ThemePresenter write them: body custom properties plus the dark-mode
/// content attribute. Missing fields use the schema defaults, and `system`
/// resolves through the browser media query rather than being treated as dark.
fn apply_browser_theme_settings(theme: &Value) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let preference = theme
        .get("preference")
        .and_then(Value::as_str)
        .unwrap_or("system");
    let dark = match preference {
        "dark" => true,
        "light" => false,
        _ => window
            .match_media("(prefers-color-scheme: dark)")
            .ok()
            .flatten()
            .map(|query| query.matches())
            .unwrap_or(false),
    };
    if dark {
        let _ = body.set_attribute("data-ds-dark-theme", "");
    } else {
        let _ = body.remove_attribute("data-ds-dark-theme");
    }
    let style = body.style();
    for (key, variable, default) in [
        ("fontSize", "--dsh-content-font-size", 14.0),
        ("codeFontSize", "--dsh-code-font-size", 11.0),
        ("terminalFontSize", "--dsh-terminal-font-size", 13.0),
    ] {
        let size = theme.get(key).and_then(Value::as_f64).unwrap_or(default);
        let _ = style.set_property(variable, &format!("{size}px"));
    }
    for (key, variable) in [
        ("textFontFamily", "--dsh-font-family-text"),
        ("codeFontFamily", "--dsh-font-family-code"),
        ("terminalFontFamily", "--dsh-font-family-terminal"),
    ] {
        if let Some(value) = theme.get(key).and_then(Value::as_str) {
            if value.is_empty() {
                let _ = style.remove_property(variable);
            } else {
                let _ = style.set_property(variable, value);
            }
        }
    }
}

fn detect_locale() -> String {
    let Some(window) = web_sys::window() else {
        return "en".to_owned();
    };
    let navigator = window.navigator();
    if let Ok(languages) =
        js_sys::Reflect::get(&navigator, &wasm_bindgen::JsValue::from_str("languages"))
    {
        if let Ok(array) = languages.dyn_into::<js_sys::Array>() {
            for value in array.iter() {
                if let Some(tag) = value.as_string().and_then(|tag| supported_locale(&tag)) {
                    return tag;
                }
            }
        }
    }
    navigator
        .language()
        .and_then(|tag| supported_locale(&tag))
        .unwrap_or_else(|| "en".to_owned())
}

fn browser_time_zone() -> Option<String> {
    let formatter =
        js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &js_sys::Object::new());
    js_sys::Reflect::get(&formatter.resolved_options(), &"timeZone".into())
        .ok()
        .and_then(|zone| zone.as_string())
        .filter(|zone| !zone.is_empty())
}

fn settings_copy(locale: &str, namespace: &str, key: &str) -> String {
    copy_value(locale, &format!("{namespace}:{key}"))
}

fn typed_settings_value<'a>(
    describe: &'a crate::webclient::settings::SettingsDescribeValue,
    ns: &str,
) -> Option<&'a Value> {
    describe
        .namespaces
        .iter()
        .find(|namespace| namespace.ns == ns)
        .map(|namespace| &namespace.value)
}

fn theme_settings_from_value(value: &Value) -> ThemeSettings {
    let mut settings = ThemeSettings::default();
    if let Some(preference) = value
        .get("preference")
        .and_then(Value::as_str)
        .and_then(ThemePreference::parse)
    {
        settings.preference = preference;
    }
    for (role, field) in [
        (FontRole::Text, "fontSize"),
        (FontRole::Code, "codeFontSize"),
        (FontRole::Terminal, "terminalFontSize"),
    ] {
        if let Some(size) = value.get(field).and_then(Value::as_u64) {
            let size = u32::try_from(size).unwrap_or_default();
            if is_font_size(role, size) {
                match role {
                    FontRole::Text => settings.font_size = size,
                    FontRole::Code => settings.code_font_size = size,
                    FontRole::Terminal => settings.terminal_font_size = size,
                }
            }
        }
    }
    for (field, target) in [
        ("textFontFamily", &mut settings.text_font_family),
        ("codeFontFamily", &mut settings.code_font_family),
        ("terminalFontFamily", &mut settings.terminal_font_family),
    ] {
        if let Some(family) = value.get(field).and_then(Value::as_str) {
            *target = family.to_owned();
        }
    }
    settings
}

fn submit_mode_as_str(mode: InputSubmitMode) -> &'static str {
    match mode {
        InputSubmitMode::Queue => "queue",
        InputSubmitMode::Steer => "steer",
    }
}

fn parse_submit_mode(value: Option<&Value>) -> InputSubmitMode {
    match value.and_then(Value::as_str) {
        Some("steer") => InputSubmitMode::Steer,
        Some("queue") => InputSubmitMode::Queue,
        _ => InputSubmitMode::default(),
    }
}

fn publish_settings_snapshot(state: ShellState) {
    let controller = state.settings_controller.get_value();
    state.settings_snapshot.set(controller.snapshot());
}

fn mark_settings_write_pending(state: ShellState, key: &str) {
    state.settings_snapshot.update(|snapshot| {
        snapshot.settings_pending.insert(key.to_owned());
    });
}

fn settings_field_disabled(state: ShellState, key: &str) -> bool {
    state.settings_snapshot.with(|snapshot| {
        snapshot.settings_pending.contains(key)
            || snapshot
                .settings
                .as_ref()
                .is_some_and(|settings| !settings.writable)
    })
}

/// Adopt one bounded typed describe/write readback into every live surface that
/// consumes Host settings. This is the browser composition point: parsing rules
/// come from ui-core's feature crates, while this shell only republishes the
/// resulting scalar preferences to composer, transcript, locale and theme.
fn apply_host_settings_snapshot(state: ShellState) {
    let snapshot = state.settings_snapshot.get_untracked();
    let Some(describe) = snapshot.settings.as_ref() else {
        return;
    };
    if let Some(chat_value) = typed_settings_value(describe, "ui-chat") {
        let chat = ChatSettings::from_value(chat_value);
        state
            .performance_usage
            .set(chat.performance_usage.as_str().to_owned());
        let mode = chat.transcript_mode(TranscriptViewMode::Detailed);
        state.transcript_mode.set(mode);
        state.chat_settings.set(chat);
    }
    if let Some(conversation) = typed_settings_value(describe, "ui-conversation") {
        state
            .busy_enter
            .set(parse_submit_mode(conversation.get("busyEnter")));
    }
    if let Some(theme_value) = typed_settings_value(describe, "ui-theme") {
        apply_browser_theme_settings(theme_value);
        state
            .theme_settings
            .set(theme_settings_from_value(theme_value));
    }
    if let Some(locale_value) = typed_settings_value(describe, "locale") {
        let preference = locale_value
            .get("preference")
            .and_then(Value::as_str)
            .and_then(supported_locale);
        let active = preference.unwrap_or_else(detect_locale);
        state.locale.set(active.clone());
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
        {
            let _ = element.set_attribute("lang", &active);
        }
    }
}

fn settle_settings_connection(
    state: ShellState,
    generation: u64,
    started_ms: i64,
    connected: bool,
) {
    wasm_bindgen_futures::spawn_local(async move {
        // Oracle SettingsRoot keeps even a fast reconnecting pill visible for
        // 800ms so a successful handshake does not read as flicker.
        let elapsed = js_sys::Date::now() as i64 - started_ms;
        let remaining = 800i64 - elapsed;
        if remaining > 0 {
            gloo_timers::future::TimeoutFuture::new(remaining as u32).await;
        }
        if state.settings_connection_generation.get_untracked() != generation {
            return;
        }
        if !connected {
            state
                .settings_connection
                .set(BrowserSettingsConnection::Disconnected);
            return;
        }
        state
            .settings_connection
            .set(BrowserSettingsConnection::Recovered);
        gloo_timers::future::TimeoutFuture::new(2000).await;
        if state.settings_connection_generation.get_untracked() == generation {
            state
                .settings_connection
                .set(BrowserSettingsConnection::Connected);
        }
    });
}

async fn load_host_settings(state: ShellState) -> Result<(), String> {
    let generation = state.settings_connection_generation.get_untracked() + 1;
    state.settings_connection_generation.set(generation);
    state
        .settings_connection
        .set(BrowserSettingsConnection::Connecting);
    let started_ms = js_sys::Date::now() as i64;
    let controller = state.settings_controller.get_value();
    let result = controller.load_settings().await;
    publish_settings_snapshot(state);
    apply_host_settings_snapshot(state);
    settle_settings_connection(state, generation, started_ms, result.is_ok());
    result.map_err(|error| error.message)
}

fn select_settings_section(state: ShellState, section: SettingsSectionId) {
    if section == SettingsSectionId::Plugins {
        state.settings_open.set(false);
        open_plugins_page(state);
        return;
    }
    let controller = state.settings_controller.get_value();
    controller.select_section(section);
    publish_settings_snapshot(state);
    if section == SettingsSectionId::Models {
        wasm_bindgen_futures::spawn_local(async move {
            let controller = state.settings_controller.get_value();
            let _ = controller.load_model_catalog().await;
            let refs = credential_refs_for_snapshot(&controller.snapshot());
            let _ = controller.load_credentials(&refs).await;
            publish_settings_snapshot(state);
        });
    }
}

fn open_plugins(state: ShellState) {
    state.settings_open.set(false);
    state.plugins_open.set(true);
}

fn permission_label(value: &str, locale: &str) -> String {
    match value {
        "read-only" => copy_value(locale, "permission.access:preset.readOnly"),
        "workspace-write" => copy_value(locale, "permission.access:preset.workspaceWrite"),
        "danger-full-access" => copy_value(locale, "permission.access:preset.fullAccess"),
        "auto-review" => copy_value(locale, "permission.access:auto.label"),
        other => other.to_owned(),
    }
}

fn workspace_label_copy(row: &WorkspaceRow, locale: &str) -> String {
    if row.title == "default-workspace" {
        copy_value(locale, "common:workspace.defaultName")
    } else {
        workspace_label(row)
    }
}

fn preset_name_copy(id: &str, declared: &str, locale: &str) -> String {
    match id {
        "standard" => copy_value(locale, "settings.agentPreset:presetStandardName"),
        "ptc" => copy_value(locale, "settings.agentPreset:presetPtcName"),
        "minimal" => copy_value(locale, "settings.agentPreset:presetMinimalName"),
        "cordis" => copy_value(locale, "settings.agentPreset:presetCordisName"),
        _ => declared.to_owned(),
    }
}

fn preset_description_copy(id: &str, declared: Option<String>, locale: &str) -> String {
    let key = match id {
        "standard" => Some("settings.agentPreset:presetStandardDescription"),
        "ptc" => Some("settings.agentPreset:presetPtcDescription"),
        "minimal" => Some("settings.agentPreset:presetMinimalDescription"),
        "cordis" => Some("settings.agentPreset:presetCordisDescription"),
        _ => None,
    };
    key.map(|key| copy_value(locale, key))
        .or(declared)
        .unwrap_or_else(|| copy_value(locale, "settings.agentPreset:noDescription"))
}

fn parse_session_rows(value: &Value) -> Vec<SessionRow> {
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let mut rows = Vec::new();
    for item in items.into_iter().flatten().take(MAX_SESSION_ROWS) {
        let Some(id) = item.get("sessionId").and_then(Value::as_str) else {
            continue;
        };
        let values = item
            .get("projections")
            .and_then(|projections| projections.get("values"));
        let projected_title = values
            .and_then(|values| values.get("title"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let cwd = item
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|cwd| !cwd.is_empty())
            .map(str::to_owned);
        rows.push(SessionRow {
            id: id.to_owned(),
            title: projected_title,
            cwd,
            blank: item.get("blank").and_then(Value::as_bool).unwrap_or(false),
            running: item
                .get("running")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            updated_at: item
                .get("updatedAt")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            parent_session_id: item
                .get("parentSessionId")
                .and_then(Value::as_str)
                .map(str::to_owned),
            origin_subagent: item.get("origin").and_then(Value::as_str) == Some("subagent"),
            agent_preset: values
                .and_then(|values| values.get("agentPreset"))
                .and_then(Value::as_str)
                .map(str::to_owned),
        });
    }
    rows
}

fn path_basename(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(path)
}

fn session_display_title(row: &SessionRow, locale: &str) -> String {
    if row.blank {
        return copy_value(locale, "workspace:session.new");
    }
    if !row.title.is_empty() {
        return row.title.clone();
    }
    if let Some(cwd) = row.cwd.as_deref() {
        let basename = path_basename(cwd);
        if !basename.is_empty() {
            return basename.to_owned();
        }
    }
    copy_value(locale, "workspace:session.untitled")
}

fn relative_time_label(updated_at: u64, locale: &str) -> String {
    const MINUTE: u64 = 60_000;
    const HOUR: u64 = 3_600_000;
    const DAY: u64 = 86_400_000;
    let now = js_sys::Date::now() as u64;
    let diff = now.saturating_sub(updated_at);
    let (unit, n) = if diff < MINUTE {
        ("now", 0)
    } else if diff < HOUR {
        ("minutes", diff / MINUTE)
    } else if diff < DAY {
        ("hours", diff / HOUR)
    } else if diff < 30 * DAY {
        ("days", diff / DAY)
    } else if diff < 365 * DAY {
        ("months", diff / (30 * DAY))
    } else {
        ("years", diff / (365 * DAY))
    };
    copy_value(locale, &format!("workspace:time.{unit}")).replace("{n}", &n.to_string())
}

fn session_matches_workspace(row: &SessionRow, workspace: &WorkspaceRow) -> bool {
    row.cwd.as_deref() == Some(workspace.path.as_str())
}

fn upsert_session_rows(rows: &mut Vec<SessionRow>, incoming: Vec<SessionRow>) {
    rows.clear();
    rows.extend(incoming.into_iter().take(MAX_SESSION_ROWS));
}

fn ensure_current_workspace_expanded(state: ShellState) {
    let Some(session_id) = state.session_id.get_untracked() else {
        return;
    };
    let Some(session) = state
        .sessions
        .get_untracked()
        .into_iter()
        .find(|session| session.id == session_id)
    else {
        return;
    };
    let Some(workspace) = state
        .workspaces
        .get_untracked()
        .into_iter()
        .find(|workspace| session_matches_workspace(&session, workspace))
    else {
        return;
    };
    if !state
        .workspace_expansion
        .get_untracked()
        .iter()
        .any(|(key, _)| key == &workspace.id)
    {
        set_workspace_expanded(state, workspace.id, true);
    }
}

async fn refresh_sessions(state: ShellState) {
    if let Ok(value) = unary_call("session/list", json!({})).await {
        state
            .sessions
            .update(|rows| upsert_session_rows(rows, parse_session_rows(&value)));
        ensure_current_workspace_expanded(state);
    }
}

/// Read one Workspace baseline through the oracle `workspace/follow` stream.
/// The stream is cancelled immediately after its mandatory first frame: this
/// preserves the browser shell's existing point-in-time refresh behavior without
/// relying on the retired non-oracle `workspace/state` unary shortcut. The mux
/// and logical stream are owned by this async scope and close on every return.
async fn refresh_workspace_state(state: ShellState) {
    let Ok(mux) = BrowserWebSocketMux::current_origin(false) else {
        return;
    };
    let mut stream = match mux.open("workspace/follow", json!({"args":{}})).await {
        Ok(stream) => stream,
        Err(_) => {
            mux.close();
            return;
        }
    };
    if let Ok(Some(Some(frame))) = stream.next().await {
        let baseline = if frame.get("type").and_then(Value::as_str) == Some("baseline") {
            frame.get("value")
        } else {
            None
        };
        if let Some(value) = baseline {
            let workspaces = value
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(parse_workspace_view)
                .take(MAX_WORKSPACES)
                .collect::<Vec<_>>();
            state.workspaces.set(workspaces);
            state.archived_sessions.set(parse_string_list(
                value,
                "archivedSessionIds",
                MAX_SESSION_ROWS,
            ));
            state.pinned_sessions.set(parse_string_list(
                value,
                "pinnedSessionIds",
                MAX_SESSION_ROWS,
            ));
            ensure_current_workspace_expanded(state);
        }
    }
    stream.cancel();
    mux.close();
}

fn apply_archive_pin_response(state: ShellState, value: &Value) {
    if let Some(ids) = value.get("archivedSessionIds") {
        let ids = ids.clone();
        state.archived_sessions.set(
            ids.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(MAX_SESSION_ROWS)
                .map(str::to_owned)
                .collect(),
        );
    }
    if let Some(ids) = value.get("pinnedSessionIds") {
        let ids = ids.clone();
        state.pinned_sessions.set(
            ids.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(MAX_SESSION_ROWS)
                .map(str::to_owned)
                .collect(),
        );
    }
}

async fn toggle_pin_session(state: ShellState, session_id: String, pinned: bool) {
    let endpoint = if pinned {
        "workspace/unpinSession"
    } else {
        "workspace/pinSession"
    };
    match unary_call(endpoint, json!({"request":{"sessionId":session_id}})).await {
        Ok(value) => {
            apply_archive_pin_response(state, &value);
            state.notice.set(None);
        }
        Err(error) => state.notice.set(Some(format!(
            "{}: {error}",
            copy_value(
                &state.locale.get_untracked(),
                if pinned {
                    "workspace:toast.unpinFailed"
                } else {
                    "workspace:toast.pinFailed"
                },
            )
        ))),
    }
}

async fn toggle_archive_session(state: ShellState, session_id: String, archived: bool) {
    let endpoint = if archived {
        "workspace/unarchiveSession"
    } else {
        "workspace/archiveSession"
    };
    let request = if archived {
        json!({"sessionId":session_id})
    } else {
        json!({"sessionId":session_id,"stopActivity":false})
    };
    match unary_call(endpoint, json!({"request":request})).await {
        Ok(value) => {
            apply_archive_pin_response(state, &value);
            if state.session_id.get_untracked().as_deref() == Some(session_id.as_str()) && !archived
            {
                state.session_id.set(None);
            }
            state.notice.set(None);
            refresh_sessions(state).await;
        }
        Err(error) => state.notice.set(Some(error.chars().take(512).collect())),
    }
}

/// The transcript opens the child; the sidebar fork leaves selection intact.
async fn fork_session(state: ShellState, session_id: String, at_seq: Option<i64>) {
    let mut request = json!({"sessionId":session_id});
    if let Some(at_seq) = at_seq {
        request["atSeq"] = json!(at_seq);
    }
    let result = unary_call("session/fork", json!({"request":request})).await;
    match result {
        Ok(value) => {
            state.notice.set(None);
            refresh_sessions(state).await;
            if at_seq.is_some() && state.session_id.get_untracked().as_deref() == Some(&session_id)
            {
                if let Some(child) = value.get("sessionId").and_then(Value::as_str) {
                    select_session(state, child.to_owned());
                }
            }
        }
        Err(error) => {
            state.notice.set(Some(format!("Fork failed: {error}")));
        }
    }
}

async fn submit_session_rename(state: ShellState) {
    let Some(dialog) = state.rename_dialog.get_untracked() else {
        return;
    };
    let title = dialog.draft.trim().to_owned();
    if title.is_empty() || dialog.busy {
        return;
    }
    state.rename_dialog.update(|current| {
        if let Some(current) = current {
            current.busy = true;
            current.error = None;
        }
    });
    let session_id = dialog.session_id.clone();
    match unary_call(
        "session/rename",
        json!({"request":{"sessionId":session_id,"title":title}}),
    )
    .await
    {
        Ok(_) => {
            state.rename_dialog.set(None);
            refresh_sessions(state).await;
        }
        Err(error) => state.rename_dialog.update(|current| {
            if let Some(current) = current {
                current.busy = false;
                current.error = Some(error.chars().take(512).collect());
            }
        }),
    }
}

fn focus_session_search(state: ShellState) {
    state.search_expanded.set(true);
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.query_selector(".wbb-searchInput").ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
}

async fn run_session_search(state: ShellState, query: String) {
    let query = query.trim().to_owned();
    if query.is_empty() {
        state.search_hits.set(Vec::new());
        state.search_has_more.set(false);
        state.search_pending.set(false);
        return;
    }
    state.search_pending.set(true);
    match unary_call("session/search", json!({"request":{"query":query}})).await {
        Ok(value) => {
            let hits = value
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .take(20)
                .filter_map(|item| {
                    Some(SessionSearchHit {
                        session_id: item.get("sessionId")?.as_str()?.to_owned(),
                        snippet: item
                            .get("snippet")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                    })
                })
                .collect();
            state.search_hits.set(hits);
            state.search_has_more.set(
                value
                    .get("hasMore")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            );
        }
        Err(_) => {
            state.search_hits.set(Vec::new());
            state.search_has_more.set(false);
        }
    }
    state.search_pending.set(false);
}

fn parse_model_catalog(value: &Value) -> Vec<ModelRow> {
    let mut rows = Vec::new();
    for group in value
        .get("groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let group_name = group
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let provider = group
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        for model in group
            .get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if rows.len() >= MAX_MODEL_ROWS {
                return rows;
            }
            let id = model
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let name = model
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_owned();
            let reasoning = model.get("reasoning");
            let effort = reasoning
                .and_then(|reasoning| reasoning.get("defaultEffort"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let efforts = reasoning
                .and_then(|reasoning| reasoning.get("efforts"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|entry| {
                    let id = entry.get("id").and_then(Value::as_str)?.to_owned();
                    let name = entry
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or(&id)
                        .to_owned();
                    Some((id, name))
                })
                .collect::<Vec<_>>();
            let effort_label = effort.as_ref().map(|effort| {
                efforts
                    .iter()
                    .find(|(id, _)| id == effort)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_else(|| effort.clone())
            });
            if !provider.is_empty() && !id.is_empty() {
                rows.push(ModelRow {
                    provider: provider.clone(),
                    model: id,
                    label: name,
                    group: group_name.clone(),
                    effort,
                    effort_label,
                    efforts,
                });
            }
        }
    }
    rows
}

fn stats_u64(data: &Value, key: &str) -> Option<u64> {
    data.get(key)?.as_u64()
}

fn elapsed_ms(later: i64, earlier: i64) -> u64 {
    later.saturating_sub(earlier).max(0) as u64
}

fn usage_output_tokens(value: Option<&Value>) -> Option<u64> {
    let output = value?.get("outputTokens")?.as_f64()?;
    (output.is_finite() && output >= 0.0).then_some(output as u64)
}

fn packed_first_member_time(record: &Value, accept_tool: bool) -> Option<i64> {
    let fragments = record
        .get("texts")
        .or_else(|| record.get("args"))?
        .as_array()?;
    let dt = record.get("dt").and_then(Value::as_array)?;
    let mut time = record.get("time0")?.as_i64()?;
    for (index, fragment) in fragments.iter().enumerate() {
        if index > 0 {
            time += dt
                .get(index - 1)
                .and_then(Value::as_i64)
                .unwrap_or_default();
        }
        let nonempty = fragment.as_str().is_some_and(|text| !text.is_empty());
        if nonempty && (accept_tool || record.get("texts").is_some()) {
            return Some(time);
        }
    }
    None
}

/// First-token boundary of the compact durable stream, mechanically reduced
/// from `assistant_stream_first_token_time` without depending on native LLM crates.
fn browser_stream_first_token_time(data: &Value) -> Option<i64> {
    for record in data.get("stream")?.as_array()? {
        match record.get("type").and_then(Value::as_str) {
            Some("text-chunks") | Some("reasoning-chunks") => {
                if let Some(time) = packed_first_member_time(record, false) {
                    return Some(time);
                }
            }
            Some("tool-call-chunks") => {
                if record.get("name").and_then(Value::as_str).is_some()
                    && let Some(time) = record.get("time0").and_then(Value::as_i64)
                {
                    return Some(time);
                }
            }
            Some("chunk") => {
                let chunk = record.get("chunk").unwrap_or(&Value::Null);
                let token = match chunk.get("type").and_then(Value::as_str) {
                    Some("text-delta") | Some("reasoning-delta") => chunk
                        .get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|text| !text.is_empty()),
                    Some("tool-call-delta") => chunk.get("name").and_then(Value::as_str).is_some(),
                    _ => false,
                };
                if token && let Some(time) = record.get("time").and_then(Value::as_i64) {
                    return Some(time);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whole-log live fold mirror of `dsh-session-session-stats` for events after
/// the exact projection baseline. State and events remain bounded by the
/// browser transcript cache; baseline values carry the durable whole log.
fn apply_browser_stats_event(fold: &mut BrowserSessionStatsFold, event: &SessionWireEvent) {
    let data = &event.data;
    match event.event_type.as_str() {
        "step/start" => {
            if let (Some(turn), Some(step)) = (stats_u64(data, "turn"), stats_u64(data, "step")) {
                fold.open_step = Some(BrowserOpenStep {
                    turn,
                    step,
                    start_time: event.time,
                    first_token_time: None,
                });
            }
        }
        "assistant/attempt" => {
            if let (Some(turn), Some(step)) = (stats_u64(data, "turn"), stats_u64(data, "step"))
                && let Some(open) = fold.open_step
                && open.turn == turn
                && open.step == step
                && open.first_token_time.is_none()
                && let Some(first) = browser_stream_first_token_time(data)
            {
                fold.open_step = Some(BrowserOpenStep {
                    first_token_time: Some(first),
                    ..open
                });
            }
        }
        "assistant/message" => {
            if let (Some(turn), Some(step)) = (stats_u64(data, "turn"), stats_u64(data, "step"))
                && let Some(open) = fold.open_step
                && open.turn == turn
                && open.step == step
            {
                let first = open
                    .first_token_time
                    .or_else(|| browser_stream_first_token_time(data));
                fold.stats.llm_ms = fold
                    .stats
                    .llm_ms
                    .saturating_add(elapsed_ms(event.time, open.start_time));
                fold.open_step = None;
                if let Some(first) = first {
                    fold.stats.ttft_ms = fold
                        .stats
                        .ttft_ms
                        .saturating_add(elapsed_ms(first, open.start_time));
                    fold.stats.ttft_steps += 1;
                    if let Some(output) = usage_output_tokens(data.get("usage")) {
                        fold.stats.decode_ms = fold
                            .stats
                            .decode_ms
                            .saturating_add(elapsed_ms(event.time, first));
                        fold.stats.decode_tokens = fold.stats.decode_tokens.saturating_add(output);
                    }
                }
            }
        }
        "tool/call" => {
            if let Some(call_id) = data.get("callId").and_then(Value::as_str) {
                if fold.pending_calls.len() < 512 {
                    fold.pending_calls.insert(call_id.to_owned(), event.time);
                }
            }
        }
        "tool/result" => {
            if let Some(call_id) = data
                .get("message")
                .and_then(|message| message.get("source"))
                .and_then(|source| source.get("callId"))
                .and_then(Value::as_str)
                && let Some(dispatched) = fold.pending_calls.remove(call_id)
            {
                fold.stats.tool_ms = fold
                    .stats
                    .tool_ms
                    .saturating_add(elapsed_ms(event.time, dispatched));
            }
        }
        "step/end" => {
            if let Some(turn) = stats_u64(data, "turn") {
                if fold.last_turn != Some(turn) {
                    fold.stats.turns += 1;
                }
                fold.stats.steps += 1;
                fold.last_turn = Some(turn);
                fold.open_step = None;
            }
        }
        "turn/end" => fold.pending_calls.clear(),
        _ => {}
    }
}

fn current_browser_session_stats(state: ShellState) -> BrowserSessionStats {
    let baseline = state.session_stats_baseline.get();
    let (as_of, initial) = baseline.unwrap_or((i64::MIN, BrowserSessionStats::default()));
    let mut fold = BrowserSessionStatsFold::seeded(initial);
    for event in state
        .transcript_events
        .get()
        .iter()
        .filter(|event| event.seq > as_of)
    {
        apply_browser_stats_event(&mut fold, event);
    }
    fold.stats
}

fn browser_stats_count_label(locale: &str, stats: BrowserSessionStats) -> String {
    copy_value(locale, "chat:stats.counts")
        .replace("{turns}", &stats.turns.to_string())
        .replace("{steps}", &stats.steps.to_string())
}

fn browser_decode_speed_label(stats: BrowserSessionStats, locale: &str) -> Option<String> {
    if stats.decode_ms == 0 {
        return None;
    }
    let tps = stats.decode_tokens as f64 / (stats.decode_ms as f64 / 1000.0);
    let formatted = if tps >= 10.0 {
        format!("{}", tps.round() as u64)
    } else {
        let rounded = (tps * 10.0).round() / 10.0;
        format!("{rounded:.1}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    Some(chat_t_with(
        Locale::from_tag(locale).unwrap_or_default(),
        "message.tokensPerSecond",
        &[(
            "tps",
            formatted
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned(),
        )],
    ))
}

fn merge_browser_usage(total: &mut BrowserTurnUsage, usage: &BrowserTurnUsage) {
    total.total_tokens = total.total_tokens.saturating_add(usage.total_tokens);
    total.input_tokens = total.input_tokens.saturating_add(usage.input_tokens);
    total.output_tokens = total.output_tokens.saturating_add(usage.output_tokens);
    total.uncached_input_tokens = total
        .uncached_input_tokens
        .saturating_add(usage.uncached_input_tokens);
    if let Some(value) = usage.cache_read_tokens {
        total.cache_read_tokens = Some(
            total
                .cache_read_tokens
                .unwrap_or_default()
                .saturating_add(value),
        );
    }
    if let Some(value) = usage.cache_write_tokens {
        total.cache_write_tokens = Some(
            total
                .cache_write_tokens
                .unwrap_or_default()
                .saturating_add(value),
        );
    }
    if let Some(value) = usage.reasoning_tokens {
        total.reasoning_tokens = Some(
            total
                .reasoning_tokens
                .unwrap_or_default()
                .saturating_add(value),
        );
    }
    for route in &usage.routes {
        if !total.routes.contains(route) {
            total.routes.push(route.clone());
        }
    }
}

fn current_browser_token_usage(state: ShellState) -> Option<BrowserTurnUsage> {
    let (as_of, mut usage) = state
        .session_token_baseline
        .get()
        .unwrap_or((i64::MIN, BrowserTurnUsage::default()));
    let mut found = state.session_token_baseline.get().is_some();
    for event in state
        .transcript_events
        .get()
        .iter()
        .filter(|event| event.seq > as_of && event.event_type == "assistant/message")
    {
        if let Some(step_usage) =
            BrowserTurnUsage::from_value(event.data.get("usage").unwrap_or(&Value::Null))
        {
            merge_browser_usage(&mut usage, &step_usage);
            found = true;
        }
    }
    if !found {
        for row in state.browser_transcript.get().rows {
            if let BrowserChatRow::Assistant(row) = row
                && let Some(step_usage) = row.usage
            {
                merge_browser_usage(&mut usage, &step_usage);
                found = true;
            }
        }
    }
    found.then_some(usage)
}

fn browser_stream_usage(stream: &Value) -> Option<BrowserTurnUsage> {
    stream.as_array()?.iter().rev().find_map(|record| {
        if record.get("type").and_then(Value::as_str) != Some("chunk") {
            return None;
        }
        let chunk = record.get("chunk")?;
        if chunk.get("type").and_then(Value::as_str) != Some("usage") {
            return None;
        }
        BrowserTurnUsage::from_value(chunk.get("usage").unwrap_or(&Value::Null))
    })
}

fn browser_event_usage(event: &SessionWireEvent) -> Option<BrowserTurnUsage> {
    if event.event_type != "assistant/message" && event.event_type != "assistant/attempt" {
        return None;
    }
    BrowserTurnUsage::from_value(event.data.get("usage").unwrap_or(&Value::Null))
        .or_else(|| browser_stream_usage(event.data.get("stream").unwrap_or(&Value::Null)))
}

fn upsert_browser_context_pressure(state: ShellState, session_id: &str, seq: i64, value: &Value) {
    let Some(pressure) = BrowserContextPressure::from_value(value) else {
        return;
    };
    state.context_pressure_projections.update(|rows| {
        if let Some(row) = rows.iter_mut().find(|(owner, _, _)| owner == session_id) {
            if seq >= row.1 {
                row.1 = seq;
                row.2 = pressure;
            }
        } else {
            rows.push((session_id.to_owned(), seq, pressure));
            while rows.len() > MAX_SESSION_ROWS {
                rows.remove(0);
            }
        }
    });
}

/// Apply one host-wide Session-control frame. Baselines seed complete wire
/// views; projection frames advance the same key event-by-event, so the meter
/// consumes the host fold rather than reconstructing billing semantics locally.
fn apply_session_control_frame(state: ShellState, frame: &Value) {
    match frame.get("type").and_then(Value::as_str) {
        Some("baseline") => {
            let Some(projections) = frame
                .get("value")
                .and_then(|value| value.get("projections"))
                .and_then(Value::as_object)
            else {
                return;
            };
            for (session_id, block) in projections {
                let seq = block
                    .get("asOfSeq")
                    .and_then(Value::as_i64)
                    .unwrap_or(i64::MIN);
                if let Some(pressure) = block
                    .get("values")
                    .and_then(|values| values.get("contextPressure"))
                {
                    upsert_browser_context_pressure(state, session_id, seq, pressure);
                }
            }
        }
        Some("projection") => {
            let Some(session_id) = frame.get("sessionId").and_then(Value::as_str) else {
                return;
            };
            let seq = frame.get("seq").and_then(Value::as_i64).unwrap_or(i64::MIN);
            if let Some(pressure) = frame
                .get("changes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|change| {
                    change.get("key").and_then(Value::as_str) == Some("contextPressure")
                })
                .filter_map(|change| change.get("val"))
                .last()
            {
                upsert_browser_context_pressure(state, session_id, seq, pressure);
            }
        }
        _ => {}
    }
}

/// Follow the host-wide projection stream with the oracle's baseline-then-
/// per-event shape. Reconnection resubscribes because closed followers lose
/// queued frames; the next baseline realigns every retained Session view.
fn spawn_session_control_follow(state: ShellState) {
    state
        .session_control_generation
        .update(|generation| *generation += 1);
    let generation = state.session_control_generation.get_untracked();
    wasm_bindgen_futures::spawn_local(async move {
        let mut retry_ms = 500_u32;
        loop {
            if state.session_control_generation.get_untracked() != generation {
                break;
            }
            let mux = match BrowserWebSocketMux::current_origin(true) {
                Ok(mux) => mux,
                Err(_) => {
                    gloo_timers::future::TimeoutFuture::new(500).await;
                    continue;
                }
            };
            let mut stream = match mux.open("session/control", json!({"args":{}})).await {
                Ok(stream) => stream,
                Err(error) => {
                    if error.is_carrier_loss() {
                        mux.reconnect();
                    }
                    gloo_timers::future::TimeoutFuture::new(retry_ms).await;
                    retry_ms = (retry_ms.saturating_mul(2)).min(5_000);
                    continue;
                }
            };
            loop {
                if state.session_control_generation.get_untracked() != generation {
                    break;
                }
                let item = match stream.next().await {
                    Ok(Some(item)) => item.unwrap_or(Value::Null),
                    Ok(None) | Err(_) => break,
                };
                if item.get("type").and_then(Value::as_str) == Some("baseline") {
                    retry_ms = 500;
                }
                apply_session_control_frame(state, &item);
            }
            stream.cancel();
            if state.session_control_generation.get_untracked() != generation {
                break;
            }
            gloo_timers::future::TimeoutFuture::new(retry_ms).await;
            retry_ms = (retry_ms.saturating_mul(2)).min(5_000);
        }
    });
}

fn current_browser_context_pressure(state: ShellState) -> Option<(u64, u64)> {
    let session_id = state.session_id.get()?;
    state
        .context_pressure_projections
        .get()
        .into_iter()
        .find(|(owner, _, _)| owner == &session_id)
        .and_then(|(_, _, pressure)| pressure.occupancy())
}

fn parse_browser_model_selection(value: &Value) -> Option<BrowserModelSelection> {
    Some(BrowserModelSelection {
        provider: value.get("provider")?.as_str()?.to_owned(),
        model: value.get("model")?.as_str()?.to_owned(),
        effort: value
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// Resolve the projection baseline plus post-baseline durable selections. The
/// scan is bounded by the same transcript event cache that drives the browser.
fn browser_session_model_selection(state: ShellState) -> Option<BrowserModelSelection> {
    let Some((as_of, mut selection)) = state.session_model_baseline.get().or_else(|| {
        state
            .optimistic_model_selection
            .get()
            .map(|selection| (i64::MIN, selection))
    }) else {
        return None;
    };
    let mut saw_post_baseline = false;
    for event in state
        .transcript_events
        .get()
        .iter()
        .filter(|event| event.seq > as_of && event.event_type == "model/selection")
    {
        if let Some(next) = parse_browser_model_selection(&event.data) {
            saw_post_baseline = true;
            selection = next;
        }
    }
    if let Some(optimistic) = state.optimistic_model_selection.get()
        && (!saw_post_baseline || selection == optimistic)
    {
        return Some(optimistic);
    }
    Some(selection)
}

fn model_row_for_selection(row: &ModelRow, selection: &BrowserModelSelection) -> ModelRow {
    let effort = selection.effort.clone().or_else(|| row.effort.clone());
    let effort_label = effort.as_ref().map(|effort| {
        row.efforts
            .iter()
            .find(|(id, _)| id == effort)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| effort.clone())
    });
    ModelRow {
        effort,
        effort_label,
        ..row.clone()
    }
}

fn displayed_model_row(state: ShellState) -> Option<ModelRow> {
    if let Some(selection) = browser_session_model_selection(state)
        && let Some(row) = state
            .models
            .get()
            .into_iter()
            .find(|row| row.provider == selection.provider && row.model == selection.model)
    {
        return Some(model_row_for_selection(&row, &selection));
    }
    state.selected_model.get()
}

fn capture_snapshot_chrome_projection(state: ShellState, frame: &SessionFollowFrame) {
    let SessionFollowFrame::Snapshot { projections, .. } = frame else {
        return;
    };
    let values = projections.get("values").unwrap_or(&Value::Null);
    if let Some(stats) = values
        .get("sessionStats")
        .and_then(BrowserSessionStats::from_value)
    {
        let as_of = projections
            .get("asOfSeq")
            .and_then(Value::as_i64)
            .unwrap_or(i64::MIN);
        state.session_stats_baseline.set(Some((as_of, stats)));
    }
    if let Some(usage) = values
        .get("tokenUsage")
        .and_then(BrowserTurnUsage::from_value)
    {
        let as_of = projections
            .get("asOfSeq")
            .and_then(Value::as_i64)
            .unwrap_or(i64::MIN);
        state.session_token_baseline.set(Some((as_of, usage)));
    }
    if let Some(pressure) = values.get("contextPressure")
        && let Some(session_id) = state.session_id.get_untracked()
    {
        let as_of = projections
            .get("asOfSeq")
            .and_then(Value::as_i64)
            .unwrap_or(i64::MIN);
        upsert_browser_context_pressure(state, &session_id, as_of, pressure);
    }
    if let Some(working_directory) = values
        .get("workingDirectory")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
    {
        let as_of = projections
            .get("asOfSeq")
            .and_then(Value::as_i64)
            .unwrap_or(i64::MIN);
        state
            .session_working_directory
            .set(Some((as_of, working_directory.to_owned())));
    }
    if let Some(selection) = values
        .get("modelSelection")
        .and_then(|projection| projection.get("next"))
        .and_then(parse_browser_model_selection)
    {
        let as_of = projections
            .get("asOfSeq")
            .and_then(Value::as_i64)
            .unwrap_or(i64::MIN);
        state.session_model_baseline.set(Some((as_of, selection)));
    }
    if values.is_object() {
        state.user_questions_baseline.set(
            values
                .get("userQuestions")
                .and_then(parse_user_questions_view)
                .unwrap_or_default(),
        );
    }
}

fn parse_presets(value: &Value) -> Vec<PresetRow> {
    value
        .get("presets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_PRESETS)
        .filter_map(|preset| {
            let id = preset.get("id")?.as_str()?.to_owned();
            Some(PresetRow {
                label: preset
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(&id)
                    .to_owned(),
                description: preset
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                is_default: preset
                    .get("isDefault")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                broken: preset
                    .get("broken")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                id,
            })
        })
        .collect()
}

fn fallback_permission_rows(locale: &str) -> Vec<PermissionRow> {
    ["read-only", "workspace-write", "danger-full-access"]
        .into_iter()
        .map(|value| PermissionRow {
            value: value.to_owned(),
            label: permission_label(value, locale),
            description: None,
        })
        .collect()
}

fn parse_permissions(value: &Value, locale: &str) -> Vec<PermissionRow> {
    value
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|option| {
            let value = option.get("value")?.as_str()?.to_owned();
            Some(PermissionRow {
                label: permission_label(&value, locale),
                description: option
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                value,
            })
        })
        .collect()
}

fn parse_directory_listing(value: &Value) -> Option<DirectoryListing> {
    let path = value.get("path")?.as_str()?.to_owned();
    let parse_entries = |name: &str, cap: usize| {
        value
            .get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(cap)
            .filter_map(|entry| {
                Some(DirectoryEntry {
                    name: entry.get("name")?.as_str()?.to_owned(),
                    path: entry.get("path")?.as_str()?.to_owned(),
                    hidden: entry
                        .get("hidden")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
            })
            .collect::<Vec<_>>()
    };
    Some(DirectoryListing {
        path,
        crumbs: parse_entries("crumbs", 64),
        entries: parse_entries("entries", MAX_DIRECTORY_ENTRIES),
        truncated: value
            .get("truncated")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

async fn read_welcome_settings(state: ShellState) -> Result<(), String> {
    let value = unary_call("settings/describe", json!({})).await?;
    let (available, acknowledged, revision) = welcome_projection(&value);
    state.welcome_available.set(available);
    state.welcome_acknowledged.set(Some(acknowledged));
    state.welcome_revision.set(revision);
    Ok(())
}

async fn acknowledge_welcome(state: ShellState) {
    if state.welcome_saving.get_untracked() {
        return;
    }
    state.welcome_saving.set(true);
    state.welcome_error.set(false);
    let args = welcome_acknowledge_args(state.welcome_revision.get_untracked());
    let result = unary_call("settings/mutate", args).await;
    let persisted = result
        .as_ref()
        .ok()
        .is_some_and(welcome_acknowledgement_persisted);
    if persisted {
        state.welcome_acknowledged.set(Some(true));
        state.welcome_available.set(true);
        state.welcome_revision.set(
            result
                .as_ref()
                .ok()
                .and_then(|namespace| namespace.get("revision"))
                .and_then(Value::as_u64),
        );
    } else {
        state.welcome_error.set(true);
        state.welcome_acknowledged.set(Some(false));
        let _ = read_welcome_settings(state).await;
    }
    state.welcome_saving.set(false);
}

/// Oracle `startSession`: expand the workspace and connect/reuse its blank
/// session. The selection stays draft-like only while that connection is in
/// flight; the created/reused blank then becomes the selected session.
fn open_session_draft(state: ShellState, workspace_id: Option<String>) {
    state.automation_main_open.set(false);
    state.plugins_main_open.set(false);
    let workspace_id = workspace_id
        .or_else(|| state.selected_workspace.get_untracked())
        .or_else(|| {
            state
                .workspaces
                .get_untracked()
                .first()
                .map(|row| row.id.clone())
        });
    let Some(workspace_id) = workspace_id else {
        return;
    };
    if state.workspace_connecting.get_untracked().as_deref() == Some(workspace_id.as_str()) {
        return;
    }
    set_workspace_expanded(state, workspace_id.clone(), true);
    state.draft_workspace.set(Some(workspace_id.clone()));
    state.session_id.set(None);
    state.notice.set(None);
    state.workspace_connecting.set(Some(workspace_id.clone()));
    wasm_bindgen_futures::spawn_local(async move {
        let _ = create_session_inner(state, Some(workspace_id.clone())).await;
        if state.workspace_connecting.get_untracked().as_deref() == Some(workspace_id.as_str()) {
            state.workspace_connecting.set(None);
        }
    });
}

async fn create_session_inner(state: ShellState, workspace_id: Option<String>) -> Option<String> {
    refresh_sessions(state).await;
    let preset = state.selected_preset.get_untracked();
    let workspace_id_for_rows = workspace_id.clone();
    let workspace_path = workspace_id_for_rows.as_deref().and_then(|id| {
        state
            .workspaces
            .get_untracked()
            .into_iter()
            .find(|row| row.id == id)
            .map(|row| row.path)
    });
    let reusable_blank = workspace_path.and_then(|path| {
        state
            .sessions
            .get_untracked()
            .into_iter()
            .find(|row| row.blank && row.cwd.as_deref() == Some(path.as_str()))
            .map(|row| row.id)
    });
    let mut request = json!({});
    if let Some(session_id) = reusable_blank {
        request["sessionId"] = json!(session_id);
    }
    if let Some(workspace_id) = workspace_id {
        set_workspace_expanded(state, workspace_id.clone(), true);
        request["workspaceId"] = json!(workspace_id);
    }
    if preset != "standard" {
        request["agentPreset"] = json!(preset);
    }
    match unary_call("session/create", json!({"request": request})).await {
        Ok(value) => {
            if let Some(id) = value.get("sessionId").and_then(Value::as_str) {
                select_session(state, id.to_owned());
                state.connection_error.set(None);
                refresh_sessions(state).await;
                return Some(id.to_owned());
            }
            None
        }
        Err(error) => {
            state
                .connection_error
                .set(Some(format!("session/create: {error}")));
            None
        }
    }
}

fn locale_value(tag: &str) -> Locale {
    Locale::from_tag(tag).unwrap_or_default()
}

const MAX_TRANSCRIPT_MESSAGES: usize = 128;
const TRANSCRIPT_EVENT_CACHE_MAX_EVENTS: usize = 512;
const TRANSCRIPT_EVENT_CACHE_MAX_BYTES: usize = 1024 * 1024;

fn transcript_event_cache_bytes(events: &[SessionWireEvent]) -> usize {
    events
        .iter()
        .map(|event| event.event_type.len() + event.data.to_string().len() + 24)
        .sum()
}

fn bound_transcript_event_cache(events: &mut Vec<SessionWireEvent>) {
    while events.len() > TRANSCRIPT_EVENT_CACHE_MAX_EVENTS
        || (events.len() > 1
            && transcript_event_cache_bytes(events) > TRANSCRIPT_EVENT_CACHE_MAX_BYTES)
    {
        events.remove(0);
    }
}

/// Oracle text extraction for message content blocks (`extractTextContent`):
/// text blocks join with newlines; non-text blocks contribute nothing.
fn wire_content_text(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Oracle system-prompt extraction (`extractTextContent` with a blank-line
/// separator and trim), distinct from ContextBody's adjacent-text runs.
fn wire_system_prompt_text(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_owned()
}

/// Oracle retention of systemic events the shared bounded projection does not
/// classify. The oracle's chat and trajectory surfaces fold `system/message`,
/// non-user `user/message` and `developer/message` context injections, and the
/// compaction lifecycle into first-class rows; dropping them starves the
/// trajectory density lanes of their input/system/compaction rows. Compaction
/// starts and their end/summary settle into one row keyed by `compactionId`,
/// mirroring the oracle compaction Definition's start/update correlation.
fn surface_data_with_turn(data: &Value, turn: Option<u64>) -> Value {
    let mut projected = data.clone();
    if let (Some(turn), Some(object)) = (turn, projected.as_object_mut()) {
        object.insert("_dshTurn".to_owned(), json!(turn));
    }
    projected
}

fn preserve_systemic_surface_rows(
    projection: &mut BrowserTranscriptProjection,
    events: &[SessionWireEvent],
) {
    let mut extra: Vec<BrowserChatRow> = Vec::new();
    let mut compactions: HashMap<String, usize> = HashMap::new();
    let mut current_turn: Option<u64> = None;
    for event in events {
        if event.event_type == "turn/start" {
            current_turn = event.data.get("turn").and_then(Value::as_u64);
        }
        let seq = event.seq as f64;
        let data = &event.data;
        let context_data = || {
            let mut data = data.clone();
            if let Some((turn, object)) = current_turn.zip(data.as_object_mut()) {
                object.insert("turn".into(), json!(turn));
            }
            data
        };
        match event.event_type.as_str() {
            "turn/start" => current_turn = data.get("turn").and_then(Value::as_u64),
            "turn/end" => current_turn = None,
            "system/message" => {
                let text = wire_system_prompt_text(
                    data.get("message")
                        .and_then(|message| message.get("content"))
                        .or_else(|| data.get("content"))
                        .unwrap_or(&Value::Null),
                );
                if text.trim().is_empty() {
                    continue;
                }
                extra.push(BrowserChatRow::Surface(BrowserSurfaceRow {
                    key: format!("system:{seq}"),
                    seq,
                    time_ms: event.time,
                    kind: "system".into(),
                    text,
                    data: surface_data_with_turn(data, current_turn),
                }));
            }
            "developer/message" => {
                let message = data.get("message").unwrap_or(data);
                let text = wire_content_text(message.get("content").unwrap_or(&Value::Null));
                if text.trim().is_empty() {
                    continue;
                }
                extra.push(BrowserChatRow::Surface(BrowserSurfaceRow {
                    key: format!("context:{seq}"),
                    seq,
                    time_ms: event.time,
                    kind: "context".into(),
                    text,
                    data: surface_data_with_turn(data, current_turn),
                }));
            }
            "user/message" => {
                let source_kind = data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str);
                // Oracle trajectory-input-message: non-user sources are context
                // injections. Genuine user input and retries project as user
                // rows upstream; answered question replies already surface.
                if source_kind.is_none() || matches!(source_kind, Some("user" | "retry")) {
                    continue;
                }
                if source_kind == Some("user-question-reply")
                    && data.pointer("/source/outcome").and_then(Value::as_str) == Some("answered")
                {
                    continue;
                }
                let text = wire_content_text(data.get("content").unwrap_or(&Value::Null));
                if text.trim().is_empty() {
                    continue;
                }
                extra.push(BrowserChatRow::Surface(BrowserSurfaceRow {
                    key: format!("context:{seq}"),
                    seq,
                    time_ms: event.time,
                    kind: "context".into(),
                    text,
                    data: surface_data_with_turn(data, current_turn),
                }));
            }
            "agent/inbox/spliced" => {
                // Injected inputs enter the durable transcript inside the
                // inbox splice, not as top-level user/message events. The
                // oracle unfolds those inserted messages into context rows;
                // user-authored inserts are already projected by the shared
                // turn input path and stay excluded here.
                for (index, message) in data
                    .get("inserted")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let source_kind = message
                        .get("source")
                        .and_then(|source| source.get("kind"))
                        .and_then(Value::as_str);
                    let role = message.get("role").and_then(Value::as_str);
                    if role == Some("user")
                        && (source_kind.is_none() || matches!(source_kind, Some("user" | "retry")))
                    {
                        continue;
                    }
                    if source_kind == Some("user-question-reply")
                        && message.pointer("/source/outcome").and_then(Value::as_str)
                            == Some("answered")
                    {
                        continue;
                    }
                    let text = wire_content_text(message.get("content").unwrap_or(&Value::Null));
                    if text.trim().is_empty() {
                        continue;
                    }
                    let mut row_data = message.clone();
                    if let Some(source) = message.get("source").cloned() {
                        if let Some(object) = row_data.as_object_mut() {
                            object.insert("source".into(), source);
                        }
                    }
                    extra.push(BrowserChatRow::Surface(BrowserSurfaceRow {
                        key: format!("context:{seq}:{}", index),
                        seq: seq + (index as f64 / 1000.0),
                        time_ms: event.time,
                        kind: "context".into(),
                        text,
                        data: surface_data_with_turn(&row_data, current_turn),
                    }));
                }
            }
            "compaction/start" | "compaction/end" | "compaction/summary" => {
                if data.get("sourceCommandId").is_some() {
                    continue;
                }
                let Some(compaction_id) = data.get("compactionId").and_then(Value::as_str) else {
                    continue;
                };
                let index = match compactions.get(compaction_id) {
                    Some(index) => *index,
                    None => {
                        let index = extra.len();
                        compactions.insert(compaction_id.to_owned(), index);
                        extra.push(BrowserChatRow::Surface(BrowserSurfaceRow {
                            key: format!("compaction:{compaction_id}"),
                            seq,
                            time_ms: event.time,
                            kind: "compaction".into(),
                            text: String::new(),
                            data: json!({"status": "running"}),
                        }));
                        index
                    }
                };
                let BrowserChatRow::Surface(row) = &mut extra[index] else {
                    continue;
                };
                match event.event_type.as_str() {
                    "compaction/end" => {
                        let error = data.get("error").and_then(Value::as_str);
                        row.data = json!({
                            "status": if error.is_some() { "error" } else { "complete" },
                            "error": error,
                        });
                        row.time_ms = event.time;
                    }
                    "compaction/summary" => {
                        let summary = data
                            .get("summary")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .or_else(|| {
                                data.get("message")
                                    .and_then(|message| message.get("content"))
                                    .map(|content| wire_content_text(content))
                                    .filter(|text| !text.is_empty())
                            });
                        if let Some(summary) = summary {
                            row.text = summary.clone();
                            if let Some(object) = row.data.as_object_mut() {
                                object.insert("summary".into(), Value::String(summary));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if extra.is_empty() {
        return;
    }
    projection.rows.extend(extra);
    projection.rows.sort_by(|left, right| {
        left.seq()
            .partial_cmp(&right.seq())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let budget = BrowserTranscriptBudget::default();
    while projection.rows.len() > budget.max_rows {
        projection.rows.remove(0);
        projection.dropped_rows += 1;
    }
}

fn project_wire_transcript(events: &[SessionWireEvent]) -> BrowserTranscriptProjection {
    let records = events
        .iter()
        .filter_map(|event| serde_json::to_value(event).ok())
        .collect::<Vec<_>>();
    let mut projection = project_browser_transcript(&records, BrowserTranscriptBudget::default());
    preserve_systemic_surface_rows(&mut projection, events);
    projection
}

fn refresh_browser_transcript_projection(state: ShellState) {
    let events = state.transcript_events.get_untracked();
    state
        .browser_transcript
        .set(project_wire_transcript(&events));
    let question_events = events
        .iter()
        .map(|event| (event.event_type.clone(), event.data.clone()))
        .collect::<Vec<_>>();
    let questions = fold_user_question_events_with_baseline(
        &state.user_questions_baseline.get_untracked(),
        &question_events,
    );
    state.user_questions.set(questions);
    reconcile_user_questions(state);
}

fn cache_follow_events(state: ShellState, frame: &SessionFollowFrame) {
    capture_snapshot_chrome_projection(state, frame);
    match frame {
        SessionFollowFrame::Snapshot { records, .. } => {
            let mut events = records
                .iter()
                .map(|record| record.event.clone())
                .collect::<Vec<_>>();
            bound_transcript_event_cache(&mut events);
            state.transcript_events.set(events);
        }
        SessionFollowFrame::Event { event } => {
            state.transcript_events.update(|events| {
                if !events.iter().any(|existing| existing.seq == event.seq) {
                    events.push(event.clone());
                    bound_transcript_event_cache(events);
                }
            });
        }
        SessionFollowFrame::AssistantStream { .. } => return,
    }
    refresh_browser_transcript_projection(state);
}

fn current_session_running(state: ShellState) -> bool {
    let Some(session_id) = state.session_id.get() else {
        return false;
    };
    state
        .sessions
        .get()
        .iter()
        .any(|row| row.id == session_id && row.running)
}
fn clear_session_transcript(state: ShellState) {
    state.session_stats_baseline.set(None);
    state.session_token_baseline.set(None);
    state.session_model_baseline.set(None);
    state.optimistic_model_selection.set(None);
    state.session_working_directory.set(None);
    state.transcript_rows.set(Vec::new());
    state.transcript_events.set(Vec::new());
    state
        .user_questions_baseline
        .set(UserQuestionProjectionView::default());
    state
        .user_questions
        .set(UserQuestionProjectionView::default());
    state
        .browser_transcript
        .set(BrowserTranscriptProjection::default());
}

fn normalize_session_follow_value(mut value: Value) -> Value {
    // Compatibility normalization for the existing wire entry shape. The raw
    // JSON transcript defect is intentionally outside this merge's scope.
    if value.get("type").and_then(Value::as_str) == Some("snapshot")
        && let Some(records) = value.get_mut("records").and_then(Value::as_array_mut)
    {
        for record in records {
            if let Some(object) = record.as_object_mut()
                && !object.contains_key("type")
            {
                object.insert("type".to_owned(), Value::String("event".to_owned()));
            }
        }
    }
    value
}

fn apply_session_follow_value(
    state: ShellState,
    projection: &mut TranscriptProjection,
    value: Value,
) -> Result<(), String> {
    let frame = serde_json::from_value::<SessionFollowFrame>(normalize_session_follow_value(value))
        .map_err(|error| error.to_string().chars().take(256).collect::<String>())?;
    cache_follow_events(state, &frame);
    projection.apply_frame(frame);
    state.transcript_rows.set(projection.rows.clone());
    state.connection_error.set(None);
    Ok(())
}

thread_local! {
    static SESSION_FOLLOW_MUX: std::cell::RefCell<Option<BrowserWebSocketMux>> =
        const { std::cell::RefCell::new(None) };
    static REMOTE_EVENT_MUX: std::cell::RefCell<Option<BrowserWebSocketMux>> =
        const { std::cell::RefCell::new(None) };
    static REMOTE_EVENT_ABORT: std::cell::RefCell<Option<web_sys::AbortController>> =
        const { std::cell::RefCell::new(None) };
    static COMPOSITION_GUARD: CompositionGuard =
        CompositionGuard::new().expect("composition observer");
}

fn upsert_pending_interaction(state: ShellState, interaction: BrowserPendingInteraction) {
    state.pending_interactions.update(|rows| {
        rows.retain(|row| row.event_id() != interaction.event_id());
        rows.push(interaction);
        while rows.len() > MAX_PENDING_INTERACTIONS {
            rows.remove(0);
        }
    });
}

fn remove_pending_interaction(state: ShellState, event_id: &str) {
    state
        .pending_interactions
        .update(|rows| rows.retain(|row| row.event_id() != event_id));
}

fn clear_pending_interactions(state: ShellState) {
    state.pending_interactions.set(Vec::new());
}

fn replace_remote_event_generation() -> Option<web_sys::AbortSignal> {
    REMOTE_EVENT_ABORT.with(|slot| {
        if let Some(previous) = slot.borrow_mut().take() {
            previous.abort();
        }
        let controller = web_sys::AbortController::new().ok()?;
        let signal = controller.signal();
        *slot.borrow_mut() = Some(controller);
        Some(signal)
    })
}

fn current_remote_event_generation_signal() -> Option<web_sys::AbortSignal> {
    REMOTE_EVENT_ABORT.with(|slot| slot.borrow().as_ref().map(web_sys::AbortController::signal))
}

fn end_remote_event_generation() {
    REMOTE_EVENT_ABORT.with(|slot| {
        if let Some(controller) = slot.borrow_mut().take() {
            controller.abort();
        }
    });
}

fn spawn_connection_rehydration(state: ShellState) {
    wasm_bindgen_futures::spawn_local(async move {
        refresh_workspace_state(state).await;
        refresh_sessions(state).await;
        if let Some(session_id) = state.session_id.get_untracked() {
            spawn_session_follow(state, session_id);
        }
    });
}

fn interaction_key(prefix: &str, agent_id: &str, call_id: Option<&str>, event_id: &str) -> String {
    match call_id {
        Some(call_id) => format!("{prefix}:{agent_id}:{call_id}"),
        None => format!("{prefix}:{agent_id}:event:{event_id}"),
    }
}

fn reconcile_user_questions(state: ShellState) {
    let Some(session_id) = state.session_id.get_untracked() else {
        return;
    };
    let view = state.user_questions.get_untracked();
    for row in &view.active {
        let key = interaction_key("question", &session_id, Some(&row.call_id), "projection");
        let exists = state
            .pending_interactions
            .get_untracked()
            .iter()
            .any(|interaction| matches!(interaction, BrowserPendingInteraction::Question(question) if question.key == key));
        if !exists {
            upsert_pending_interaction(
                state,
                BrowserPendingInteraction::Question(BrowserQuestionInteraction {
                    event_id: format!("question-projection:{session_id}:{}", row.call_id),
                    agent_id: session_id.clone(),
                    key,
                    questions: row.questions.clone(),
                    call_id: Some(row.call_id.clone()),
                    timed: true,
                    hidden: false,
                    minimized: false,
                    busy: None,
                    feedback: None,
                    index: 0,
                    drafts: initial_question_drafts(&row.questions),
                    deadline_ms: None,
                    remaining_ms: None,
                    focused: false,
                    engaged: false,
                    held: false,
                    continued: row.state == UserQuestionState::Continued,
                    settled: false,
                    waterfall: false,
                    projection_state: row.state,
                }),
            );
        }
    }
    let active = view
        .active
        .iter()
        .map(|row| row.call_id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    state.pending_interactions.update(|rows| {
        for interaction in rows.iter_mut() {
            if let BrowserPendingInteraction::Question(question) = interaction
                && question.agent_id == session_id
                && let Some(call_id) = &question.call_id
                && let Some(projected) = view.active.iter().find(|row| &row.call_id == call_id)
            {
                question.projection_state = projected.state;
                question.continued = projected.state == UserQuestionState::Continued;
                if question.continued {
                    question.waterfall = false;
                    question.deadline_ms = None;
                    question.remaining_ms = None;
                }
            }
        }
        rows.retain(|interaction| match interaction {
            BrowserPendingInteraction::Question(question)
                if question.agent_id == session_id && question.call_id.is_some() =>
            {
                let call_id = question.call_id.as_deref().unwrap_or_default();
                active.contains(call_id)
                    || question.waterfall
                    || question.busy.is_some()
                    || question.settled
            }
            _ => true,
        });
    });
}

fn spawn_question_attach_wait(
    state: ShellState,
    event_id: String,
    agent_id: String,
    call_id: String,
) {
    wasm_bindgen_futures::spawn_local(async move {
        let Some(mux) = REMOTE_EVENT_MUX.with(|slot| slot.borrow().clone()) else {
            return;
        };
        let mut stream = match mux
            .open(
                "userQuestions/attachWait",
                json!({"args":{"agentId":agent_id,"callId":call_id}}),
            )
            .await
        {
            Ok(stream) => stream,
            Err(_) => return,
        };
        let first = match stream.next().await {
            Ok(Some(Some(value))) => value,
            Ok(Some(None)) => Value::Null,
            _ => return,
        };
        let Some(remaining) = first.get("remainingMs").and_then(Value::as_f64) else {
            return;
        };
        let now = js_sys::Date::now() as i64;
        let deadline = now.saturating_add(remaining.max(0.0) as i64);
        update_question(state, &event_id, |row| {
            if row.engaged || row.held || row.continued || row.settled {
                return;
            }
            let (next_deadline, next_remaining) =
                question_attach_deadline(deadline, row.focused, now);
            row.deadline_ms = next_deadline;
            row.remaining_ms = next_remaining;
        });
        loop {
            match stream.next().await {
                Ok(Some(Some(_))) | Ok(Some(None)) => continue,
                Ok(None) => {
                    let active = lookup_question(state, &event_id).is_some_and(|row| {
                        row.waterfall && !row.settled && !row.continued && row.busy.is_none()
                    });
                    if active {
                        reject_question(
                            state,
                            event_id.clone(),
                            "ASK_TIMED_OUT",
                            ASK_TIMED_OUT_MESSAGE,
                        );
                    }
                    break;
                }
                Err(_) => break,
            }
        }
    });
}

fn accept_remote_event_invocation(
    state: ShellState,
    invocation: dsh_client_ui_core::interaction::RemoteEventInvocation,
) {
    match invocation.event.as_str() {
        "approval/request" => {
            let Some(request) = parse_approval_request(&invocation.request) else {
                return;
            };
            upsert_pending_interaction(
                state,
                BrowserPendingInteraction::Approval(BrowserApprovalInteraction {
                    key: interaction_key(
                        "approval",
                        &invocation.agent_id,
                        request.call_id.as_deref(),
                        &invocation.event_id,
                    ),
                    event_id: invocation.event_id,
                    agent_id: invocation.agent_id,
                    tool_name: request.tool_name,
                    call_id: request.call_id,
                    reason: request.reason,
                    display_reason: request.display_reason,
                    answered: false,
                }),
            );
        }
        "user-questions/request" => {
            let Some(questions) =
                parse_question_items(invocation.request.get("questions").unwrap_or(&Value::Null))
            else {
                return;
            };
            if questions.is_empty() {
                return;
            }
            let wait = invocation.request.get("wait").and_then(Value::as_object);
            let call_id = wait
                .and_then(|wait| wait.get("callId"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let timed = wait
                .and_then(|wait| wait.get("timed"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let key = interaction_key(
                "question",
                &invocation.agent_id,
                call_id.as_deref(),
                &invocation.event_id,
            );
            let event_id = invocation.event_id.clone();
            let agent_id = invocation.agent_id.clone();
            let existing = state
                .pending_interactions
                .get_untracked()
                .iter()
                .any(|row| matches!(row, BrowserPendingInteraction::Question(question) if question.key == key));
            if existing {
                state.pending_interactions.update(|rows| {
                    if let Some(BrowserPendingInteraction::Question(question)) = rows.iter_mut().find(|row| {
                        matches!(row, BrowserPendingInteraction::Question(question) if question.key == key)
                    }) {
                        question.event_id = event_id.clone();
                        question.questions = questions.clone();
                        question.drafts = initial_question_drafts(&questions);
                        question.timed = timed;
                        question.hidden = false;
                        question.continued = false;
                        question.settled = false;
                        question.waterfall = true;
                        question.projection_state = UserQuestionState::Open;
                    }
                });
            } else {
                upsert_pending_interaction(
                    state,
                    BrowserPendingInteraction::Question(BrowserQuestionInteraction {
                        key,
                        event_id: event_id.clone(),
                        agent_id: agent_id.clone(),
                        drafts: initial_question_drafts(&questions),
                        questions,
                        call_id: call_id.clone(),
                        timed,
                        hidden: false,
                        minimized: false,
                        busy: None,
                        feedback: None,
                        index: 0,
                        deadline_ms: None,
                        remaining_ms: None,
                        focused: false,
                        engaged: false,
                        held: false,
                        continued: false,
                        settled: false,
                        waterfall: true,
                        projection_state: UserQuestionState::Open,
                    }),
                );
            }
            if timed && let Some(call_id) = call_id {
                spawn_question_attach_wait(state, event_id, agent_id, call_id);
            }
        }
        _ => {}
    }
}

async fn post_remote_event_result(
    args: Value,
    generation_signal: Option<web_sys::AbortSignal>,
) -> Result<(), String> {
    unary_call_with_signal("$events/result", args, generation_signal.as_ref())
        .await
        .map(|_| ())
}

fn spawn_answer_remote_event(
    state: ShellState,
    event_id: String,
    outcome: Value,
    rejection: Option<(&'static str, &'static str)>,
    after: impl FnOnce(ShellState, String, Result<(), String>) + 'static,
) {
    let Some(client_id) = state.remote_event_client_id.get_untracked() else {
        after(
            state,
            event_id,
            Err("remote event stream is not ready".to_owned()),
        );
        return;
    };
    let args = match rejection {
        Some((code, message)) => remote_event_rejection_args(&client_id, &event_id, code, message),
        None => remote_event_result_args(&client_id, &event_id, outcome),
    };
    let generation_signal = current_remote_event_generation_signal();
    wasm_bindgen_futures::spawn_local(async move {
        let result = post_remote_event_result(args, generation_signal).await;
        after(state, event_id, result);
    });
}

fn settle_question(state: ShellState, event_id: String, answer: Value, remote_channel: bool) {
    let Some(current) = lookup_question(state, &event_id) else {
        return;
    };
    state.pending_interactions.update(|rows| {
        if let Some(BrowserPendingInteraction::Question(question)) =
            rows.iter_mut().find(|row| row.event_id() == event_id)
        {
            question.busy = Some("answer");
            question.feedback = None;
        }
    });
    if current.continued && !current.waterfall {
        let Some(call_id) = current.call_id.clone() else {
            return;
        };
        let agent_id = current.agent_id.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let result = unary_call(
                "userQuestions/answer",
                json!({"agentId":agent_id,"callId":call_id,"answer":answer}),
            )
            .await
            .map(|_| ());
            state.pending_interactions.update(|rows| {
                if let Some(BrowserPendingInteraction::Question(question)) =
                    rows.iter_mut().find(|row| row.event_id() == event_id)
                {
                    match result {
                        Ok(()) => {
                            question.busy = None;
                            question.settled = true;
                            question.hidden = true;
                        }
                        Err(error) => {
                            question.busy = None;
                            question.feedback = Some(error.chars().take(512).collect());
                        }
                    }
                }
            });
        });
        return;
    }
    spawn_answer_remote_event(
        state,
        event_id,
        answer,
        None,
        move |state, event_id, result| {
            state.pending_interactions.update(|rows| {
                if let Some(BrowserPendingInteraction::Question(question)) =
                    rows.iter_mut().find(|row| row.event_id() == event_id)
                {
                    match result {
                        Ok(()) => {
                            question.busy = None;
                            question.settled = true;
                            question.waterfall = false;
                            if remote_channel {
                                question.hidden = true;
                            }
                        }
                        Err(error) => {
                            question.busy = None;
                            question.feedback = Some(error.chars().take(512).collect());
                        }
                    }
                }
            });
        },
    );
}

fn reject_question(state: ShellState, event_id: String, code: &'static str, message: &'static str) {
    state.pending_interactions.update(|rows| {
        if let Some(BrowserPendingInteraction::Question(question)) =
            rows.iter_mut().find(|row| row.event_id() == event_id)
        {
            question.busy = Some("cancel");
            question.feedback = None;
        }
    });
    spawn_answer_remote_event(
        state,
        event_id,
        Value::Null,
        Some((code, message)),
        |state, event_id, result| {
            if result.is_ok() {
                let keep = lookup_question(state, &event_id)
                    .is_some_and(|row| row.call_id.is_some() && row.timed);
                if keep {
                    update_question(state, &event_id, |row| {
                        row.busy = None;
                        row.waterfall = false;
                        row.deadline_ms = None;
                        row.remaining_ms = None;
                    });
                } else {
                    remove_pending_interaction(state, &event_id);
                }
                return;
            }
            state.pending_interactions.update(|rows| {
                if let Some(BrowserPendingInteraction::Question(question)) =
                    rows.iter_mut().find(|row| row.event_id() == event_id)
                {
                    question.busy = None;
                    question.feedback = result.err().map(|error| error.chars().take(512).collect());
                }
            });
        },
    );
}

fn hide_question_panel(state: ShellState, event_id: &str) {
    state.pending_interactions.update(|rows| {
        if let Some(BrowserPendingInteraction::Question(question)) =
            rows.iter_mut().find(|row| row.event_id() == event_id)
        {
            question.hidden = true;
        }
    });
}

fn update_question(
    state: ShellState,
    event_id: &str,
    update: impl FnOnce(&mut BrowserQuestionInteraction),
) {
    state.pending_interactions.update(|rows| {
        if let Some(question) = rows.iter_mut().find_map(|row| match row {
            BrowserPendingInteraction::Question(question) if question.event_id == event_id => {
                Some(question)
            }
            _ => None,
        }) {
            update(question);
        }
    });
}

async fn refresh_model_catalog(state: ShellState) {
    state
        .model_catalog_generation
        .update(|generation| *generation += 1);
    let generation = state.model_catalog_generation.get_untracked();
    let Ok(value) = unary_call("session/modelCatalog", json!({})).await else {
        return;
    };
    if state.model_catalog_generation.get_untracked() != generation {
        return;
    }
    let rows = parse_model_catalog(&value);
    if let Some(default) = value.get("default") {
        let provider = default
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let model = default
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if let Some(row) = rows
            .iter()
            .find(|row| row.provider == provider && row.model == model)
            .or_else(|| rows.first())
        {
            state.selected_model.set(Some(row.clone()));
        }
    }
    state.models.set(rows);
}

fn spawn_remote_event_listener(state: ShellState) {
    state
        .remote_event_generation
        .update(|generation| *generation += 1);
    let generation = state.remote_event_generation.get_untracked();
    wasm_bindgen_futures::spawn_local(async move {
        let mut retry_ms = 500_u32;
        loop {
            if state.remote_event_generation.get_untracked() != generation {
                break;
            }
            let mux = match BrowserWebSocketMux::current_origin(true) {
                Ok(mux) => mux,
                Err(error) => {
                    state
                        .connection_error
                        .set(Some(format!("remote events: {error}")));
                    gloo_timers::future::TimeoutFuture::new(500).await;
                    continue;
                }
            };
            REMOTE_EVENT_MUX.with(|slot| *slot.borrow_mut() = Some(mux.clone()));
            let mut stream = match mux.open("$events", json!({"args":{}})).await {
                Ok(stream) => stream,
                Err(error) => {
                    let carrier_lost = error.is_carrier_loss();
                    state
                        .connection_error
                        .set(Some(format!("remote events: {error}")));
                    if carrier_lost {
                        mux.reconnect();
                    }
                    gloo_timers::future::TimeoutFuture::new(retry_ms).await;
                    retry_ms = (retry_ms.saturating_mul(2)).min(5_000);
                    continue;
                }
            };
            let failed: Option<(String, bool)>;
            loop {
                if state.remote_event_generation.get_untracked() != generation {
                    failed = Some(("generation ended".to_owned(), false));
                    break;
                }
                let item = match stream.next().await {
                    Ok(Some(item)) => item.unwrap_or(Value::Null),
                    Ok(None) => {
                        failed = Some(("remote event stream ended".to_owned(), false));
                        break;
                    }
                    Err(error) => {
                        failed = Some((error.to_string(), error.is_carrier_loss()));
                        break;
                    }
                };
                match parse_remote_event_downlink(&item) {
                    Ok(dsh_client_ui_core::interaction::RemoteEventDownlink::Ready {
                        client_id,
                    }) => {
                        retry_ms = 500;
                        let _generation_signal = replace_remote_event_generation();
                        state.remote_event_client_id.set(Some(client_id));
                        state.connection_error.set(None);
                        spawn_connection_rehydration(state);
                    }
                    Ok(dsh_client_ui_core::interaction::RemoteEventDownlink::Waterfall(
                        invocation,
                    )) => accept_remote_event_invocation(state, invocation),
                    Ok(dsh_client_ui_core::interaction::RemoteEventDownlink::Cancel {
                        event_id,
                    }) => remove_pending_interaction(state, &event_id),
                    Ok(dsh_client_ui_core::interaction::RemoteEventDownlink::Emit {
                        event,
                        ..
                    }) => {
                        if matches!(
                            event.as_str(),
                            "llm/adapters-updated"
                                | "llm/models-updated"
                                | "settings/document-updated"
                                | "credentials/record-updated"
                                | "credentials/reference-updated"
                        ) {
                            wasm_bindgen_futures::spawn_local(async move {
                                refresh_model_catalog(state).await;
                            });
                        }
                    }
                    Err(error) => state
                        .connection_error
                        .set(Some(format!("remote events: {error}"))),
                }
            }
            end_remote_event_generation();
            clear_pending_interactions(state);
            state.remote_event_client_id.set(None);
            stream.cancel();
            if state.remote_event_generation.get_untracked() != generation {
                break;
            }
            if let Some((error, carrier_lost)) = failed {
                state
                    .connection_error
                    .set(Some(format!("remote events: {error}")));
                if carrier_lost {
                    mux.reconnect();
                }
            }
            gloo_timers::future::TimeoutFuture::new(retry_ms).await;
            retry_ms = (retry_ms.saturating_mul(2)).min(5_000);
        }
    });
}

/// Oracle `sessionStatus/follow` consumer: every connection starts with a
/// complete baseline, then whole-record replacements. Reconnects resubscribe
/// because the Host discards queued frames for closed followers. Reading marks
/// stay disabled until a baseline arrives, matching the oracle `readingReady`
/// gate on the Session menu's mark entry.
fn spawn_reading_follow(state: ShellState) {
    state
        .reading_generation
        .update(|generation| *generation += 1);
    let generation = state.reading_generation.get_untracked();
    wasm_bindgen_futures::spawn_local(async move {
        let mut retry_ms = 500_u32;
        loop {
            if state.reading_generation.get_untracked() != generation {
                break;
            }
            let mux = match BrowserWebSocketMux::current_origin(true) {
                Ok(mux) => mux,
                Err(_) => {
                    gloo_timers::future::TimeoutFuture::new(500).await;
                    continue;
                }
            };
            let mut stream = match mux.open("sessionStatus/follow", json!({"args":{}})).await {
                Ok(stream) => stream,
                Err(error) => {
                    state.reading_ready.set(false);
                    if error.is_carrier_loss() {
                        mux.reconnect();
                    }
                    gloo_timers::future::TimeoutFuture::new(retry_ms).await;
                    retry_ms = (retry_ms.saturating_mul(2)).min(5_000);
                    continue;
                }
            };
            loop {
                if state.reading_generation.get_untracked() != generation {
                    break;
                }
                let item = match stream.next().await {
                    Ok(Some(item)) => item.unwrap_or(Value::Null),
                    Ok(None) => break,
                    Err(_) => break,
                };
                let frame_type = item.get("type").and_then(Value::as_str).unwrap_or_default();
                if frame_type == "baseline" {
                    retry_ms = 500;
                    let rows = item
                        .get("items")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(parse_reading_row)
                        .collect::<Vec<_>>();
                    state.session_reading.set(rows);
                    state.reading_ready.set(true);
                } else if frame_type == "changed" {
                    if let Some(row) = item.get("state").and_then(parse_reading_row) {
                        state.session_reading.update(|rows| {
                            match rows
                                .iter_mut()
                                .find(|existing| existing.session_id == row.session_id)
                            {
                                Some(existing) => *existing = row,
                                None => rows.push(row),
                            }
                        });
                    }
                }
            }
            state.reading_ready.set(false);
            stream.cancel();
            if state.reading_generation.get_untracked() != generation {
                break;
            }
            gloo_timers::future::TimeoutFuture::new(retry_ms).await;
            retry_ms = (retry_ms.saturating_mul(2)).min(5_000);
        }
    });
}

fn parse_reading_row(value: &Value) -> Option<BrowserReadingRow> {
    Some(BrowserReadingRow {
        session_id: value.get("sessionId")?.as_str()?.to_owned(),
        completed_turn: value
            .get("completedTurn")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        read_turn: value.get("readTurn").and_then(Value::as_i64).unwrap_or(0),
        manual_unread: value
            .get("manualUnread")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn reading_row_for(state: ShellState, session_id: &str) -> Option<BrowserReadingRow> {
    state
        .session_reading
        .get_untracked()
        .into_iter()
        .find(|row| row.session_id == session_id)
}

/// Oracle `markSession`: explicit marks replace the manual reminder; a read
/// mark advances through the latest completion this Client knows.
async fn mark_session_reading(state: ShellState, session_id: String, unread: bool) {
    let through_turn = reading_row_for(state, &session_id)
        .map(|row| row.completed_turn)
        .unwrap_or(0);
    let action = if unread {
        json!({"type": "unread"})
    } else {
        json!({"type": "read", "throughTurn": through_turn})
    };
    match unary_call(
        "sessionStatus/mark",
        json!({"sessionId": session_id, "action": action}),
    )
    .await
    {
        Ok(_) => state.notice.set(None),
        Err(_) => state.notice.set(Some(copy_value(
            &state.locale.get_untracked(),
            "workspace:toast.readingFailed",
        ))),
    }
}

fn close_session_follow(state: ShellState) {
    state
        .follow_generation
        .update(|generation| *generation += 1);
    if let Some(mux) = SESSION_FOLLOW_MUX.with(|slot| slot.borrow_mut().take()) {
        mux.close();
    }
}

fn spawn_session_follow(state: ShellState, session_id: String) {
    close_session_follow(state);
    clear_session_transcript(state);
    let generation = state.follow_generation.get_untracked();
    wasm_bindgen_futures::spawn_local(async move {
        let mux = match BrowserWebSocketMux::current_origin(true) {
            Ok(mux) => mux,
            Err(error) => {
                state
                    .connection_error
                    .set(Some(format!("session/follow: {error}")));
                return;
            }
        };
        if state.follow_generation.get_untracked() == generation {
            SESSION_FOLLOW_MUX.with(|slot| *slot.borrow_mut() = Some(mux.clone()));
        }
        let mut projection = TranscriptProjection::default();
        while state.follow_generation.get_untracked() == generation {
            let request = json!({
                "address": {"kind":"session","sessionId":session_id},
                "activate": true,
                "assistantStream": true,
                "maxMessages": MAX_TRANSCRIPT_MESSAGES,
            });
            let mut stream = match mux
                .open("session/follow", json!({ "args": { "request": request } }))
                .await
            {
                Ok(stream) => stream,
                Err(error) => {
                    if state.follow_generation.get_untracked() != generation {
                        break;
                    }
                    state
                        .connection_error
                        .set(Some(format!("session/follow: {error}")));
                    mux.reconnect();
                    gloo_timers::future::TimeoutFuture::new(500).await;
                    continue;
                }
            };
            state.connection_error.set(None);
            loop {
                if state.follow_generation.get_untracked() != generation {
                    break;
                }
                match stream.next().await {
                    Ok(Some(Some(frame))) => {
                        if state.follow_generation.get_untracked() == generation
                            && let Err(error) =
                                apply_session_follow_value(state, &mut projection, frame)
                        {
                            state
                                .notice
                                .set(Some(format!("session/follow frame rejected: {error}")));
                        }
                    }
                    Ok(Some(None)) => {}
                    Ok(None) | Err(_) => break,
                }
            }
            stream.cancel();
            if state.follow_generation.get_untracked() != generation {
                break;
            }
            mux.reconnect();
            gloo_timers::future::TimeoutFuture::new(500).await;
        }
        mux.close();
        if state.follow_generation.get_untracked() == generation {
            SESSION_FOLLOW_MUX.with(|slot| *slot.borrow_mut() = None);
        }
    });
}

/// Restart the live follow stream at the durable snapshot boundary. Session
/// selection uses the same path; cancellation uses it as the immediate central
/// recovery read while the reconnection supervisor remains authoritative.
async fn refresh_transcript(state: ShellState) {
    if let Some(session_id) = state.session_id.get_untracked() {
        spawn_session_follow(state, session_id);
    } else {
        close_session_follow(state);
        clear_session_transcript(state);
    }
}

async fn cancel_turn(state: ShellState) {
    let Some(session_id) = state.session_id.get_untracked() else {
        return;
    };
    match unary_call(
        "session/cancel",
        json!({"request": {"sessionId": session_id}}),
    )
    .await
    {
        Ok(_) => {
            state.notice.set(None);
            refresh_sessions(state).await;
            refresh_transcript(state).await;
        }
        Err(error) => state.notice.set(Some(format!("Stop failed: {error}"))),
    }
}

async fn cancel_session_prompt(state: ShellState) {
    cancel_turn(state).await;
}

fn select_session(state: ShellState, session_id: String) {
    state.automation_main_open.set(false);
    state.plugins_main_open.set(false);
    state.conversation_view.set("chat".to_owned());
    state.session_panel_overlay.set(false);
    state.optimistic_model_selection.set(None);
    state.draft_workspace.set(None);
    state.session_id.set(Some(session_id.clone()));
    ensure_command_catalog(state, session_id.clone());
    spawn_session_follow(state, session_id);
}

fn clear_composer_text(state: ShellState) {
    state.composer_reference_tokens.set(Vec::new());
    state.composer_command_claim.set(None);
    state.draft.set(String::new());
    state.composer_menu.set(None);
    if let Some(element) = composer_input_element() {
        element.set_text_content(Some(""));
    }
}

/// Execute one Host command through the same `commands/execute` admission
/// boundary as the oracle. `None` means the line named no host command.
async fn execute_slash_command(
    state: ShellState,
    session_id: String,
    line: String,
    attachments: Vec<Value>,
) -> bool {
    let result = unary_call(
        "commands/execute",
        json!({"agentId": session_id, "line": line, "submittedAttachments": attachments}),
    )
    .await;
    match result {
        Ok(value) if !value.is_null() => {
            let failed = value
                .get("result")
                .and_then(|result| result.get("kind"))
                .and_then(Value::as_str)
                == Some("error");
            if failed {
                let text = value
                    .get("result")
                    .and_then(|result| result.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("Command failed");
                state.notice.set(Some(text.to_owned()));
                false
            } else {
                clear_composer_text(state);
                clear_ready_composer_attachments(state);
                state.notice.set(None);
                refresh_sessions(state).await;
                refresh_transcript(state).await;
                true
            }
        }
        Ok(_) => {
            state
                .notice
                .set(Some("Unknown or unavailable slash command".to_owned()));
            false
        }
        Err(error) => {
            state.notice.set(Some(format!("Command failed: {error}")));
            false
        }
    }
}

fn insert_composer_reference(state: ShellState, item: ComposerMenuItem) {
    let token = item.insert.trim_end().to_owned();
    if token.is_empty() {
        return;
    }
    let skill = token.starts_with('/');
    state.composer_reference_tokens.update(|rows| {
        rows.retain(|row| row.token != token);
        rows.push(ComposerReferenceToken {
            token: token.clone(),
            label: if skill {
                token.clone()
            } else {
                item.label.clone()
            },
            appearance: if skill { "skill" } else { item.kind },
        });
        rows.truncate(64);
    });
    replace_composer_trigger(state, format!("{token} "));
}

fn activate_composer_menu_item(state: ShellState, item: ComposerMenuItem) {
    match item.action {
        "pick-file" => {
            replace_composer_trigger(state, String::new());
            click_composer_file_input();
        }
        "open-model" => {
            replace_composer_trigger(state, String::new());
            open_menu(state, "model");
        }
        "open-permission" => {
            replace_composer_trigger(state, String::new());
            open_menu(state, "permission");
        }
        "claim" => {
            let canonical = format!("/{} ", item.name);
            let shown = item.insert.clone();
            let hint = session_command_catalog(state)
                .and_then(|rows| rows.into_iter().find(|row| row.name == item.name))
                .and_then(|row| row.hint);
            state
                .composer_command_claim
                .set(Some((canonical, shown.clone(), hint)));
            replace_composer_trigger(state, shown);
        }
        "execute" => {
            replace_composer_trigger(state, String::new());
            if let Some(session_id) = state.session_id.get_untracked() {
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = execute_slash_command(
                        state,
                        session_id,
                        format!("/{}", item.name),
                        Vec::new(),
                    )
                    .await;
                });
            }
        }
        _ if item.insert.starts_with('@') || item.insert.starts_with('/') => {
            insert_composer_reference(state, item)
        }
        _ => replace_composer_trigger(state, item.insert),
    }
}

fn line_matches_claim(line: &str, token: &str) -> bool {
    line == token
        || line
            .strip_prefix(token)
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

/// Sample the browser zone for one exact outbound prompt operation, matching
/// the oracle's `Intl.DateTimeFormat().resolvedOptions().timeZone` capture.
fn resolved_browser_client_time_zone() -> Result<String, &'static str> {
    let format = js_sys::Intl::DateTimeFormat::default();
    let options = format.resolved_options();
    let zone = js_sys::Reflect::get(
        options.as_ref(),
        &wasm_bindgen::JsValue::from_str("timeZone"),
    )
    .map_err(|_| "browser time zone is unavailable")?;
    zone.as_string()
        .filter(|zone| !zone.is_empty())
        .ok_or("browser time zone is unavailable")
}

async fn send_prompt(state: ShellState, gesture: ComposerSubmitGesture) {
    let text = state.draft.get_untracked().trim().to_owned();
    // Oracle startSession normally finishes connecting the reusable blank
    // before input; when a very fast submit races that connection, join the
    // in-flight attempt rather than creating a duplicate session.
    let session_id = match state.session_id.get_untracked() {
        Some(session_id) => Some(session_id),
        None => match state.draft_workspace.get_untracked() {
            Some(workspace) => {
                if state.workspace_connecting.get_untracked().as_deref() == Some(workspace.as_str())
                {
                    for _ in 0..100 {
                        gloo_timers::future::TimeoutFuture::new(50).await;
                        if state.workspace_connecting.get_untracked().as_deref()
                            != Some(workspace.as_str())
                        {
                            break;
                        }
                    }
                }
                if let Some(session_id) = state.session_id.get_untracked() {
                    Some(session_id)
                } else {
                    create_session_inner(state, Some(workspace)).await
                }
            }
            None => None,
        },
    };
    let Some(session_id) = session_id else {
        state
            .notice
            .set(Some("Session is not connected yet".to_owned()));
        return;
    };
    let attachments = state.attachments.get_untracked();
    if (text.is_empty() && attachments.is_empty()) || state.sending.get_untracked() {
        return;
    }
    if attachments
        .iter()
        .any(|row| row.state != BrowserAttachmentState::Ready)
    {
        state.notice.set(Some(copy_value(
            &state.locale.get_untracked(),
            "conversation:attachment.pending",
        )));
        return;
    }
    if text.starts_with('/') {
        if let Some((canonical, shown, _hint)) = state.composer_command_claim.get_untracked() {
            let shown_prefix = shown.trim_end().to_owned();
            let matches_claim = line_matches_claim(&text, &shown_prefix)
                || line_matches_claim(&text, canonical.trim_end());
            if matches_claim {
                state.sending.set(true);
                let prefix_len = if line_matches_claim(&text, &shown_prefix) {
                    shown_prefix.len()
                } else {
                    canonical.trim_end().len()
                };
                let args = text[prefix_len.min(text.len())..].trim_start().to_owned();
                let submitted = attachments
                    .iter()
                    .filter_map(|row| row.receipt_id.clone())
                    .map(|receipt_id| json!({"type":"file","receiptId":receipt_id}))
                    .collect::<Vec<_>>();
                let settled = execute_slash_command(
                    state,
                    session_id.clone(),
                    format!("{canonical}{args}"),
                    submitted,
                )
                .await;
                state.sending.set(false);
                let _ = settled;
                return;
            }
            state.composer_command_claim.set(None);
        }
        let line = text.clone();
        let token = line.split_whitespace().next().unwrap_or_default();
        let bare = token.len() == line.len();
        if bare && token == "/model" {
            clear_composer_text(state);
            open_menu(state, "model");
            return;
        }
        if bare && token == "/permission" {
            clear_composer_text(state);
            open_menu(state, "permission");
            return;
        }
        let command_name = token.trim_start_matches('/');
        let command = session_command_catalog(state)
            .unwrap_or_else(|| {
                [
                    "goal",
                    "plan",
                    "feedback",
                    "compact",
                    "permission",
                    "export",
                ]
                .into_iter()
                .map(|name| SlashCommandDescriptor {
                    name: name.to_owned(),
                    description: String::new(),
                    has_input: matches!(name, "goal" | "plan" | "feedback"),
                    hint: None,
                })
                .collect()
            })
            .into_iter()
            .find(|row| row.name == command_name);
        if let Some(command) = command {
            if command.has_input {
                // Oracle Enter on a host input command is the claim transition,
                // never direct execution. A second Enter submits through the
                // claim's canonical execute line.
                let canonical = format!("/{} ", command.name);
                state.composer_command_claim.set(Some((
                    canonical,
                    format!("{token} "),
                    command.hint.clone(),
                )));
                state.composer_menu.set(None);
                set_composer_text(state, text);
                return;
            }
            if bare {
                state.sending.set(true);
                let settled =
                    execute_slash_command(state, session_id.clone(), line, Vec::new()).await;
                state.sending.set(false);
                let _ = settled;
                return;
            }
        }
    }
    state.sending.set(true);
    let running = current_session_running(state);
    // This web host's session/prompt backend owns both queue follow-up and live
    // steer delivery, so steering is available while a compatible turn runs.
    let mode = resolve_submit_mode(state.busy_enter.get_untracked(), running, gesture, running);
    let mut content = Vec::new();
    if !text.is_empty() {
        content.push(json!({"type":"text","text":text}));
    }
    for attachment in attachments.iter().filter_map(|row| row.receipt_id.clone()) {
        content.push(json!({"type":"file","receiptId":attachment}));
    }
    let client_time_zone = match resolved_browser_client_time_zone() {
        Ok(zone) => zone,
        Err(error) => {
            state.notice.set(Some(format!("Prompt failed: {error}")));
            state.sending.set(false);
            return;
        }
    };
    let request = json!({
        "requestId": Uuid::new_v4().to_string(),
        "sessionId": session_id,
        "mode": submit_mode_as_str(mode),
        "content": content,
        "clientTimeZone": client_time_zone,
    });
    let result = unary_call("session/prompt", json!({"request": request})).await;
    match result {
        Ok(_) => {
            state.draft.set(String::new());
            state.composer_menu.set(None);
            clear_ready_composer_attachments(state);
            if let Some(element) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| {
                    document
                        .query_selector("[data-composer-input]")
                        .ok()
                        .flatten()
                })
            {
                element.set_text_content(Some(""));
            }
            state.notice.set(None);
            refresh_sessions(state).await;
        }
        Err(error) => state.notice.set(Some(format!("Prompt failed: {error}"))),
    }
    state.sending.set(false);
}

fn browser_retryable_failure(state: ShellState) -> bool {
    if state.session_id.get_untracked().is_none()
        || current_session_running(state)
        || state.sending.get_untracked()
        || !state.draft.get_untracked().trim().is_empty()
        || pending_interaction_for_session(state).is_some()
    {
        return false;
    }
    state
        .browser_transcript
        .get_untracked()
        .rows
        .iter()
        .rev()
        .take(12)
        .any(|row| match row {
            BrowserChatRow::Turn(row) => matches!(
                row.end_kind,
                BrowserTurnEndKind::Error | BrowserTurnEndKind::MaxTokens
            ),
            BrowserChatRow::Surface(row) => {
                matches!(row.kind.as_str(), "turn-error" | "turn-max-tokens")
            }
            _ => false,
        })
}

/// Retry a completed failed turn through the same queue-click path as the
/// TypeScript input hub. The retry projection, not the empty draft, supplies
/// the user message identity; this deliberately bypasses the normal blank-draft
/// rejection exactly once a retryable failure is selected.
async fn retry_failed_turn(state: ShellState) {
    if !browser_retryable_failure(state) {
        return;
    }
    let Some(session_id) = state.session_id.get_untracked() else {
        return;
    };
    state.sending.set(true);
    let client_time_zone = match resolved_browser_client_time_zone() {
        Ok(zone) => zone,
        Err(error) => {
            state.notice.set(Some(format!("Prompt failed: {error}")));
            state.sending.set(false);
            return;
        }
    };
    let request = json!({
        "requestId": Uuid::new_v4().to_string(),
        "sessionId": session_id,
        "mode": "queue",
        "content": [],
        "clientTimeZone": client_time_zone,
    });
    let result = unary_call("session/prompt", json!({"request": request})).await;
    match result {
        Ok(_) => {
            state.notice.set(None);
            refresh_sessions(state).await;
        }
        Err(error) => state.notice.set(Some(format!("Prompt failed: {error}"))),
    }
    state.sending.set(false);
}

async fn load_directory_signal(
    browse: RwSignal<Option<DirectoryListing>>,
    browse_error: RwSignal<Option<String>>,
    path: Option<String>,
) {
    let args = path
        .map(|path| json!({"path":path}))
        .unwrap_or_else(|| json!({}));
    match unary_call("directoryPicker/list", args).await {
        Ok(value) => {
            browse.set(parse_directory_listing(&value));
            browse_error.set(None);
        }
        Err(error) => browse_error.set(Some(error)),
    }
}

fn spawn_workspace_adopt(state: ShellState, path: String) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(value) = unary_call("workspace/create", json!({"request":{"path":path}})).await {
            if let Some(row) = parse_workspace(&value) {
                state.selected_workspace.set(Some(row.id.clone()));
                state.workspaces.update(|rows| {
                    if !rows.iter().any(|existing| existing.id == row.id)
                        && rows.len() < MAX_WORKSPACES
                    {
                        rows.push(row.clone());
                    }
                });
                open_session_draft(state, Some(row.id));
            }
        }
    });
    state.active_menu.set(None);
}

fn open_workspace_picker(state: ShellState) {
    if state.directory_opening.get_untracked() || state.directory_browse.get_untracked().is_some() {
        return;
    }
    state.active_menu.set(None);
    state.directory_opening.set(true);
    state.directory_browse_error.set(None);
    wasm_bindgen_futures::spawn_local(async move {
        match unary_call_detailed("directoryPicker/list", json!({"path":null}), None).await {
            Ok(value) => state.directory_browse.set(parse_directory_listing(&value)),
            Err((Some(code), _)) if code == "directory-picker/unavailable" => {
                match unary_call("directoryPicker/pick", json!({})).await {
                    Ok(path) => {
                        if let Some(path) = path.as_str() {
                            spawn_workspace_adopt(state, path.to_owned());
                        }
                    }
                    Err(error) => state.notice.set(Some(error)),
                }
            }
            Err((_, error)) => state.notice.set(Some(error)),
        }
        state.directory_opening.set(false);
    });
}

fn open_session_menu(state: ShellState, session_id: String, title: String, x: f64, y: f64) {
    state.session_menu.set(Some(SessionMenuState {
        session_id,
        title,
        x,
        y,
    }));
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector("[data-session-menu] [role='menuitem']:not([disabled])")
                    .ok()
                    .flatten()
            })
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
}

fn open_workspace_menu(state: ShellState, workspace_id: String, title: String, x: f64, y: f64) {
    state.workspace_menu.set(Some(WorkspaceMenuState {
        workspace_id,
        title,
        x,
        y,
    }));
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector("[data-workspace-menu] [role='menuitem']:not([disabled])")
                    .ok()
                    .flatten()
            })
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
}

async fn submit_workspace_dialog(state: ShellState) {
    let Some(dialog) = state.workspace_dialog.get_untracked() else {
        return;
    };
    if dialog.busy {
        return;
    }
    if dialog.action == "rename" && dialog.draft.trim().is_empty() {
        return;
    }
    state.workspace_dialog.update(|current| {
        if let Some(current) = current {
            current.busy = true;
            current.error = None;
        }
    });
    let result = if dialog.action == "rename" {
        unary_call(
            "workspace/rename",
            json!({"request":{"workspaceId":dialog.workspace_id,"title":dialog.draft.trim()}}),
        )
        .await
    } else {
        unary_call(
            "workspace/delete",
            json!({"request":{"workspaceId":dialog.workspace_id}}),
        )
        .await
    };
    match result {
        Ok(_) => {
            state.workspace_dialog.set(None);
            refresh_workspace_state(state).await;
        }
        Err(error) => state.workspace_dialog.update(|current| {
            if let Some(current) = current {
                current.busy = false;
                current.error = Some(error.chars().take(512).collect());
            }
        }),
    }
}

fn copy_session_id(state: ShellState, session_id: String) {
    let copied = web_sys::window().map(|window| {
        let _ = window.navigator().clipboard().write_text(&session_id);
    });
    let locale = state.locale.get_untracked();
    state.notice.set(Some(copy_value(
        &locale,
        if copied.is_some() {
            "workspace:toast.sessionIdCopied"
        } else {
            "workspace:toast.sessionIdCopyFailed"
        },
    )));
}

#[component]
fn OpenInApplicationMenuItem(
    state: ShellState,
    session_id: String,
    application: &'static str,
    application_name: &'static str,
) -> impl IntoView {
    let click = move |_| {
        state.session_menu.set(None);
        let cwd = state
            .sessions
            .get_untracked()
            .into_iter()
            .find(|row| row.id == session_id)
            .and_then(|row| row.cwd);
        if let Some(path) = cwd {
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(error) = unary_call(
                    "session/openWorkspacePath",
                    json!({"request":{"path":path,"application":application}}),
                )
                .await
                {
                    let _ = error;
                }
            });
        }
    };
    view! {
        <button type="button" role="menuitem" data-open-in-app=application on:click=click>{external_icon(14)}<span><strong>{application_name}</strong></span></button>
    }
}

/// Oracle MenuRow shortcut chrome: right-aligned keycaps hidden from assistive
/// technology while the button carries `aria-keyshortcuts`.
fn menu_shortcut_hint(state: ShellState, command: &'static str) -> impl IntoView {
    move || {
        let hint = browser_shortcut_hint(state, command);
        view! {
          <span class="dsh-menuShortcut" aria-hidden="true" data-shortcut-aria=hint.aria>
            <span class="dsh-menuKeys">
                {hint.keys.into_iter().map(|key| view! { <kbd class="dsh-menuKey">{key}</kbd> }).collect_view()}
            </span>
          </span>
        }
    }
}

#[component]
fn OpenInMenu(state: ShellState, session_id: String) -> impl IntoView {
    view! {
        <>
            <OpenInApplicationMenuItem state=state session_id=session_id.clone() application="finder" application_name="Finder"/>
            <OpenInApplicationMenuItem state=state session_id=session_id.clone() application="xcode" application_name="Xcode"/>
            <OpenInApplicationMenuItem state=state session_id=session_id.clone() application="terminal" application_name="Terminal"/>
            <OpenInApplicationMenuItem state=state session_id=session_id.clone() application="cursor" application_name="Cursor"/>
            <OpenInApplicationMenuItem state=state session_id=session_id.clone() application="vscode" application_name="Visual Studio Code"/>
            <OpenInApplicationMenuItem state=state session_id=session_id application="zed" application_name="Zed"/>
        </>
    }
}

#[component]
fn SessionContextMenu(state: ShellState) -> impl IntoView {
    let menu_ref = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        let Some(menu) = state.session_menu.get() else {
            return;
        };
        let Some(element) = menu_ref.get() else {
            return;
        };
        let html = element.unchecked_ref::<web_sys::HtmlElement>();
        let rect = element.get_bounding_client_rect();
        let viewport_width = web_sys::window()
            .and_then(|window| window.inner_width().ok())
            .and_then(|width| width.as_f64())
            .unwrap_or(1440.0);
        let viewport_height = web_sys::window()
            .and_then(|window| window.inner_height().ok())
            .and_then(|height| height.as_f64())
            .unwrap_or(900.0);
        let width = rect.width().max(224.0);
        let height = rect.height().max(34.0);
        let left = menu.x.min((viewport_width - width - 8.0).max(8.0));
        let below = menu.y + height + 8.0 <= viewport_height;
        let top = if below {
            menu.y
        } else {
            (menu.y - height).max(8.0)
        };
        let style = html.style();
        let _ = style.set_property("left", &format!("{}px", left.max(8.0)));
        let _ = style.set_property("top", &format!("{top}px"));
        let _ = style.set_property(
            "max-height",
            &format!("{}px", (viewport_height - 16.0).max(120.0)),
        );
    });
    let locale = state.locale;
    view! {
      <Show when=move || state.session_menu.get().is_some()>
        <Portal>
          {move || state.session_menu.get().map(|menu| {
            let session_id = menu.session_id.clone();
            let title = menu.title.clone();
            let menu_title = title.clone();
            let pin_id = session_id.clone();
            let rename_id = session_id.clone();
            let fork_id = session_id.clone();
            let copy_id = session_id.clone();
            let archive_id = session_id.clone();
            view! {
              <div node_ref=menu_ref class="dsh-workspace-menu dsh-session-context-menu" data-session-menu role="menu" aria-label=title.clone() on:keydown=menu_keydown>
                {move || {
                  let archived = state.archived_sessions.get().iter().any(|id| id == &session_id);
                  let pinned = state.pinned_sessions.get().iter().any(|id| id == &session_id);
                  let mark_session_id = session_id.clone();
                  view! {
                    <>
                      <button type="button" role="menuitem" disabled=archived on:click={
                        let pin_id = pin_id.clone();
                        move |_| {
                          state.session_menu.set(None);
                          wasm_bindgen_futures::spawn_local(toggle_pin_session(state, pin_id.clone(), pinned));
                        }
                      }>{pin_icon(14)}<span><strong>{move || copy_value(&locale.get(), if pinned { "workspace:menu.unpinSession" } else { "workspace:menu.pinSession" })}</strong></span></button>
                      <button type="button" role="menuitem" disabled=archived aria-keyshortcuts=move || browser_shortcut_hint(state, "session.rename").aria on:click={
                        let rename_id = rename_id.clone();
                        let rename_title = menu_title.clone();
                        move |_| {
                          state.session_menu.set(None);
                          state.rename_dialog.set(Some(RenameDialogState {
                            session_id: rename_id.clone(),
                            draft: rename_title.clone(),
                            busy: false,
                            error: None,
                          }));
                        }
                      }>{edit_icon(14)}<span><strong>{move || copy_value(&locale.get(), "workspace:rename")}</strong></span>{menu_shortcut_hint(state, "session.rename")}</button>
                      {move || {
                        // Oracle `session.read-state` at order 250: archived rows read as
                        // read and offer no mark; the entry stays visible but disabled
                        // until the Host reading baseline arrives.
                        if archived {
                          return ().into_any();
                        }
                        let mark_id = mark_session_id.clone();
                        let reading = state.session_reading.get();
                        let row = reading.iter().find(|row| row.session_id == mark_session_id);
                        let unread = row.map(BrowserReadingRow::unread).unwrap_or(false);
                        let ready = state.reading_ready.get();
                        let icon = if unread { mail_read_icon(14).into_any() } else { mail_unread_icon(14).into_any() };
                        view! {
                          <button type="button" role="menuitem" disabled=!ready aria-keyshortcuts=move || browser_shortcut_hint(state, "session.toggleRead").aria on:click={
                            let mark_id = mark_id.clone();
                            move |_| {
                              state.session_menu.set(None);
                              wasm_bindgen_futures::spawn_local(mark_session_reading(state, mark_id.clone(), !unread));
                            }
                          }>{icon}<span><strong>{move || copy_value(&locale.get(), if unread { "workspace:menu.markRead" } else { "workspace:menu.markUnread" })}</strong></span>{menu_shortcut_hint(state, "session.toggleRead")}</button>
                        }.into_any()
                      }}
                      <button type="button" role="menuitem" aria-keyshortcuts=move || browser_shortcut_hint(state, "session.fork").aria on:click={
                        let fork_id = fork_id.clone();
                        move |_| {
                          state.session_menu.set(None);
                          wasm_bindgen_futures::spawn_local(fork_session(state, fork_id.clone(), None));
                        }
                      }>{fork_icon(14)}<span><strong>{move || copy_value(&locale.get(), "workspace:menu.fork")}</strong></span>{menu_shortcut_hint(state, "session.fork")}</button>
                      <button type="button" role="menuitem" class="dsh-menuSeparatorBefore" on:click={
                        let copy_id = copy_id.clone();
                        move |_| {
                          state.session_menu.set(None);
                          copy_session_id(state, copy_id.clone());
                        }
                      }>{copy_icon(14)}<span><strong>{move || copy_value(&locale.get(), "workspace:menu.sessionId")}</strong></span></button>
                      <div class="dsh-openInItem" role="none">
                        <button type="button" role="menuitem" aria-haspopup="menu">{external_icon(14)}<span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.openIn")}</strong></span><span class="dsh-menuChevron">{chevron_right_icon(12)}</span></button>
                        <div class="dsh-openInSubmenu" role="menu">
                          <OpenInMenu state=state session_id=session_id.clone()/>
                        </div>
                      </div>
                      <button type="button" role="menuitem" class="dsh-menuSeparatorBefore" aria-keyshortcuts=move || browser_shortcut_hint(state, "session.archive").aria on:click={
                        let archive_id = archive_id.clone();
                        move |_| {
                          state.session_menu.set(None);
                          wasm_bindgen_futures::spawn_local(toggle_archive_session(state, archive_id.clone(), archived));
                        }
                      }>{archive_icon(14)}<span><strong>{move || copy_value(&locale.get(), if archived { "workspace:menu.unarchiveSession" } else { "workspace:menu.archiveSession" })}</strong></span>{menu_shortcut_hint(state, "session.archive")}</button>
                    </>
                  }
                }}
              </div>
            }
          })}
        </Portal>
      </Show>
    }
}

#[component]
fn WorkspaceContextMenu(state: ShellState) -> impl IntoView {
    let menu_ref = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        let Some(menu) = state.workspace_menu.get() else {
            return;
        };
        let Some(element) = menu_ref.get() else {
            return;
        };
        let html = element.unchecked_ref::<web_sys::HtmlElement>();
        let rect = element.get_bounding_client_rect();
        let viewport_width = web_sys::window()
            .and_then(|window| window.inner_width().ok())
            .and_then(|width| width.as_f64())
            .unwrap_or(1440.0);
        let viewport_height = web_sys::window()
            .and_then(|window| window.inner_height().ok())
            .and_then(|height| height.as_f64())
            .unwrap_or(900.0);
        let width = rect.width().max(224.0);
        let height = rect.height().max(34.0);
        let left = menu.x.min((viewport_width - width - 8.0).max(8.0));
        let below = menu.y + height + 8.0 <= viewport_height;
        let top = if below {
            menu.y
        } else {
            (menu.y - height).max(8.0)
        };
        let style = html.style();
        let _ = style.set_property("left", &format!("{}px", left.max(8.0)));
        let _ = style.set_property("top", &format!("{top}px"));
        let _ = style.set_property(
            "max-height",
            &format!("{}px", (viewport_height - 16.0).max(120.0)),
        );
    });
    let locale = state.locale;
    view! {
      <Show when=move || state.workspace_menu.get().is_some()>
        <Portal>
          {move || state.workspace_menu.get().map(|menu| {
            let workspace_id = menu.workspace_id.clone();
            let reveal_workspace_id = workspace_id.clone();
            let title = menu.title.clone();
            let rename_title = title.clone();
            let delete_title = title.clone();
            view! {
              <div node_ref=menu_ref class="dsh-workspace-menu dsh-workspace-context-menu" data-workspace-menu role="menu" aria-label=title.clone() on:keydown=menu_keydown>
                <button type="button" role="menuitem" on:click={
                  let workspace_id = workspace_id.clone();
                  move |_| {
                    state.workspace_menu.set(None);
                    state.workspace_dialog.set(Some(WorkspaceDialogState {
                      workspace_id: workspace_id.clone(),
                      action: "rename",
                      title: rename_title.clone(),
                      draft: rename_title.clone(),
                      busy: false,
                      error: None,
                    }));
                  }
                }>{edit_icon(14)}<span><strong>{move || copy_value(&locale.get(), "workspace:rename")}</strong></span></button>
                {move || {
                  let reveal_row = state.workspaces.get().into_iter().find(|row| row.id == reveal_workspace_id);
                  let path = reveal_row.as_ref().map(|row| row.path.clone()).unwrap_or_default();
                  let mac = web_sys::window()
                    .map(|window| window.navigator().platform().unwrap_or_default().to_ascii_lowercase().contains("mac"))
                    .unwrap_or(false);
                  let label = copy_value(&locale.get(), if mac { "open-in-app:menu.finder" } else { "open-in-app:menu.reveal" });
                  view! { <button type="button" role="menuitem" disabled=!mac on:click=move |_| {
                    state.workspace_menu.set(None);
                    let path = path.clone();
                    wasm_bindgen_futures::spawn_local(async move {
                      if let Err(error) = unary_call("session/openWorkspacePath", json!({"request":{"path":path,"action":"reveal"}})).await {
                        let _ = error;
                      }
                    });
                  }>{folder_open_outline_icon(14)}<span><strong>{label}</strong></span></button> }
                }}
                <button type="button" role="menuitem" class="dsh-menuSeparatorBefore dsh-menuDanger" on:click=move |_| {
                  state.workspace_menu.set(None);
                  state.workspace_dialog.set(Some(WorkspaceDialogState {
                    workspace_id: workspace_id.clone(),
                    action: "delete",
                    title: delete_title.clone(),
                    draft: String::new(),
                    busy: false,
                    error: None,
                  }));
                }>{trash_icon(14)}<span><strong>{move || copy_value(&locale.get(), "workspace:delete.workspace")}</strong></span></button>
              </div>
            }
          })}
        </Portal>
      </Show>
    }
}

#[component]
fn WorkspaceActionDialog(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      <Show when=move || state.workspace_dialog.get().is_some()>
        <Portal>
          <div class="dp-mask" data-modal-root>
            <div class="dp-createDialog dsh-workspace-action-dialog" role="dialog" aria-modal="true" aria-labelledby="dsh-workspace-action-title">
              {move || state.workspace_dialog.get().map(|dialog| {
                let rename = dialog.action == "rename";
                let title_text = copy_value(&locale.get_untracked(), if rename { "workspace:rename.workspace.title" } else { "workspace:delete.workspace" });
                let description = copy_value(&locale.get_untracked(), "workspace:delete.desc").replace("{name}", &dialog.title);
                view! {
                  <>
                    <div class="dp-createBody">
                      <h3 id="dsh-workspace-action-title" class="dp-createTitle">{title_text}</h3>
                      {rename.then(|| view! {
                        <input class="wbb-renameInput" type="text" aria-label=move || copy_value(&locale.get(), "workspace:field.workspaceName") prop:value=move || state.workspace_dialog.get().map(|current| current.draft).unwrap_or_default() disabled=move || state.workspace_dialog.get().is_some_and(|current| current.busy) on:input=move |event| {
                          let value = event_target_value(&event);
                          state.workspace_dialog.update(|current| {
                            if let Some(current) = current {
                              current.draft = value.clone();
                              current.error = None;
                            }
                          });
                        } on:keydown=move |event| {
                          if event.key() == "Enter" {
                            event.prevent_default();
                            wasm_bindgen_futures::spawn_local(submit_workspace_dialog(state));
                          }
                        }/>
                      })}
                      {(!rename).then(|| view! { <p class="wbb-deleteDescription">{description.clone()}</p> })}
                      {move || state.workspace_dialog.get().is_some_and(|current| current.busy).then(|| view! { <div class="wbb-deleteStatus" role="status">{move || copy_value(&locale.get(), "workspace:delete.pending")}</div> })}
                      {move || state.workspace_dialog.get().and_then(|current| current.error).map(|error| view! { <div class="wbb-renameError" role="alert">{error}</div> })}
                    </div>
                    <div class="dp-createActions">
                      <button type="button" class="dsh-button" disabled=move || state.workspace_dialog.get().is_some_and(|current| current.busy) on:click=move |_| state.workspace_dialog.set(None)>{move || copy_value(&locale.get(), "directory-browser:browser.cancel")}</button>
                      <button type="button" class=if rename { "dsh-button dsh-buttonPrimary" } else { "dsh-button dsh-buttonPrimary wbb-deleteAction" } disabled=move || state.workspace_dialog.get().is_none_or(|current| current.busy || (current.action == "rename" && current.draft.trim().is_empty())) on:click=move |_| wasm_bindgen_futures::spawn_local(submit_workspace_dialog(state))>{move || copy_value(&locale.get(), if rename { "workspace:rename" } else { "workspace:delete.workspace" })}</button>
                    </div>
                  </>
                }
              })}
            </div>
          </div>
        </Portal>
      </Show>
    }
}

#[component]
fn SessionRenameDialog(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      <Show when=move || state.rename_dialog.get().is_some()>
        <Portal>
          <div class="dp-mask" data-modal-root>
            <div class="dp-createDialog dsh-rename-dialog" role="dialog" aria-modal="true" aria-labelledby="dsh-session-rename-title">
              <div class="dp-createBody">
                <h3 id="dsh-session-rename-title" class="dp-createTitle">{move || copy_value(&locale.get(), "workspace:rename.session.title")}</h3>
                <input class="wbb-renameInput" type="text" aria-label=move || copy_value(&locale.get(), "workspace:field.sessionName") prop:value=move || state.rename_dialog.get().map(|dialog| dialog.draft).unwrap_or_default() disabled=move || state.rename_dialog.get().is_some_and(|dialog| dialog.busy) on:input=move |event| {
                  let value = event_target_value(&event);
                  state.rename_dialog.update(|dialog| {
                    if let Some(dialog) = dialog {
                      dialog.draft = value.clone();
                      dialog.error = None;
                    }
                  });
                } on:keydown=move |event| {
                  if event.key() == "Enter" {
                    event.prevent_default();
                    wasm_bindgen_futures::spawn_local(submit_session_rename(state));
                  }
                }/>
                {move || state.rename_dialog.get().and_then(|dialog| dialog.error).map(|error| view! { <div class="wbb-renameError" role="alert">{error}</div> })}
              </div>
              <div class="dp-createActions">
                <button type="button" class="dsh-button" disabled=move || state.rename_dialog.get().is_some_and(|dialog| dialog.busy) on:click=move |_| state.rename_dialog.set(None)>{move || copy_value(&locale.get(), "directory-browser:browser.cancel")}</button>
                <button type="button" class="dsh-button dsh-buttonPrimary" disabled=move || state.rename_dialog.get().is_none_or(|dialog| dialog.busy || dialog.draft.trim().is_empty()) on:click=move |_| wasm_bindgen_futures::spawn_local(submit_session_rename(state))>{move || copy_value(&locale.get(), "workspace:rename")}</button>
              </div>
            </div>
          </div>
        </Portal>
      </Show>
    }
}

fn schedule_workspace_hover_card(state: ShellState, row: WorkspaceRow, event: web_sys::MouseEvent) {
    let Some(target) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    let rect = target.get_bounding_client_rect();
    let generation = state.workspace_hover_generation.get_untracked() + 1;
    state.workspace_hover_generation.set(generation);
    state.workspace_hover_card.set(None);
    // Oracle HoverCardGroup: once one card in the group has shown, the group
    // is warm and sibling rows open without the first-display dwell.
    let dwell = if state.workspace_hover_warm.get_untracked() {
        0
    } else {
        800
    };
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(dwell).await;
        if state.workspace_hover_generation.get_untracked() != generation
            || state
                .workspace_menu
                .get_untracked()
                .is_some_and(|menu| menu.workspace_id == row.id)
        {
            return;
        }
        let viewport_width = web_sys::window()
            .and_then(|window| window.inner_width().ok())
            .and_then(|width| width.as_f64())
            .unwrap_or(1440.0);
        let viewport_height = web_sys::window()
            .and_then(|window| window.inner_height().ok())
            .and_then(|height| height.as_f64())
            .unwrap_or(900.0);
        let width = 244.0;
        let estimated_height = 112.0;
        let right = rect.right() + 8.0;
        let left = if right + width <= viewport_width - 8.0 {
            right
        } else {
            (rect.left() - width - 8.0).max(8.0)
        };
        let top = if rect.top() + estimated_height <= viewport_height - 8.0 {
            rect.top()
        } else {
            (viewport_height - estimated_height - 8.0).max(8.0)
        };
        state.workspace_hover_warm.set(true);
        state
            .workspace_hover_card
            .set(Some(WorkspaceHoverCardState {
                title: workspace_label_copy(&row, &state.locale.get_untracked()),
                workspace_id: row.id,
                path: row.path,
                created_at: row.created_at,
                left,
                top,
            }));
    });
}

/// Instant dismissal for menu-open suppression and explicit closes; the
/// group warmth survives only through the pointer grace below.
fn dismiss_workspace_hover_card_now(state: ShellState) {
    state
        .workspace_hover_generation
        .update(|generation| *generation += 1);
    state.workspace_hover_card.set(None);
    state.workspace_hover_warm.set(false);
}

/// Oracle pointer-grace close (POINTER_GRACE_MS = 200): leaving the anchor or
/// the card arms a 200ms close that entering another row or the card itself
/// cancels, so the pointer may cross the gap without losing the card. When
/// the close completes the group's warmth ends with it.
fn dismiss_workspace_hover_card(state: ShellState) {
    let generation = state.workspace_hover_generation.get_untracked() + 1;
    state.workspace_hover_generation.set(generation);
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(200).await;
        if state.workspace_hover_generation.get_untracked() != generation {
            return;
        }
        state.workspace_hover_card.set(None);
        state.workspace_hover_warm.set(false);
    });
}

#[component]
fn WorkspaceHoverCard(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      <Show when=move || state.workspace_hover_card.get().is_some()>
        <Portal>
          {move || state.workspace_hover_card.get().map(|card| {
            let created = workspace_created_label(&card.created_at, &locale.get_untracked());
            view! {
              <div class="hc-card hc-compact wr-hoverCard" data-workspace-hover-card style:left=format!("{}px", card.left) style:top=format!("{}px", card.top) on:mouseenter=move |_| {
                state.workspace_hover_generation.update(|generation| *generation += 1);
              } on:mouseleave=move |_| dismiss_workspace_hover_card(state)>
                <div class="wr-hoverContent">
                  <div class="wr-hoverTitle">{card.title}</div>
                  <div class="wr-hoverPath">{abbreviated_home_path(&card.path)}</div>
                  <div class="wr-hoverTime">{created}</div>
                </div>
              </div>
            }
          })}
        </Portal>
      </Show>
    }
}

#[component]
fn WorkspaceSection(row: WorkspaceRow, state: ShellState) -> impl IntoView {
    let locale = state.locale;
    let project_row = row.clone();
    let class_row = project_row.clone();
    let expanded_row = project_row.clone();
    let folder_state_row = project_row.clone();
    let folder_icon_row = project_row.clone();
    let arrow_row = project_row.clone();
    let workspace_actions_row = project_row.clone();
    let new_session_actions_row = project_row.clone();
    view! {
      <section class="wbb-groupSection">
        <div class=move || {
            let menu_open = state.workspace_menu.get().is_some_and(|menu| menu.workspace_id == class_row.id);
            if menu_open { "wr-projectRow wr-menuOpen" } else { "wr-projectRow" }
        } role="treeitem" aria-expanded=move || workspace_expanded(&state.workspace_expansion.get(), &expanded_row.id).to_string() tabindex="0" on:click={
          let toggle_row = project_row.clone();
          move |_| {
            let expanded = workspace_expanded(&state.workspace_expansion.get_untracked(), &toggle_row.id);
            set_workspace_expanded(state, toggle_row.id.clone(), !expanded);
          }
        } on:keydown={
          let toggle_row = project_row.clone();
          move |event| {
            if event.key() != "Enter" && event.key() != " " {
              return;
            }
            event.prevent_default();
            let expanded = workspace_expanded(&state.workspace_expansion.get_untracked(), &toggle_row.id);
            set_workspace_expanded(state, toggle_row.id.clone(), !expanded);
          }
        } on:mouseenter={
          let hover_row = project_row.clone();
          move |event| schedule_workspace_hover_card(state, hover_row.clone(), event)
        } on:mouseleave=move |_| dismiss_workspace_hover_card(state) on:contextmenu={
          let menu_row = project_row.clone();
          move |event| {
            event.prevent_default();
            dismiss_workspace_hover_card_now(state);
            let title = workspace_label_copy(&menu_row, &state.locale.get_untracked());
            open_workspace_menu(state, menu_row.id.clone(), title, f64::from(event.client_x()), f64::from(event.client_y()));
          }
        }><span class=move || {
          let expanded = workspace_expanded(&state.workspace_expansion.get(), &folder_state_row.id);
          let active = expanded && state.session_id.get().is_some_and(|selected| {
            state.sessions.get().iter().any(|session| {
              session.id == selected && !session.origin_subagent && session_matches_workspace(session, &folder_state_row)
            })
          });
          if active { "wr-slot wr-folder wr-folderActive" } else { "wr-slot wr-folder" }
        }>{move || if workspace_expanded(&state.workspace_expansion.get(), &folder_icon_row.id) { folder_open_icon(16).into_any() } else { folder_icon(16).into_any() }}</span><span class="wr-slot wr-chevron"><span class=move || if workspace_expanded(&state.workspace_expansion.get(), &arrow_row.id) { "wr-arrow wr-arrowOpen" } else { "wr-arrow" }>{triangle_right_icon(14)}</span></span><span class="wr-projectText"><span class="wr-title">{workspace_label_copy(&row, &locale.get_untracked())}</span></span><span class="wr-rowActions" on:click=move |event| event.stop_propagation()><button type="button" class="wr-iconButton" aria-label=move || copy_value(&locale.get(), "workspace:actions.workspace.aria").replace("{name}", &workspace_label_copy(&workspace_actions_row, &locale.get())) aria-haspopup="menu" on:click={
          let menu_row = project_row.clone();
          move |event| {
            event.stop_propagation();
            if state.workspace_menu.get_untracked().is_some_and(|menu| menu.workspace_id == menu_row.id) {
              state.workspace_menu.set(None);
            } else {
              let title = workspace_label_copy(&menu_row, &state.locale.get_untracked());
              open_workspace_menu(state, menu_row.id.clone(), title, f64::from(event.client_x()), f64::from(event.client_y()) + 12.0);
            }
          }
        }>{more_icon(16)}</button><button type="button" class="wr-iconButton" aria-label=move || copy_value(&locale.get(), "workspace:actions.newSession.aria").replace("{name}", &workspace_label_copy(&new_session_actions_row, &locale.get())) title=move || copy_value(&locale.get(), "workspace:actions.newSession") on:click={
          let create_row = project_row.clone();
          move |event| {
            event.stop_propagation();
            open_session_draft(state, Some(create_row.id.clone()));
          }
        }>{new_chat_icon(14)}</button></span></div>
        {move || {
          let workspace = row.clone();
          if !workspace_expanded(&state.workspace_expansion.get(), &workspace.id) {
            return view! { <span class="wr-visuallyHidden"></span> }.into_any();
          }
          let archived_ids = state.archived_sessions.get();
          let pinned_ids = state.pinned_sessions.get();
          let pin_position = |id: &str| pinned_ids.iter().position(|row| row == id).unwrap_or(usize::MAX);
          let mut sessions = state.sessions.get().into_iter()
            .filter(|session| !session.origin_subagent && session_matches_workspace(session, &workspace))
            .filter(|session| !archived_ids.iter().any(|id| id == &session.id))
            .filter(|session| !session.blank || state.session_id.get().as_deref() == Some(session.id.as_str()))
            .collect::<Vec<_>>();
          sessions.sort_by(|left, right| {
            let left_pinned = pinned_ids.iter().any(|id| id == &left.id);
            let right_pinned = pinned_ids.iter().any(|id| id == &right.id);
            right_pinned.cmp(&left_pinned)
              .then_with(|| pin_position(&left.id).cmp(&pin_position(&right.id)))
              .then_with(|| right.updated_at.cmp(&left.updated_at))
              .then_with(|| left.id.cmp(&right.id))
          });
          // Oracle useNewSession draft row: a client-side "New Session" row
          // sits above the materialized sessions until the first prompt.
          let draft_active = state.draft_workspace.get().as_deref() == Some(workspace.id.as_str());
          if sessions.is_empty() && !draft_active {
            sessions.push(SessionRow {
              id: state.session_id.get().unwrap_or_default(),
              title: String::new(),
              cwd: Some(workspace.path.clone()),
              blank: true,
              running: false,
              updated_at: 0,
              parent_session_id: None,
              origin_subagent: false,
              agent_preset: None,
            });
          }
          let draft_row = draft_active.then(|| {
            view! {
              <div class=move || if state.session_id.get().is_none() { "wr-sessionRow wr-selected" } else { "wr-sessionRow" } role="treeitem" aria-selected=move || state.session_id.get().is_none().to_string() tabindex="0"
                on:click=move |_| {
                  state.session_id.set(None);
                }
                on:keydown=move |event| {
                  if event.key() == "Enter" || event.key() == " " {
                    event.prevent_default();
                    state.session_id.set(None);
                  }
                }>
                <span class="wr-slot"></span>
                <span class="wr-title">{move || copy_value(&locale.get(), "sidebar:session.new")}</span>
              </div>
            }
          });
          let session_rows = sessions.into_iter().map(|session| {
            let aria_session = session.id.clone();
            let click_session = session.id.clone();
            let selected_id = session.id.clone();
            let key_session = session.id.clone();
            let row_key = session.id.clone();
            let menu_id = session.id.clone();
            let context_id = session.id.clone();
            let action_id = session.id.clone();
            let rename_id = session.id.clone();
            let title_session = session.clone();
            let display_title = session_display_title(&title_session, &locale.get_untracked());
            let context_title = display_title.clone();
            let rename_title = display_title.clone();
            let action_title = display_title.clone();
            let aria_title = display_title.clone();
            let blank = session.blank;
            let running = session.running;
            let updated_at = session.updated_at;
            let archived = archived_ids.iter().any(|id| id == &session.id);
            let pinned = pinned_ids.iter().any(|id| id == &session.id);
            let approval_session = session.id.clone();
            let awaiting_approval = Memo::new(move |_| {
                !archived && state.pending_interactions.with(|items| items.iter().any(|item| {
                    matches!(item, BrowserPendingInteraction::Approval(approval)
                        if approval.agent_id == approval_session)
                }))
            });
            view! {
              <div class=move || {
                  let selected = state.session_id.get().as_deref() == Some(selected_id.as_str());
                  let menu_open = state.session_menu.get().is_some_and(|menu| menu.session_id == selected_id);
                  match (selected, menu_open, archived) {
                    (true, true, true) => "wr-sessionRow wr-selected wr-menuOpen wr-archived",
                    (true, true, false) => "wr-sessionRow wr-selected wr-menuOpen",
                    (true, false, true) => "wr-sessionRow wr-selected wr-archived",
                    (true, false, false) => "wr-sessionRow wr-selected",
                    (false, true, true) => "wr-sessionRow wr-menuOpen wr-archived",
                    (false, true, false) => "wr-sessionRow wr-menuOpen",
                    (false, false, true) => "wr-sessionRow wr-archived",
                    (false, false, false) => "wr-sessionRow",
                  }
                }
                data-row-key=format!("session:{row_key}") role="treeitem" aria-selected=move || (state.session_id.get().as_deref() == Some(aria_session.as_str())).to_string() aria-description=archived.then(|| copy_value(&locale.get_untracked(), "workspace:toast.archivedNotOpenable")) tabindex="0"
                on:click=move |_| {
                  if archived {
                    state.notice.set(Some(copy_value(&state.locale.get_untracked(), "workspace:toast.archivedNotOpenable")));
                  } else if !click_session.is_empty() {
                    select_session(state, click_session.clone());
                  }
                }
                on:contextmenu=move |event| {
                  if blank {
                    return;
                  }
                  event.prevent_default();
                  let title = context_title.clone();
                  open_session_menu(state, context_id.clone(), title, f64::from(event.client_x()), f64::from(event.client_y()));
                }
                on:keydown=move |event| {
                  if (event.key() == "Enter" || event.key() == " ") && !key_session.is_empty() {
                    event.prevent_default();
                    if archived {
                      state.notice.set(Some(copy_value(&state.locale.get_untracked(), "workspace:toast.archivedNotOpenable")));
                    } else {
                      select_session(state, key_session.clone());
                    }
                  }
                }>
                <span class="wr-slot" aria-label=move || awaiting_approval.get().then(|| copy_value(&locale.get(), "workspace:status.waitingApproval"))>
                  {move || if awaiting_approval.get() {
                    Some(state_dot("warning"))
                  } else {
                    (!archived && running).then(|| state_dot("ongoing"))
                  }}
                </span>
                <span class="wr-title" on:dblclick=move |event| {
                  if blank || archived {
                    return;
                  }
                  event.stop_propagation();
                  state.rename_dialog.set(Some(RenameDialogState {
                    session_id: rename_id.clone(),
                    draft: rename_title.clone(),
                    busy: false,
                    error: None,
                  }));
                }>{display_title.clone()}</span>
                {(!blank).then(|| view! {
                  <span class="wr-rowResting"><span class=move || if awaiting_approval.get() { "wr-time" } else { "wr-time wr-timestamp" } aria-hidden=move || awaiting_approval.get().then_some("true")>{move || if awaiting_approval.get() {
                    copy_value(&locale.get(), "workspace:status.compact.approval")
                  } else {
                    relative_time_label(updated_at, &locale.get())
                  }}</span>{(pinned && !archived).then(|| view! { <span class="wr-pinIndicator" role="img" aria-label=move || copy_value(&locale.get(), "workspace:row.pinned") title=move || copy_value(&locale.get(), "workspace:row.pinned")>{pin_icon(14)}</span> })}</span>
                  <span class="wr-rowActions" on:click=move |event| event.stop_propagation()><button type="button" class="wr-iconButton" aria-label=move || copy_value(&locale.get(), "workspace:actions.session.aria") aria-haspopup="menu" on:click=move |event| {
                    event.stop_propagation();
                    if action_id.is_empty() {
                      return;
                    }
                    let title = action_title.clone();
                    if state.session_menu.get_untracked().is_some_and(|menu| menu.session_id == action_id) {
                      state.session_menu.set(None);
                    } else {
                      open_session_menu(state, action_id.clone(), title, f64::from(event.client_x()), f64::from(event.client_y()) + 12.0);
                    }
                  }>{more_icon(14)}</button><span class="wr-rowQuickActions"><button type="button" class=if pinned { "wr-iconButton wr-pinnedAction" } else { "wr-iconButton" } aria-label=move || copy_value(&locale.get(), if pinned { "workspace:actions.unpin" } else { "workspace:actions.pin" }) on:click={
                    let quick_id = menu_id.clone();
                    move |event| {
                      event.stop_propagation();
                      wasm_bindgen_futures::spawn_local(toggle_pin_session(state, quick_id.clone(), pinned));
                    }
                  }>{pin_icon(14)}</button><button type="button" class="wr-iconButton" aria-label=move || copy_value(&locale.get(), "workspace:actions.archive") on:click={
                    let quick_id = row_key.clone();
                    move |event| {
                      event.stop_propagation();
                      wasm_bindgen_futures::spawn_local(toggle_archive_session(state, quick_id.clone(), archived));
                    }
                  }>{archive_icon(14)}</button></span></span>
                })}
              </div>
            }
          }).collect_view();
          view! { <>{draft_row}{session_rows}</> }.into_any()
        }}
      </section>
    }
}

#[component]
fn DirectoryBrowserDialog(
    state: ShellState,
    browse: RwSignal<Option<DirectoryListing>>,
    browse_error: RwSignal<Option<String>>,
) -> impl IntoView {
    let child = RwSignal::new(None::<DirectoryListing>);
    let selected_path = RwSignal::new(None::<String>);
    let show_hidden = RwSignal::new(false);
    let create_open = RwSignal::new(false);
    let create_name = RwSignal::new(String::new());
    let create_error = RwSignal::new(None::<String>);
    let path_editing = RwSignal::new(false);
    let path_draft = RwSignal::new(String::new());
    let filter_prefix = RwSignal::new(None::<String>);
    let locale = state.locale;
    view! {
      {move || browse.get().map(|listing| {
        let current_path = listing.path.clone();
        let create_in_label = copy_value(&locale.get_untracked(), "directory-browser:browser.createIn").replace("{name}", path_basename(&current_path));
        let crumbs = listing.crumbs.clone();
        let entries = listing.entries.clone();
        let truncated = listing.truncated;
        view! {
          <div class="dp-mask" data-modal-root>
            <div class="dp-dialog" role="dialog" aria-modal="true" aria-label=move || copy_value(&locale.get(), "directory-browser:browser.title") on:keydown=move |event| {
              if event.key() == "Escape" {
                browse.set(None);
                child.set(None);
                selected_path.set(None);
                path_editing.set(false);
                filter_prefix.set(None);
              }
            }>
              <div class="dp-header">
                <h2 class="dp-title">{move || copy_value(&locale.get(), "directory-browser:browser.title")}</h2>
                <div class="dp-crumbBar"><div class="dp-crumbTrail">
                  {crumbs.into_iter().map(|crumb| {
                    let path = crumb.path.clone();
                    view! { <span class="dp-crumbSeat"><button type="button" class="dp-crumb" on:click=move |_| {
                      child.set(None);
                      selected_path.set(None);
                      wasm_bindgen_futures::spawn_local(load_directory_signal(browse, browse_error, Some(path.clone())));
                    }>{crumb.name.clone()}</button><span class="dp-crumbChevron">{chevron_icon(12)}</span></span> }
                  }).collect_view()}
                </div><button type="button" class="dp-crumbEditZone" aria-label=move || copy_value(&locale.get(), "directory-browser:browser.editPath") on:click=move |_| {
                    path_draft.set(current_path.clone());
                    path_editing.set(true);
                  }><span class="dp-crumbEditGlyph">{edit_icon(14)}</span></button><Show when=move || path_editing.get()><input type="text" class="dp-pathInput" aria-label=move || copy_value(&locale.get(), "directory-browser:browser.editPath") autofocus prop:value=move || path_draft.get() on:input=move |event| {
                    let value = event_target_value(&event);
                    let prefix = value.rsplit('/').next().filter(|part| part.starts_with('.')).map(str::to_owned);
                    filter_prefix.set(prefix);
                    path_draft.set(value);
                  } on:keydown=move |event| {
                    if event.key() == "Escape" {
                      event.stop_propagation();
                      path_editing.set(false);
                      filter_prefix.set(None);
                    } else if event.key() == "Enter" {
                      event.prevent_default();
                      let path = path_draft.get_untracked();
                      if !path.trim().is_empty() {
                        path_editing.set(false);
                        filter_prefix.set(None);
                        child.set(None);
                        selected_path.set(None);
                        wasm_bindgen_futures::spawn_local(load_directory_signal(browse, browse_error, Some(path)));
                      }
                    }
                  }/></Show></div>
              </div>
              <div class="dp-content"><div class="dp-millerRow">
                <div class="dp-column" role="list">
                  {entries.into_iter().filter(|entry| filter_prefix.get().is_some_and(|prefix| entry.name.starts_with(&prefix)) || (filter_prefix.get().is_none() && (show_hidden.get() || !entry.hidden))).map(|entry| {
                    let entry_path = entry.path.clone();
                    let row_path = entry.path.clone();
                    view! { <span role="listitem" class="dp-rowSeat"><button type="button" class=move || if selected_path.get().as_deref() == Some(row_path.as_str()) { "dp-row dp-rowSelected" } else { "dp-row" } aria-current=move || (selected_path.get().as_deref() == Some(entry_path.as_str())).then_some("true") on:click=move |_| {
                      selected_path.set(Some(entry.path.clone()));
                      child.set(None);
                      let child_path = entry.path.clone();
                      wasm_bindgen_futures::spawn_local(async move {
                        if let Ok(value) = unary_call("directoryPicker/list", json!({"path":child_path})).await {
                          child.set(parse_directory_listing(&value));
                        }
                      });
                    }><span class="dp-rowIcon">{folder_icon(16)}</span><span class="dp-rowName">{entry.name.clone()}</span><span class="dp-rowChevron">{chevron_icon(12)}</span></button></span> }
                  }).collect_view()}
                </div>
                {move || child.get().map(|child_listing| view! {
                  <><span class="dp-divider"></span><div class="dp-column" role="list">
                    {child_listing.entries.into_iter().filter(|entry| filter_prefix.get().is_some_and(|prefix| entry.name.starts_with(&prefix)) || (filter_prefix.get().is_none() && (show_hidden.get() || !entry.hidden))).map(|entry| view! {
                      <span role="listitem" class="dp-rowSeat"><button type="button" class="dp-row" on:click=move |_| {
                        let next = entry.path.clone();
                        selected_path.set(Some(next.clone()));
                        child.set(None);
                        wasm_bindgen_futures::spawn_local(load_directory_signal(browse, browse_error, Some(next)));
                      }><span class="dp-rowIcon">{folder_icon(16)}</span><span class="dp-rowName">{entry.name.clone()}</span><span class="dp-rowChevron">{chevron_icon(12)}</span></button></span>
                    }).collect_view()}
                  </div></>
                })}
              </div>
              {truncated.then(|| view! { <div class="dp-status">{move || copy_value(&locale.get(), "directory-browser:browser.truncated")}</div> })}
              {move || browse_error.get().map(|error| view! { <div class="dp-error" role="alert">{error}</div> })}
              </div>
              <div class="dp-footerBar">
                <button type="button" class="dsh-button dp-newFolder" on:click=move |_| {
                  create_name.set(String::new());
                  create_error.set(None);
                  create_open.set(true);
                }>{plus_icon(14)}{move || copy_value(&locale.get(), "directory-browser:browser.newFolder")}</button>
                <button type="button" class=move || if show_hidden.get() { "dp-showHidden dp-showHiddenActive" } else { "dp-showHidden" } aria-pressed=move || show_hidden.get().to_string() on:click=move |_| show_hidden.update(|value| *value = !*value)>{move || copy_value(&locale.get(), "directory-browser:browser.showHidden")}{show_hidden.get().then(|| view!{<span class="dp-check">{"✓"}</span>})}</button>
                <span class="dp-footerGap"></span>
                <button type="button" class="dsh-button dp-footerAction" on:click=move |_| {
                  browse.set(None);
                  child.set(None);
                  selected_path.set(None);
                }>{move || copy_value(&locale.get(), "directory-browser:browser.cancel")}</button>
                <button type="button" class="dsh-button dsh-buttonPrimary dp-footerAction" on:click=move |_| {
                  let path = selected_path.get().or_else(|| browse.get_untracked().map(|listing| listing.path)).unwrap_or_default();
                  spawn_workspace_adopt(state, path);
                  browse.set(None);
                  child.set(None);
                  selected_path.set(None);
                }>{move || copy_value(&locale.get(), "directory-browser:browser.open")}</button>
              </div>
            </div>
            <Show when=move || create_open.get()><div class="dp-createMask"><div class="dp-createDialog" role="dialog" aria-modal="true">
              <div class="dp-createBody"><h3 class="dp-createTitle">{move || copy_value(&locale.get(), "directory-browser:browser.newFolder")}</h3><p class="dp-createIn">{create_in_label.clone()}</p>
              <input class="dp-createInput" type="text" placeholder=move || copy_value(&locale.get(), "directory-browser:browser.untitledFolder") aria-label=move || copy_value(&locale.get(), "directory-browser:browser.folderName") prop:value=move || create_name.get() on:input=move |event| create_name.set(event_target_value(&event))/>
              {move || create_error.get().map(|error| view! { <div class="dp-error" role="alert">{error}</div> })}</div>
              <div class="dp-createActions"><button type="button" class="dsh-button" on:click=move |_| create_open.set(false)>{move || copy_value(&locale.get(), "directory-browser:browser.cancel")}</button><button type="button" class="dsh-button dsh-buttonPrimary" disabled=move || create_name.with(|name| name.trim().is_empty()) on:click=move |_| {
                let name = create_name.get().trim().to_owned();
                let path = selected_path.get().or_else(|| browse.get_untracked().map(|listing| listing.path)).unwrap_or_default();
                let refresh_path = path.clone();
                wasm_bindgen_futures::spawn_local(async move {
                  match unary_call("directoryPicker/createDirectory", json!({"path":path,"name":name.clone()})).await {
                    Ok(value) => {
                      create_open.set(false);
                      load_directory_signal(browse, browse_error, Some(refresh_path.clone())).await;
                      let created_path = value.as_str().map(str::to_owned).or_else(|| value.get("path").and_then(Value::as_str).map(str::to_owned)).unwrap_or_else(|| format!("{refresh_path}/{name}"));
                      selected_path.set(Some(created_path.clone()));
                      if let Ok(child_value) = unary_call("directoryPicker/list", json!({"path":created_path})).await {
                        child.set(parse_directory_listing(&child_value));
                      }
                    }
                    Err(error) => create_error.set(Some(error)),
                  }
                });
              }>{move || copy_value(&locale.get(), "directory-browser:browser.create")}</button></div>
            </div></div></Show>
          </div>
        }
      })}
    }
}

#[component]
fn WelcomeNotice(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    let visible = move || state.welcome_acknowledged.get() == Some(false);
    view! {
      <Show when=visible>
        <div class="dsh-onboarding-root" role="presentation">
          <div class="dsh-onboarding-mask"></div>
          <div class="dsh-onboarding-dialog dsh-welcome-dialog" role="dialog" aria-modal="true" aria-labelledby="dsh-welcome-title">
            <div class="dsh-onboarding-content">
              <h2 id="dsh-welcome-title" class="dsh-onboarding-title" tabindex="-1">{move || copy_value(&locale.get(), "settings.onboarding:welcomeTitle")}</h2>
              <div class="dsh-onboarding-body">
                <div class="dsh-welcome-copy">
                  {move || copy_value(&locale.get(), "settings.onboarding:welcomeBody").split("\n\n").map(str::to_owned).map(|paragraph| view!{<p>{paragraph}</p>}).collect_view()}
                </div>
                <Show when=move || state.welcome_error.get() || !state.welcome_available.get()>
                  <p class="dsh-welcome-error" role="alert">{move || copy_value(&locale.get(), "settings.onboarding:welcomeError")}</p>
                </Show>
                <div class="dsh-welcome-actions"><button type="button" class="dsh-button-primary dsh-welcome-primary" disabled=move || state.welcome_saving.get() on:click=move |_| wasm_bindgen_futures::spawn_local(acknowledge_welcome(state))>{move || copy_value(&locale.get(), "settings.onboarding:welcomeContinue")}</button></div>
              </div>
            </div>
          </div>
        </div>
      </Show>
    }
}

#[component]
fn Sidebar(collapsed: Signal<bool>, on_toggle: Callback<()>, state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      <div class=move || if collapsed.get() { "sb-root sb-collapsed" } else { "sb-root sb-wide" }>
        <div class="sb-logoRow" data-window-drag>
          {move || (!collapsed.get()).then(|| view! {
            <button type="button" class="sb-brand" aria-label=move || copy_value(&locale.get(), "sidebar:session.new.label")>
              <span class="sb-brandIdentity"><span class="sb-brandMark"><span class="sb-copyVersion" data-copy-version>{fish(24, "")}</span></span><span class="sb-brandName"><span class="sb-localBuildBrand sb-copyVersion" data-copy-version><span class="sb-localBuildTitle">"DSH Local Build"</span><span class="sb-buildVersion">"0.2.3-alpha.2-4b399c3"</span></span></span></span>
            </button>
          })}
          <button type="button" class="sb-iconButton sb-toggle toggle" aria-label=move || copy_value(&locale.get(), if collapsed.get() { "sidebar:toggle.open" } else { "sidebar:toggle.collapse" }) on:click=move |_| on_toggle.run(())>
            <span class="sb-panelIcon">{panel_icon(16)}</span><span class="sb-railMark">{fish(20, "")}</span>
          </button>
        </div>
        <div class="sb-newSessionRow"><button type="button" class="sb-newSession" aria-label=move || copy_value(&locale.get(), "sidebar:session.new.label") on:click=move |_| {
            open_session_draft(state, None);
        }><span class="sb-newSessionLabelMask"><span class="sb-newSessionContent">{new_chat_icon(14)}<span class="sb-newSessionLabel sb-wide">{move || copy_value(&locale.get(), "sidebar:session.new")}</span></span></span>{move || (!collapsed.get()).then(|| view! { <span class="sb-newSessionShortcut" aria-hidden="true"><span class="dsh-menuKeys"><kbd class="dsh-menuKey">"⌥"</kbd><kbd class="dsh-menuKey">"⌘"</kbd><kbd class="dsh-menuKey">"N"</kbd></span></span> })}</button></div>
        <div class="sb-scrollRegion"><div class="sb-scrollArea" data-sidebar-scrollport>
          <nav class="sb-panelList" aria-label=move || copy_value(&locale.get(), "sidebar:panels.label")>
            <div class="sb-panelEntry sb-panelEntryWide"><button type="button" class="sb-panelRow" aria-label=move || copy_value(&locale.get(), "sidebar:panels.plugins") on:click=move |_| open_plugins_page(state)><span class="sb-panelGlyph">{plugin_icon(16)}</span><span class="sb-panelTitle sb-wide">{move || copy_value(&locale.get(), "sidebar:panels.plugins")}</span><span class="sb-panelTrailing"></span></button></div>
            <div class="sb-panelEntry sb-panelEntryWide"><button type="button" class="sb-panelRow" aria-label=move || copy_value(&locale.get(), "sidebar:panels.automationTasks") on:click=move |_| open_automation_page(state)><span class="sb-panelGlyph">{clock_icon(16)}</span><span class="sb-panelTitle sb-wide">{move || copy_value(&locale.get(), "sidebar:panels.automationTasks")}</span><span class="sb-panelTrailing"></span></button></div>
            <div class="sb-panelEntry sb-panelEntryWide"><button type="button" class="sb-panelRow" aria-label=move || copy_value(&locale.get(), "sidebar:panels.more") aria-haspopup="menu"><span class="sb-panelGlyph">{apps_add_icon(16)}</span><span class="sb-panelTitle sb-wide">{move || copy_value(&locale.get(), "sidebar:panels.more")}</span><span class="sb-panelTrailing"></span></button></div>
          </nav>
          <div class="sb-regionArea" aria-label=move || copy_value(&locale.get(), "sidebar:navigation.label")><div class="wbb-root">
            <div class="wbb-sectionHeader"><span class=move || if state.search_expanded.get() { "wbb-sectionLabel wbb-wide wbb-sectionLabelHidden" } else { "wbb-sectionLabel wbb-wide" }>{move || copy_value(&locale.get(), "sidebar:workspaces")}</span><div class=move || if state.search_expanded.get() { "wbb-searchSlot wbb-searchSlotExpanded" } else { "wbb-searchSlot" }><div class=move || if state.search_expanded.get() { "wbb-search wbb-searchExpanded" } else { "wbb-search" }><button type="button" class="wbb-searchButton" aria-label=move || copy_value(&locale.get(), "workspace:search.sessions.aria") aria-expanded=move || state.search_expanded.get().to_string() on:click=move |_| {
                focus_session_search(state);
              }>{search_icon(14)}</button><input type="text" class="wbb-searchInput" aria-label=move || copy_value(&locale.get(), "workspace:search.sessions.aria") placeholder=move || copy_value(&locale.get(), "workspace:search.placeholder") tabindex=move || if state.search_expanded.get() { "0" } else { "-1" } prop:value=move || state.search_query.get() on:input=move |event| {
                let value = event_target_value(&event);
                state.search_query.set(value.clone());
                wasm_bindgen_futures::spawn_local(async move {
                  gloo_timers::future::TimeoutFuture::new(250).await;
                  if state.search_query.get_untracked() == value {
                    run_session_search(state, value).await;
                  }
                });
              } on:keydown=move |event| {
                if event.key() == "Escape" {
                  state.search_query.set(String::new());
                  state.search_hits.set(Vec::new());
                  state.search_expanded.set(false);
                }
              }/><Show when=move || state.search_expanded.get()><button type="button" class="wbb-clearButton" aria-label=move || copy_value(&locale.get(), "workspace:search.clear") on:click=move |_| {
                state.search_query.set(String::new());
                state.search_hits.set(Vec::new());
                state.search_has_more.set(false);
                state.search_expanded.set(false);
              }>{close_icon(12)}</button></Show></div></div><div class=move || if state.search_expanded.get() { "wbb-headerActions wbb-headerActionsHidden" } else { "wbb-headerActions" }><button type="button" class="wbb-iconButton" aria-label=move || copy_value(&locale.get(), "sidebar:workspace.viewOptions")>{sliders_icon(16)}</button><button type="button" class="wbb-iconButton" aria-label=move || copy_value(&locale.get(), "workspace:menu.addWorkspace") aria-keyshortcuts=move || browser_shortcut_hint(state, "workspace.add").aria on:click=move |_| open_workspace_picker(state)>{project_add_icon(16)}</button></div></div>
            <div class="wbb-listArea"><div class="wbb-list">
              {move || if state.search_query.get().trim().is_empty() {
                view! { <div>{state.workspaces.get().into_iter().map(|row| view! { <WorkspaceSection row=row state=state/> }).collect_view()}</div> }.into_any()
              } else {
                view! {
                  <div class="wbb-searchTree" role="tree" aria-label=move || copy_value(&locale.get(), "workspace:search.results.aria")>
                    {move || {
                      let hits = state.search_hits.get();
                      let sessions = state.sessions.get();
                      let workspaces = state.workspaces.get();
                      let archived_ids = state.archived_sessions.get();
                      if state.search_pending.get() && hits.is_empty() {
                        return view! { <div role="status" aria-label=move || copy_value(&locale.get(), "workspace:search.pending")><span class="wbb-skeletonRow"><span class="wbb-skeletonDot"></span><span class="wbb-skeletonBars"><span class="wbb-skeletonBar wbb-skeletonBarWide"></span><span class="wbb-skeletonBar"></span></span></span></div> }.into_any();
                      }
                      if hits.is_empty() {
                        return view! { <div class="wbb-empty">{move || copy_value(&locale.get(), "workspace:search.noMatches")}</div> }.into_any();
                      }
                      view! {
                        <div>
                          {hits.into_iter().map(|hit| {
                            let session = sessions.iter().find(|row| row.id == hit.session_id).cloned();
                            let archived = archived_ids.iter().any(|id| id == &hit.session_id);
                            let open_id = hit.session_id.clone();
                            let aria_open_id = open_id.clone();
                            let unarchive_id = hit.session_id.clone();
                            let title = session.as_ref().map(|row| session_display_title(row, &locale.get_untracked())).unwrap_or_else(|| copy_value(&locale.get_untracked(), "workspace:session.untitled"));
                            let workspace_name = session.as_ref().and_then(|session| workspaces.iter().find(|workspace| Some(workspace.path.as_str()) == session.cwd.as_deref()).map(|workspace| workspace_label_copy(workspace, &locale.get_untracked()))).unwrap_or_else(|| copy_value(&locale.get_untracked(), "workspace:group.ungrouped"));
                            view! {
                              <div class=if archived { "wr-searchResultRow wr-archived" } else { "wr-searchResultRow" } role="treeitem" aria-selected=move || (state.session_id.get().as_deref() == Some(aria_open_id.as_str())).to_string() aria-description=archived.then(|| copy_value(&locale.get_untracked(), "workspace:toast.archivedNotOpenable")) on:click=move |_| {
                                if archived {
                                  state.notice.set(Some(copy_value(&state.locale.get_untracked(), "workspace:toast.archivedNotOpenable")));
                                } else {
                                  select_session(state, open_id.clone());
                                }
                              }>
                                <span class="wr-searchResultHeading"><span class="wr-slot">{session.as_ref().is_some_and(|row| row.running).then(|| state_dot("ongoing"))}</span><span class="wr-searchResultTitle">{title}</span>{archived.then(|| view! { <span class="wr-rowActions"><button type="button" class="wr-iconButton" aria-label=move || copy_value(&locale.get(), "workspace:menu.unarchiveSession") on:click=move |event| {
                                  event.stop_propagation();
                                  wasm_bindgen_futures::spawn_local(toggle_archive_session(state, unarchive_id.clone(), true));
                                }>{archive_icon(14)}</button></span> })}</span>
                                <span class="wr-searchResultMeta"><span class="wr-searchResultWorkspace">{workspace_name}</span><span class="wr-searchResultSnippet">{hit.snippet.clone()}</span></span>
                              </div>
                            }
                          }).collect_view()}
                          {move || state.search_has_more.get().then(|| view! { <div class="wbb-searchStatus">{copy_value(&locale.get(), "workspace:search.hasMore").replace("{n}", "20")}</div> })}
                        </div>
                      }.into_any()
                    }}
                  </div>
                }.into_any()
              }}
            </div></div>
          </div></div>
        </div><span class="sb-scrollFade" aria-hidden="true"></span></div>
        <div class="sb-footArea"><div class="sb-footerActions"></div><div class="sb-settingsArea"><div class="st-triggerRow acct-menuRoot" data-menu-root><button type="button" class="sb-panelRow acct-trigger" data-signed-out="true" data-menu-anchor-for="account" aria-label=move || settings_copy(&locale.get(), "settings.account", "menu") aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some("account")).to_string() on:click=move |_| open_menu(state, "account")><span class="sb-panelGlyph acct-triggerGlyph">{more_icon(14)}</span><span class="sb-panelTitle sb-wide acct-triggerLabel">{move || settings_copy(&locale.get(), "settings.account", "more")}</span></button>
              {move || (!collapsed.get()).then(|| view! { <SettingsConnectionIndicator state=state/> })}
              <Show when=move || state.active_menu.get() == Some("account")><Portal><div class="dsh-workspace-menu acct-signedOutMenu" data-menu="account" role="menu" on:keydown=menu_keydown>
                <button type="button" role="menuitem" on:click=move |_| {
                  state.settings_open.set(true);
                  select_settings_section(state, SettingsSectionId::General);
                  focus_settings_dialog();
                  // Closing this menu removes the clicked node; defer that
                  // unmount until the event closure has returned.
                  wasm_bindgen_futures::spawn_local(async move {
                    gloo_timers::future::TimeoutFuture::new(0).await;
                    state.active_menu.set(None);
                  });
                }><span class="acct-menuIcon">{settings_icon(14)}</span><span>{move || settings_copy(&locale.get(), "settings.account", "settings")}</span></button>
                <button type="button" role="menuitem" on:click=move |_| {
                  state.active_menu.set(None);
                  if let Some(window) = web_sys::window() { let _ = window.open_with_url("https://www.deepseek.com/"); }
                }><span class="acct-menuIcon">{paper_plane_icon(14)}</span><span>{move || settings_copy(&locale.get(), "settings.account", "contactUs")}</span></button>
                <button type="button" role="menuitem" on:click=move |_| {
                  state.active_menu.set(None);
                  state.notice.set(Some(settings_copy(&state.locale.get_untracked(), "settings.account", "signedOut")));
                }><span class="acct-menuIcon">{user_icon(14)}</span><span>{move || settings_copy(&locale.get(), "settings.account", "signIn")}</span></button>
              </div></Portal></Show>
            </div></div></div>
      </div>
    }
}

fn position_open_menu(menu: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let anchor_selector = format!("[data-menu-anchor-for='{menu}']");
    let menu_selector = format!("[data-menu='{menu}']");
    let (Some(anchor), Some(menu_element)) = (
        document.query_selector(&anchor_selector).ok().flatten(),
        document.query_selector(&menu_selector).ok().flatten(),
    ) else {
        return;
    };
    let Some(menu_element) = menu_element.dyn_into::<web_sys::HtmlElement>().ok() else {
        return;
    };
    let rect = anchor.get_bounding_client_rect();
    let width = menu_element.offset_width() as f64;
    let height = menu_element.offset_height() as f64;
    let viewport_width = window
        .inner_width()
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(rect.right() + width + 24.0);
    let viewport_height = window
        .inner_height()
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(rect.bottom() + height + 24.0);
    // Oracle Menu defaults: align 'start' pins the list's left edge to the anchor's
    // left edge; side 'bottom' opens below with the 4px trigger->list gap, flipping
    // above only when the viewport cannot fit it. The account launcher pins
    // side='top' in AccountMenu.tsx, so its list always opens above the anchor.
    let account = menu == "account";
    let composer = menu == "permission" || menu == "model";
    let align_start = account || menu == "permission";
    let left = if align_start {
        rect.left()
            .min((viewport_width - width - 12.0).max(12.0))
            .max(12.0)
    } else {
        (rect.right() - width)
            .min((viewport_width - width - 12.0).max(12.0))
            .max(12.0)
    };
    let mut top = rect.bottom() + 4.0;
    if account || composer {
        top = rect.top() - height - 4.0;
    } else if top + height + 12.0 > viewport_height && rect.top() - height - 4.0 >= 12.0 {
        top = rect.top() - height - 4.0;
    }
    let style = menu_element.style();
    let _ = style.set_property("position", "fixed");
    let _ = style.set_property("left", &format!("{}px", left));
    let _ = style.set_property("top", &format!("{}px", top.max(12.0)));
    let _ = style.set_property("right", "auto");
    let _ = style.set_property("bottom", "auto");
}

fn position_point_menu(selector: &str, x: f64, y: f64) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Some(menu) = document
        .query_selector(selector)
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    let width = menu.offset_width() as f64;
    let height = menu.offset_height() as f64;
    let viewport_width = window
        .inner_width()
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(x + width + 12.0);
    let viewport_height = window
        .inner_height()
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(y + height + 12.0);
    let left = x.min((viewport_width - width - 8.0).max(8.0)).max(8.0);
    let top = if y + height + 8.0 > viewport_height {
        (y - height).max(8.0)
    } else {
        y
    };
    let style = menu.style();
    let _ = style.set_property("position", "fixed");
    let _ = style.set_property("left", &format!("{left}px"));
    let _ = style.set_property("top", &format!("{top}px"));
}

fn open_rightbar_tab_menu(state: ShellState, tab_id: String, pane: u8, x: f64, y: f64) {
    state.rightbar_file_menu.set(None);
    state
        .rightbar_tab_menu
        .set(Some(RightbarTabMenuState { tab_id, pane, x, y }));
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        if let Some(menu) = state.rightbar_tab_menu.get_untracked() {
            position_point_menu("[data-rightbar-tab-menu]", menu.x, menu.y);
            if let Some(element) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| {
                    document
                        .query_selector(
                            "[data-rightbar-tab-menu] [role='menuitem']:not([disabled])",
                        )
                        .ok()
                        .flatten()
                })
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = element.focus();
            }
        }
    });
}

fn open_rightbar_file_menu(
    state: ShellState,
    tab_id: String,
    path: String,
    kind: String,
    x: f64,
    y: f64,
) {
    state.rightbar_tab_menu.set(None);
    state.rightbar_file_menu.set(Some(RightbarFileMenuState {
        tab_id,
        path,
        kind,
        x,
        y,
    }));
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        if let Some(menu) = state.rightbar_file_menu.get_untracked() {
            position_point_menu("[data-rightbar-file-menu]", menu.x, menu.y);
            if let Some(element) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| {
                    document
                        .query_selector(
                            "[data-rightbar-file-menu] [role='menuitem']:not([disabled])",
                        )
                        .ok()
                        .flatten()
                })
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = element.focus();
            }
        }
    });
}

fn sidebar_absolute_path(state: ShellState, path: &str) -> String {
    let Some(session_id) = state.session_id.get_untracked() else {
        return path.to_owned();
    };
    let Some(root) = workspace_file_root(state, &session_id) else {
        return path.to_owned();
    };
    let root = root.trim_end_matches('/');
    if path.is_empty() {
        root.to_owned()
    } else if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("{root}/{path}")
    }
}

fn image_file_name(path: &str) -> bool {
    matches!(
        path.rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "svg")
    )
}

fn open_menu(state: ShellState, menu: &'static str) {
    let opening = state.active_menu.get_untracked() != Some(menu);
    state.active_menu.set(opening.then_some(menu));
    if !opening {
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        position_open_menu(menu);
        let selector = format!("[data-menu='{menu}'] [role='menuitem']:not([disabled])");
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.query_selector(&selector).ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
}

const BROWSER_SHORTCUTS: [(&str, &str, &str, &str, &[ShortcutModifier]); 18] = {
    use ShortcutModifier::*;
    [
        ("shortcuts.open", "shortcuts", "open", "Slash", &[Primary]),
        (
            "session.new",
            "workspace",
            "session.new",
            "KeyN",
            &[Primary, Alt],
        ),
        (
            "sidebar.left.toggle",
            "shortcuts.layout",
            "toggle",
            "KeyB",
            &[Primary, Alt],
        ),
        (
            "session.search",
            "workspace",
            "search.sessions.aria",
            "KeyK",
            &[Primary, Alt],
        ),
        (
            "workspace.add",
            "workspace",
            "workspace.add",
            "KeyO",
            &[Primary, Alt],
        ),
        (
            "session.rename",
            "workspace",
            "rename.session.title",
            "KeyG",
            &[Primary, Alt],
        ),
        (
            "session.fork",
            "workspace",
            "menu.fork",
            "KeyF",
            &[Primary, Shift],
        ),
        (
            "session.archive",
            "workspace",
            "menu.archiveSession",
            "KeyA",
            &[Primary, Alt],
        ),
        (
            "settings.open",
            "settings",
            "shortcut.open",
            "Comma",
            &[Primary, Alt],
        ),
        (
            "workspace.openLocal",
            "open-in-app",
            "open.tooltip",
            "KeyO",
            &[Primary, Shift],
        ),
        (
            "sidebar.right.toggle",
            "sidebarRight",
            "command.toggle",
            "KeyB",
            &[Primary, Shift],
        ),
        (
            "workspace.files",
            "sidebarFiles",
            "guide.title",
            "KeyP",
            &[Primary, Alt],
        ),
        (
            "terminal.new",
            "sidebarTerminal",
            "new",
            "Backquote",
            &[Control],
        ),
        (
            "pane.split",
            "sidebarRight",
            "dock.splitPane",
            "Backslash",
            &[Primary],
        ),
        (
            "pane.fullscreen.toggle",
            "sidebarRight",
            "command.fullscreen",
            "Enter",
            &[Primary, Alt],
        ),
        (
            "page.refresh",
            "sidebarRight",
            "command.refresh",
            "KeyR",
            &[Primary, Alt],
        ),
        (
            "page.close",
            "sidebarRight",
            "command.close",
            "KeyW",
            &[Primary, Alt],
        ),
        (
            "session.toggleRead",
            "workspace",
            "shortcut.toggleRead",
            "KeyU",
            &[Primary, Shift],
        ),
    ]
};

fn browser_shortcut_platform() -> ShortcutPlatform {
    let platform = web_sys::window()
        .map(|window| {
            window
                .navigator()
                .platform()
                .unwrap_or_default()
                .to_ascii_lowercase()
        })
        .unwrap_or_default();
    if platform.contains("mac") {
        ShortcutPlatform::Macos
    } else if platform.contains("win") {
        ShortcutPlatform::Windows
    } else {
        ShortcutPlatform::Linux
    }
}

fn browser_shortcut_definitions() -> Vec<ShortcutDefinition> {
    BROWSER_SHORTCUTS
        .iter()
        .map(|&(id, _, _, code, modifiers)| ShortcutDefinition {
            id: ShortcutCommandId(id.to_owned()),
            defaults: [
                ShortcutPlatform::Macos,
                ShortcutPlatform::Windows,
                ShortcutPlatform::Linux,
            ]
            .into_iter()
            .filter(|platform| match platform {
                ShortcutPlatform::Macos => id != "page.refresh",
                ShortcutPlatform::Linux => id == "shortcuts.open",
                ShortcutPlatform::Windows => true,
            })
            .map(|platform| {
                (
                    shortcut_profile(ShortcutRuntime::Web, platform),
                    ShortcutBinding {
                        code: code.to_owned(),
                        second_code: None,
                        modifiers: modifiers.to_vec(),
                    },
                )
            })
            .collect(),
            fixed: None,
        })
        .collect()
}

fn shortcut_event_binding(event: &web_sys::KeyboardEvent) -> ShortcutBinding {
    use ShortcutModifier::*;
    ShortcutBinding {
        code: event.code(),
        second_code: None,
        modifiers: [
            (event.ctrl_key(), Control),
            (event.alt_key(), Alt),
            (event.shift_key(), Shift),
            (event.meta_key(), Meta),
        ]
        .into_iter()
        .filter_map(|(held, modifier)| held.then_some(modifier))
        .collect(),
    }
}

fn browser_shortcut_hint(
    state: ShellState,
    id: &str,
) -> dsh_client_ui_core::shortcuts::binding::PresentedBinding {
    let platform = browser_shortcut_platform();
    state.shortcut_document.with(|document| {
        let rows = effective_shortcuts(
            &browser_shortcut_definitions(),
            document,
            ShortcutRuntime::Web,
            platform,
        );
        let binding = rows
            .iter()
            .find(|row| row.id.0 == id && row.issue.is_none() && row.conflicts.is_empty())
            .and_then(|row| row.binding.as_ref());
        present_binding(binding, platform)
    })
}

async fn load_browser_shortcuts(state: ShellState) -> Result<Value, String> {
    let snapshot = unary_call(
        "shortcuts/get",
        json!({
            "definitions": browser_shortcut_definitions(),
            "platform": browser_shortcut_platform(),
        }),
    )
    .await?;
    publish_browser_shortcuts(state, &snapshot)?;
    Ok(snapshot)
}

fn publish_browser_shortcuts(state: ShellState, snapshot: &Value) -> Result<(), String> {
    let document =
        serde_json::from_value(snapshot["document"].clone()).map_err(|error| error.to_string())?;
    let _ = state.shortcut_document.try_set(document);
    Ok(())
}

fn menu_keydown(event: web_sys::KeyboardEvent) {
    let key = event.key();
    let printable =
        key.chars().count() == 1 && !event.ctrl_key() && !event.meta_key() && !event.alt_key();
    if !matches!(key.as_str(), "ArrowDown" | "ArrowUp" | "Home" | "End") && !printable {
        return;
    }
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Some(menu) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| {
            element
                .closest(".dsh-workspace-menu,.st-menu")
                .ok()
                .flatten()
        })
    else {
        return;
    };
    let Ok(items) = menu.query_selector_all("[role='menuitem']:not([disabled])") else {
        return;
    };
    if items.length() == 0 {
        return;
    }
    event.prevent_default();
    let active = document.active_element();
    let mut current = None;
    for index in 0..items.length() {
        if items.item(index).as_ref().is_some_and(|node| {
            node.is_same_node(
                active
                    .as_ref()
                    .map(|element| element.unchecked_ref::<web_sys::Node>()),
            )
        }) {
            current = Some(index);
            break;
        }
    }
    let last = items.length() - 1;
    if printable {
        let needle = key.to_lowercase();
        let count = items.length() as usize;
        let start = current.map(|index| index as usize + 1).unwrap_or(0);
        for offset in 0..count {
            let index = (start + offset) % count;
            let matches = items
                .item(index as u32)
                .and_then(|item| item.text_content())
                .map(|text| text.trim().to_lowercase().starts_with(&needle))
                .unwrap_or(false);
            if matches {
                if let Some(element) = items
                    .item(index as u32)
                    .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = element.focus();
                }
                return;
            }
        }
        return;
    }
    let next = match key.as_str() {
        "Home" => 0,
        "End" => last,
        "ArrowDown" => current.map(|index| (index + 1).min(last)).unwrap_or(0),
        _ => current.map(|index| index.saturating_sub(1)).unwrap_or(last),
    };
    if let Some(element) = items
        .item(next)
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = element.focus();
    }
}

fn run_browser_shortcut(state: ShellState, command: &str, target: Option<&web_sys::Element>) {
    let notice = move |key: &str| {
        state
            .notice
            .set(Some(copy_value(&state.locale.get_untracked(), key)))
    };
    let current_session = || {
        let id = state.session_id.get_untracked()?;
        state
            .sessions
            .get_untracked()
            .into_iter()
            .find(|row| row.id == id)
    };
    let in_rightbar = target.is_some_and(|element| {
        element
            .closest("[data-dockkit-pane]")
            .ok()
            .flatten()
            .is_some()
    });
    let settings = state.settings_open.get_untracked();
    let shortcuts = state.shortcuts_open.get_untracked();
    let other_modal = state.directory_browse.get_untracked().is_some()
        || state.rename_dialog.get_untracked().is_some()
        || state.workspace_dialog.get_untracked().is_some()
        || target.is_some_and(|element| {
            element
                .closest("[data-modal-root]:not([data-shortcut-modal])")
                .ok()
                .flatten()
                .is_some()
        });
    if shortcuts {
        if matches!(command, "shortcuts.open" | "page.close") {
            close_shortcut_editor(state);
        }
        return;
    }
    if other_modal {
        if command == "page.close" {
            if state.directory_browse.get_untracked().is_some() {
                state.directory_browse.set(None);
            } else if let Some(dialog) = state.rename_dialog.get_untracked() {
                if !dialog.busy {
                    state.rename_dialog.set(None);
                }
            } else if let Some(dialog) = state.workspace_dialog.get_untracked() {
                if !dialog.busy {
                    state.workspace_dialog.set(None);
                }
            }
        }
        return;
    }
    if settings {
        match command {
            "shortcuts.open" => state.shortcuts_open.set(true),
            "settings.open" | "page.close" => state.settings_open.set(false),
            _ => {}
        }
        return;
    }
    if matches!(
        command,
        "session.new"
            | "session.search"
            | "workspace.add"
            | "session.rename"
            | "session.fork"
            | "session.archive"
            | "session.toggleRead"
            | "workspace.openLocal"
            | "sidebar.left.toggle"
    ) && target.is_some_and(|element| element.closest(".xterm").ok().flatten().is_some())
    {
        return;
    }
    match command {
        "shortcuts.open" => state.shortcuts_open.set(true),
        "workspace.add" => open_workspace_picker(state),
        "session.new" => open_session_draft(state, None),
        "session.search" => {
            if state
                .layout
                .with_untracked(|layout| layout.frame().sidebar_collapsed)
            {
                state.layout.update(|layout| layout.toggle_sidebar());
            }
            focus_session_search(state);
        }
        "session.rename" | "session.fork" | "session.archive" | "session.toggleRead" => {
            let Some(row) = current_session() else {
                notice("workspace:shortcut.noSession");
                return;
            };
            let archived = state
                .archived_sessions
                .with_untracked(|ids| ids.contains(&row.id));
            match command {
                "session.rename"
                    if !row.blank && !archived && !state.plugins_open.get_untracked() =>
                {
                    state.rename_dialog.set(Some(RenameDialogState {
                        session_id: row.id,
                        draft: row.title.trim().to_owned(),
                        busy: false,
                        error: None,
                    }));
                }
                "session.fork" if !row.blank => {
                    wasm_bindgen_futures::spawn_local(fork_session(state, row.id, None))
                }
                "session.fork" => notice("workspace:shortcut.noCompletedTurn"),
                "session.archive" => wasm_bindgen_futures::spawn_local(toggle_archive_session(
                    state, row.id, archived,
                )),
                "session.toggleRead" if archived => notice("workspace:shortcut.archivedReading"),
                "session.toggleRead" if !state.reading_ready.get_untracked() => {
                    notice("workspace:shortcut.readingUnavailable")
                }
                "session.toggleRead" if !row.blank && !state.plugins_open.get_untracked() => {
                    let unread = reading_row_for(state, &row.id).is_some_and(|row| row.unread());
                    wasm_bindgen_futures::spawn_local(mark_session_reading(state, row.id, !unread));
                }
                _ => notice("workspace:shortcut.noSession"),
            }
        }
        "workspace.openLocal" => {
            let path = (!state.plugins_open.get_untracked())
                .then(|| {
                    current_session()
                        .and_then(|row| browser_session_working_directory(state).or(row.cwd))
                })
                .flatten();
            let Some(path) = path else {
                notice("open-in-app:shortcut.unavailable");
                return;
            };
            wasm_bindgen_futures::spawn_local(async move {
                if unary_call(
                    "session/openWorkspacePath",
                    json!({"request":{"path":path}}),
                )
                .await
                .is_err()
                {
                    notice("open-in-app:shortcut.unavailable");
                }
            });
        }
        "settings.open" => {
            state.settings_open.set(true);
            select_settings_section(state, SettingsSectionId::General);
            focus_settings_dialog();
        }
        "sidebar.left.toggle" => state.layout.update(|layout| layout.toggle_sidebar()),
        "sidebar.right.toggle" | "workspace.files" | "terminal.new" => {
            if state.session_id.get_untracked().is_none() || state.plugins_open.get_untracked() {
                notice("sidebarRight:command.noSession");
                return;
            }
            match command {
                "sidebar.right.toggle" if state.rightbar_expanded.get_untracked() => {
                    state.rightbar_expanded.set(false)
                }
                "sidebar.right.toggle" => expand_rightbar(state),
                "workspace.files" => open_sidebar_kind(state, RightDockTabKind::Files),
                "terminal.new" => open_sidebar_kind(state, RightDockTabKind::Terminal),
                _ => unreachable!(),
            }
        }
        "pane.split" | "pane.fullscreen.toggle" | "page.close" | "page.refresh" => {
            if !in_rightbar || !state.rightbar_expanded.get_untracked() {
                notice(if command == "page.refresh" {
                    "sidebarRight:command.noRefresh"
                } else {
                    "sidebarRight:command.noFocus"
                });
                return;
            }
            let id = active_rightbar_tab_id(state);
            match command {
                "pane.split" => split_rightbar(state),
                "pane.fullscreen.toggle" => {
                    state.rightbar_fullscreen.update(|value| *value = !*value)
                }
                "page.close" => {
                    if state.rightbar_tabs.with_untracked(|tabs| {
                        can_close_rightbar_tab(tabs, &id, state.rightbar_split.get_untracked())
                    }) {
                        close_rightbar_tab(state, id);
                    } else {
                        notice("sidebarRight:command.noFocus");
                    }
                }
                "page.refresh" => {
                    let tab = state
                        .rightbar_tabs
                        .with_untracked(|tabs| tabs.iter().find(|tab| tab.id == id).cloned());
                    match tab {
                        Some(tab) if tab.kind == RightDockTabKind::Files => {
                            wasm_bindgen_futures::spawn_local(load_sidebar_files(
                                state,
                                id,
                                String::new(),
                            ));
                        }
                        Some(tab)
                            if tab
                                .browser
                                .as_ref()
                                .is_some_and(|browser| browser.committed_url.is_some()) =>
                        {
                            commit_browser_address(state, id)
                        }
                        _ => notice("sidebarRight:command.noRefresh"),
                    }
                }
                _ => unreachable!(),
            }
        }
        _ => unreachable!(),
    }
}

fn install_menu_lifecycle(state: ShellState) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let click_state = state;
    let click = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let inside = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| {
                element
                    .closest("[data-menu-root],[data-modal-root],[data-menu],[data-workspace-menu],[data-session-menu]")
                    .ok()
                    .flatten()
            })
            .is_some();
        if !inside {
            click_state.active_menu.set(None);
            click_state.session_menu.set(None);
            click_state.workspace_menu.set(None);
            dismiss_rightbar_tab_menu(click_state);
            click_state.rightbar_file_menu.set(None);
        }
        let inside_guide_more = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| element.closest(".rs-guideMoreAnchor").ok().flatten())
            .is_some();
        if !inside_guide_more {
            click_state.rightbar_more_open.set(false);
        }
    });
    let _ = document.add_event_listener_with_callback("click", click.as_ref().unchecked_ref());
    click.forget();
    // Oracle MenuView outside dismissal listens at pointerdown and deliberately
    // ignores every point inside the composer card; this keeps composer focus
    // semantics intact while outside presses close before the click resolves.
    let pointer_state = state;
    let pointer = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let inside_composer = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| element.closest("[data-composer-card]").ok().flatten())
            .is_some();
        if !inside_composer {
            pointer_state.composer_menu.set(None);
        }
    });
    let _ =
        document.add_event_listener_with_callback("pointerdown", pointer.as_ref().unchecked_ref());
    pointer.forget();
    let key_state = state;
    let last_escape = std::rc::Rc::new(std::cell::Cell::new(0.0_f64));
    let shortcut_platform = browser_shortcut_platform();
    let definitions = browser_shortcut_definitions();
    let bindings = Memo::new(move |_| {
        key_state.shortcut_document.with(|document| {
            effective_shortcuts(
                &definitions,
                document,
                ShortcutRuntime::Web,
                shortcut_platform,
            )
        })
    });
    wasm_bindgen_futures::spawn_local(async move {
        let _ = load_browser_shortcuts(key_state).await;
    });
    let keydown =
        Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
            let command = (!event.default_prevented() && !event.is_composing() && !event.repeat())
                .then(|| normalize_binding(&shortcut_event_binding(&event), shortcut_platform).ok())
                .flatten()
                .and_then(|binding| {
                    bindings.with_untracked(|rows| {
                        rows.iter()
                            .find(|row| {
                                row.issue.is_none()
                                    && row.conflicts.is_empty()
                                    && row.binding.as_ref() == Some(&binding)
                            })
                            .map(|row| row.id.0.clone())
                    })
                });
            if let Some(command) = command {
                let target = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok());
                run_browser_shortcut(key_state, &command, target.as_ref());
                event.prevent_default();
                return;
            }
            if event.key() == "Escape" && !event.default_prevented() {
                let had_menu = key_state.active_menu.get_untracked().is_some()
                    || key_state.session_menu.get_untracked().is_some()
                    || key_state.workspace_menu.get_untracked().is_some()
                    || key_state.rightbar_tab_menu.get_untracked().is_some()
                    || key_state.rightbar_file_menu.get_untracked().is_some();
                key_state.active_menu.set(None);
                key_state.session_menu.set(None);
                key_state.workspace_menu.set(None);
                dismiss_rightbar_tab_menu(key_state);
                key_state.rightbar_file_menu.set(None);
                let had_settings_modal = !had_menu && key_state.settings_open.get_untracked();
                if had_settings_modal {
                    key_state.settings_open.set(false);
                }
                let now = web_sys::window()
                    .and_then(|window| window.performance())
                    .map(|performance| performance.now())
                    .unwrap_or_default();
                let double_press = now - last_escape.get() <= 700.0;
                last_escape.set(now);
                let running = key_state
                    .session_id
                    .get_untracked()
                    .and_then(|selected| {
                        key_state
                            .sessions
                            .get_untracked()
                            .into_iter()
                            .find(|session| session.id == selected)
                    })
                    .is_some_and(|session| session.running);
                if double_press && !had_menu && !had_settings_modal && running {
                    wasm_bindgen_futures::spawn_local(cancel_session_prompt(key_state));
                }
            }
        });
    let _ = document.add_event_listener_with_callback("keydown", keydown.as_ref().unchecked_ref());
    keydown.forget();
}

fn spawn_permission_select(state: ShellState, preset: String) {
    // Oracle PermissionSelect never calls a direct preset mutation endpoint from
    // the composer: it submits the user-visible `/permission <preset>` host
    // command so the Host command admission path owns execution.
    state.current_permission.set(preset.clone());
    if let Some(session_id) = state.session_id.get_untracked() {
        wasm_bindgen_futures::spawn_local(async move {
            let _ = execute_slash_command(
                state,
                session_id,
                format!("/permission {preset}"),
                Vec::new(),
            )
            .await;
        });
    }
}

/// Oracle ToolRowVariant classification (ui-tool tool-call-model.ts TOOL_VARIANTS).
fn classify_tool_variant(name: &str) -> &'static str {
    match name {
        "bash" | "pwsh" => "bash",
        "read"
        | "read_image"
        | "web_fetch"
        | "cordis_package_inspect"
        | "cordis_runtime_inspect" => "read",
        "web_search" | "grep" | "glob" => "search",
        "write" => "write",
        "edit" | "apply_patch" => "edit",
        "run_code" | "cua_run_code" => "code",
        _ => "others",
    }
}

/// Oracle VARIANT_TITLE_KEYS: the generic row title per variant.
fn variant_title_key(variant: &str) -> &'static str {
    match variant {
        "search" => "conversation:tool.title.search",
        "read" => "conversation:tool.title.read",
        "bash" => "conversation:tool.title.bash",
        "write" => "conversation:tool.title.write",
        "edit" => "conversation:tool.title.edit",
        "code" => "conversation:tool.title.code",
        _ => "conversation:tool.title.generic",
    }
}

fn variant_icon(variant: &str, size: u32) -> AnyView {
    match variant {
        "search" => search_variant_icon(size).into_any(),
        "read" => browse_variant_icon(size).into_any(),
        "bash" => api_variant_icon(size).into_any(),
        "write" | "edit" => edit_variant_icon(size).into_any(),
        "code" => code_variant_icon(size).into_any(),
        _ => sparkle_icon(size).into_any(),
    }
}

fn first_line(text: &str) -> &str {
    match text.find('\n') {
        Some(index) => &text[..index],
        None => text,
    }
}

/// Oracle deriveSummary: key preference per variant, falling back to the first
/// non-empty string argument value and then the raw first line.
fn derive_tool_summary(variant: &str, args_raw: &str) -> String {
    let keys: &[&str] = match variant {
        "bash" => &["description", "command"],
        "read" => &["path", "file_path", "url"],
        "search" => &["query", "pattern", "url"],
        "write" | "edit" => &["path", "file_path"],
        "code" => &["description"],
        _ => &[],
    };
    let Ok(parsed) = serde_json::from_str::<Value>(args_raw) else {
        return first_line(args_raw).to_owned();
    };
    let Some(args) = parsed.as_object() else {
        return first_line(args_raw).to_owned();
    };
    if variant == "search" {
        if let Some(queries) = args.get("queries").and_then(Value::as_array) {
            let parts: Vec<&str> = queries
                .iter()
                .filter_map(Value::as_str)
                .filter(|query| !query.is_empty())
                .map(first_line)
                .collect();
            if !parts.is_empty() {
                return parts.join(", ");
            }
        }
    }
    for key in keys {
        if let Some(value) = args
            .get(*key)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
        {
            return first_line(value).to_owned();
        }
    }
    for value in args.values() {
        if let Some(text) = value.as_str().filter(|v| !v.is_empty()) {
            return first_line(text).to_owned();
        }
    }
    first_line(args_raw).to_owned()
}

/// Oracle resultText: flatten text content blocks verbatim; empty failure content
/// falls back to the structured error line. The browser projection already flattens
/// result content into `result_text`, so the wire row carries the oracle value.
fn tool_row_state(call: &BrowserToolRow) -> &'static str {
    match call.phase {
        BrowserToolPhase::Preparing => "preparing",
        BrowserToolPhase::Running => "running",
        BrowserToolPhase::Completed => {
            if call.error.is_some() {
                "error"
            } else {
                "ok"
            }
        }
        BrowserToolPhase::Failed => {
            if call
                .error
                .as_deref()
                .is_some_and(|error| error.contains("interrupted"))
            {
                "stopped"
            } else {
                "error"
            }
        }
    }
}

fn process_row_toggle(state: ShellState, key: String) {
    state.process_rows_open.update(|open| {
        if let Some(index) = open.iter().position(|candidate| candidate == &key) {
            open.remove(index);
        } else if open.len() < 256 {
            open.push(key);
        }
    });
}

fn process_row_keydown(state: ShellState, key: String, event: web_sys::KeyboardEvent) {
    if event.key() != "Enter" && event.key() != " " {
        return;
    }
    event.prevent_default();
    process_row_toggle(state, key);
}

/// Oracle DisclosureRow leading slot: the open row shows the up chevron; the
/// collapsed row shows the state icon at rest and the down chevron on hover.
fn disclosure_leading(open: bool, icon: AnyView) -> AnyView {
    if open {
        return view! { <span class="dsc-leadingGlyph">{chevron_up_icon(14)}</span> }.into_any();
    }
    view! {
        <span class="dsc-iconIdle">{icon}</span>
        <span class="dsc-chevronHover">{chevron_down_icon(14)}</span>
    }
    .into_any()
}

/// Shared oracle DisclosureRow chrome: 24px tertiary row, icon/title/dot/summary,
/// row click and Enter/Space toggle the lazily mounted body.
fn process_disclosure_row(
    state: ShellState,
    key: String,
    icon: impl Fn() -> AnyView + Clone + Send + Sync + 'static,
    title: String,
    summary: String,
    summary_class: &'static str,
    data_attrs: Vec<(&'static str, String)>,
    expandable: bool,
    body: impl Fn() -> AnyView + Clone + Send + Sync + 'static,
) -> AnyView {
    let open_key = key.clone();
    let aria_key = key.clone();
    let leading_key = key.clone();
    let body_key = key.clone();
    let click_key = key.clone();
    let keyboard_key = key.clone();
    view! {
        <div class="dsc-root"
            data-open=move || state.process_rows_open.get().iter().any(|candidate| candidate == &open_key)
            attr:data-tool=data_attrs.iter().find(|(name, _)| *name == "data-tool").map(|(_, value)| value.clone())
            attr:data-state=data_attrs.iter().find(|(name, _)| *name == "data-state").map(|(_, value)| value.clone())
        >
            <div class="dsc-header" data-disclosure-header>
                <div
                    class="dsc-row"
                    data-disclosure-row
                    data-expandable=expandable.then_some("")
                    role=move || expandable.then_some("button")
                    tabindex=move || expandable.then_some("0")
                    aria-expanded=move || expandable.then(|| state.process_rows_open.get().iter().any(|candidate| candidate == &aria_key).to_string())
                    on:click=move |_| {
                        if expandable {
                            process_row_toggle(state, click_key.clone());
                        }
                    }
                    on:keydown=move |event| {
                        if expandable {
                            process_row_keydown(state, keyboard_key.clone(), event);
                        }
                    }
                >
                    <span class="dsc-leading">
                        {move || {
                            let open = state.process_rows_open.get().iter().any(|candidate| candidate == &leading_key);
                            disclosure_leading(open, icon())
                        }}
                    </span>
                    <span class="dsc-title">{title}</span>
                    {(!summary.is_empty()).then(|| view! {
                        <>
                            <span class="dsc-sep" aria-hidden="true"></span>
                            <span class=summary_class>{summary.clone()}</span>
                        </>
                    })}
                </div>
            </div>
            {move || state.process_rows_open.get().iter().any(|candidate| candidate == &body_key).then(|| body())}
        </div>
    }
    .into_any()
}

/// Oracle formatToolBody for the generic row: pretty-printed JSON arguments, the
/// raw string for unparseable input.
fn format_tool_body(args_raw: &str) -> String {
    match serde_json::from_str::<Value>(args_raw) {
        Ok(value) => serde_json::to_string_pretty(&value).unwrap_or_else(|_| args_raw.to_owned()),
        Err(_) => args_raw.to_owned(),
    }
}

/// Oracle `inspectCall` handoff (ui-conversation apply.ts): the target view is
/// the registered tool-call-focus view — the trajectory view — and its focus
/// transform is the identity on the call id. The trajectory surface owns the
/// resolve/expand/scroll application of the pending focus.
fn apply_inspect_focus(state: ShellState, call_id: String) {
    // `dsh_client_ui_chat::browser::browser_inspect_target` owns the exact
    // oracle seam for ui-chat consumers; the WASM shell cannot link that crate
    // (its native dependency chain is tokio-bound) and therefore applies the
    // same identity focus transform onto the same target view verbatim.
    state.conversation_view.set("trajectory".to_owned());
    state.inspect_focus.set(Some(call_id));
}

/// Oracle ToolRow Inspect pill: rendered inside the expanded body whenever the
/// inspection target view exists, which the browser trajectory view always
/// does. Hidden until the card hover reveals it, exactly like the oracle
/// stylesheet.
fn inspect_pill(state: ShellState, call_id: String, label: String) -> AnyView {
    view! {
        <button type="button" class="tb-inspectButton" data-inspect-call=call_id.clone() on:click=move |event| {
            event.stop_propagation();
            apply_inspect_focus(state, call_id.clone());
        }>{inspect_icon(14)}<span>{label.clone()}</span></button>
    }
    .into_any()
}

/// Oracle GenericToolCard generic slice: variant icon, localized title, args-derived
/// one-line summary, error rows replace it with the first output line, and the
/// expanded body carries IN/OUT sections in one card.
fn generic_tool_row_view(state: ShellState, call: BrowserToolRow, locale: &str) -> AnyView {
    if call.name == "skill" {
        return skill_tool_row_view(state, call, locale);
    }
    let variant = classify_tool_variant(&call.name);
    if variant == "bash" {
        if let Some(row) = bash_tool_row_view(state, call.clone(), locale) {
            return row;
        }
    }
    let row_state = tool_row_state(&call);
    let title = copy_value(locale, variant_title_key(variant));
    let mut summary = if variant == "others" {
        // Oracle: generic rows retain the wire tool name; arguments append their summary.
        let derived = derive_tool_summary(variant, &call.arguments);
        if derived.is_empty() {
            call.name.clone()
        } else {
            format!("{} · {derived}", call.name)
        }
    } else {
        derive_tool_summary(variant, &call.arguments)
    };
    let output = if call.result_text.is_empty() {
        call.error.clone()
    } else {
        Some(call.result_text.clone())
    };
    if row_state == "error" {
        if let Some(text) = output.as_ref().filter(|text| !text.is_empty()) {
            summary = first_line(text).to_owned();
        }
    } else if row_state == "stopped" {
        summary = copy_value(locale, "conversation:row.stopped");
    }
    let input = (!call.arguments.is_empty()).then(|| format_tool_body(&call.arguments));
    let expandable = row_state != "preparing" && (input.is_some() || output.is_some());
    let summary_class = if row_state == "error" {
        "dsc-summary dsc-errorSummary"
    } else if row_state == "stopped" {
        "dsc-summary dsc-stoppedSummary"
    } else {
        "dsc-summary"
    };
    let input_label = copy_value(locale, "conversation:row.input");
    let output_label = copy_value(locale, "conversation:row.output");
    let inspect_label = copy_value(locale, "conversation:row.inspect");
    let inspect_call_id = call.call_id.clone();
    let error_tone = row_state == "error";
    let build_body = move || {
        view! {
        <div class="dsc-bodyWrap">
            {(input.is_some() || output.is_some()).then(|| view! {
                <div class="tro-ioCard">
                    {input.clone().map(|text| view! {
                        <div class="tro-ioSection">
                            <span class="tro-ioLabel">{input_label.clone()}</span>
                            <span class="tro-ioText">{text}</span>
                        </div>
                    })}
                    {(input.is_some() && output.is_some()).then(|| view! { <span class="tro-ioDivider" aria-hidden="true"></span> })}
                    {output.clone().map(|text| view! {
                        <div class="tro-ioSection">
                            <span class="tro-ioLabel">{output_label.clone()}</span>
                            <span class="tro-ioText" data-error=error_tone.then_some("")>{text}</span>
                        </div>
                    })}
                </div>
            })}
            {inspect_pill(state, inspect_call_id.clone(), inspect_label.clone())}
        </div>
    }
    .into_any()
    };
    process_disclosure_row(
        state,
        format!("tool:{}", call.key),
        move || variant_icon(variant, 14),
        title,
        summary,
        summary_class,
        vec![
            ("data-tool", call.name.clone()),
            ("data-state", row_state.to_owned()),
        ],
        expandable,
        build_body,
    )
}

/// Oracle SkillRow (ui-skill SkillRow.tsx): title Skill, args-derived skill-name
/// summary, collapsed by default, Instructions body with the flattened output.
fn skill_tool_row_view(state: ShellState, call: BrowserToolRow, locale: &str) -> AnyView {
    let row_state = tool_row_state(&call);
    let parsed = serde_json::from_str::<Value>(&call.arguments).ok();
    let name = parsed
        .as_ref()
        .and_then(|args| args.get("name"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(first_line)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if call.arguments.is_empty() {
                call.call_id.clone()
            } else {
                first_line(&call.arguments).to_owned()
            }
        });
    let output = if call.result_text.is_empty() {
        call.error.clone()
    } else {
        Some(call.result_text.clone())
    };
    let summary = if row_state == "stopped" {
        copy_value(locale, "skill:row.stopped")
    } else if row_state == "error" {
        output
            .as_ref()
            .map(|text| first_line(text).to_owned())
            .unwrap_or_else(|| name.clone())
    } else {
        name.clone()
    };
    let expandable = output.is_some();
    let summary_class = if row_state == "error" {
        "dsc-summary dsc-errorSummary"
    } else if row_state == "stopped" {
        "dsc-summary dsc-stoppedSummary"
    } else {
        "dsc-summary"
    };
    let instructions = copy_value(locale, "skill:row.instructions");
    let inspect_label = copy_value(locale, "conversation:row.inspect");
    let inspect_call_id = call.call_id.clone();
    let error_tone = row_state == "error";
    let build_body = move || {
        view! {
        <div class="dsc-bodyWrap">
            <section class="skl-instructionsCard" aria-label=instructions.clone()>
                <div class="skl-instructionsHeader">{instructions.clone()}</div>
                <pre class="skl-instructions" data-error=error_tone.then_some("")>{output.clone().unwrap_or_default()}</pre>
            </section>
            {inspect_pill(state, inspect_call_id.clone(), inspect_label.clone())}
        </div>
    }
    .into_any()
    };
    process_disclosure_row(
        state,
        format!("tool:{}", call.key),
        || skill_icon(14).into_any(),
        copy_value(locale, "skill:row.title"),
        summary,
        summary_class,
        vec![
            ("data-tool", "skill".to_owned()),
            ("data-state", row_state.to_owned()),
        ],
        expandable,
        build_body,
    )
}

#[component]
fn BrowserUsagePanel(usage: BrowserTurnUsage, locale: Locale) -> impl IntoView {
    let open = RwSignal::new(false);
    let compact_count = |value| {
        chat_t_with(
            locale,
            "message.turnUsage.count",
            &[("count", format_tokens(value, locale))],
        )
    };
    let exact_count = |value| {
        chat_t_with(
            locale,
            "message.turnUsage.count",
            &[("count", format_exact_tokens(value, locale))],
        )
    };
    let total = compact_count(usage.total_tokens);
    let trigger_label = chat_t_with(locale, "message.turnUsage.consumed", &[("total", total)]);
    let title = chat_t(locale, "message.turnUsage.title");
    let exact_total = exact_count(usage.total_tokens);
    let routes = usage
        .routes
        .iter()
        .map(|(provider, model)| format!("{provider}/{model}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut details = Vec::<(String, String, String, bool)>::new();
    if !routes.is_empty() {
        details.push((
            chat_t(locale, "message.turnUsage.model"),
            routes,
            String::new(),
            true,
        ));
    }
    if let Some(cache_read) = usage.cache_read_tokens {
        let prompt_tokens = usage.total_tokens.saturating_sub(usage.output_tokens);
        if let Some(percent) = format_cache_hit_percent(cache_read, prompt_tokens, 1) {
            details.push((
                chat_t(locale, "message.turnUsage.cacheHit"),
                format!("{percent}%"),
                String::new(),
                false,
            ));
        }
    }
    details.push((
        chat_t(locale, "message.turnUsage.input"),
        exact_count(usage.uncached_input_tokens),
        String::new(),
        false,
    ));
    if let Some(cache_read) = usage.cache_read_tokens {
        details.push((
            chat_t(locale, "message.turnUsage.cacheRead"),
            exact_count(cache_read),
            String::new(),
            false,
        ));
    }
    if let Some(cache_write) = usage.cache_write_tokens {
        details.push((
            chat_t(locale, "message.turnUsage.cacheWrite"),
            exact_count(cache_write),
            String::new(),
            false,
        ));
    }
    let reasoning_suffix = usage
        .reasoning_tokens
        .map_or_else(String::new, |reasoning| {
            chat_t_with(
                locale,
                "message.turnUsage.reasoning",
                &[("tokens", exact_count(reasoning))],
            )
        });
    details.push((
        chat_t(locale, "message.turnUsage.output"),
        exact_count(usage.output_tokens),
        reasoning_suffix,
        false,
    ));
    view! {
        <span class="tu-root">
            <button type="button" class="tu-trigger" aria-haspopup="dialog" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|open| *open = !*open)>
                <span class="tu-database" aria-hidden="true">{data_icon(16)}</span>
                <span class="tu-label">{trigger_label}</span>
            </button>
            <Show when=move || open.get()>
                <div class="tu-panel" role="dialog" aria-label=title.clone()>
                    <div class="tu-title"><span>{data_icon(16)}<span>{title.clone()}</span></span><strong>{exact_total.clone()}</strong></div>
                    <div class="tu-titleRule" aria-hidden="true"></div>
                    <dl class="tu-details" data-turn-usage-details>
                        {details.clone().into_iter().map(|(label, value, reasoning, route)| view! {
                            <><dt>{label}</dt><dd class=route.then_some("tu-route")>{value}{(!reasoning.is_empty()).then(|| view! { <span class="tu-reasoning">{reasoning}</span> })}</dd></>
                        }).collect_view()}
                    </dl>
                </div>
            </Show>
        </span>
    }
}

fn reveal_question_call(state: ShellState, call_id: &str) {
    state.pending_interactions.update(|rows| {
        if let Some(BrowserPendingInteraction::Question(question)) = rows.iter_mut().find(|row| {
            matches!(row, BrowserPendingInteraction::Question(question) if question.call_id.as_deref() == Some(call_id))
        }) {
            question.hidden = false;
            question.minimized = false;
        }
    });
}

/// Oracle PlanCards projection input: a submitted plan is a completed exit_plan_mode
/// invocation whose arguments carry the plan markdown (ui-plan plan.ts SubmittedPlan).
fn submitted_plan_of(row: &BrowserToolRow, locale: &str) -> Option<(String, String, String)> {
    if row.name != "exit_plan_mode" || row.phase != BrowserToolPhase::Completed {
        return None;
    }
    let arguments = serde_json::from_str::<Value>(&row.arguments).ok()?;
    let markdown = arguments.get("plan").and_then(Value::as_str)?.to_owned();
    if markdown.is_empty() {
        return None;
    }
    let first_line = markdown_plain_text(&markdown, "first-line");
    let title = if first_line.is_empty() {
        copy_value(locale, "plan:preview.title")
    } else {
        first_line
    };
    Some((row.call_id.clone(), title, markdown))
}

fn question_call_hidden(state: ShellState, call_id: &str) -> bool {
    state.pending_interactions.get().iter().any(|row| {
        matches!(row, BrowserPendingInteraction::Question(question) if question.call_id.as_deref() == Some(call_id) && question.hidden)
    })
}

fn browser_row_turn(row: &BrowserChatRow) -> Option<u64> {
    match row {
        BrowserChatRow::Assistant(row) => Some(row.turn),
        BrowserChatRow::Tool(row) => Some(row.turn),
        BrowserChatRow::Turn(row) => Some(row.turn),
        BrowserChatRow::Surface(row) if matches!(row.kind.as_str(), "system" | "context") => {
            row.data.get("_dshTurn").and_then(Value::as_u64)
        }
        _ => None,
    }
}

/// Render-time transcript item: one projected row, or a step-process group of
/// consecutive process members in a completed turn.
enum ProcessRenderItem {
    Single(BrowserChatRow),
    Group {
        key: String,
        turn: u64,
        title: String,
        activity: ProcessActivity,
        members: Vec<BrowserChatRow>,
    },
}

/// Oracle ChatNode members a group absorbs: tool calls and reasoning-only
/// assistant steps. Independent replies (assistant text), user input, turn
/// boundaries, and surface rows break a group.
fn process_member_turn(row: &BrowserChatRow) -> Option<u64> {
    match row {
        BrowserChatRow::Tool(row) => Some(row.turn),
        BrowserChatRow::Assistant(row)
            if row.text.trim().is_empty() && !row.reasoning.trim().is_empty() =>
        {
            Some(row.turn)
        }
        BrowserChatRow::Surface(row) if matches!(row.kind.as_str(), "system" | "context") => {
            row.data.get("_dshTurn").and_then(Value::as_u64)
        }
        _ => None,
    }
}

fn is_context_row(row: &BrowserChatRow) -> bool {
    matches!(row, BrowserChatRow::Surface(row) if row.kind == "context")
}

/// Segment consecutive process members of one completed turn into a collapsed
/// step-process group titled after its activity kinds, most frequent first
/// (`processTitle` over the oracle activity classification). Rows of a running
/// turn stay flat, as do reply/input rows.
fn segment_process_groups(rows: Vec<BrowserChatRow>, lang: &str) -> Vec<ProcessRenderItem> {
    let completed_turns: std::collections::BTreeSet<u64> = rows
        .iter()
        .filter_map(|row| match row {
            BrowserChatRow::Turn(turn) => Some(turn.turn),
            _ => None,
        })
        .collect();
    let mut out: Vec<ProcessRenderItem> = Vec::new();
    let mut pending: Vec<BrowserChatRow> = Vec::new();
    let mut pending_turn: u64 = 0;
    let flush =
        |pending: &mut Vec<BrowserChatRow>, pending_turn: u64, out: &mut Vec<ProcessRenderItem>| {
            if pending.is_empty() {
                return;
            }
            let mut counts: Vec<ProcessActivityCount> = Vec::new();
            for member in pending.iter() {
                let kind = match member {
                    BrowserChatRow::Tool(tool) => Some(process_activity_kind(&tool.name)),
                    BrowserChatRow::Surface(surface)
                        if matches!(surface.kind.as_str(), "system" | "context") =>
                    {
                        Some(ProcessActivity::Context)
                    }
                    _ => None,
                };
                if let Some(kind) = kind {
                    match counts.iter_mut().find(|entry| entry.kind == kind) {
                        Some(entry) => entry.count += 1,
                        None => counts.push(ProcessActivityCount { kind, count: 1 }),
                    }
                }
            }
            // Stable sort keeps first-seen order among equal counts.
            counts.sort_by(|a, b| b.count.cmp(&a.count));
            let activity = counts
                .first()
                .map(|entry| entry.kind)
                .unwrap_or(ProcessActivity::Tools);
            let summary = ProcessActivitySummary {
                counts,
                running: None,
                running_detail: String::new(),
                preparing: false,
            };
            let title = process_group_title(&summary, lang);
            let key = format!(
                "pgroup:{}",
                pending
                    .first()
                    .map(|row| row.key().to_owned())
                    .unwrap_or_default()
            );
            out.push(ProcessRenderItem::Group {
                key,
                turn: pending_turn,
                title,
                activity,
                members: std::mem::take(pending),
            });
        };
    let mut current_turn: Option<u64> = None;
    for row in rows {
        if let BrowserChatRow::Turn(turn) = &row {
            current_turn = Some(turn.turn);
        }
        let injected_context = matches!(
            &row,
            BrowserChatRow::Surface(surface) if matches!(surface.kind.as_str(), "system" | "context")
        );
        let projected_turn = process_member_turn(&row);
        let member_turn = if injected_context {
            // While the first turn is still running there is no end row yet;
            // the injected rows still form the same context-only process group.
            projected_turn.or(Some(current_turn.unwrap_or(0)))
        } else {
            projected_turn
        };
        let groupable =
            injected_context || member_turn.is_some_and(|turn| completed_turns.contains(&turn));
        if groupable
            && pending.first().is_some_and(|first| {
                member_turn != Some(pending_turn) || is_context_row(first) != is_context_row(&row)
            })
        {
            flush(&mut pending, pending_turn, &mut out);
        }
        if groupable {
            pending_turn = member_turn.unwrap_or(pending_turn);
            pending.push(row);
        } else {
            flush(&mut pending, pending_turn, &mut out);
            out.push(ProcessRenderItem::Single(row));
        }
    }
    flush(&mut pending, pending_turn, &mut out);
    out
}

/// Oracle process-group leading activity glyph (ChatGroupSeat PROCESS_ICONS);
/// kinds without a dedicated clone glyph reuse the closest existing artwork.
fn process_activity_icon(kind: ProcessActivity) -> AnyView {
    match kind {
        ProcessActivity::Read | ProcessActivity::ReadImage | ProcessActivity::WebFetch => {
            search_icon(14).into_any()
        }
        ProcessActivity::Search | ProcessActivity::WebSearch => search_icon(14).into_any(),
        ProcessActivity::Write | ProcessActivity::Edit => edit_icon(14).into_any(),
        ProcessActivity::Commands => api_variant_icon(14).into_any(),
        ProcessActivity::Code => api_variant_icon(14).into_any(),
        ProcessActivity::Subagents => agent_preset_icon(14).into_any(),
        ProcessActivity::Plan => plan_file_icon(14).into_any(),
        ProcessActivity::Questions => info_context_icon(14).into_any(),
        ProcessActivity::Context => context_injection_icon(14).into_any(),
        ProcessActivity::Tools => api_variant_icon(14).into_any(),
    }
}

/// Oracle ProcessGroupHeader: full-width tertiary disclosure whose leading
/// activity icon swaps for the expansion chevron on hover/focus/open, with the
/// member rows in a gap-4 flow beneath it. Closed groups start collapsed and
/// hide with their owning turn's outer fold.
#[allow(clippy::too_many_arguments)]
fn process_group_view(
    state: ShellState,
    key: String,
    turn: u64,
    title: String,
    activity: ProcessActivity,
    members: Vec<BrowserChatRow>,
    locale: Locale,
    detailed_usage: bool,
) -> AnyView {
    let open_key = key.clone();
    let click_key = key.clone();
    let aria_key = key.clone();
    let label_key = key.clone();
    let activity_key = activity.key();
    view! {
        <div class="pg-root" data-step-process data-key=key data-turn=turn.to_string()
            hidden=move || state.collapsed_turns.get().contains(&turn)>
            <button
                type="button"
                class="pg-title"
                data-process-activity=activity_key
                aria-expanded=move || state.process_rows_open.get().iter().any(|candidate| candidate == &aria_key).to_string()
                on:click=move |_| process_row_toggle(state, click_key.clone())
            >
                <span class="pg-leading" aria-hidden="true">
                    <span class="pg-activityIcon" data-step-process-icon>{process_activity_icon(activity)}</span>
                    <span class="pg-chevron" data-step-process-chevron>
                        {move || if state.process_rows_open.get().iter().any(|candidate| candidate == &label_key) {
                            chevron_up_icon(14).into_any()
                        } else {
                            chevron_down_icon(14).into_any()
                        }}
                    </span>
                </span>
                <span class="pg-label">{title}</span>
            </button>
            {move || {
                let open = state.process_rows_open.get().iter().any(|candidate| candidate == &open_key);
                open.then(|| {
                    let members = members.clone();
                    view! {
                        <div class="pg-body" data-step-process-body>
                            <div class="pg-content" data-step-process-content>
                                {members.into_iter().map(|row| {
                                    view! { <BrowserChatRowView state=state row=row locale=locale detailed_usage=detailed_usage/> }
                                }).collect_view()}
                            </div>
                        </div>
                    }
                })
            }}
        </div>
    }
    .into_any()
}

fn oracle_ordered_transcript_rows(rows: Vec<BrowserChatRow>) -> Vec<BrowserChatRow> {
    // Chat never renders system-prompt nodes: the oracle visibility contract
    // excludes them from the flow and from process grouping inputs. Context
    // injections remain visible process members.
    let mut rows = rows
        .into_iter()
        .filter(|row| !matches!(row, BrowserChatRow::Surface(surface) if surface.kind == "system"))
        .collect::<Vec<_>>();
    let turns = rows
        .iter()
        .filter_map(|row| match row {
            BrowserChatRow::Turn(turn) => Some(turn.turn),
            _ => None,
        })
        .collect::<Vec<_>>();
    for turn in turns {
        let Some(current_index) = rows
            .iter()
            .position(|row| matches!(row, BrowserChatRow::Turn(row) if row.turn == turn))
        else {
            continue;
        };
        let first_content_index = rows
            .iter()
            .enumerate()
            .filter(|(index, row)| *index != current_index && browser_row_turn(row) == Some(turn))
            .map(|(index, _)| index)
            .next();
        let Some(first_content_index) = first_content_index else {
            continue;
        };
        let mut last_opening_input_index = None;
        for (index, row) in rows.iter().enumerate().take(first_content_index) {
            if index != current_index && matches!(row, BrowserChatRow::User(_)) {
                last_opening_input_index = Some(index);
            }
        }
        let target_index = last_opening_input_index
            .map(|index| index + 1)
            .unwrap_or(first_content_index);
        if target_index == current_index || target_index == current_index + 1 {
            continue;
        }
        let row = rows.remove(current_index);
        let insertion_index = if current_index < target_index {
            target_index - 1
        } else {
            target_index
        };
        rows.insert(insertion_index, row);
    }
    rows
}

fn clipboard_write_text(text: String) {
    if let Some(window) = web_sys::window() {
        let _ = window.navigator().clipboard().write_text(&text);
    }
}

/// Oracle message clock: same-day rows use the compact local HH:MM form.
fn browser_message_clock(time_ms: i64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(time_ms as f64));
    format!(
        "{:02}:{:02}",
        date.get_hours().to_string().parse::<u32>().unwrap_or(0),
        date.get_minutes().to_string().parse::<u32>().unwrap_or(0)
    )
}

/// Shared oracle message IconActions chrome: copy plus message-time metadata;
/// assistant rows additionally carry the feedback actions. The
/// actions stay mounted (not text) so row hover can reveal them without layout shifts.
#[component]
fn BrowserMessageActions(
    state: ShellState,
    text: String,
    time_ms: i64,
    assistant: bool,
    locale: Locale,
    #[prop(optional_no_strip)] sequence: Option<i64>,
    #[prop(optional_no_strip)] branch: Option<(i64, bool)>,
    #[prop(optional_no_strip)] usage: Option<BrowserTurnUsage>,
) -> impl IntoView {
    let copied = RwSignal::new(false);
    let copy_pending = RwSignal::new(false);
    let time = browser_message_clock(time_ms);
    view! {
        <div class="mia-actions" data-clock=if assistant { "end" } else { "start" }>
            {(!assistant).then(|| view! { <span class="mia-time mia-timeStart">{time.clone()}</span> })}
            <button type="button" class="mia-action" aria-label=move || copy_value(&locale.code(), if copied.get() { "message:action.copied" } else { "message:action.copy" }) on:click={
                move |_| {
                    if copied.get_untracked() || copy_pending.get_untracked() {
                        return;
                    }
                    let Some(window) = web_sys::window() else { return; };
                    let write = window.navigator().clipboard().write_text(&text);
                    copy_pending.set(true);
                    wasm_bindgen_futures::spawn_local(async move {
                        let result = wasm_bindgen_futures::JsFuture::from(write).await;
                        copy_pending.try_set(false);
                        if result.is_ok() {
                            copied.try_set(true);
                            gloo_timers::future::TimeoutFuture::new(1000).await;
                            copied.try_set(false);
                        }
                    });
                }
            }>{move || if copied.get() { check_icon(15).into_any() } else { copy_icon(15).into_any() }}</button>
            {sequence.filter(|_| assistant).map(|sequence| view! {
                <BrowserMessageFeedback state=state locale=locale sequence=sequence/>
            })}
            {branch.map(|(at_seq, available)| view! {
                <button type="button" class="mia-action"
                    aria-label=chat_t(locale, "message.branch")
                    title=chat_t(locale, if available { "message.branch" } else { "message.branchUnavailable" })
                    aria-disabled=(!available).then_some("true")
                    data-unavailable=(!available).then_some("")
                    on:click=move |_| {
                        if available && let Some(session_id) = state.session_id.get_untracked() {
                            wasm_bindgen_futures::spawn_local(fork_session(state, session_id, Some(at_seq)));
                        }
                    }
                >{fork_icon(16)}</button>
            })}
            {assistant.then(|| view! { <span class="mia-endInfo">{usage.map(|usage| view! { <BrowserUsagePanel usage=usage locale=locale/> })}<span class="mia-time mia-timeEnd">{time.clone()}</span></span> })}
        </div>
    }
}

fn feedback_message_id(events: &[SessionWireEvent], sequence: i64) -> Option<&str> {
    events
        .iter()
        .find(|event| event.seq == sequence && event.event_type == "assistant/message")?
        .data
        .pointer("/message/id")
        .and_then(Value::as_str)
}

fn current_message_feedback<'a>(
    events: &'a [SessionWireEvent],
    session_id: &str,
    message_id: &str,
) -> Option<&'a Value> {
    events
        .iter()
        .rev()
        .find_map(|event| {
            if event.data.get("sessionId").and_then(Value::as_str) != Some(session_id) {
                return None;
            }
            match event.event_type.as_str() {
                "feedback/message-put"
                    if event
                        .data
                        .pointer("/item/messageId")
                        .and_then(Value::as_str)
                        == Some(message_id) =>
                {
                    Some(event.data.get("item"))
                }
                "feedback/message-delete"
                    if event.data.get("messageId").and_then(Value::as_str) == Some(message_id) =>
                {
                    Some(None)
                }
                _ => None,
            }
        })
        .flatten()
}

fn message_feedback_copy(locale: Locale, key: &str) -> String {
    copy_value(&locale.code(), &format!("messageFeedback:{key}"))
}

#[component]
fn BrowserMessageFeedback(state: ShellState, locale: Locale, sequence: i64) -> impl IntoView {
    let snapshot = Memo::new(move |_| {
        let session_id = state.session_id.get()?;
        state.transcript_events.with(|events| {
            let message_id = feedback_message_id(events, sequence)?;
            let current = current_message_feedback(events, &session_id, message_id).cloned();
            Some((session_id, message_id.to_owned(), current))
        })
    });
    let draft = RwSignal::new(None::<(&'static str, String, String, Option<String>)>);
    let category = RwSignal::new(None::<&'static str>);
    let note = RwSignal::new(String::new());
    let pending = RwSignal::new(false);
    let dialog_error = RwSignal::new(None::<String>);
    let active = move |rating| {
        snapshot.with(|snapshot| {
            snapshot
                .as_ref()
                .and_then(|(_, _, item)| item.as_ref())
                .and_then(|item| item.get("rating"))
                .and_then(Value::as_str)
                == Some(rating)
        })
    };
    let choose = move |rating: &'static str| {
        let Some((session_id, message_id, existing)) = snapshot.get_untracked() else {
            return;
        };
        let version = existing
            .as_ref()
            .and_then(|item| item.get("version"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        if let Some(version) = version.as_ref().filter(|_| active(rating)) {
            let request =
                json!({"sessionId": session_id, "messageId": message_id, "ifVersion": version});
            pending.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                let result =
                    unary_call("messageFeedback/delete", json!({"request": request})).await;
                pending.try_set(false);
                if !result.ok().is_some_and(|result| result["ok"] == true) {
                    state
                        .notice
                        .set(Some(message_feedback_copy(locale, "generic")));
                }
            });
        } else {
            category.set(None);
            note.set(String::new());
            dialog_error.set(None);
            draft.set(Some((rating, session_id, message_id, version)));
        }
    };
    let dismiss = move || {
        if !pending.get_untracked() {
            draft.set(None);
        }
    };
    let submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let Some((rating, session_id, message_id, version)) = draft.get_untracked() else {
            return;
        };
        let mut request = json!({"sessionId": session_id, "messageId": message_id, "rating": rating, "ifVersion": version});
        let detail = note.get_untracked();
        if !detail.trim().is_empty() {
            request["note"] = json!(detail);
        }
        if let Some(selected) = category.get_untracked() {
            request["category"] = json!(selected);
        }
        pending.set(true);
        dialog_error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            let result = unary_call("messageFeedback/put", json!({"request": request})).await;
            pending.try_set(false);
            match result {
                Ok(result) if result["ok"] == true => {
                    draft.try_set(None);
                    state
                        .notice
                        .set(Some(message_feedback_copy(locale, "recorded")));
                }
                result => {
                    let code = result
                        .as_ref()
                        .ok()
                        .and_then(|value| value.pointer("/error/code"))
                        .and_then(Value::as_str);
                    let key = match code {
                        Some("version-conflict") => "version-conflict",
                        Some("note-too-large") => "note-too-large",
                        _ => "generic",
                    };
                    if key == "version-conflict" {
                        draft.try_set(None);
                        state.notice.set(Some(message_feedback_copy(locale, key)));
                    } else {
                        dialog_error.try_set(Some(message_feedback_copy(locale, key)));
                    }
                }
            }
        });
    };
    const CATEGORIES: [&str; 7] = [
        "task-result",
        "instruction-following",
        "product-interaction",
        "service-stability",
        "resource-cost",
        "security-privacy-permission",
        "other",
    ];
    view! {
        <Show when=move || snapshot.with(Option::is_some)>
            <button type="button" class="mia-action" disabled=move || pending.get() data-active=move || active("positive").then_some("") aria-label=move || message_feedback_copy(locale, if active("positive") { "retract" } else { "like" }) on:click=move |_| choose("positive")>{move || like_icon(16, active("positive"))}</button>
            <button type="button" class="mia-action" disabled=move || pending.get() data-active=move || active("negative").then_some("") aria-label=move || message_feedback_copy(locale, if active("negative") { "retract" } else { "dislike" }) on:click=move |_| choose("negative")>{move || dislike_icon(16, active("negative"))}</button>
        </Show>
        <Show when=move || draft.with(Option::is_some)>
            <Portal><div class="st-dialogScrim mf-scrim" on:click=move |_| dismiss()>
                <form class="mf-dialog" role="dialog" aria-modal="true" aria-label=message_feedback_copy(locale, "title") on:submit=submit on:click=move |event| event.stop_propagation() on:keydown=move |event| {
                    if event.key() == "Escape" { event.stop_propagation(); dismiss(); }
                }>
                    <header><h2>{message_feedback_copy(locale, "title")}</h2><button type="button" class="mia-action" autofocus aria-label=message_feedback_copy(locale, "close") on:click=move |_| dismiss()>{close_icon(18)}</button></header>
                    <div>
                        <div class="mf-categories" role="group" aria-label=message_feedback_copy(locale, "categories")>
                            {CATEGORIES.into_iter().map(|id| view! {
                                <button type="button" class="mf-chip" disabled=move || pending.get() aria-pressed=move || (category.get() == Some(id)).to_string() on:click=move |_| category.update(|current| *current = if *current == Some(id) { None } else { Some(id) })>{message_feedback_copy(locale, id)}</button>
                            }).collect_view()}
                        </div>
                        <textarea class="mf-detail" aria-label=message_feedback_copy(locale, "detail") placeholder=message_feedback_copy(locale, "hint") readonly=move || pending.get() prop:value=move || note.get() on:input=move |event| note.set(event_target_value(&event))></textarea>
                        {move || dialog_error.get().map(|message| view! { <div role="alert" class="mf-error">{message}</div> })}
                    </div>
                    <footer><button type="submit" disabled=move || pending.get()>{move || message_feedback_copy(locale, if pending.get() { "submitting" } else { "submit" })}</button></footer>
                </form>
            </div></Portal>
        </Show>
    }
}

#[derive(Clone, Debug, Default)]
struct BrowserTerminalModel {
    command: String,
    description: Option<String>,
    workdir: Option<String>,
    output: String,
    exit_code: Option<i64>,
    signal: Option<String>,
    running: bool,
    background: bool,
}

fn parse_terminal_exit_status(text: &str) -> (String, Option<i64>, Option<String>) {
    if let Some(index) = text.rfind("\n[killed by signal: ") {
        if text.ends_with(']') {
            let start = index + "\n[killed by signal: ".len();
            let signal = text[start..text.len().saturating_sub(1)].to_owned();
            return (
                text[..index].to_owned(),
                None,
                (!signal.is_empty()).then_some(signal),
            );
        }
    }
    if let Some(index) = text.rfind("\n[exit code: ") {
        if text.ends_with(']') {
            let start = index + "\n[exit code: ".len();
            let raw = &text[start..text.len().saturating_sub(1)];
            let code = if raw == "null" {
                None
            } else {
                raw.parse::<i64>().ok()
            };
            return (text[..index].to_owned(), code.or(Some(0)), None);
        }
    }
    (text.to_owned(), Some(0), None)
}

fn terminal_prompt_label(cwd: Option<&str>) -> String {
    let Some(cwd) = cwd.filter(|cwd| !cwd.is_empty()) else {
        return "$".to_owned();
    };
    let trimmed = cwd.trim_end_matches(['/', '\\']);
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(cwd)
        .to_owned()
}

/// Recover a settled call's result metadata from the raw wire events. The
/// bounded row projection flattens result text but cannot carry the metadata
/// object; the oracle terminal card reads the recorded absolute `cwd` from it
/// (`recorded_absolute_path(result.meta, "cwd")`), so the detail surface
/// rejoins it here at the browser boundary.
fn wire_tool_result_meta(events: &[SessionWireEvent], call_id: &str) -> Option<Value> {
    events.iter().rev().find_map(|event| {
        if event.event_type != "tool/result" {
            return None;
        }
        let message = event.data.get("message").unwrap_or(&event.data);
        let id = message
            .get("source")
            .and_then(|source| source.get("callId"))
            .and_then(Value::as_str)
            .or_else(|| event.data.get("callId").and_then(Value::as_str))?;
        if id != call_id {
            return None;
        }
        message
            .get("meta")
            .cloned()
            .or_else(|| event.data.get("meta").cloned())
    })
}

/// Oracle `recorded_absolute_path`: only absolute recorded paths apply.
fn recorded_absolute_cwd(meta: Option<&Value>) -> Option<String> {
    let cwd = meta?.get("cwd")?.as_str()?;
    (cwd.starts_with('/') || cwd.chars().nth(1) == Some(':')).then(|| cwd.to_owned())
}

/// Oracle terminal-card extraction for ordinary foreground bash/pwsh calls.
fn browser_terminal_model(
    call: &BrowserToolRow,
    session_cwd: Option<String>,
    result_meta: Option<&Value>,
) -> Option<BrowserTerminalModel> {
    if call.name != "bash" && call.name != "pwsh" {
        return None;
    }
    let args = serde_json::from_str::<Value>(&call.arguments).ok()?;
    let command = args.get("command")?.as_str()?.to_owned();
    if command.trim().is_empty() {
        return None;
    }
    let description = args
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_owned);
    // Persistent shell providers omit description and follow the generic IN/OUT body.
    description.as_ref()?;
    let background = args.get("run_in_background").and_then(Value::as_bool) == Some(true);
    let workdir = recorded_absolute_cwd(result_meta).or_else(|| {
        args.get("workdir")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or(session_cwd)
    });
    let running = matches!(
        call.phase,
        BrowserToolPhase::Preparing | BrowserToolPhase::Running
    );
    if call.error.is_some() && !running {
        return None;
    }
    let raw_output = if call.result_text.is_empty() {
        String::new()
    } else {
        call.result_text.clone()
    };
    let (output, exit_code, signal) = if raw_output.is_empty() {
        (String::new(), None, None)
    } else {
        parse_terminal_exit_status(&raw_output)
    };
    Some(BrowserTerminalModel {
        command,
        description,
        workdir,
        output,
        exit_code,
        signal,
        running,
        background,
    })
}

/// Oracle BashRow expanded terminal card: command banner, state dot, exit pill,
/// output copy control, terminal-shaped output, and hover-revealed Inspect pill.
fn bash_tool_row_view(state: ShellState, call: BrowserToolRow, locale: &str) -> Option<AnyView> {
    let cwd = state
        .session_id
        .get_untracked()
        .and_then(|selected| {
            state
                .sessions
                .get_untracked()
                .into_iter()
                .find(|row| row.id == selected)
        })
        .and_then(|row| row.cwd);
    let result_meta =
        wire_tool_result_meta(&state.transcript_events.get_untracked(), &call.call_id);
    let model = browser_terminal_model(&call, cwd, result_meta.as_ref())?;
    let row_state = tool_row_state(&call);
    let title = copy_value(locale, variant_title_key("bash"));
    let mut summary = model
        .description
        .clone()
        .unwrap_or_else(|| derive_tool_summary("bash", &call.arguments));
    let failed = model.signal.is_some() || model.exit_code.is_some_and(|code| code != 0);
    let row_state = if row_state == "ok" && failed {
        "error"
    } else {
        row_state
    };
    if row_state == "error" && model.output.is_empty() {
        summary = call
            .error
            .clone()
            .map(|error| first_line(&error).to_owned())
            .unwrap_or(summary);
    } else if row_state == "stopped" {
        summary = copy_value(locale, "conversation:row.stopped");
    }
    let exit_label = if model.running || model.background {
        None
    } else if let Some(signal) = model.signal.clone() {
        Some(copy_value(locale, "conversation:terminal.signal").replace("{signal}", &signal))
    } else if failed {
        model.exit_code.map(|code| {
            copy_value(locale, "conversation:terminal.exitCode")
                .replace("{code}", &code.to_string())
        })
    } else {
        None
    };
    let summary_class = if row_state == "error" {
        "dsc-summary dsc-errorSummary"
    } else if row_state == "stopped" {
        "dsc-summary dsc-stoppedSummary"
    } else {
        "dsc-summary"
    };
    let expandable = true;
    let terminal = model.clone();
    let copy_label = copy_value(locale, "message:action.copy");
    let no_output = copy_value(locale, "conversation:terminal.noOutput");
    let running_label = copy_value(locale, "conversation:terminal.running");
    let done_label = copy_value(locale, "conversation:terminal.done");
    let failed_label = copy_value(locale, "conversation:terminal.failed");
    let inspect_label = copy_value(locale, "conversation:row.inspect");
    let inspect_call_id = call.call_id.clone();
    let build_body = move || {
        let terminal = terminal.clone();
        let inspect_call_id = inspect_call_id.clone();
        let copied = RwSignal::new(false);
        let output_copy = if terminal.output.is_empty() {
            terminal.command.clone()
        } else {
            terminal.output.clone()
        };
        let prompt = terminal_prompt_label(terminal.workdir.as_deref());
        let lines = terminal
            .output
            .trim_end_matches('\n')
            .split('\n')
            .filter(|line| !line.is_empty() || terminal.output.trim().is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let empty = terminal.output.trim().is_empty();
        let status_label = if terminal.running {
            running_label.clone()
        } else if failed {
            failed_label.clone()
        } else {
            done_label.clone()
        };
        let state_class = if terminal.running {
            "tb-stateDot tb-stateRunning"
        } else if failed {
            "tb-stateDot tb-stateError"
        } else {
            "tb-stateDot tb-stateDone"
        };
        view! {
            <div class="dsc-bodyWrap">
                <div class="tb-block" data-terminal="" data-running=terminal.running.then_some("")>
                    <div class="tb-header" data-terminal-banner="">
                        <div class="tb-prompt">
                            <span class="dsh-visuallyHidden">{status_label}</span>
                            {terminal.command.trim_end_matches('\n').split('\n').enumerate().map(|(index, line)| {
                                let prompt_label = if index == 0 { prompt.clone() } else { "$".to_owned() };
                                view! { <div class="tb-promptLine">
                                    {if index == 0 { view! { <span class=state_class aria-hidden="true"></span> }.into_any() } else { ().into_any() }}
                                    <span class="tb-cwd" data-terminal-prompt="">{prompt_label}</span>
                                    <code class="tb-command">{line.to_owned()}</code>
                                </div> }
                            }).collect_view()}
                        </div>
                        {exit_label.clone().map(|label| view! { <span class="tb-status">{label}</span> })}
                        <button type="button" class="tb-copyButton" aria-label=copy_label.clone() on:click=move |event| {
                            event.stop_propagation();
                            clipboard_write_text(output_copy.clone());
                            copied.set(true);
                        }>{move || if copied.get() { check_icon(13).into_any() } else { copy_icon(13).into_any() }}<span class="dsh-visuallyHidden">{copy_label.clone()}</span></button>
                    </div>
                    {(!terminal.background && (!terminal.running || !empty)).then(|| {
                        if empty {
                            view! { <div class="tb-empty">{no_output.clone()}</div> }.into_any()
                        } else {
                            view! { <div class="tb-output" data-terminal-output="">
                                {lines.iter().map(|line| view! { <div class="tb-line">{line.clone()}</div> }).collect_view()}
                            </div> }.into_any()
                        }
                    })}
                </div>
                <button type="button" class="tb-inspectButton" data-inspect-call=inspect_call_id.clone() on:click=move |event| {
                    event.stop_propagation();
                    apply_inspect_focus(state, inspect_call_id.clone());
                }>{inspect_icon(14)}<span>{inspect_label.clone()}</span></button>
            </div>
        }.into_any()
    };
    Some(process_disclosure_row(
        state,
        format!("tool:{}", call.key),
        move || api_variant_icon(14).into_any(),
        title,
        summary,
        summary_class,
        vec![
            ("data-tool", call.name.clone()),
            ("data-state", row_state.to_owned()),
            ("data-variant", "bash".to_owned()),
        ],
        expandable,
        build_body,
    ))
}

/// Producer label projected by the oracle chat context row: durable kind by
/// default, with recall references, instruction paths, and skill names using
/// their producer-specific fields.
fn context_producer_label(data: &Value) -> String {
    let source = data.get("source").or_else(|| {
        data.get("message")
            .and_then(|message| message.get("source"))
    });
    let Some(source) = source else {
        return String::new();
    };
    let kind = source
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let joined = |member: &str, field: &str| {
        source
            .get(member)
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| entry.get(field).and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .filter(|text| !text.is_empty())
    };
    match kind {
        "session-reference" => joined("references", "label").unwrap_or_else(|| kind.to_owned()),
        "agent-instructions" => joined("changes", "path").unwrap_or_else(|| kind.to_owned()),
        "skill-invocation" => source
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(kind)
            .to_owned(),
        _ => kind.to_owned(),
    }
}

fn context_message_content(data: &Value) -> Value {
    data.get("message")
        .and_then(|message| message.get("content"))
        .or_else(|| data.get("content"))
        .cloned()
        .unwrap_or(Value::Null)
}

fn context_message_source(data: &Value) -> Value {
    data.get("source")
        .or_else(|| {
            data.get("message")
                .and_then(|message| message.get("source"))
        })
        .cloned()
        .unwrap_or(Value::Null)
}

/// Oracle ContextBody contentRuns: adjacent text blocks concatenate with no
/// separator; unknown blocks interrupt the run and remain visible as JSON.
fn context_content_runs(content: &Value) -> Vec<Result<String, String>> {
    let mut runs: Vec<Result<String, String>> = Vec::new();
    for block in content.as_array().into_iter().flatten() {
        if block.get("type").and_then(Value::as_str) == Some("text") {
            let text = block
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if let Some(Ok(last)) = runs.last_mut() {
                last.push_str(text);
            } else {
                runs.push(Ok(text.to_owned()));
            }
        } else {
            runs.push(Err(serde_json::to_string_pretty(block).unwrap_or_default()));
        }
    }
    runs
}

fn context_named_text_list(source: &Value, member: &str) -> Option<Vec<(String, String)>> {
    let list = source.get(member)?.as_array()?;
    let mut rows = Vec::new();
    for item in list {
        let name = item.get("name")?.as_str()?;
        let text = item
            .get("text")
            .or_else(|| item.get("description"))?
            .as_str()?;
        if name.is_empty() {
            return None;
        }
        rows.push((name.to_owned(), text.to_owned()));
    }
    Some(rows)
}

fn context_field_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(value) => value.to_string(),
        _ => serde_json::to_string(value).unwrap_or_default(),
    }
}

/// Oracle SystemPromptRow / ContextInjectionRow: model-facing system and
/// injected context never render as transcript prose. Each is a 24px tertiary
/// disclosure; expanding reveals bounded preformatted model-facing text.
fn surface_context_row_view(
    state: ShellState,
    row: dsh_client_ui_core::chat::browser_transcript::BrowserSurfaceRow,
    locale: Locale,
) -> AnyView {
    let system = row.kind == "system";
    let title = chat_t(
        locale,
        if system {
            "message.systemPrompt"
        } else {
            "message.contextInjection"
        },
    );
    let summary = if system {
        String::new()
    } else {
        context_producer_label(&row.data)
    };
    let content = if system {
        json!([{ "type": "text", "text": row.text.clone() }])
    } else {
        context_message_content(&row.data)
    };
    let source = context_message_source(&row.data);
    let form = source
        .get("form")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let runs = context_content_runs(&content);
    let fields = if system {
        Vec::new()
    } else {
        source
            .as_object()
            .map(|object| {
                object
                    .iter()
                    .filter(|(key, _)| key.as_str() != "kind")
                    .map(|(key, value)| (key.clone(), context_field_value(value)))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let snapshot_sections =
        context_named_text_list(&source, "sections").filter(|sections| !sections.is_empty());
    let catalog_entries = context_named_text_list(&source, "entries");
    let catalog_update = source.get("update").and_then(Value::as_bool) == Some(true);
    let snapshot_notice = chat_t(locale, "message.context.snapshot.supersedes");
    let catalog_notice = chat_t(locale, "message.context.catalog.replaced");
    let body = move || {
        let runs = runs.clone();
        let fields = fields.clone();
        let form = form.clone();
        let rendered_form = match form.as_deref() {
            Some("snapshot") if snapshot_sections.is_some() => Some("snapshot"),
            Some("catalog") if catalog_entries.is_some() => Some("catalog"),
            _ => None,
        };
        let inner = if rendered_form == Some("snapshot") {
            let sections = snapshot_sections.clone().unwrap_or_default();
            view! {
                <>
                    <p class="ctx-catalogNotice" data-context-snapshot-supersedes>{snapshot_notice.clone()}</p>
                    <dl class="ctx-sections" data-context-sections>
                        {sections.into_iter().map(|(name, text)| view! {
                            <div class="ctx-section"><dt class="ctx-sectionName">{name}</dt><dd class="ctx-sectionText">{text}</dd></div>
                        }).collect_view()}
                    </dl>
                </>
            }.into_any()
        } else if rendered_form == Some("catalog") {
            let entries = catalog_entries.clone().unwrap_or_default();
            let shown = entries.iter().take(200).cloned().collect::<Vec<_>>();
            let remaining = entries.len().saturating_sub(shown.len());
            view! {
                <>
                    {catalog_update.then(|| view! { <p class="ctx-catalogNotice" data-context-catalog-update>{catalog_notice.clone()}</p> })}
                    <ul class="ctx-entries" data-context-entries>
                        {shown.into_iter().map(|(name, description)| view! {
                            <li class="ctx-entry"><code class="ctx-entryName">{name}</code><span class="ctx-entryDescription">{description}</span></li>
                        }).collect_view()}
                    </ul>
                    {(remaining > 0).then(|| view! {
                        <p class="ctx-catalogNotice" data-context-entries-truncated>{chat_t_with(locale, "message.context.catalog.more", &[("count", remaining.to_string())])}</p>
                    })}
                </>
            }.into_any()
        } else {
            view! {
                <>
                    {runs.into_iter().map(|run| match run {
                        Ok(text) => view! { <pre class="ctx-text" data-context-text>{text}</pre> }.into_any(),
                        Err(json) => view! { <pre class="ctx-jsonBlock" data-context-unknown-block>{json}</pre> }.into_any(),
                    }).collect_view()}
                    {(!fields.is_empty()).then(|| view! {
                        <dl class="ctx-fields" data-context-fields>
                            {fields.into_iter().map(|(key, value)| view! {
                                <div class="ctx-field"><dt class="ctx-fieldKey">{key}</dt><dd class="ctx-fieldValue">{value}</dd></div>
                            }).collect_view()}
                        </dl>
                    })}
                </>
            }.into_any()
        };
        view! {
            <div class="ctx-body"
                attr:data-system-prompt-body=system.then_some("")
                attr:data-context-injection-body=(!system).then_some("")
                attr:data-context-form=rendered_form.map(str::to_owned)
            >
                {inner}
            </div>
        }
        .into_any()
    };
    process_disclosure_row(
        state,
        format!("context-row:{}", row.key),
        move || {
            if system {
                browse_variant_icon(14).into_any()
            } else {
                context_injection_icon(14).into_any()
            }
        },
        title,
        summary,
        "dsc-summary ctx-source",
        vec![
            ("data-event-kind", row.kind.clone()),
            ("data-state", "ok".to_owned()),
        ],
        true,
        body,
    )
}

#[component]
fn WorkspaceFileDiff(
    session: String,
    seq: i64,
    index: usize,
    locale: Locale,
    preview: bool,
    #[prop(default = Signal::derive(|| false))] split: Signal<bool>,
    #[prop(default = Signal::derive(|| false))] wrap: Signal<bool>,
) -> impl IntoView {
    let diff = LocalResource::new(move || {
        let session = session.clone();
        async move {
            unary_call(
                "workspaceChanges/diff",
                json!({ "sessionId": session, "seq": seq, "index": index }),
            )
            .await
        }
    });
    let label = move |key| MessageCatalog::new(locale).text("deliverables", key);
    move || {
        let notice = |key| view! { <p class="tm-diffNotice">{label(key)}</p> }.into_any();
        let data = match diff.get() {
            None => return notice("diff.loading"),
            Some(Err(_)) => return notice("diff.error"),
            Some(Ok(data)) => data,
        };
        match data.get("kind").and_then(Value::as_str) {
            Some("binary") => return notice("diff.binary"),
            Some("oversized") => return notice("diff.oversized"),
            Some("text") => {}
            _ => return notice("diff.missing"),
        }
        let status = if data["before"] == false {
            Some("diff.created")
        } else if data["after"] == false {
            Some("diff.deleted")
        } else if data["coarse"] == true {
            Some("diff.coarse")
        } else {
            None
        };
        let hunks = data["hunks"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let changes = hunks
            .iter()
            .flat_map(|hunk| hunk["lines"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .fold((false, false), |(add, del), line| {
                (add || line.starts_with('+'), del || line.starts_with('-'))
            });
        let split = split.get() && changes.0 && changes.1;
        let wrap = wrap.get();
        let mut rows = Vec::new();
        let mut wrapped_rows = Vec::new();
        let mut sides = [Vec::new(), Vec::new()];
        let max_lines = if preview { 60 } else { 5_000 };
        let mut remaining = max_lines;
        let mut truncated = false;
        for hunk in hunks {
            let mut old = hunk["oldStart"].as_u64().unwrap_or_default();
            let mut new = hunk["newStart"].as_u64().unwrap_or_default();
            let mut deleted = Vec::new();
            let mut added = Vec::new();
            let header = format!(
                "@@ -{},{} +{},{} @@",
                hunk["oldStart"], hunk["oldLines"], hunk["newStart"], hunk["newLines"]
            );
            let heading = || view! { <div class="tm-diffHunk">{header.clone()}</div> }.into_any();
            if !preview {
                if split && !wrap {
                    sides[0].push(heading());
                    sides[1].push(heading());
                } else if split {
                    wrapped_rows.push(heading());
                } else {
                    rows.push(heading());
                }
            }
            let mut pair = |left, right| {
                if wrap {
                    wrapped_rows.push(view! { <div class="tm-diffSplitLine">{split_diff_cell(left)}{split_diff_cell(right)}</div> }.into_any());
                } else {
                    sides[0].push(split_diff_cell(left));
                    sides[1].push(split_diff_cell(right));
                }
            };
            let mut flush = |deleted: &mut Vec<_>, added: &mut Vec<_>, context| {
                let mut deleted = std::mem::take(deleted).into_iter();
                let mut added = std::mem::take(added).into_iter();
                while deleted.len() + added.len() > 0 {
                    pair(deleted.next(), added.next());
                }
                if let Some((left, right)) = context {
                    pair(Some(left), Some(right));
                }
            };
            for line in hunk["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if remaining == 0 {
                    truncated = true;
                    break;
                }
                remaining -= 1;
                let (left, right, kind) = match line.as_bytes().first() {
                    Some(b'+') => {
                        new += 1;
                        (None, Some(new - 1), "added")
                    }
                    Some(b'-') => {
                        old += 1;
                        (Some(old - 1), None, "deleted")
                    }
                    _ => {
                        old += 1;
                        new += 1;
                        (Some(old - 1), Some(new - 1), "context")
                    }
                };
                let contents = line.get(1..).unwrap_or(line);
                if split {
                    match kind {
                        "deleted" => deleted.push((left, contents.to_owned(), kind)),
                        "added" => added.push((right, contents.to_owned(), kind)),
                        _ => flush(
                            &mut deleted,
                            &mut added,
                            Some((
                                (left, contents.to_owned(), kind),
                                (right, contents.to_owned(), kind),
                            )),
                        ),
                    }
                } else {
                    let sign = match kind {
                        "added" => "+",
                        "deleted" => "-",
                        _ => "",
                    };
                    rows.push(view! {
                        <div class="tm-diffLine" data-diff-kind=kind>
                            <span>{left}</span><span>{right}</span><span>{sign}</span><code>{contents.to_owned()}</code>
                        </div>
                    }.into_any());
                }
            }
            if split {
                flush(&mut deleted, &mut added, None);
            }
            if truncated {
                break;
            }
        }
        view! {
            {(!preview || hunks.is_empty()).then(|| status.map(notice)).flatten()}
            {(hunks.is_empty() && status.is_none()).then(|| notice("diff.unchanged"))}
            <div class="tm-diffLines" data-review-view=if split { "split" } else { "unified" } data-review-wrap=wrap.then_some("")>
                {if split && !wrap {
                    let [left, right] = sides;
                    let offsets = StoredValue::new([(0, 0); 2]);
                    view! {
                        <div class="tm-diffColumns">
                            <div data-diff-side="left" on:scroll=move |event| sync_diff_scroll(event, 0, offsets)>{left}</div>
                            <div data-diff-side="right" on:scroll=move |event| sync_diff_scroll(event, 1, offsets)>{right}</div>
                        </div>
                    }.into_any()
                } else if split { wrapped_rows.into_any() } else { rows.into_any() }}
            </div>
            {truncated.then(|| view! { <p class="tm-diffNotice">{label("diff.truncated").replace("{count}", &max_lines.to_string())}</p> })}
        }.into_any()
    }
}

fn split_diff_cell(line: Option<(Option<u64>, String, &'static str)>) -> AnyView {
    let (number, text, kind) = line.unwrap_or_default();
    view! { <div class="tm-diffCell" data-diff-kind=kind><span>{number}</span><code>{text}</code></div> }.into_any()
}

fn sync_diff_scroll(event: web_sys::Event, side: usize, offsets: StoredValue<[(i32, i32); 2]>) {
    let Some(current) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    let peer = if side == 0 {
        current.next_element_sibling()
    } else {
        current.previous_element_sibling()
    };
    let Some(peer) = peer else { return };
    offsets.update_value(|offsets| {
        let x = current.scroll_left();
        let y = current.scroll_top();
        if x != offsets[side].0 {
            peer.set_scroll_left(x);
        }
        if y != offsets[side].1 {
            peer.set_scroll_top(y);
        }
        offsets[side] = (x, y);
        offsets[1 - side] = (peer.scroll_left(), peer.scroll_top());
    });
}

#[component]
fn WorkspaceChangesTarget(
    state: ShellState,
    locale: Locale,
    review: SidebarChangesReview,
    title: String,
    aria_label: String,
    #[prop(optional)] header: bool,
    preview_path: Option<String>,
    children: Children,
) -> impl IntoView {
    let generation = RwSignal::new(0_u64);
    let position = RwSignal::new(None::<(f64, f64, f64, f64, bool)>);
    let dismiss = move || {
        generation.update(|value| *value += 1);
        position.set(None);
    };
    let session = review.session.clone();
    let seq = review.seq;
    let index = review.index;
    let can_preview = preview_path.is_some();
    view! {
        <button
            type="button"
            class=if header { "tm-changesHeader" } else { "tm-changesRow" }
            data-diff-previewable=can_preview.then_some("")
            aria-label=aria_label
            on:mouseenter=move |event: web_sys::MouseEvent| {
                if !can_preview { return; }
                let Some(anchor) = event.current_target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) else { return };
                let token = generation.get_untracked().wrapping_add(1);
                generation.set(token);
                wasm_bindgen_futures::spawn_local(async move {
                    gloo_timers::future::TimeoutFuture::new(500).await;
                    if generation.try_get_untracked() != Some(token) { return; }
                    let Some(window) = web_sys::window() else { return };
                    let rect = anchor.get_bounding_client_rect();
                    let width = window.inner_width().ok().and_then(|value| value.as_f64()).unwrap_or(0.0);
                    let height = window.inner_height().ok().and_then(|value| value.as_f64()).unwrap_or(0.0);
                    let bounds = anchor.closest(".tm-changesCard").ok().flatten()
                        .map(|card| card.get_bounding_client_rect()).unwrap_or_else(|| anchor.get_bounding_client_rect());
                    let card_width = (bounds.width() - 48.0).min(width - 16.0).max(0.0);
                    let left = (bounds.left() + 24.0).min(width - card_width - 8.0).max(8.0);
                    let below_top = (rect.bottom() + 8.0).max(8.0);
                    let above = (rect.top() - 16.0).max(0.0);
                    let below = (height - below_top - 8.0).max(0.0);
                    let on_top = above >= below.min(420.0);
                    let max_height = (if on_top { above } else { below }).min(420.0);
                    let offset = if on_top { height - rect.top() + 8.0 } else { below_top };
                    position.set(Some((left, offset, card_width, max_height, on_top)));
                });
            }
            on:mouseleave=move |_| dismiss()
            on:keydown=move |event: web_sys::KeyboardEvent| { if event.key() == "Escape" { dismiss(); } }
            on:click=move |_| { dismiss(); open_changes_review(state, title.clone(), review.clone()); }
        >{children()}</button>
        {move || position.get().map(|(left, offset, width, max_height, on_top)| {
            let path = preview_path.clone();
            let session = session.clone();
            view! { <Portal>
                <div class="tm-changesPreview" data-changes-diff-preview="" style:left=format!("{left}px")
                    style:top=(!on_top).then(|| format!("{offset}px")) style:bottom=on_top.then(|| format!("{offset}px"))
                    style:width=format!("{width}px") style:max-height=format!("{max_height}px")>
                    <div class="tm-diffPath">{path.clone()}</div>
                    <WorkspaceFileDiff session=session.clone() seq=seq index=index locale=locale preview=true/>
                </div>
            </Portal> }
        })}
    }
}

#[component]
fn WorkspaceChangesCard(
    state: ShellState,
    turn: u64,
    sequence: i64,
    locale: Locale,
) -> impl IntoView {
    let coordinate = Memo::new(move |_| {
        let session = state.session_id.get()?;
        let last_assistant = state.browser_transcript.with(|projection| {
            projection.rows.iter().rev().find_map(|row| match row {
                BrowserChatRow::Assistant(row) if row.turn == turn && !row.streaming => {
                    Some(row.seq as i64)
                }
                _ => None,
            })
        });
        if last_assistant != Some(sequence) {
            return None;
        }
        state.transcript_events.with(|events| {
            events
                .iter()
                .rev()
                .find(|event| {
                    event.event_type == "workspace/changes"
                        && event.data.get("turn").and_then(Value::as_u64) == Some(turn)
                })
                .map(|event| (session, event.seq))
        })
    });
    let summary = LocalResource::new(move || {
        let coordinate = coordinate.get();
        async move {
            let (session, seq) = coordinate?;
            unary_call(
                "workspaceChanges/summary",
                json!({ "sessionId": session, "seq": seq }),
            )
            .await
            .ok()
        }
    });
    move || {
        let (session, seq) = coordinate.get()?;
        let summary = summary.get()?.filter(|summary| {
            summary
                .get("total")
                .and_then(Value::as_u64)
                .is_some_and(|count| count > 0)
        })?;
        let catalog = MessageCatalog::new(locale);
        let count = summary
            .get("total")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let single = (count == 1)
            .then(|| {
                summary
                    .pointer("/files/0/display")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .flatten();
        let title = if count == 1 {
            let path = summary.pointer("/files/0/path").and_then(Value::as_str)?;
            let basename = path.rsplit(['/', '\\']).next().unwrap_or(path);
            catalog
                .text("deliverables", "changes.singleTitle")
                .replace("{name}", basename)
        } else {
            catalog
                .text("deliverables", "changes.title")
                .replace("{count}", &count.to_string())
        };
        let added = summary
            .get("added")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let deleted = summary
            .get("deleted")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let added = catalog
            .text("deliverables", "changes.added")
            .replace("{count}", &added.to_string());
        let deleted = catalog
            .text("deliverables", "changes.deleted")
            .replace("{count}", &deleted.to_string());
        let review_title = catalog
            .text("deliverables", "review.title")
            .replace("{turn}", &turn.to_string());
        let aria_label = single.as_ref().map_or_else(
            || catalog.text("deliverables", "changes.openReview"),
            |display| {
                catalog
                    .text("deliverables", "changes.viewDiff")
                    .replace("{name}", display)
            },
        );
        let preview_hint = catalog.text("deliverables", "presented.preview");
        let review = SidebarChangesReview {
            session,
            seq,
            summary: std::sync::Arc::new(summary),
            index: 0,
            split: true,
            wrap: false,
        };
        let header_review = review.clone();
        let rows = if single.is_none() {
            review.summary["files"].as_array().into_iter().flatten().enumerate().filter_map(|(index, file)| {
                let display = file["display"].as_str()?.to_owned();
                let aria_label = catalog.text("deliverables", "changes.viewDiff").replace("{name}", &display);
                let review = SidebarChangesReview { index, ..review.clone() };
                let plus = catalog.text("deliverables", "changes.added").replace("{count}", &file["added"].to_string());
                let minus = catalog.text("deliverables", "changes.deleted").replace("{count}", &file["deleted"].to_string());
                Some(view! {
                    <WorkspaceChangesTarget state=state locale=locale review=review title=review_title.clone() aria_label=aria_label preview_path=Some(display.clone())>
                        <span class="tm-changesTitle">{display}</span><span class="tm-changesCounts"><span>{plus}</span><span>{minus}</span></span>
                    </WorkspaceChangesTarget>
                })
            }).collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        Some(view! {
            <div class="tm-changesCard" data-workspace-changes="">
                <WorkspaceChangesTarget state=state locale=locale review=header_review title=review_title aria_label=aria_label header=true preview_path=single>
                    <span class="tm-changesIcon" aria-hidden="true">{file_icon(18)}</span>
                    <span class="tm-changesText">
                        <span class="tm-changesTitle">{title}</span>
                        <span class="tm-changesCounts"><span>{added}</span><span>{deleted}</span></span>
                        <span class="tm-changesPreviewHint">{preview_hint}</span>
                    </span>
                </WorkspaceChangesTarget>
                {rows}
            </div>
        })
    }
}

#[derive(Clone)]
struct BrowserTurnTailData {
    text: String,
    time_ms: i64,
    sequence: i64,
    usage: Option<BrowserTurnUsage>,
    ends_with_response: bool,
}

fn browser_turn_tail_data(state: ShellState, turn: u64) -> Option<BrowserTurnTailData> {
    let durable = state.browser_transcript.get().rows;
    let live = live_browser_rows(&state.transcript_rows.get());
    let mut final_row: Option<BrowserAssistantRow> = None;
    let mut usage = BrowserTurnUsage::default();
    let mut has_usage = false;
    for row in durable.iter().chain(live.iter()) {
        let BrowserChatRow::Assistant(row) = row else {
            continue;
        };
        if row.turn != turn {
            continue;
        }
        if !row.streaming {
            final_row = Some(row.clone());
        }
        if let Some(step_usage) = &row.usage {
            merge_browser_usage(&mut usage, step_usage);
            has_usage = true;
        }
    }
    let row = final_row?;
    Some(BrowserTurnTailData {
        ends_with_response: !row.text.trim().is_empty(),
        text: row.text,
        time_ms: row.time_ms,
        sequence: row.seq as i64,
        usage: has_usage.then_some(usage),
    })
}

#[component]
fn BrowserTurnPlanCards(
    state: ShellState,
    turn_plans: Vec<(String, String, String)>,
) -> impl IntoView {
    let locale_code = state.locale.get();
    view! {
        <div class="plc-cards" data-plan-artifacts>
            {turn_plans.into_iter().map(|(call_id, title, markdown)| {
                let aria = copy_value(&locale_code, "plan:preview.openNamed").replace("{title}", &title);
                let open = {
                    let call_id = call_id.clone();
                    let title = title.clone();
                    let markdown = markdown.clone();
                    move |_| open_plan_preview(state, format!("call:{call_id}"), title.clone(), markdown.clone())
                };
                view! {
                    <button type="button" class="plc-card" data-plan-card=call_id aria-label=aria on:click=open>
                        <span class="plc-cardIcon">{markdown_file_icon(20)}</span>
                        <span class="plc-cardDetails">
                            <span class="plc-cardTitle">{title}</span>
                            <span class="plc-cardDescription">{copy_value(&locale_code, "plan:preview.document")}</span>
                        </span>
                        <span class="plc-cardOpen">{copy_value(&locale_code, "plan:preview.action")}</span>
                    </button>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
fn BrowserTurnTail(
    state: ShellState,
    turn: BrowserTurnRow,
    locale: Locale,
    detailed_usage: bool,
    #[prop(default = Vec::new())] turn_plans: Vec<(String, String, String)>,
) -> impl IntoView {
    let turn_key = turn.turn;
    let end_seq = turn.seq as i64;
    let branch_available = turn.end_kind != BrowserTurnEndKind::Error;
    browser_turn_tail_data(state, turn_key).map(move |tail| {
        let reveal = if tail.ends_with_response { "always" } else { "hover" };
        let usage = detailed_usage.then_some(tail.usage.clone()).flatten();
        view! {
            <div class="tt-root" data-chat-flow-kind="turn-tail" data-turn-tail=turn_key.to_string() data-actions-reveal=reveal>
                {(!turn_plans.is_empty()).then(|| view! { <BrowserTurnPlanCards state=state turn_plans=turn_plans.clone()/> })}
                <div class="tt-tailActions">
                    <BrowserMessageActions state=state text=tail.text time_ms=tail.time_ms assistant=true locale=locale sequence=Some(tail.sequence) branch=Some((end_seq, branch_available)) usage=usage/>
                </div>
            </div>
        }
    })
}

#[component]
fn BrowserChatRowView(
    state: ShellState,
    row: BrowserChatRow,
    locale: Locale,
    detailed_usage: bool,
    #[prop(default = Vec::new())] turn_plans: Vec<(String, String, String)>,
) -> impl IntoView {
    match row {
        BrowserChatRow::User(row) => {
            let actions_text = row.text.clone();
            let time_ms = row.time_ms;
            view! {
                <div class="tm-userRow" data-key=row.key data-chat-flow-kind="user"><div class="tm-userStack"><div class="tm-bubble" data-message-bubble="">{row.text}</div></div><BrowserMessageActions state=state text=actions_text time_ms=time_ms assistant=false locale=locale/></div>
            }.into_any()
        },
        BrowserChatRow::Assistant(row) => {
            let reasoning = row.reasoning.clone();
            let interrupted = row.interrupted;
            let sequence = (!row.streaming).then_some(row.seq as i64);
            let turn = row.turn;
            view! {
                <div class="tm-assistantRow" data-key=row.key data-turn=row.turn.to_string() data-step=row.step.to_string()>
                    {(!reasoning.is_empty()).then(|| {
                        // Oracle ReasoningRow: collapsed-by-default Think disclosure; the
                        // summary is the first line with `**` markers stripped, the
                        // expanded body renders the complete reasoning as Markdown.
                        let text = reasoning.clone();
                        let summary = text
                            .lines()
                            .next()
                            .filter(|line| !line.trim().is_empty())
                            .unwrap_or("")
                            .replace("**", "");
                        let key = format!("think:{}", row.key);
                        let title = chat_t(locale, "message.think");
                        let build_body = move || view! {
                            <div class="dsc-bodyWrap"><div class="thk-body"><Markdown source=text.clone()/></div></div>
                        }.into_any();
                        let disclosure = process_disclosure_row(
                            state,
                            key,
                            || think_icon(14).into_any(),
                            title,
                            summary,
                            "dsc-summary thk-summary",
                            vec![("data-variant", "think".to_owned()), ("data-state", "ok".to_owned())],
                            true,
                            build_body,
                        );
                        let think_turn = row.turn;
                        view! {
                            <div hidden=move || state.collapsed_turns.get().contains(&think_turn)>{disclosure}</div>
                        }
                    })}
                    <div class="tm-assistantText"><Markdown source=row.text.clone()/></div>
                    {interrupted.then(|| view! { <span class="tm-stopped">{chat_t(locale, "message.stopped")}</span> })}
                    {sequence.map(|sequence| view! { <WorkspaceChangesCard state=state turn=turn sequence=sequence locale=locale/> })}
                </div>
            }.into_any()
        }
        BrowserChatRow::Tool(row) => {
            let question_call = (row.name == "ask_user_question").then(|| row.call_id.clone());
            let tool_row = generic_tool_row_view(state, row.clone(), &locale.code());
            let tool_turn_key = row.turn;
            view! {
                <div
                    class="tp-row"
                    data-key=row.key.clone()
                    hidden=move || state.collapsed_turns.get().contains(&tool_turn_key)
                >
                    {tool_row}
                    {question_call.and_then(|call_id| {
                        let hidden = question_call_hidden(state, &call_id);
                        hidden.then(|| {
                            let reopen = call_id.clone();
                            view! {
                                <button type="button" class="tm-questionReopen" on:click=move |_| reveal_question_call(state, &reopen)>
                                    {copy_value(&locale.code(), "conversation:ask.reopen")}
                                </button>
                            }
                        })
                    })}
                </div>
            }.into_any()
        },
        BrowserChatRow::Turn(row) => {
            let (label, parts) = browser_turn_status_content(&row, locale);
            let plain = format!("{}{}", label, parts.iter().map(|part| part.text.as_str()).collect::<String>());
            // Oracle TurnProcessNodeView: full-width tertiary disclosure header with a
            // horizontal rule beneath and a collapse chevron; clicking or pressing
            // Enter/Space toggles every process row owned by the turn. Completed turns
            // are collapsed by default (seeded in the render loop), while live, stopped,
            // and failed turns are always open and expose no collapse chevron.
            let turn_key = row.turn;
            let always_open = matches!(
                row.end_kind,
                BrowserTurnEndKind::Error
                    | BrowserTurnEndKind::Aborted
                    | BrowserTurnEndKind::Interrupted
            );
            let has_content = row.message_count > 0 || row.tool_call_count > 0 || row.subagent_count > 0;
            let can_collapse = !always_open && has_content;
            view! {
                <div class="tproc-row" data-key=row.key data-chat-flow-kind="turn-process" data-turn=row.turn.to_string()
                    data-open=move || !can_collapse || !state.collapsed_turns.get().contains(&turn_key)>
                    <button
                        type="button"
                        class="tproc-button"
                        data-turn-process
                        data-turn-process-messages=row.message_count.to_string()
                        data-turn-process-tool-calls=row.tool_call_count.to_string()
                        data-turn-process-subagents=row.subagent_count.to_string()
                        disabled=!can_collapse
                        aria-expanded=move || (!state.collapsed_turns.get().contains(&turn_key)).to_string()
                        aria-label=plain.clone()
                        on:click=move |_| {
                            if !can_collapse {
                                return;
                            }
                            let collapsed_now = state.collapsed_turns.get().contains(&turn_key);
                            if collapsed_now {
                                state.collapsed_turns.update(|collapsed| {
                                    if let Some(index) = collapsed.iter().position(|key| *key == turn_key) {
                                        collapsed.remove(index);
                                    }
                                });
                                state.expanded_turns.update(|expanded| {
                                    if !expanded.contains(&turn_key) && expanded.len() < 256 {
                                        expanded.push(turn_key);
                                    }
                                });
                            } else {
                                state.expanded_turns.update(|expanded| {
                                    if let Some(index) = expanded.iter().position(|key| *key == turn_key) {
                                        expanded.remove(index);
                                    }
                                });
                                state.collapsed_turns.update(|collapsed| {
                                    if !collapsed.contains(&turn_key) && collapsed.len() < 256 {
                                        collapsed.push(turn_key);
                                    }
                                });
                            }
                        }
                    >
                        <span class="tproc-label">{label}</span>
                        {parts.into_iter().map(|part| if part.numeric {
                            view! { <span class="tproc-number">{part.text}</span> }.into_any()
                        } else {
                            view! { <span>{part.text}</span> }.into_any()
                        }).collect_view()}
                        {can_collapse.then(|| view! { <span class="tproc-chevron">{chevron_down_icon(14)}</span> })}
                    </button>

                </div>
            }.into_any()
        }
        BrowserChatRow::Surface(row) => match row.kind.as_str() {
            "system" | "context" => surface_context_row_view(state, row, locale),
            "turn-max-tokens" => view! {
                <div class="tm-turnErrorRow" data-key=row.key data-event-kind=row.kind role="status">
                    <span class="tm-stateDot tm-stateWarning" aria-hidden="true"></span>
                    <div class="tm-turnErrorCopy">
                        <span class="tm-maxTokensTitle">{chat_t(locale, "message.maxTokens")}</span>
                        <span class="tm-turnErrorMessage">{chat_t(locale, "message.maxTokens.hint")}</span>
                    </div>
                </div>
            }.into_any(),
            "question-reply" => {
                let pairs = question_reply_pairs(&row.text);
                if pairs.questions.is_empty() {
                    view! {
                        <div class="tm-userRow tm-questionReplyRow" data-key=row.key data-question-reply="" data-reply-outcome="answered" role="group" aria-label=question_copy(locale, "reply.label")>
                            <div class="tm-userStack"><div class="tm-bubble tm-questionReplyBubble"><p class="tm-questionReplyText">{row.text}</p></div></div>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <div class="tm-userRow tm-questionReplyRow" data-key=row.key data-question-reply=row.data.pointer("/source/callId").and_then(Value::as_str).unwrap_or_default().to_owned() data-reply-outcome="answered" role="group" aria-label=question_copy(locale, "reply.label")>
                            <div class="tm-userStack"><div class="tm-bubble tm-questionReplyBubble"><dl class="tm-questionReplyDetails">
                                {pairs.questions.iter().cloned().map(|question| {
                                    let values = question_reply_values(&pairs, &question.id);
                                    let answer = if values.is_empty() { question_copy(locale, "reply.skipped") } else { values.join(", ") };
                                    view! {
                                        <div>
                                            <dt class="tm-questionReplyQuestion">
                                                {question.header.filter(|header| header != &question.question).map(|header| view! { <span class="tm-questionReplyHeader">{header}</span> })}
                                                <span>{question.question}</span>
                                            </dt>
                                            <dd class="tm-questionReplyAnswer">{answer}</dd>
                                        </div>
                                    }
                                }).collect_view()}
                            </dl></div></div>
                        </div>
                    }.into_any()
                }
            }
            "turn-error" => {
                let code = row.data.get("code").and_then(Value::as_str).map(str::to_owned);
                let title = match code.as_deref() {
                    Some("ACCOUNT_SIGNED_OUT" | "INTERRUPTED") => "message.taskStopped",
                    _ => "message.turnError",
                };
                let message = match code.as_deref() {
                    Some("AUTH") => chat_t(locale, "message.failure.auth"),
                    Some("ACCOUNT_SIGNED_OUT") => chat_t(locale, "message.failure.accountSignedOut"),
                    Some("INTERRUPTED") => chat_t(locale, "message.failure.interrupted"),
                    Some("ACCOUNT_SIGN_IN_REQUIRED") => chat_t(locale, "message.failure.accountSignInRequired"),
                    Some("QUOTA" | "ACCOUNT_QUOTA") => chat_t(locale, "message.failure.quota"),
                    _ => row.text,
                };
                view! {
                <div class="tm-turnErrorRow" data-key=row.key data-event-kind=row.kind role="status">
                    <span class="tm-stateDot tm-stateError" aria-hidden="true"></span>
                    <div class="tm-turnErrorCopy">
                        <span class="tm-turnErrorTitle">{chat_t(locale, title)}</span>
                        <span class="tm-turnErrorMessage">{message}</span>
                    </div>
                    {code.filter(|code| code != "INTERRUPTED").map(|code| view! { <code class="tm-turnErrorCode">{code}</code> })}
                </div>
                }.into_any()
            },
            _ => view! {
                <div class="tm-surfaceRow" data-key=row.key data-event-kind=row.kind>{row.text}</div>
            }.into_any(),
        },
    }
}

#[component]
fn RunningTurnStatus(
    start_time_ms: Option<i64>,
    holding: bool,
    divider: bool,
    locale: Locale,
    clock_ms: RwSignal<i64>,
) -> impl IntoView {
    let label = move || browser_running_status_label(start_time_ms, clock_ms.get(), locale);
    let hidden_label = chat_t(locale, "chat.deepDiving");
    view! {
        <div class="tm-running" data-chat-running data-holding=holding.then_some("") data-divider=divider.then_some("") aria-hidden=holding.then_some("true")>
            {(!holding).then(|| view! { <span class="dsh-visuallyHidden" role="status" aria-live="polite" aria-atomic="true">{hidden_label.clone()}</span> })}
            <span class="tm-runningDivider" aria-hidden="true"></span>
            <span class="tm-runningContent">
                <span class="tm-runningIcon" aria-hidden="true"><span class="tm-runningWhaleAnimated"></span><svg class="tm-runningWhaleStill" width="100%" height="100%" viewBox="0 0 16 16" fill="none"><path d="M8.844 13.742C8.967 12.328 8.45 10.4 8.45 9.65C8.45 8.94 8.88 8.43 9.6 8.43C11.285 8.43 12.106 8.281 12.685 8.104C13.71 7.791 14.585 6.768 15.055 5.945C15.137 5.803 14.99 5.641 14.829 5.671C13.829 5.86 12.828 5.376 11.827 4.978C10.659 4.514 9.491 4.707 8.935 4.876C8.805 4.915 8.658 4.819 8.636 4.686C8.468 3.643 7.405 2.615 5.498 2.238C4.54 2.048 3.748 1.574 3.347 1.202C3.252 1.113 3.088 1.125 3.03 1.242C2.628 2.059 2.168 3.82 5.248 6.115C5.82 6.494 6.31 6.785 6.574 7.637C6.72 8.104 6.157 9.168 6.061 9.368C5.157 11.27 5.089 12.19 4.926 13.742" stroke="currentColor" stroke-width="1"></path></svg></span>
                <span class="tm-shimmerRoot tm-runningText" data-shimmer=(!holding).then_some("")>
                    <span class="tm-shimmerContent"><span class="tm-shimmerText">{move || label()}</span></span>
                    {(!holding).then(|| view! { <span class="tm-shimmerDecoration" aria-hidden="true" inert=""><span class="tm-shimmerSweep"><span class="tm-shimmerContent tm-shimmerHighlight"><span class="tm-shimmerText" data-shimmer-text=move || label()></span></span></span></span> })}
                </span>
            </span>
        </div>
    }
}

fn live_browser_rows(rows: &[TranscriptRow]) -> Vec<BrowserChatRow> {
    rows.iter()
        .filter(|row| row.streaming)
        .enumerate()
        .filter_map(|(index, row)| {
            let seq = row
                .seq
                .map(|seq| seq as f64 + (index as f64 + 1.0) / 1024.0)
                .unwrap_or((index + 1) as f64 / 1024.0);
            match row.kind {
                TranscriptRowKind::Assistant | TranscriptRowKind::Reasoning => {
                    let text = row.content.raw_text().unwrap_or_default().to_owned();
                    let (text, reasoning) = if row.kind == TranscriptRowKind::Reasoning {
                        (String::new(), text)
                    } else {
                        (text, String::new())
                    };
                    Some(BrowserChatRow::Assistant(BrowserAssistantRow {
                        key: row.key.clone(),
                        seq,
                        time_ms: 0,
                        turn: 0,
                        step: 0,
                        text,
                        reasoning,
                        streaming: true,
                        interrupted: false,
                        usage: None,
                    }))
                }
                TranscriptRowKind::Process => {
                    let name = match &row.content {
                        TranscriptRowContent::ToolCalling { name }
                        | TranscriptRowContent::ToolRunning { name }
                        | TranscriptRowContent::CommandRunning { name } => name.clone(),
                        _ => "tool".to_owned(),
                    };
                    Some(BrowserChatRow::Tool(BrowserToolRow {
                        key: row.key.clone(),
                        seq,
                        time_ms: 0,
                        call_id: row.key.clone(),
                        parent_call_id: None,
                        turn: 0,
                        step: 0,
                        name,
                        phase: BrowserToolPhase::Preparing,
                        arguments: String::new(),
                        result_text: String::new(),
                        error: None,
                        sub_calls: Vec::new(),
                    }))
                }
                _ => None,
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GeneralSettingKind {
    TranscriptView,
    CollapseTiming,
    FoldedReplies,
    PerformanceUsage,
    EnterBehavior,
    Language,
}

fn general_setting_spec(
    kind: GeneralSettingKind,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match kind {
        GeneralSettingKind::TranscriptView => (
            "ui-chat",
            "transcriptView",
            "chat",
            "settings.transcript.title",
            "settings.transcript.description",
        ),
        GeneralSettingKind::CollapseTiming => (
            "ui-chat",
            "collapseTiming",
            "chat",
            "settings.collapse.title",
            "settings.collapse.description",
        ),
        GeneralSettingKind::FoldedReplies => (
            "ui-chat",
            "foldedReplies",
            "chat",
            "settings.foldedReplies.title",
            "settings.foldedReplies.description",
        ),
        GeneralSettingKind::PerformanceUsage => (
            "ui-chat",
            "performanceUsage",
            "chat",
            "settings.performance.title",
            "settings.performance.description",
        ),
        GeneralSettingKind::EnterBehavior => (
            "ui-conversation",
            "busyEnter",
            "conversation",
            "settings.enter.title",
            "settings.enter.description",
        ),
        GeneralSettingKind::Language => (
            "locale",
            "preference",
            "settings.locale",
            "language.title",
            "language.title",
        ),
    }
}

fn general_setting_options(kind: GeneralSettingKind) -> Vec<(&'static str, &'static str)> {
    match kind {
        GeneralSettingKind::TranscriptView => vec![
            ("compact", "settings.transcript.compact"),
            ("standard", "settings.transcript.standard"),
            ("detailed", "settings.transcript.detailed"),
            ("verbose", "settings.transcript.verbose"),
        ],
        GeneralSettingKind::CollapseTiming => vec![
            ("completion", "settings.collapse.completion"),
            ("next-input", "settings.collapse.nextInput"),
        ],
        GeneralSettingKind::FoldedReplies => vec![
            ("all", "settings.foldedReplies.all"),
            ("final", "settings.foldedReplies.final"),
        ],
        GeneralSettingKind::PerformanceUsage => vec![
            ("compact", "settings.performance.compact"),
            ("detailed", "settings.performance.detailed"),
        ],
        GeneralSettingKind::EnterBehavior => vec![
            ("queue", "settings.enter.queue"),
            ("steer", "settings.enter.steer"),
        ],
        GeneralSettingKind::Language => vec![
            ("zh", "language.zh"),
            ("en", "language.en"),
            ("ja", "language.ja"),
            ("es", "language.es"),
            ("fr", "language.fr"),
            ("de", "language.de"),
            ("ru", "language.ru"),
            ("pt", "language.pt"),
        ],
    }
}

fn general_setting_value(state: ShellState, kind: GeneralSettingKind) -> String {
    match kind {
        GeneralSettingKind::TranscriptView => state.transcript_mode.get().as_str().to_owned(),
        GeneralSettingKind::CollapseTiming => state
            .chat_settings
            .get()
            .collapse_timing
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        GeneralSettingKind::FoldedReplies => state
            .chat_settings
            .get()
            .folded_replies
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        GeneralSettingKind::PerformanceUsage => state.performance_usage.get(),
        GeneralSettingKind::EnterBehavior => submit_mode_as_str(state.busy_enter.get()).to_owned(),
        GeneralSettingKind::Language => state.locale.get(),
    }
}

fn general_option_label(kind: GeneralSettingKind, option: &str, locale: &str) -> String {
    if kind == GeneralSettingKind::Language {
        return Locale::from_tag(option)
            .map(|locale| locale.endonym().to_owned())
            .unwrap_or_else(|| option.to_owned());
    }
    let (_, _, namespace, _, _) = general_setting_spec(kind);
    let key = general_setting_options(kind)
        .into_iter()
        .find(|(id, _)| *id == option)
        .map(|(_, key)| key)
        .unwrap_or(option);
    settings_copy(locale, namespace, key)
}

fn general_setting_menu_id(kind: GeneralSettingKind) -> &'static str {
    match kind {
        GeneralSettingKind::TranscriptView => "settings-transcript-view",
        GeneralSettingKind::CollapseTiming => "settings-collapse-timing",
        GeneralSettingKind::FoldedReplies => "settings-folded-replies",
        GeneralSettingKind::PerformanceUsage => "settings-performance-usage",
        GeneralSettingKind::EnterBehavior => "settings-enter-behavior",
        GeneralSettingKind::Language => "settings-language",
    }
}

async fn mutate_general_setting(
    state: ShellState,
    kind: GeneralSettingKind,
    value: Value,
) -> Result<(), String> {
    let (ns, field, _, _, _) = general_setting_spec(kind);
    let controller = state.settings_controller.get_value();
    let key = format!("{ns}.{field}");
    mark_settings_write_pending(state, &key);
    let result = controller
        .mutate_settings_path(key, ns, vec![field.to_owned()], value)
        .await;
    publish_settings_snapshot(state);
    // A conflict/refusal performs recovery describe inside the controller; adopt
    // that authoritative document too, not only successful write readbacks.
    apply_host_settings_snapshot(state);
    result.map(|_| ()).map_err(|error| error.message)
}

fn spawn_general_setting(state: ShellState, kind: GeneralSettingKind, value: Value) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(error) = mutate_general_setting(state, kind, value).await {
            state
                .notice
                .set(Some(format!("Settings write failed: {error}")));
        }
    });
}

#[component]
fn GeneralSelectSettingRow(state: ShellState, kind: GeneralSettingKind) -> impl IntoView {
    let (ns, field, namespace, title_key, description_key) = general_setting_spec(kind);
    let pending_key = format!("{ns}.{field}");
    let menu = general_setting_menu_id(kind);
    view! {
        <div class="st-prefRow" data-settings-field=format!("{ns}.{field}")>
            <div class="st-prefText">
                <div class="st-prefTitle">{move || settings_copy(&state.locale.get(), namespace, title_key)}</div>
                {if description_key != title_key {
                    Some(view! { <div class="st-prefDescription">{move || settings_copy(&state.locale.get(), namespace, description_key)}</div> })
                } else { None }}
            </div>
            <span class="st-menuAnchor" data-menu-root data-menu-anchor-for=menu>
                <button type="button" class="st-selector" aria-label=move || settings_copy(&state.locale.get(), namespace, title_key) aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some(menu)).to_string() disabled=move || {
                    settings_field_disabled(state, &pending_key)
                } on:click=move |_| open_menu(state, menu)>
                    {move || {
                        let value = general_setting_value(state, kind);
                        general_option_label(kind, &value, &state.locale.get())
                    }}
                    {selector_chevron_icon(14)}
                </button>
                <Show when=move || state.active_menu.get() == Some(menu)>
                    <Portal>
                    <div class="st-menu" data-menu=menu role="menu" on:keydown=menu_keydown>
                        {move || general_setting_options(kind).into_iter().map(|(id, _key)| {
                            let selected = move || general_setting_value(state, kind) == id;
                            view! {
                                <div class="st-menuItemWrap"><button type="button" role="menuitem" class=move || if selected() { "st-menuItem st-menuSelected" } else { "st-menuItem" } data-selected=move || selected().then_some("true") on:click=move |_| {
                                    state.active_menu.set(None);
                                    spawn_general_setting(state, kind, json!(id));
                                }>
                                    <span class="st-menuItemLabel">{move || general_option_label(kind, id, &state.locale.get())}</span>
                                    {move || selected().then(|| view! { <span class="st-menuCheck">{check_icon(14)}</span> })}
                                </button></div>
                            }
                        }).collect_view()}
                    </div>
                    </Portal>
                </Show>
            </span>
        </div>
    }
}

#[component]
fn AppearanceCubesRow(state: ShellState) -> impl IntoView {
    view! {
        <div class="st-appearanceGroup" data-settings-field="ui-theme.preference">
            <div class="st-appearanceTitle">{move || settings_copy(&state.locale.get(), "settings.theme", "appearance.title")}</div>
            <div class="st-appearanceCubeRow">
                {["light", "dark", "system"].into_iter().map(|preference| {
                    let select = move |_| {
                        let controller = state.settings_controller.get_value();
                        mark_settings_write_pending(state, "ui-theme.preference");
                        wasm_bindgen_futures::spawn_local(async move {
                            let result = controller
                                .mutate_settings_path(
                                    "ui-theme.preference",
                                    "ui-theme",
                                    vec!["preference".to_owned()],
                                    json!(preference),
                                )
                                .await;
                            publish_settings_snapshot(state);
                            apply_host_settings_snapshot(state);
                            if let Err(error) = result {
                                state.notice.set(Some(error.message));
                            }
                        });
                    };
                    view! {
                        <button type="button" class=move || if state.theme_settings.get().preference.as_str() == preference { "st-themeCube st-selected" } else { "st-themeCube" } aria-pressed=move || (state.theme_settings.get().preference.as_str() == preference).to_string() disabled=move || settings_field_disabled(state, "ui-theme.preference") on:click=select>
                            <span class="st-themeCubeIcon" aria-hidden="true">{match preference { "light" => light_theme_icon(16).into_any(), "dark" => dark_theme_icon(16).into_any(), _ => system_theme_icon(16).into_any() }}</span>
                            {move || settings_copy(&state.locale.get(), "settings.theme", match preference { "light" => "appearance.light", "dark" => "appearance.dark", _ => "appearance.system" })}
                        </button>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}

#[component]
fn FontSizeSettingRow(
    state: ShellState,
    role: FontRole,
    expanded: Option<(RwSignal<bool>, &'static str)>,
) -> impl IntoView {
    let spec = role.spec();
    let field = spec.field;
    let title_key = format!("fontSize.{}.title", role.as_str());
    let description_key = format!("fontSize.{}.description", role.as_str());
    let increase_key = format!("fontSize.{}.increase", role.as_str());
    let decrease_key = format!("fontSize.{}.decrease", role.as_str());
    let pending_key = format!("ui-theme.{field}");
    let current = move || state.theme_settings.get().font_sizes().get(role);
    let step = move |delta: i64| {
        let next = (current() as i64 + delta).clamp(spec.min as i64, spec.max as i64) as u32;
        if next == current() {
            return;
        }
        let controller = state.settings_controller.get_value();
        mark_settings_write_pending(state, &format!("ui-theme.{field}"));
        wasm_bindgen_futures::spawn_local(async move {
            let result = controller
                .mutate_settings_path(
                    format!("ui-theme.{field}"),
                    "ui-theme",
                    vec![field.to_owned()],
                    json!(next),
                )
                .await;
            publish_settings_snapshot(state);
            apply_host_settings_snapshot(state);
            if let Err(error) = result {
                state.notice.set(Some(error.message));
            }
        });
    };
    let increase_disabled = {
        let pending_key = pending_key.clone();
        move || current() >= spec.max || settings_field_disabled(state, &pending_key)
    };
    let decrease_disabled = {
        let pending_key = pending_key.clone();
        move || current() <= spec.min || settings_field_disabled(state, &pending_key)
    };
    view! {
        <div class="st-prefRow st-fontSizeRow" data-settings-field=format!("ui-theme.{field}")>
            <div class="st-prefText">
                <div class="st-prefTitle">{{
                let title_key = title_key.clone();
                move || settings_copy(&state.locale.get(), "settings.theme", &title_key)
            }}</div>
                <div class="st-prefDescription">{move || settings_copy(&state.locale.get(), "settings.theme", &description_key)}</div>
            </div>
            <div class="st-fontControl">
                <div class="st-stepper"><span class="st-stepperValue">{current}</span><span class="st-stepperArrows">
                    <button type="button" class="st-stepperArrow" aria-label=move || settings_copy(&state.locale.get(), "settings.theme", &increase_key) disabled=increase_disabled on:click=move |_| step(1)>{chevron_icon(9)}</button>
                    <button type="button" class="st-stepperArrow st-stepperDown" aria-label=move || settings_copy(&state.locale.get(), "settings.theme", &decrease_key) disabled=decrease_disabled on:click=move |_| step(-1)>{chevron_icon(9)}</button>
                </span></div>
                <span class="st-fontUnit">{move || settings_copy(&state.locale.get(), "settings.theme", "fontSize.unit")}</span>
                {expanded.map(|(open, controls)| view! {
                    <button type="button" class="st-fontExpander" aria-label=move || settings_copy(&state.locale.get(), "settings.theme", "fontSize.more") aria-expanded=move || open.get().to_string() aria-controls=controls on:click=move |_| open.update(|open| *open = !*open)>{chevron_icon(12)}</button>
                })}
            </div>
        </div>
    }
}

#[component]
fn FontFamilySettingRow(state: ShellState, role: FontRole) -> impl IntoView {
    let field = role.family_field();
    let title_key = format!("fontFamily.{}.title", role.as_str());
    let description_key = format!("fontFamily.{}.description", role.as_str());
    let commit = move |event: web_sys::Event| {
        let Some(target) = event.target() else {
            return;
        };
        let input: web_sys::HtmlInputElement = target.unchecked_into();
        let normalized = normalize_font_family(&input.value());
        input.set_value(&normalized);
        let controller = state.settings_controller.get_value();
        mark_settings_write_pending(state, &format!("ui-theme.{field}"));
        wasm_bindgen_futures::spawn_local(async move {
            let result = controller
                .mutate_settings_path(
                    format!("ui-theme.{field}"),
                    "ui-theme",
                    vec![field.to_owned()],
                    json!(normalized),
                )
                .await;
            publish_settings_snapshot(state);
            apply_host_settings_snapshot(state);
            if let Err(error) = result {
                state.notice.set(Some(error.message));
            }
        });
    };
    view! {
        <div class="st-prefRow st-fontFamilyRow" data-settings-field=format!("ui-theme.{field}")>
            <div class="st-prefText">
                <div class="st-prefTitle">{{
                let title_key = title_key.clone();
                move || settings_copy(&state.locale.get(), "settings.theme", &title_key)
            }}</div>
                <div class="st-prefDescription">{move || settings_copy(&state.locale.get(), "settings.theme", &description_key)}</div>
            </div>
            <input class="st-fontFamilyInput" prop:value=move || state.theme_settings.get().font_families().get(role).to_owned() placeholder=move || settings_copy(&state.locale.get(), "settings.theme", "fontFamily.placeholder") aria-label={{
                let title_key = title_key.clone();
                move || settings_copy(&state.locale.get(), "settings.theme", &title_key)
            }} spellcheck="false" autocomplete="off" maxlength=200 disabled=move || settings_field_disabled(state, &format!("ui-theme.{field}")) on:change=commit/>
        </div>
    }
}

fn spawn_permission_default(state: ShellState, preset: &'static str) {
    if preset == "danger-full-access" {
        let message = settings_copy(
            &state.locale.get_untracked(),
            "settings.permission",
            "confirm.description",
        );
        let confirmed = web_sys::window()
            .and_then(|window| window.confirm_with_message(&message).ok())
            .unwrap_or(false);
        if !confirmed {
            return;
        }
    }
    let controller = state.settings_controller.get_value();
    mark_settings_write_pending(state, "permission.defaultPreset");
    wasm_bindgen_futures::spawn_local(async move {
        let result = controller
            .mutate_settings_path(
                "permission.defaultPreset",
                "permission",
                vec!["defaultPreset".to_owned()],
                json!(preset),
            )
            .await;
        publish_settings_snapshot(state);
        if result.is_ok() {
            state.current_permission.set(preset.to_owned());
            if let Ok(value) = unary_call("permissionPresets/catalog", json!({})).await {
                state
                    .permissions
                    .set(parse_permissions(&value, &state.locale.get_untracked()));
            }
        }
    });
}

#[component]
fn PermissionSettingsRow(state: ShellState) -> impl IntoView {
    view! {
        <div class="st-prefRow" data-settings-field="permission.defaultPreset">
            <div class="st-prefText">
                <div class="st-prefTitle">{move || settings_copy(&state.locale.get(), "settings.permission", "title")}</div>
                <div class="st-prefDescription">{move || settings_copy(&state.locale.get(), "settings.permission", "description")}</div>
            </div>
            <span class="st-menuAnchor" data-menu-root data-menu-anchor-for="settings-permission">
                <button type="button" class="st-selector" aria-label=move || settings_copy(&state.locale.get(), "settings.permission", "title") aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some("settings-permission")).to_string() disabled=move || settings_field_disabled(state, "permission.defaultPreset") on:click=move |_| open_menu(state, "settings-permission")>
                    {move || permission_label(&state.current_permission.get(), &state.locale.get())}
                    {selector_chevron_icon(14)}
                </button>
                <Show when=move || state.active_menu.get() == Some("settings-permission")>
                    <Portal><div class="st-menu" data-menu="settings-permission" role="menu" on:keydown=menu_keydown>
                        {["read-only", "workspace-write", "danger-full-access"].into_iter().map(|preset| {
                            view! { <div class="st-menuItemWrap"><button type="button" role="menuitem" class=move || if state.current_permission.get() == preset { "st-menuItem st-menuSelected" } else { "st-menuItem" } data-selected=move || (state.current_permission.get() == preset).then_some("true") on:click=move |_| { state.active_menu.set(None); spawn_permission_default(state, preset); }><span class="st-menuItemLabel">{move || permission_label(preset, &state.locale.get())}</span>{move || (state.current_permission.get() == preset).then(|| view! { <span class="st-menuCheck">{check_icon(14)}</span> })}</button></div> }
                        }).collect_view()}
                    </div></Portal>
                </Show>
            </span>
        </div>
    }
}

fn developer_tools_enabled(state: ShellState) -> bool {
    state.settings_snapshot.with(|snapshot| {
        snapshot
            .settings
            .as_ref()
            .and_then(|settings| {
                settings
                    .namespaces
                    .iter()
                    .find(|row| row.ns == "ui-settings")
            })
            .and_then(|row| row.value.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    })
}

#[component]
fn DeveloperToolsSettingsRow(state: ShellState) -> impl IntoView {
    view! {
        <div class="st-devRow" data-settings-field="ui-settings.enabled">
            <div class="st-devRowText"><div class="st-devRowTitle">{move || settings_copy(&state.locale.get(),"settings","developerTools.title")}</div><div class="st-devRowDescription">{move || settings_copy(&state.locale.get(),"settings","developerTools.description")}</div></div>
            <button type="button" class=move || if developer_tools_enabled(state) { "st-switch st-switchOn" } else { "st-switch" } role="switch" aria-checked=move || developer_tools_enabled(state).to_string() aria-label=move || settings_copy(&state.locale.get(),"settings","developerTools.title") disabled=move || settings_field_disabled(state, "ui-settings.enabled") on:click=move |_| {
                let enabled = !developer_tools_enabled(state);
                let controller = state.settings_controller.get_value();
                mark_settings_write_pending(state, "ui-settings.enabled");
                wasm_bindgen_futures::spawn_local(async move {
                    let result = controller.mutate_settings_path("ui-settings.enabled", "ui-settings", vec!["enabled".to_owned()], json!(enabled)).await;
                    publish_settings_snapshot(state);
                    if let Err(error) = result { state.notice.set(Some(error.message)); }
                });
            }><span class="st-switchThumb"></span></button>
        </div>
    }
}

fn settings_namespace_enabled(state: ShellState, namespace: &str) -> bool {
    state.settings_snapshot.with(|snapshot| {
        snapshot
            .settings
            .as_ref()
            .and_then(|settings| settings.namespaces.iter().find(|row| row.ns == namespace))
            .and_then(|row| row.value.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    })
}

fn spawn_plugin_settings_toggle(state: ShellState, namespace: &'static str, enabled: bool) {
    let controller = state.settings_controller.get_value();
    wasm_bindgen_futures::spawn_local(async move {
        if controller
            .mutate_settings_path(
                format!("{namespace}.enabled"),
                namespace,
                vec!["enabled".to_owned()],
                Value::Bool(enabled),
            )
            .await
            .is_err()
        {
            state
                .notice
                .set(Some("Could not save. Please try again.".to_owned()));
        }
        let _ = load_host_settings(state).await;
    });
}

#[component]
fn PluginGeneralSwitchRow(
    state: ShellState,
    namespace: &'static str,
    title: &'static str,
    description: &'static str,
) -> impl IntoView {
    let namespace_value = namespace;
    view! {
        <div class="st-prefRow st-pluginGeneralRow" data-settings-field=format!("{namespace_value}.enabled")>
            <div class="st-prefText"><div class="st-prefTitle">{title}</div><div class="st-prefDescription">{description}</div></div>
            <button type="button" class=move || if settings_namespace_enabled(state, namespace) { "st-switch st-switchOn" } else { "st-switch" } role="switch" aria-checked=move || settings_namespace_enabled(state, namespace).to_string() aria-label=title on:click=move |_| {
                let enabled = !settings_namespace_enabled(state, namespace);
                spawn_plugin_settings_toggle(state, namespace, enabled);
            }><span class="st-switchThumb"></span></button>
        </div>
    }
}

#[component]
fn UnavailablePreferenceRow(
    state: ShellState,
    namespace: &'static str,
    title: &'static str,
    description: &'static str,
) -> impl IntoView {
    view! {
        <div class="st-prefRow">
            <div class="st-prefText">
                <div class="st-prefTitle">{move || settings_copy(&state.locale.get(), namespace, title)}</div>
                <div class="st-prefDescription">{move || settings_copy(&state.locale.get(), namespace, description)}</div>
            </div>
            <button type="button" class="st-switch" role="switch" aria-checked="false"
                aria-label=move || settings_copy(&state.locale.get(), namespace, title) disabled=true>
                <span class="st-switchThumb"></span>
            </button>
        </div>
    }
}

#[component]
fn ShortcutsSettingsRow(state: ShellState) -> impl IntoView {
    view! {
        <div class="st-prefRow" data-settings-row="shortcuts">
            <div class="st-prefText"><div class="st-prefTitle">{move || settings_copy(&state.locale.get(),"shortcuts","settings")}</div><div class="st-prefDescription">{move || settings_copy(&state.locale.get(),"shortcuts","description")}</div></div>
            <button type="button" class="st-outlineButton st-shortcutEdit" aria-haspopup="dialog"
                aria-keyshortcuts=move || browser_shortcut_hint(state, "shortcuts.open").aria
                aria-expanded=move || state.shortcuts_open.get().to_string()
                on:click=move |_| state.shortcuts_open.set(true)>{move || settings_copy(&state.locale.get(),"shortcuts","view")}</button>
        </div>
    }
}

fn close_shortcut_editor(state: ShellState) {
    state.shortcuts_open.set(false);
    if let Some(button) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(".st-shortcutEdit").ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = button.focus();
    }
}

#[component]
fn BrowserShortcutEditor(state: ShellState, close: Callback<()>) -> impl IntoView {
    let snapshot = RwSignal::new(None::<Value>);
    let busy = RwSignal::new(false);
    let issue = RwSignal::new(None::<String>);
    let active = RwSignal::new(None::<&'static str>);
    let draft = RwSignal::new(None::<ShortcutBinding>);
    let search = RwSignal::new(String::new());
    let search_input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = search_input.get() {
            let _ = input.focus();
        }
    });
    let platform = browser_shortcut_platform();
    let copy = move |key: &str| settings_copy(&state.locale.get(), "shortcuts", key);
    let load = move || {
        busy.set(true);
        issue.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            match load_browser_shortcuts(state).await {
                Ok(value) => {
                    let _ = snapshot.try_set(Some(value));
                }
                Err(_) => {
                    let _ = issue.try_set(Some("not-ready".to_owned()));
                }
            }
            let _ = busy.try_set(false);
        });
    };
    load();
    let ready = move || {
        snapshot.with(|value| {
            value
                .as_ref()
                .is_some_and(|value| value["status"] == "ready")
        }) && !busy.get()
    };
    let save = move |edit: ShortcutEdit| {
        let Some(revision) = snapshot.with_untracked(|value| {
            value
                .as_ref()
                .filter(|value| value["status"] == "ready")
                .map(|value| value["revision"].clone())
        }) else {
            return;
        };
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        issue.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            let result = unary_call(
                "shortcuts/edit",
                json!({"edit": edit, "revision": revision, "platform": platform}),
            )
            .await;
            match result {
                Ok(value) if publish_browser_shortcuts(state, &value["snapshot"]).is_ok() => {
                    let _ = snapshot.try_set(Some(value["snapshot"].clone()));
                    if value["status"] == "saved" {
                        let _ = active.try_set(None);
                        let _ = draft.try_set(None);
                    } else {
                        let key = match value["issue"].as_str().or(value["status"].as_str()) {
                            Some(
                                key @ ("reserved"
                                | "unsupported-browser"
                                | "modifier-required"
                                | "unsupported-key"
                                | "stale"
                                | "write-failed"),
                            ) => key,
                            Some("conflict") => "reserved",
                            _ => "not-ready",
                        };
                        let _ = issue.try_set(Some(key.to_owned()));
                    }
                }
                _ => {
                    let _ = issue.try_set(Some("write-failed".to_owned()));
                }
            }
            let _ = busy.try_set(false);
        });
    };
    let definitions = browser_shortcut_definitions();
    let effective = Memo::new(move |_| {
        state.shortcut_document.with(|document| {
            effective_shortcuts(&definitions, document, ShortcutRuntime::Web, platform)
        })
    });
    view! {
      <div class="st-shortcutOverlay">
        <div class="st-mask" aria-hidden="true" on:click=move |_| if !busy.get_untracked() { close.run(()); }></div>
        <section class="st-shortcutEditor" role="dialog" aria-modal="true" data-modal-root data-shortcut-modal="shortcuts"
            aria-label=move || copy("title") aria-busy=move || busy.get().to_string()
            on:keydown=move |event: web_sys::KeyboardEvent| {
                if event.key() != "Escape" { return; }
                event.stop_propagation();
                event.prevent_default();
                if busy.get_untracked() { return; }
                if active.get_untracked().is_some() {
                    active.set(None); draft.set(None); issue.set(None);
                    if let Some(input) = search_input.get_untracked() { let _ = input.focus(); }
                } else { close.run(()); }
            }>
            <header><h2>{move || copy("title")}</h2>
                <button type="button" class="st-close" aria-label=move || copy("close")
                    disabled=move || busy.get() on:click=move |_| close.run(())>{close_icon(14)}</button>
            </header>
            <div class="st-shortcutSearch">
                {search_icon(14)}
                <input node_ref=search_input type="search" aria-label=move || copy("search") placeholder=move || copy("search") on:input=move |event| search.set(event_target_value(&event))/>
            </div>
            <div class="st-shortcutList">
            <Show when=move || !ready() && !busy.get()>
                <button type="button" class="st-outlineButton" on:click=move |_| load()>{move || copy("retry-save")}</button>
            </Show>
            {move || issue.get().map(|key| view! { <p role="alert">{copy(&key)}</p> })}
            {BROWSER_SHORTCUTS.into_iter().map(|(id, namespace, key, _, _)| {
                let label = move || settings_copy(&state.locale.get(), namespace, key);
                let binding_label = move || {
                    let keys = effective.with(|rows| {
                        let binding = rows.iter().find(|row| row.id.0 == id).and_then(|row| row.binding.as_ref());
                        present_binding(binding, platform).keys.join(" ")
                    });
                    if keys.is_empty() { copy("unbound") } else { keys }
                };
                view! {
                    <div class="st-prefRow" hidden=move || {
                        let query = search.get().trim().to_lowercase();
                        !label().to_lowercase().contains(&query) && !id.to_lowercase().contains(&query)
                            && !binding_label().to_lowercase().contains(&query)
                    }>
                        <span data-shortcut-id=id>{label}</span>
                        <Show when=move || active.get() == Some(id) fallback=move || view! {
                            <button type="button" class="st-outlineButton" disabled=move || !ready()
                                aria-label=move || format!("{}: {}", label(), binding_label())
                                on:click=move |_| { active.set(Some(id)); draft.set(None); issue.set(None); }>{binding_label}</button>
                        }>
                            <input type="text" readonly autofocus aria-label=move || copy("record") placeholder=move || copy("record")
                                on:keydown=move |event: web_sys::KeyboardEvent| {
                                    if event.key() == "Tab" { return; }
                                    event.stop_propagation();
                                    event.prevent_default();
                                    if event.key() == "Escape" {
                                        active.set(None); draft.set(None); issue.set(None);
                                        if let Some(input) = search_input.get_untracked() { let _ = input.focus(); }
                                        return;
                                    }
                                    let binding = shortcut_event_binding(&event);
                                    if normalize_binding(&binding, platform).is_ok() { draft.set(Some(binding)); }
                                }
                                on:keyup=move |event: web_sys::KeyboardEvent| {
                                    if let Some(binding) = draft.get_untracked().filter(|binding| binding.code == event.code()) {
                                        draft.set(None);
                                        save(ShortcutEdit::Set { id: ShortcutCommandId(id.to_owned()), binding: Some(binding) });
                                    }
                                }/>
                            <button type="button" class="st-outlineButton" disabled=move || !ready() on:click=move |_| save(ShortcutEdit::Set { id: ShortcutCommandId(id.to_owned()), binding: None })>{move || copy("clear")}</button>
                            <button type="button" class="st-outlineButton" disabled=move || !ready() on:click=move |_| save(ShortcutEdit::Reset { id: ShortcutCommandId(id.to_owned()) })>{move || copy("reset")}</button>
                            <button type="button" class="st-outlineButton" on:click=move |_| { active.set(None); draft.set(None); issue.set(None); }>{move || copy("cancel")}</button>
                        </Show>
                    </div>
                }
            }).collect_view()}
            {[
                ("input", &[
                    ("fixed.complementary", "conversation", "shortcut.complementary", "Primary + Enter"),
                    ("fixed.mention", "conversation", "shortcut.mention", "@"),
                    ("fixed.newline", "conversation", "shortcut.newline", "Shift + Enter"),
                    ("fixed.send", "conversation", "input.send", "Enter"),
                    ("fixed.slash", "conversation", "shortcut.slash", "/"),
                    ("response.stop", "conversation", "input.stop", "Esc Esc"),
                ][..]),
                ("menus", &[("fixed.dismiss", "shortcuts", "dismiss", "Esc"), ("fixed.move", "shortcuts", "move", "↑ ↓"), ("fixed.select", "shortcuts", "select", "Enter")]),
                ("approval", &[("approval.allow", "approval", "allow", "Enter"), ("approval.reject", "approval", "reject", "Esc")]),
            ].into_iter().map(|(group, rows)| view! {
                <section>
                    <h3>{move || copy(group)}</h3>
                    {rows.iter().map(|&(id, namespace, key, binding)| {
                        let label = move || settings_copy(&state.locale.get(), namespace, key);
                        let keys = if id == "fixed.complementary" || id == "fixed.newline" {
                            let modifier = if id == "fixed.complementary" { ShortcutModifier::Primary } else { ShortcutModifier::Shift };
                            let binding = ShortcutBinding { code: "Enter".to_owned(), second_code: None, modifiers: vec![modifier] };
                            present_binding(normalize_binding(&binding, platform).ok().as_ref(), platform).keys.join(" ")
                        } else { binding.to_owned() };
                        let keys_query = keys.to_lowercase();
                        view! {
                            <div class="st-prefRow" hidden=move || {
                                let query = search.get().trim().to_lowercase();
                                !label().to_lowercase().contains(&query) && !id.contains(&query) && !keys_query.contains(&query)
                            }><span data-shortcut-id=id>{label}</span><kbd>{keys}</kbd></div>
                        }
                    }).collect_view()}
                </section>
            }).collect_view()}
            </div>
            <footer><button type="button" class="st-outlineButton" disabled=move || !ready() ||
                snapshot.with(|value| value.as_ref().and_then(|value|
                    value["document"]["profiles"][shortcut_profile(ShortcutRuntime::Web, platform)].as_object())
                    .is_none_or(|profile| profile.is_empty()))
                on:click=move |_| save(ShortcutEdit::ResetAll)>{move || copy("reset-all")}</button></footer>
        </section>
      </div>
    }
}

#[component]
fn CurrentVersionSettingsRow(state: ShellState) -> impl IntoView {
    view! { <div class="st-currentVersion" data-settings-row="current-version">{move || settings_copy(&state.locale.get(),"settings","general.currentVersion").replace("{version}","0.2.3-alpha.2-4b399c3")}</div> }
}

#[component]
fn GeneralSettingsGroup(
    state: ShellState,
    group: GeneralSettingsGroupKind,
    children: Children,
) -> impl IntoView {
    view! {
        <section class="st-generalGroup">
            <h3 class="st-generalGroupTitle">{move || group.label(&state.locale.get())}</h3>
            <div class="st-generalCard">{children()}</div>
        </section>
    }
}

#[derive(Clone, Copy)]
enum GeneralSettingsGroupKind {
    Preferences,
    Chat,
    Interaction,
    Data,
    Updates,
}

impl GeneralSettingsGroupKind {
    fn label(self, locale: &str) -> &'static str {
        let labels = match locale {
            "zh" => ["常规", "会话偏好", "交互与快捷键", "版本与更新"],
            "ja" => [
                "環境設定",
                "チャット体験",
                "操作とキーボードショートカット",
                "バージョンと更新",
            ],
            "es" => [
                "Preferencias",
                "Experiencia de chat",
                "Interacción y atajos de teclado",
                "Versión y actualizaciones",
            ],
            "fr" => [
                "Préférences",
                "Expérience de chat",
                "Interaction et raccourcis clavier",
                "Version et mises à jour",
            ],
            "de" => [
                "Voreinstellungen",
                "Chat-Erlebnis",
                "Interaktion und Tastaturkürzel",
                "Version und Updates",
            ],
            "ru" => [
                "Предпочтения",
                "Работа с чатом",
                "Взаимодействие и сочетания клавиш",
                "Версия и обновления",
            ],
            "pt" => [
                "Preferências",
                "Experiência de chat",
                "Interação e atalhos de teclado",
                "Versão e atualizações",
            ],
            _ => [
                "Preferences",
                "Chat experience",
                "Interaction and shortcuts",
                "Version and updates",
            ],
        };
        labels[match self {
            Self::Preferences => 0,
            Self::Chat => 1,
            Self::Interaction => 2,
            Self::Updates => 3,
            Self::Data => {
                return match locale {
                    "zh" => "数据管理",
                    "ja" => "データ管理",
                    "es" => "Gestión de datos",
                    "fr" => "Gestion des données",
                    "de" => "Datenverwaltung",
                    "ru" => "Управление данными",
                    "pt" => "Gerenciamento de dados",
                    _ => "Data management",
                };
            }
        }]
    }
}

#[component]
fn GeneralSettingsSection(state: ShellState) -> impl IntoView {
    let fonts_open = RwSignal::new(false);
    view! {
        <div class="st-section st-generalSection" data-settings-section-view="general">
            <h2 class="st-generalTitle" hidden>{move || settings_copy(&state.locale.get(), "settings", "general.nav")}</h2>
            <PermissionSettingsRow state=state/>
            <GeneralSelectSettingRow state=state kind=GeneralSettingKind::Language/>
            <AppearanceCubesRow state=state/>
            <div class="st-fontGroup">
                <FontSizeSettingRow state=state role=FontRole::Text expanded=Some((fonts_open, "st-font-details"))/>
                <div id="st-font-details" hidden=move || !fonts_open.get()>
                    <FontFamilySettingRow state=state role=FontRole::Text/>
                    <FontFamilySettingRow state=state role=FontRole::Code/>
                    <FontSizeSettingRow state=state role=FontRole::Code expanded=None/>
                    <FontFamilySettingRow state=state role=FontRole::Terminal/>
                    <FontSizeSettingRow state=state role=FontRole::Terminal expanded=None/>
                </div>
            </div>
            <GeneralSelectSettingRow state=state kind=GeneralSettingKind::TranscriptView/>
            <GeneralSelectSettingRow state=state kind=GeneralSettingKind::CollapseTiming/>
            <Show when=move || state.transcript_mode.get() != TranscriptViewMode::Verbose>
                <GeneralSelectSettingRow state=state kind=GeneralSettingKind::FoldedReplies/>
            </Show>
            <DeveloperToolsSettingsRow state=state/>
            <ShortcutsSettingsRow state=state/>
            <GeneralSelectSettingRow state=state kind=GeneralSettingKind::EnterBehavior/>
            <GeneralSelectSettingRow state=state kind=GeneralSettingKind::PerformanceUsage/>
            <PluginGeneralSwitchRow state=state namespace="action-cards" title="Personalized recommendations" description="Shows recommendation cards below the answer for what you want from DSH"/>
            <PluginGeneralSwitchRow state=state namespace="session-log-deepseek" title="Upload Session Log when using the official model API" description="Help improve DeepSeek models and products."/>
            <CurrentVersionSettingsRow state=state/>

        </div>
    }
}

fn focus_settings_dialog() {
    wasm_bindgen_futures::spawn_local(async {
        gloo_timers::future::TimeoutFuture::new(0).await;
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector("[data-shortcut-modal='settings'] .st-navCell.st-active")
                    .ok()
                    .flatten()
            })
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
}

#[component]
fn SettingsConnectionIndicator(state: ShellState) -> impl IntoView {
    let reconnect = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let _ = load_host_settings(state).await;
        });
    };
    view! {
        {move || match state.settings_connection.get() {
            BrowserSettingsConnection::Connected => None::<AnyView>,
            BrowserSettingsConnection::Recovered => Some(view! {
                <div class="st-connectionIndicator st-connectionSuccess" role="status" aria-label=move || settings_copy(&state.locale.get(), "settings", "connection.connected")>
                    <span class="st-connectionIcon" aria-hidden="true">{check_icon(14)}</span>
                    <span class="st-connectionLabel">{move || settings_copy(&state.locale.get(), "settings", "connection.connected")}</span>
                </div>
            }.into_any()),
            BrowserSettingsConnection::Connecting => Some(view! {
                <button type="button" class="st-connectionIndicator st-connectionWarning" data-phase="connecting" aria-label=move || settings_copy(&state.locale.get(), "settings", "connection.restart") on:click=reconnect>
                    <span class="st-connectionIcon" aria-hidden="true">{state_dot("ongoing")}</span>
                    <span class="st-connectionLabel">{move || settings_copy(&state.locale.get(), "settings", "connection.connecting")}<span class="st-connectionDots" aria-hidden="true"><span>.</span><span class="st-connectionSecondDot">.</span><span class="st-connectionThirdDot">.</span></span></span>
                </button>
            }.into_any()),
            BrowserSettingsConnection::Disconnected => Some(view! {
                <button type="button" class="st-connectionIndicator st-connectionWarning" data-phase="disconnected" aria-label=move || settings_copy(&state.locale.get(), "settings", "connection.reconnect") on:click=reconnect>
                    <span class="st-connectionIcon" aria-hidden="true">{refresh_icon(14)}</span>
                    <span class="st-connectionLabel">{move || settings_copy(&state.locale.get(), "settings", "connection.error")}</span>
                </button>
            }.into_any()),
        }}
    }
}

fn warning_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8 14.5C11.5899 14.5 14.5 11.5899 14.5 8C14.5 4.41015 11.5899 1.5 8 1.5C4.41015 1.5 1.5 4.41015 1.5 8C1.5 11.5899 4.41015 14.5 8 14.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 4.29199V9.79199" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 10.708V11.708" stroke="currentColor"></path></svg> }
}
fn settings_section_key(section: SettingsSectionId) -> &'static str {
    match section {
        SettingsSectionId::General => "general.nav",
        SettingsSectionId::Models => "nav",
        SettingsSectionId::Plugins => "settingsEntry",
        SettingsSectionId::Account => "menu",
        SettingsSectionId::AgentPresets => "nav",
        SettingsSectionId::RemoteConnection => "title",
    }
}

fn settings_section_namespace(section: SettingsSectionId) -> &'static str {
    match section {
        SettingsSectionId::General => "settings",
        SettingsSectionId::Models => "settings.models",
        SettingsSectionId::Plugins => "pluginManager",
        SettingsSectionId::Account => "settings.account",
        SettingsSectionId::AgentPresets => "settings.agentPreset",
        SettingsSectionId::RemoteConnection => "remoteConnection",
    }
}

#[component]
fn SettingsNavButton(
    state: ShellState,
    section: SettingsSectionId,
    icon: AnyView,
) -> impl IntoView {
    let active = move || {
        state.settings_snapshot.with(|snapshot| {
            snapshot
                .active_section
                .unwrap_or(SettingsSectionId::General)
        }) == section
    };
    let namespace = settings_section_namespace(section);
    let key = settings_section_key(section);
    view! {
        <button type="button" class=move || if active() { "st-navCell st-active" } else { "st-navCell" } aria-current=move || active().then_some("true") on:click=move |_| select_settings_section(state, section)>
            <span class="st-navIcon" aria-hidden="true">{icon}</span><span class="st-navLabel">{move || settings_copy(&state.locale.get(), namespace, key)}</span>
        </button>
    }
}

#[component]
fn SettingsSectionHeading(title: String, intro: String) -> impl IntoView {
    view! { <header class="st-sectionHeader"><h2 class="st-sectionTitle">{title}</h2><p class="st-sectionIntro">{intro}</p></header> }
}

#[component]
fn ModelsSettingsCatalog(models: Vec<ModelCatalogModel>) -> impl IntoView {
    view! {
        <ul class="st-modelCatalog">
            {models.into_iter().map(|model| view! {
                <li><code>{model.id}</code><span>{model.name}</span></li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn PiAiModelEditorRow(
    state: ShellState,
    row: (u32, RwSignal<Value>),
    models: RwSignal<Vec<(u32, RwSignal<Value>)>>,
    dragged: RwSignal<Option<u32>>,
    busy: RwSignal<bool>,
    committed: RwSignal<bool>,
) -> impl IntoView {
    let (key, draft) = row;
    let expanded = RwSignal::new(draft.with_untracked(|value| value["id"].as_str() == Some("")));
    let copy = move |key: &str| settings_copy(&state.locale.get(), "settings.models", key);
    let text =
        move |field: &str| draft.with(|value| value[field].as_str().unwrap_or_default().to_owned());
    let disabled = move || busy.get() || committed.get();
    view! {
        <div class="st-editModel" draggable=move || (!expanded.get() && !disabled()).to_string()
            on:dragstart=move |event| {
                if let Some(data) = event.data_transfer() {
                    let _ = data.set_data("text/plain", &key.to_string());
                }
                dragged.set(Some(key));
            }
            on:dragend=move |_| dragged.set(None)
            on:dragover=move |event| { if dragged.get_untracked().is_some() { event.prevent_default(); } }
            on:drop=move |event| {
                event.prevent_default();
                if let Some(source) = dragged.get_untracked().filter(|source| *source != key) {
                    models.update(|rows| {
                        let Some(from) = rows.iter().position(|row| row.0 == source) else { return };
                        let Some(to) = rows.iter().position(|row| row.0 == key) else { return };
                        let moved = rows.remove(from);
                        rows.insert(to, moved);
                    });
                }
                dragged.set(None);
            }>
            <div class="st-editModelHeader">
                <button type="button" class="st-editModelSummary"
                    aria-expanded=move || expanded.get().to_string()
                    on:click=move |_| expanded.update(|open| *open = !*open)>
                    <span>{move || { let id = text("id"); if id.is_empty() { copy("modelId") } else { id } }}</span>
                    <span>{move || text("name")}</span>
                    <span aria-hidden="true">{move || if expanded.get() { chevron_down_icon(14).into_any() } else { chevron_right_icon(14).into_any() }}</span>
                </button>
                <button type="button" class="st-outlineButton" disabled=disabled
                    aria-label=move || copy("removeModel")
                    on:click=move |_| models.update(|values| values.retain(|row| row.0 != key))>
                    {trash_icon(14)}
                </button>
            </div>
            <div class="st-editModelBody" hidden=move || !expanded.get()>
                <div class="st-modelFieldPair">
                    {[("id", "modelId"), ("name", "modelName")].into_iter().map(|(field, label)| view! {
                        <label class="st-modelField">
                            <span class="st-modelFieldLabel">{move || copy(label)}</span>
                            <input class="st-modelInput" disabled=disabled prop:value=move || text(field)
                                on:input=move |event| draft.update(|value| value[field] = json!(event_target_value(&event)))/>
                        </label>
                    }).collect_view()}
                </div>
                <div class="st-modelFieldPair">
                    {[("contextWindow", "contextWindowPlaceholder"), ("maxTokens", "maxTokensPlaceholder")].into_iter().map(|(field, placeholder)| view! {
                        <label class="st-modelField">
                            <span class="st-modelFieldLabel">{move || copy(field)}</span>
                            <input class="st-modelInput" inputmode="numeric" placeholder=move || copy(placeholder)
                                disabled=disabled
                                prop:value=move || draft.with(|value| match &value[field] {
                                    Value::Number(number) => number.to_string(),
                                    Value::String(value) => value.clone(),
                                    _ => String::new(),
                                })
                                on:input=move |event| draft.update(|value| value[field] = json!(event_target_value(&event)))/>
                        </label>
                    }).collect_view()}
                </div>
                <div class="st-modelField">
                    <span class="st-modelFieldLabel">{move || copy("modelInputTypes")}</span>
                    <div class="st-modelInputTypes">
                        {[("text", "modelInputText"), ("image", "modelInputImage")].into_iter().map(|(input, label)| view! {
                            <label>
                                <input type="checkbox" disabled=disabled
                                    prop:checked=move || draft.with(|value| value["input"].as_array()
                                        .map_or(input == "text", |values| values.iter().any(|value| value.as_str() == Some(input))))
                                    on:change=move |event| draft.update(|value| {
                                        let mut kinds = value["input"].as_array().cloned().unwrap_or_else(|| vec![json!("text")]);
                                        if event_target_checked(&event) { kinds.push(json!(input)); }
                                        else { kinds.retain(|kind| kind.as_str() != Some(input)); }
                                        value["input"] = json!(kinds);
                                    })/>
                                {move || copy(label)}
                            </label>
                        }).collect_view()}
                    </div>
                </div>
            </div>
        </div>
    }
}

fn pi_ai_model_drafts(rows: &[(u32, RwSignal<Value>)]) -> Option<Vec<Value>> {
    let mut seen = std::collections::HashSet::new();
    rows.iter()
        .map(|(_, draft)| {
            let mut model = draft.get_untracked();
            let fields = model.as_object_mut()?;
            let id = fields.get("id")?.as_str()?.trim().to_owned();
            if id.is_empty()
                || !seen.insert(id.clone())
                || fields
                    .get("input")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
            {
                return None;
            }
            fields.insert("id".into(), json!(id));
            let name = fields
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();
            if name.is_empty() {
                fields.remove("name");
            } else {
                fields.insert("name".into(), json!(name));
            }
            for field in ["contextWindow", "maxTokens"] {
                if let Some(Value::String(raw)) = fields.get(field) {
                    if raw.trim().is_empty() {
                        fields.remove(field);
                    } else {
                        let number = raw.trim().parse::<u64>().ok().filter(|value| *value > 0)?;
                        fields.insert(field.into(), json!(number));
                    }
                }
            }
            Some(model)
        })
        .collect()
}

fn valid_pi_ai_route(route: &str) -> bool {
    route.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && route.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

fn pi_ai_credential_ref(provider: &str) -> String {
    let mut result = String::new();
    let mut separated = false;
    for character in provider.to_uppercase().chars() {
        if character.is_ascii_alphanumeric() {
            result.push(character);
            separated = false;
        } else if !separated {
            result.push('_');
            separated = true;
        }
    }
    result.push_str("_API_KEY");
    result
}

#[component]
fn PiAiProviderEditor(
    state: ShellState,
    provider: Option<String>,
    profile: Value,
    revision: u64,
    taken: Vec<String>,
    #[prop(default = false)] catalog: bool,
    #[prop(default = RwSignal::new(false))] busy: RwSignal<bool>,
    finished: Callback<()>,
) -> impl IntoView {
    let creating = provider.is_none();
    let new_profile = creating || catalog;
    let id = RwSignal::new(provider.unwrap_or_default());
    let display = RwSignal::new(profile["displayName"].as_str().unwrap_or("").to_owned());
    let base_url = RwSignal::new(profile["baseURL"].as_str().unwrap_or("").to_owned());
    let protocols = [
        ("openai-completions", "protocolOpenAiCompletions"),
        ("openai-responses", "protocolOpenAiResponses"),
        ("anthropic-messages", "protocolAnthropicMessages"),
        ("google-generative-ai", "protocolGemini"),
    ];
    let api = RwSignal::new(
        profile["api"]
            .as_str()
            .unwrap_or(if creating { protocols[0].0 } else { "" })
            .to_owned(),
    );
    let models = RwSignal::new(
        profile["models"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(index, row)| (index as u32, RwSignal::new(row.clone())))
            .collect::<Vec<_>>(),
    );
    let next_row = RwSignal::new(models.with_untracked(Vec::len) as u32);
    let dragged = RwSignal::new(None);
    let retry_policy = RwSignal::new(profile["retryPolicy"].clone());
    let key_draft = RwSignal::new(String::new());
    let committed = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let copy = move |key: &str| settings_copy(&state.locale.get(), "settings.models", key);
    let route_taken =
        move || creating && !committed.get() && taken.contains(&id.get().trim().to_owned());
    let route_invalid = move || creating && !valid_pi_ai_route(&id.get());
    let invalid = move || {
        creating
            && (route_invalid()
                || base_url.get().trim().is_empty()
                || models.with(Vec::is_empty)
                || (api.get() == "google-generative-ai"
                    && key_draft.with(|value| value.trim().is_empty())))
    };
    let api_options = StoredValue::new(
        profile["api"]
            .as_str()
            .filter(|api| !protocols.iter().any(|(standard, _)| standard == api))
            .map(str::to_owned),
    );
    let protocol_control = move || {
        let api_options = api_options.get_value();
        view! {
            <label class="st-modelField"><span class="st-modelFieldLabel">{move || copy("customApi")}</span>
                <select class="st-modelInput" aria-label=move || copy("customApi") disabled=move || busy.get() || committed.get() prop:value=move || api.get() on:change=move |event| api.set(event_target_value(&event))>
                    <option value="" disabled=creating>{move || copy("customApiUnset")}</option>
                    {protocols.into_iter().map(|(value, key)| view! { <option value=value>{move || copy(key)}</option> }).collect_view()}
                    {api_options.map(|value| {
                        let label = value.clone();
                        view! { <option value=value>{label}</option> }
                    })}
                </select>
            </label>
        }
    };
    let create_protocol_control = protocol_control;
    let base_url_placeholder = move || {
        copy(match api.get().as_str() {
            "anthropic-messages" => "customAnthropicBaseUrlPlaceholder",
            "google-generative-ai" => "customGeminiBaseUrlPlaceholder",
            _ => "customBaseUrlPlaceholder",
        })
    };
    let submit = {
        let route_taken = route_taken.clone();
        move |event: web_sys::SubmitEvent| {
            event.prevent_default();
            if busy.get_untracked() || invalid() || route_taken() {
                return;
            }
            let route = id.get_untracked().trim().to_owned();
            let prefix = vec!["providers".into(), route];
            let Some(next_models) = models.with_untracked(|rows| pi_ai_model_drafts(rows)) else {
                error.set(Some(copy("modelIdRequired")));
                return;
            };
            let display_name = display.get_untracked().trim().to_owned();
            let url = base_url.get_untracked().trim().to_owned();
            let protocol = api.get_untracked();
            let key = key_draft.get_untracked().trim().to_owned();
            let reference = profile["apiKeyEnv"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| pi_ai_credential_ref(&id.get_untracked()));
            let policy = retry_policy.get_untracked();
            let fields = [
                (
                    "displayName",
                    (!display_name.is_empty()).then(|| json!(display_name)),
                ),
                ("baseURL", (!url.is_empty()).then(|| json!(url))),
                ("api", (!protocol.is_empty()).then(|| json!(protocol))),
                (
                    "models",
                    (!next_models.is_empty() || profile["models"].is_array())
                        .then(|| json!(next_models)),
                ),
                ("retryPolicy", (!policy.is_null()).then_some(policy)),
                (
                    "apiKeyEnv",
                    (!key.is_empty() || profile["apiKeyEnv"].is_string()).then(|| json!(reference)),
                ),
            ]
            .into_iter();
            let ops = if committed.get_untracked() {
                Vec::new()
            } else if new_profile {
                let value = Value::Object(
                    fields
                        .filter_map(|(field, value)| value.map(|value| (field.into(), value)))
                        .collect(),
                );
                vec![SettingsPathOp::Set {
                    path: prefix,
                    value,
                }]
            } else {
                fields
                    .filter_map(|(field, candidate)| {
                        if profile.get(field) == candidate.as_ref() {
                            return None;
                        }
                        let mut path = prefix.clone();
                        path.push(field.into());
                        Some(match candidate {
                            Some(value) => SettingsPathOp::Set { path, value },
                            None => SettingsPathOp::Unset { path },
                        })
                    })
                    .collect()
            };
            if ops.is_empty() && key.is_empty() {
                finished.run(());
                return;
            }
            busy.set(true);
            error.set(None);
            let controller = state.settings_controller.get_value();
            wasm_bindgen_futures::spawn_local(async move {
                let result = async {
                    if !ops.is_empty() {
                        controller
                            .mutate_settings_ops("model-provider", "llm-pi-ai", ops, Some(revision))
                            .await?;
                        let _ = committed.try_set(true);
                    }
                    if !key.is_empty() {
                        controller
                            .save_credential(&reference, &key, &[reference.clone()])
                            .await?;
                    }
                    Ok::<_, crate::webclient::settings::SettingsPanelError>(())
                }
                .await;
                if result.is_ok() {
                    let _ = controller.load_model_catalog().await;
                }
                publish_settings_snapshot(state);
                if busy.try_set(false).is_some() {
                    return;
                }
                match result {
                    Ok(_) => finished.run(()),
                    Err(failure) => {
                        let _ = error.try_set(Some(failure.message));
                    }
                }
            });
        }
    };
    view! {
        <form class="st-modelEditor" on:submit=submit>
            <Show when=move || creating>
                <div class="st-modelFieldPair">
                    <label class="st-modelField"><span class="st-modelFieldLabel">{move || copy("customRoute")}</span><input class="st-modelInput" required aria-label=move || copy("customRoute") disabled=move || busy.get() || committed.get() prop:value=move || id.get() on:input=move |event| id.set(event_target_value(&event))/><span class="st-modelHelp">{move || copy("customRouteHint")}</span></label>
                    <label class="st-modelField"><span class="st-modelFieldLabel">{move || copy("customDisplayName")}</span><input class="st-modelInput" disabled=move || busy.get() || committed.get() placeholder=move || if id.with(String::is_empty) { copy("customDisplayName") } else { id.get() } prop:value=move || display.get() on:input=move |event| display.set(event_target_value(&event))/></label>
                </div>
                <div class="st-modelFieldPair">
                    {create_protocol_control()}
                    <label class="st-modelField"><span class="st-modelFieldLabel">{move || copy("baseUrl")}</span><input class="st-modelInput" type="url" required disabled=move || busy.get() || committed.get() placeholder=base_url_placeholder prop:value=move || base_url.get() on:input=move |event| base_url.set(event_target_value(&event))/></label>
                </div>
            </Show>
            <label class="st-modelField">
                <span class="st-modelFieldLabel">{move || copy("keyInput")}</span>
                <input class="st-modelInput" type="password" autocomplete="off" spellcheck="false" disabled=move || busy.get()
                    placeholder=move || copy("keyPlaceholder") prop:value=move || key_draft.get()
                    on:input=move |event| key_draft.set(event_target_value(&event))/>
            </label>
            <details class="st-modelCustomized" open>
                <summary>{move || copy("models")}</summary>
                <div class="st-editModelList">
                    <For each=move || models.get() key=|(key, _)| *key
                        children=move |row| view! { <PiAiModelEditorRow state row models dragged busy committed/> }/>
                    <button type="button" class="st-outlineButton st-editModelAdd" disabled=move || busy.get() || committed.get()
                        on:click=move |_| {
                            let key = next_row.get_untracked();
                            next_row.set(key + 1);
                            models.update(|rows| rows.push((key, RwSignal::new(json!({"id":""})))));
                        }>
                        {plus_icon(14)}{move || copy("addModel")}
                    </button>
                </div>
            </details>
            <details class="st-modelCustomized">
                <summary>{move || copy("customized")}</summary>
                <div class="st-modelAdvancedFields">
                    <Show when=move || !creating>
                        <Show when=move || !catalog>
                            <label class="st-modelField"><span class="st-modelFieldLabel">{move || copy("customDisplayName")}</span><input class="st-modelInput" disabled=move || busy.get() || committed.get() prop:value=move || display.get() on:input=move |event| display.set(event_target_value(&event))/></label>
                            {protocol_control()}
                        </Show>
                        <label class="st-modelField"><span class="st-modelFieldLabel">{move || copy("baseUrl")}</span><input class="st-modelInput" type="url" disabled=move || busy.get() || committed.get() prop:value=move || base_url.get() on:input=move |event| base_url.set(event_target_value(&event))/></label>
                    </Show>
                    <Show when=move || retry_policy.with(Value::is_object)>
                        <details class="st-modelCustomized">
                            <summary>{move || copy("retryBackoff")}</summary>
                            <div class="st-modelFieldPair">
                                {[("initialDelayMs", "retryInitialDelay", "2147483647"), ("maxDelayMs", "retryMaxDelay", "2147483647"), ("jitterRatio", "retryJitter", "1")].into_iter().map(|(field, label, max)| view! {
                                    <label class="st-modelField">
                                        <span class="st-modelFieldLabel">{move || copy(label)}</span>
                                        <input class="st-modelInput" type="number" min="0" max=max step="any" disabled=move || busy.get() || committed.get()
                                            prop:value=move || retry_policy.with(|policy| policy["backoff"][field].as_f64().map(|value| value.to_string()).unwrap_or_default())
                                            on:input=move |event| retry_policy.update(|policy| {
                                                if let Ok(value) = event_target_value(&event).parse::<f64>() {
                                                    if !policy["backoff"].is_object() { policy["backoff"] = json!({}); }
                                                    policy["backoff"][field] = json!(value);
                                                } else if let Some(backoff) = policy["backoff"].as_object_mut() {
                                                    backoff.remove(field);
                                                }
                                            })/>
                                    </label>
                                }).collect_view()}
                            </div>
                        </details>
                    </Show>
                    <label class="st-modelField">
                        <span class="st-modelFieldLabel">{move || copy("retryPolicy")}</span>
                        <select class="st-modelInput" aria-label=move || copy("retryPolicy") disabled=move || busy.get() || committed.get()
                            prop:value=move || retry_policy.with(|policy| policy["mode"].as_str().unwrap_or_default().to_owned())
                            on:change=move |event| match event_target_value(&event).as_str() {
                                "" => retry_policy.set(Value::Null),
                                mode => retry_policy.update(|policy| {
                                    if !policy.is_object() { *policy = json!({}); }
                                    policy["mode"] = json!(mode);
                                    if mode == "always" {
                                        if let Some(fields) = policy.as_object_mut() {
                                            fields.remove("maxRetries");
                                            fields.remove("retryableCodes");
                                        }
                                    }
                                }),
                            }>
                            <option value="">{move || copy("retryModeDefault").replace("{mode}", &copy("retryModeNormal"))}</option>
                            <option value="normal">{move || copy("retryModeNormal")}</option>
                            <option value="always">{move || copy("retryModeAlways")}</option>
                        </select>
                    </label>
                    <Show when=move || retry_policy.with(|policy| policy["mode"] == "normal")>
                        <label class="st-modelField">
                            <span class="st-modelFieldLabel">{move || copy("retryMaxRetries")}</span>
                            <input class="st-modelInput" type="number" min="0" disabled=move || busy.get() || committed.get()
                                prop:value=move || retry_policy.with(|policy| policy["maxRetries"].as_u64().map(|count| count.to_string()).unwrap_or_default())
                                on:input=move |event| retry_policy.update(|policy| {
                                    if let Some(fields) = policy.as_object_mut() {
                                        if let Ok(count) = event_target_value(&event).parse::<u64>() {
                                            fields.insert("maxRetries".into(), json!(count));
                                        } else {
                                            fields.remove("maxRetries");
                                        }
                                    }
                                })/>
                        </label>
                    </Show>
                </div>
            </details>
            <Show when=route_taken.clone()><p class="st-modelError" role="alert">{move || copy("customRouteTaken")}</p></Show>
            <Show when=move || route_invalid() && !id.with(String::is_empty)><p class="st-modelError" role="alert">{move || copy("customRouteInvalid")}</p></Show>
            {move || error.get().map(|message| view! { <p class="st-modelError" role="alert">{message}</p> })}
            <footer class="st-modelActions">
                <button type="button" class="st-outlineButton" disabled=move || busy.get() on:click=move |_| finished.run(())>{move || copy("cancel")}</button>
                <button type="submit" class="st-primaryButton" disabled=move || busy.get() || invalid() || route_taken()>{move || match (creating, busy.get()) {
                    (true, true) => copy("creating"),
                    (true, false) => copy("create"),
                    (false, true) => copy("applying"),
                    (false, false) => copy("apply"),
                }}</button>
            </footer>
        </form>
    }
}

#[component]
fn PiAiAddProviderCard(
    state: ShellState,
    revision: u64,
    taken: Vec<String>,
    catalog_offered: bool,
    catalog: Vec<(String, String)>,
    finished: Callback<()>,
) -> impl IntoView {
    let use_custom = RwSignal::new(catalog.is_empty());
    let custom_visited = RwSignal::new(catalog.is_empty());
    let selected = RwSignal::new(catalog.first().map(|choice| choice.0.clone()));
    let catalog_busy = RwSignal::new(false);
    let custom_busy = RwSignal::new(false);
    let copy = move |key: &str| settings_copy(&state.locale.get(), "settings.models", key);
    let taken = StoredValue::new(taken);
    view! {
        <section class="st-modelCard st-addModelCard">
            <Show when=move || catalog_offered fallback=move || view! {
                <header class="st-modelCardHeader"><h3>{move || copy("addCustom")}</h3></header>
            }>
                <div class="st-modelTypes" role="group" aria-label=move || copy("addMode")>
                    <button type="button" aria-pressed=move || (!use_custom.get()).to_string()
                        disabled=move || selected.with(Option::is_none) || catalog_busy.get() || custom_busy.get()
                        on:click=move |_| use_custom.set(false)>{move || copy("addCatalog")}</button>
                    <button type="button" aria-pressed=move || use_custom.get().to_string()
                        disabled=move || catalog_busy.get() || custom_busy.get()
                        on:click=move |_| { custom_visited.set(true); use_custom.set(true); }>{move || copy("addCustom")}</button>
                </div>
            </Show>
            <p class="st-modelHelp">{move || copy(if use_custom.get() { "addCustomHint" } else { "addCatalogHint" })}</p>
            <div class="st-modelEditor" hidden=move || use_custom.get()>
                <label class="st-modelField">
                    <span class="st-modelFieldLabel">{move || copy("provider")}</span>
                    <select class="st-modelInput" aria-label=move || copy("provider") disabled=move || catalog_busy.get()
                        prop:value=move || selected.get().unwrap_or_default()
                        on:change=move |event| selected.set(Some(event_target_value(&event)))>
                        {catalog.into_iter().map(|(value, name)| view! { <option value=value>{name}</option> }).collect_view()}
                    </select>
                </label>
                {move || selected.get().map(|provider| view! {
                    <PiAiProviderEditor state provider=Some(provider) profile=Value::Null revision
                        taken=Vec::new() catalog=true busy=catalog_busy finished/>
                })}
            </div>
            <div hidden=move || !use_custom.get()>
                <Show when=move || custom_visited.get()>
                    <PiAiProviderEditor state provider=None profile=Value::Null revision taken=taken.get_value()
                        busy=custom_busy finished/>
                </Show>
            </div>
        </section>
    }
}

#[component]
fn ModelsSettingsSection(state: ShellState) -> impl IntoView {
    let editing = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let key_value = RwSignal::new(String::new());
    let save_error = RwSignal::new(None::<String>);
    let auth_help_open = RwSignal::new(false);
    let provider_editor = RwSignal::new(None::<(Option<String>, Value, u64)>);
    let copy = move |key: &str| settings_copy(&state.locale.get(), "settings.models", key);
    let directory = LocalResource::new(move || async {
        unary_call("llm/listConfigurableProviders", json!({}))
            .await
            .ok()
    });
    let configured = LocalResource::new(move || async {
        let value = unary_call(
            "llm/listConfiguredModels",
            json!({"provider": "deepseek-official"}),
        )
        .await
        .ok()?;
        serde_json::from_value::<Vec<ModelCatalogModel>>(value)
            .ok()
            .filter(|models| !models.is_empty())
    });
    let catalog = Memo::new(move |_| {
        state
            .settings_snapshot
            .with(|snapshot| snapshot.catalog.clone())
    });
    let pi_ai = Memo::new(move |_| {
        state.settings_snapshot.with(|snapshot| {
            let settings = snapshot.settings.as_ref()?;
            let row = settings
                .namespaces
                .iter()
                .find(|row| row.ns == "llm-pi-ai")?;
            Some((
                settings.writable,
                row.revision,
                row.value["providers"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            ))
        })
    });
    let official_models = move || {
        configured.get().flatten().or_else(|| {
            catalog.with(|catalog| {
                catalog
                    .as_ref()?
                    .groups
                    .iter()
                    .find(|group| group.id == "deepseek-official")
                    .map(|group| group.models.clone())
            })
        })
    };
    let base_url = move || {
        directory.get().flatten().and_then(|value| {
            let provider = value
                .as_array()?
                .iter()
                .find(|provider| provider["provider"] == "deepseek-official")?;
            provider["defaultBaseURL"].as_str().map(str::to_owned)
        })
    };
    let credential = move || {
        state.settings_snapshot.with(|snapshot| {
            snapshot
                .credentials
                .get("DEEPSEEK_API_KEY")
                .cloned()
                .unwrap_or_default()
        })
    };
    let apply = move |_| {
        let value = key_value.get_untracked();
        if saving.get_untracked() {
            return;
        }
        saving.set(true);
        save_error.set(None);
        if value.is_empty() {
            wasm_bindgen_futures::spawn_local(async move {
                saving.set(false);
                editing.set(false);
            });
            return;
        }
        let controller = state.settings_controller.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let result = controller
                .save_credential("DEEPSEEK_API_KEY", &value, &["DEEPSEEK_API_KEY".to_owned()])
                .await;
            if result.is_ok() {
                let _ = controller.load_model_catalog().await;
                let _ = key_value.try_set(String::new());
                let _ = editing.try_set(false);
            }
            publish_settings_snapshot(state);
            let _ = saving.try_set(false);
            if let Err(error) = result {
                let _ = save_error.try_set(Some(error.message));
            }
        });
    };
    view! {
        <div class="st-section st-models" data-settings-section-view="models">
            <SettingsSectionHeading title=settings_copy(&state.locale.get_untracked(), "settings.models", "title") intro=settings_copy(&state.locale.get_untracked(), "settings.models", "intro")/>
            <section class="st-modelCard" aria-label="DeepSeek API">
                <header class="st-modelCardHeader"><div class="st-modelProviderHeading"><h3 class="st-modelProviderName">"DeepSeek API"</h3><span class="st-modelProviderId">"deepseek-official"</span></div></header>
                <div class="st-modelField"><span class="st-modelFieldLabel">{move || copy("keyInput")}<button type="button" class="st-helpButton" aria-label=move || copy("authHelp") aria-expanded=move || auth_help_open.get().to_string() on:click=move |_| auth_help_open.update(|open| *open = !*open)>"?"</button></span>
                    <Show when=move || auth_help_open.get()>
                        <p class="st-modelHelp">{move || copy("keyHelp").replace("{env}", "DEEPSEEK_API_KEY")}</p>
                    </Show>
                    <input class="st-modelInput" type="password" autocomplete="off" spellcheck="false" readonly=move || credential().configured && !editing.get() placeholder=move || settings_copy(&state.locale.get(), "settings.models", "keyPlaceholderFallback").replace("{hint}", "DEEPSEEK_API_KEY") aria-label=move || settings_copy(&state.locale.get(), "settings.models", "keyInput") prop:value=move || if credential().configured && !editing.get() { credential().masked.unwrap_or_default() } else { key_value.get() } on:input=move |event| key_value.set(event_target_value(&event))/>
                    <p class="st-modelNotice">{move || if credential().configured { settings_copy(&state.locale.get(), "settings.models", "keySaved") } else { settings_copy(&state.locale.get(), "settings.models", "keyFallbackMissing").replace("{hint}", "DEEPSEEK_API_KEY") }}</p>
                    {move || save_error.get().map(|error| view!{<div class="st-modelError" role="alert">{error}<button type="button" class="st-textButton" on:click=apply>{move || settings_copy(&state.locale.get(),"settings.models","retry")}</button></div>})}
                </div>
                {move || official_models().map(|models| view! {
                    <details class="st-modelCustomized" open>
                        <summary>{move || copy("models")}</summary>
                        <ModelsSettingsCatalog models/>
                    </details>
                })}
                {move || base_url().map(|url| view! {
                    <details class="st-modelCustomized">
                        <summary>{move || copy("customized")}</summary>
                        <div class="st-modelField">
                            <label class="st-modelFieldLabel" for="st-official-endpoint">{move || copy("baseUrl")}</label>
                            <input id="st-official-endpoint" class="st-modelInput" value=url readonly/>
                            <p class="st-modelHelp">{move || copy("deepSeekEndpointHint")}</p>
                        </div>
                    </details>
                })}
                <footer class="st-modelActions">{move || if credential().configured && !editing.get() {
                    view!{<button type="button" class="st-outlineButton" on:click=move |_| {key_value.set(String::new());editing.set(true);save_error.set(None);}>{move || settings_copy(&state.locale.get(), "settings.models", "edit")}</button>}.into_any()
                } else {
                    view!{<>
                        <button type="button" class="st-outlineButton" on:click=move |_| {key_value.set(String::new());editing.set(false);save_error.set(None);}>{move || settings_copy(&state.locale.get(), "settings.models", "cancel")}</button>
                        <button type="button" class="st-primaryButton" disabled=move || saving.get() on:click=apply>{move || if saving.get(){settings_copy(&state.locale.get(), "settings.models", "applying")}else{settings_copy(&state.locale.get(), "settings.models", "apply")}}</button>
                    </>}.into_any()
                }}</footer>
            </section>
            {move || catalog.with(|catalog| catalog.as_ref().map(|catalog| {
                let configured = pi_ai.with(|row| row.as_ref().map(|(_, _, providers)| providers.keys().cloned().collect::<Vec<_>>()).unwrap_or_default());
                catalog.groups.iter().filter(|group| group.id != "deepseek-official" && !configured.contains(&group.id)).cloned().map(|group| view! {
                    <details class="st-modelCard st-modelOtherProvider" data-provider=group.id>
                        <summary>{group.name}</summary>
                        <ModelsSettingsCatalog models=group.models/>
                    </details>
                }).collect_view()
            }))}
            {move || state.settings_snapshot.with(|snapshot| snapshot.catalog_error.as_ref().map(|_| view! {
                <p class="st-error" role="alert">{move || copy("loadFailed")}</p>
            }))}
            {move || pi_ai.get().map(|(writable, revision, providers)| providers.into_iter().map(|(id, profile)| {
                let name = profile["displayName"].as_str().unwrap_or(&id).to_owned();
                let rows = profile["models"].as_array().into_iter().flatten()
                    .filter_map(|model| serde_json::from_value::<ModelCatalogModel>(model.clone()).ok()).collect();
                let edit = (Some(id.clone()), profile, revision);
                let route = id.clone();
                view! {
                    <section class="st-modelCard" data-provider=route>
                        <header class="st-modelCardHeader"><div class="st-modelProviderHeading"><h3>{name}</h3><span class="st-modelProviderId">{id}</span></div></header>
                        <ModelsSettingsCatalog models=rows/>
                        <footer class="st-modelActions"><button type="button" class="st-outlineButton" disabled=move || !writable || provider_editor.with(Option::is_some) on:click=move |_| provider_editor.set(Some(edit.clone()))>{move || copy("edit")}</button></footer>
                    </section>
                }
            }).collect_view())}
            {move || provider_editor.get().map(|(provider, profile, revision)| {
                let finished = Callback::new(move |_| provider_editor.set(None));
                if provider.is_some() {
                    return view! {
                        <section class="st-modelCard st-addModelCard">
                            <header class="st-modelCardHeader"><h3>{copy("editProvider").replace("{provider}", provider.as_deref().unwrap_or_default())}</h3></header>
                            <PiAiProviderEditor state provider profile revision taken=Vec::new() finished/>
                        </section>
                    }.into_any();
                }
                let rows = directory.get_untracked().flatten().and_then(|value| value.as_array().cloned()).unwrap_or_default();
                let taken = rows.iter().filter_map(|row| row["provider"].as_str().map(str::to_owned)).collect();
                let configured = pi_ai.get_untracked().map(|(_, _, profiles)| profiles).unwrap_or_default();
                let catalog_offered = rows.iter().any(|row| row["settingsNs"] == "llm-pi-ai");
                let choices = rows.iter().filter_map(|row| {
                    let id = row["provider"].as_str()?;
                    if row["settingsNs"] != "llm-pi-ai" || configured.contains_key(id) || row["declared"] == true {
                        return None;
                    }
                    Some((id.to_owned(), row["displayName"].as_str().unwrap_or(id).to_owned()))
                }).collect();
                view! { <PiAiAddProviderCard state revision taken catalog_offered catalog=choices finished/> }.into_any()
            })}
            <button type="button" class="st-addProvider" disabled=move || provider_editor.with(Option::is_some) || !pi_ai.with(|row| row.as_ref().is_some_and(|(writable, _, _)| *writable)) on:click=move |_| {
                if let Some((true, revision, _)) = pi_ai.get_untracked() {
                    provider_editor.set(Some((None, Value::Null, revision)));
                }
            }>{plus_icon(16)}<span>{move || copy("add")}</span></button>
        </div>
    }
}

fn preset_title_case(id: &str) -> String {
    let mut chars = id.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

fn preset_guide_key(id: &str, key: &str) -> String {
    format!("guide{}{key}", preset_title_case(id))
}

fn preset_guide_plain(text: &str) -> String {
    text.lines()
        .map(|line| {
            let line = line.strip_prefix("### ").unwrap_or(line);
            line.strip_prefix("> ").unwrap_or(line)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn preset_has_guide(id: &str) -> bool {
    matches!(id, "standard" | "ptc" | "minimal" | "cordis")
}

#[component]
fn AgentPresetCard(
    state: ShellState,
    row: crate::webclient::settings::AgentPresetRow,
) -> impl IntoView {
    let id = row.id.clone();
    let localized_key = format!(
        "preset{}Name",
        id.chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_default()
            + &id[1..]
    );
    let description_key = format!(
        "preset{}Description",
        id.chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_default()
            + &id[1..]
    );
    let name = row.name.clone().unwrap_or_else(|| {
        settings_copy(
            &state.locale.get_untracked(),
            "settings.agentPreset",
            &localized_key,
        )
    });
    let description = row.description.clone().unwrap_or_else(|| {
        settings_copy(
            &state.locale.get_untracked(),
            "settings.agentPreset",
            &description_key,
        )
    });
    let default = row.is_default;
    let name_title = name.clone();
    let has_guide = preset_has_guide(&id);
    view! {
        <article class="st-presetCard" data-preset=id.clone()>
            <div class="st-presetBody"><header class="st-presetHeader"><span class="st-presetIdentity"><h3 class="st-presetName" title=name_title>{name}</h3><span class=move || if default { "st-presetDefault st-presetBadgeSolid" } else { "st-presetDefault" }>{move || if default { settings_copy(&state.locale.get(), "settings.agentPreset", "inUse") } else { settings_copy(&state.locale.get(), "settings.agentPreset", "builtInGroup") }}</span></span><code class="st-presetId" title=id.clone()>{id.clone()}</code></header><p class="st-presetDescription">{description}</p></div>
            <footer class="st-presetFooter">
                {has_guide.then(|| {
                    let explanation_preset=id.clone();
                    let usage_preset=id.clone();
                    view! {
                        <>
                        <button type="button" class="st-textButton" on:click={let preset=explanation_preset.clone(); move |_| state.preset_guide.set(Some((preset.clone(), "explanation".to_owned())))}>{move || settings_copy(&state.locale.get(), "settings.agentPreset", "modeExplanation")}</button>
                        <button type="button" class="st-textButton" on:click={let preset=usage_preset.clone(); move |_| state.preset_guide.set(Some((preset.clone(), "usage".to_owned())))}>{move || settings_copy(&state.locale.get(), "settings.agentPreset", "howToUse")}</button>
                        </>
                    }
                })}
                <button type="button" class="st-iconOnlyButton" aria-label=move || settings_copy(&state.locale.get(), "settings.agentPreset", "view") on:click={
                    let preset=id.clone();
                    move |_| {
                        let preset=preset.clone();
                        let controller=state.settings_controller.get_value();
                        wasm_bindgen_futures::spawn_local(async move {
                            match controller.read_agent_preset(&preset).await {
                                Ok(())=>{publish_settings_snapshot(state);state.preset_dialog_open.set(true);}
                                Err(error)=>state.notice.set(Some(error.message)),
                            }
                        });
                    }
                }>{external_icon(14)}</button>
            </footer>
        </article>
    }
}

#[component]
fn AgentPresetsSettingsSection(state: ShellState) -> impl IntoView {
    let saving = RwSignal::new(false);
    let viewed = RwSignal::new(None::<BrowserAgentPresetDocument>);
    let read_only = Memo::new(move |_| {
        state
            .settings_snapshot
            .with(|snapshot| snapshot.presets.is_none())
    });
    let rows = Memo::new(move |_| {
        state.settings_snapshot.with(|snapshot| {
            snapshot
                .presets
                .iter()
                .flat_map(|roster| &roster.presets)
                .cloned()
                .map(|row| BrowserAgentPresetRow {
                    id: row.id,
                    name: row.name,
                    description: row.description,
                    order: row.order,
                    broken: row.broken,
                    is_default: row.is_default,
                })
                .collect()
        })
    });
    let on_load = Callback::new(move |_| {
        let controller = state.settings_controller.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = controller.load_agent_presets().await;
            publish_settings_snapshot(state);
        });
    });
    let on_make_default = Callback::new(move |preset: String| {
        saving.set(true);
        let controller = state.settings_controller.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(error) = controller.make_agent_preset_default(&preset, None).await {
                controller.record_preset_error(error.message);
            } else if let Some(roster) = controller.snapshot().presets {
                let rows: Vec<_> = roster
                    .presets
                    .into_iter()
                    .map(|row| PresetRow {
                        label: row.name.unwrap_or_else(|| row.id.clone()),
                        id: row.id,
                        description: row.description,
                        broken: row.broken,
                        is_default: row.is_default,
                    })
                    .collect();
                if let Some(default) = rows.iter().find(|row| row.is_default) {
                    state.selected_preset.set(default.id.clone());
                }
                state.presets.set(rows);
            }
            publish_settings_snapshot(state);
            let _ = saving.try_set(false);
        });
    });
    let on_view = Callback::new(move |preset: String| {
        let controller = state.settings_controller.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match controller.read_agent_preset(&preset).await {
                Ok(()) => {
                    let document = controller.snapshot().preset_document.map(|document| {
                        BrowserAgentPresetDocument {
                            agent_preset: document.agent_preset,
                            content: document.content,
                            name: document.name,
                            description: document.description,
                        }
                    });
                    let _ = viewed.try_set(document);
                }
                Err(error) => controller.record_preset_error(error.message),
            }
            publish_settings_snapshot(state);
        });
    });
    view! {
        <AgentPresetSettingsCards
            rows=Signal::from(rows)
            developer_tools=Signal::derive(|| true)
            saving=Signal::derive(move || saving.get())
            error=Signal::derive(move || state.settings_snapshot.with(|snapshot| snapshot.preset_error.clone()))
            locale=Signal::derive(move || state.locale.get())
            viewed_document=Signal::derive(move || viewed.get())
            on_load=on_load
            on_make_default=on_make_default
            on_view=on_view
            on_close_view=Callback::new(move |_| viewed.set(None))
            on_start_creator=Callback::new(move |_| {
                state.selected_preset.set("cordis".to_owned());
                open_session_draft(state, None);
            })
            on_close_settings=Callback::new(move |_| state.settings_open.set(false))
            read_only=Signal::from(read_only)
        />
    }
}

/// One inventory entry reshaped as the bundle card the oracle's Installed tab
/// renders: the Host this clone runs against exposes `pluginInventory/list`
/// but no persistent manager, so each composed entry lists as its own package
/// with a single component row. When the Host does expose `pluginManager`,
/// its bundle answers replace this projection wholesale.
fn plugin_inventory_package(entry: &Value) -> Value {
    let module = entry
        .get("moduleName")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let meta = entry.get("meta").cloned().unwrap_or(Value::Null);
    json!({
        "name": module,
        "installed": true,
        "enabled": plugin_bool(entry, "enabled"),
        "official": false,
        "listedByDefault": true,
        "meta": meta,
        "rows": [{
            "entryId": entry.get("entryId").cloned().unwrap_or(Value::Null),
            "rowId": module,
            "moduleName": module,
            "meta": meta,
        }],
    })
}

async fn load_plugins_inventory(state: ShellState) {
    state.plugins_loading.set(true);
    state.plugins_error.set(false);
    let inventory = unary_call("pluginInventory/list", json!({})).await;
    let Ok(inventory) = inventory else {
        state.plugins_error.set(true);
        state.plugins_bundles.set(Some(Vec::new()));
        state.plugins_entries.set(Vec::new());
        state.plugins_loading.set(false);
        return;
    };
    let inventory_entries = inventory
        .get("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    state.plugins_agent_presets.set(
        inventory
            .get("agentPresets")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    );
    let management = inventory
        .get("managementAvailable")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    state.plugins_management_available.set(Some(management));
    if !management {
        state.plugins_entries.set(inventory_entries);
        state.plugins_bundles.set(Some(Vec::new()));
        state.plugins_loading.set(false);
        return;
    }
    let bundles = unary_call("pluginManager/listBundles", json!({})).await;
    let plugins = unary_call("pluginManager/listPlugins", json!({})).await;
    match (bundles, plugins) {
        (Ok(Value::Array(bundle_rows)), Ok(Value::Array(plugin_rows))) => {
            state.plugins_bundles.set(Some(bundle_rows));
            state.plugins_entries.set(plugin_rows);
        }
        (Ok(Value::Array(bundle_rows)), Ok(_)) => {
            state.plugins_bundles.set(Some(bundle_rows));
            state.plugins_entries.set(Vec::new());
        }
        _ => {
            let mut rows = inventory_entries.clone();
            if rows.is_empty() {
                rows = inventory
                    .get("agentPresets")
                    .and_then(Value::as_array)
                    .and_then(|presets| {
                        presets
                            .iter()
                            .find(|preset| plugin_bool(preset, "isDefault"))
                            .or_else(|| presets.first())
                    })
                    .and_then(|preset| preset.get("rows"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
            }
            state.plugins_entries.set(rows.clone());
            state
                .plugins_bundles
                .set(Some(rows.iter().map(plugin_inventory_package).collect()));
        }
    }
    state.plugins_loading.set(false);
}

fn automation_text(entry: &Value, key: &str) -> String {
    entry
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn automation_status(entry: &Value) -> &str {
    entry
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("active")
}

fn automation_title(entry: &Value) -> String {
    let title = automation_text(entry, "title");
    if title.trim().is_empty() {
        automation_text(entry, "id")
    } else {
        title
    }
}

fn automation_prompt(entry: &Value) -> String {
    automation_text(entry, "prompt")
}

fn automation_next_run(entry: &Value) -> String {
    automation_text(entry, "scheduledAt")
}

fn automation_frequency(entry: &Value, locale: &str) -> String {
    match entry.get("kind").and_then(Value::as_str).unwrap_or("at") {
        "after" => copy_value(locale, "schedule.manager:frequency.once"),
        "at" => copy_value(locale, "schedule.manager:frequency.once"),
        "daily" => copy_value(locale, "schedule.manager:rule.daily"),
        "weekly" => copy_value(locale, "schedule.manager:rule.weekly"),
        "every" => copy_value(locale, "schedule.manager:host.interval"),
        "cron" | "rrule" => copy_value(locale, "schedule.manager:frequency.hostCustom"),
        _ => copy_value(locale, "schedule.manager:frequency.once"),
    }
}

async fn load_automation_catalog(state: ShellState) {
    state.automation_loading.set(true);
    state.automation_error.set(false);
    match unary_call("schedule/catalog", json!({})).await {
        Ok(value) => {
            let rows = if let Some(rows) = value.as_array() {
                rows.clone()
            } else {
                value
                    .get("records")
                    .or_else(|| value.get("items"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            state
                .automation_records
                .set(rows.into_iter().take(256).collect());
        }
        Err(error) => {
            if error.contains("expected value") || error.contains("server response") {
                state.automation_records.set(Vec::new());
            } else {
                state.automation_error.set(true);
            }
        }
    }
    state.automation_loading.set(false);
}

fn spawn_automation_reload(state: ShellState) {
    wasm_bindgen_futures::spawn_local(async move {
        load_automation_catalog(state).await;
    });
}

fn open_automation_page(state: ShellState) {
    state.plugins_main_open.set(false);
    state.settings_open.set(false);
    state.automation_main_open.set(true);
    state.automation_error.set(false);
    spawn_automation_reload(state);
}

fn automation_open_manual(state: ShellState) {
    state.automation_create_menu_open.set(false);
    state.automation_selected_id.set(None);
    state.automation_manual_open.set(true);
    if state
        .automation_manual_frequency
        .get_untracked()
        .trim()
        .is_empty()
    {
        state.automation_manual_frequency.set("once".to_owned());
    }
}

fn automation_default_start() -> (String, String) {
    let date = js_sys::Date::new_0();
    date.set_time(date.get_time() + 3_600_000.0);
    (
        format!(
            "{}/{:02}/{:02}",
            date.get_full_year(),
            date.get_month() + 1,
            date.get_date()
        ),
        format!(
            "{:02}:{:02}:{:02}",
            date.get_hours(),
            date.get_minutes(),
            date.get_seconds()
        ),
    )
}

fn automation_system_zone_label() -> String {
    let zone = resolved_browser_client_time_zone().unwrap_or_else(|_| "UTC".to_owned());
    let offset_minutes = -js_sys::Date::new_0().get_timezone_offset();
    let sign = if offset_minutes < 0.0 { '-' } else { '+' };
    let absolute = offset_minutes.abs() as u32;
    let offset = format!("UTC{sign}{:02}:{:02}", absolute / 60, absolute % 60);
    let name = match zone.as_str() {
        "America/Los_Angeles" => "Pacific Time".to_owned(),
        "America/New_York" => "Eastern Time".to_owned(),
        "America/Chicago" => "Central Time".to_owned(),
        "America/Denver" => "Mountain Time".to_owned(),
        "UTC" => return "UTC (system)".to_owned(),
        _ => zone
            .rsplit('/')
            .next()
            .unwrap_or(zone.as_str())
            .replace('_', " "),
    };
    format!("{offset} · {name} (system)")
}

fn automation_manual_timing(kind: &str) -> Value {
    match kind {
        "every" => json!({"kind":"every","every_seconds":86400}),
        "weekly" => {
            json!({"kind":"weekly","weekly":{"time":"09:00:00","time_zone":"UTC","weekdays":[1]}})
        }
        "once" => json!({"kind":"after","after_seconds":3600}),
        _ => json!({"kind":"daily","daily":{"time":"09:00:00","time_zone":"UTC"}}),
    }
}

fn spawn_automation_create(state: ShellState) {
    wasm_bindgen_futures::spawn_local(async move {
        let title = state
            .automation_manual_title
            .get_untracked()
            .trim()
            .to_owned();
        let prompt = state
            .automation_manual_prompt
            .get_untracked()
            .trim()
            .to_owned();
        if title.is_empty()
            || prompt.is_empty()
            || state.automation_action_pending.get_untracked().is_some()
        {
            return;
        }
        state
            .automation_action_pending
            .set(Some("create".to_owned()));
        let timing = automation_manual_timing(&state.automation_manual_frequency.get_untracked());
        let result = unary_call(
            "schedule/create",
            json!({"request":{"title":title,"prompt":prompt,"timing":timing,"target":{"kind":"new_once"}}}),
        )
        .await;
        state.automation_action_pending.set(None);
        match result {
            Ok(entry) => {
                state.automation_manual_open.set(false);
                state.automation_manual_title.set(String::new());
                state.automation_manual_prompt.set(String::new());
                state
                    .automation_selected_id
                    .set(entry.get("id").and_then(Value::as_str).map(str::to_owned));
                state.automation_tab.set("all".to_owned());
                load_automation_catalog(state).await;
            }
            Err(error) => state.notice.set(Some(error)),
        }
    });
}

fn spawn_automation_update_active(state: ShellState, id: String, active: bool) {
    wasm_bindgen_futures::spawn_local(async move {
        if state.automation_action_pending.get_untracked().is_some() {
            return;
        }
        state.automation_action_pending.set(Some(id.clone()));
        let result = unary_call(
            "schedule/edit",
            json!({"request":{"action":"update","id":id,"patch":{"active":active}}}),
        )
        .await;
        state.automation_action_pending.set(None);
        match result {
            Ok(_) => load_automation_catalog(state).await,
            Err(error) => state.notice.set(Some(error)),
        }
    });
}

fn spawn_automation_delete(state: ShellState, id: String) {
    wasm_bindgen_futures::spawn_local(async move {
        if state.automation_action_pending.get_untracked().is_some() {
            return;
        }
        state.automation_action_pending.set(Some(id.clone()));
        let result = unary_call(
            "schedule/edit",
            json!({"request":{"action":"delete","id":id}}),
        )
        .await;
        state.automation_action_pending.set(None);
        match result {
            Ok(_) => {
                state.automation_selected_id.set(None);
                load_automation_catalog(state).await;
            }
            Err(error) => state.notice.set(Some(error)),
        }
    });
}

fn spawn_automation_run(state: ShellState, id: String) {
    wasm_bindgen_futures::spawn_local(async move {
        if state.automation_action_pending.get_untracked().is_some() {
            return;
        }
        state.automation_action_pending.set(Some(id.clone()));
        let result = unary_call("schedule/run", json!({"request":{"id":id}})).await;
        state.automation_action_pending.set(None);
        match result {
            Ok(_) => load_automation_catalog(state).await,
            Err(error) => state.notice.set(Some(error)),
        }
    });
}

fn automation_prefill_new_session(state: ShellState, prompt: Option<String>) {
    if let Some(prompt) = prompt {
        let existing = state.draft.get_untracked();
        let prompt = if existing.trim().is_empty() {
            prompt
        } else {
            format!("{}\n\n{}", existing.trim_end(), prompt)
        };
        state.draft.set(prompt.clone());
        if let Some(element) = composer_input_element() {
            element.set_text_content(Some(&prompt));
        }
    }
    open_session_draft(state, None);
}

fn schedule_empty_illustration() -> impl IntoView {
    view! {
        <svg class="atm-emptyIllustration" width="170" height="170" viewBox="0 0 170 170" fill="none" aria-hidden="true" focusable="false">
          <path d="M163.819 97.9382C163.819 126.572 144.48 135.329 115.847 135.329C87.2129 135.329 60.1276 126.572 60.1276 97.9382C60.1276 69.3047 101.003 46.0927 129.637 46.0927C158.27 46.0927 163.819 69.3047 163.819 97.9382Z" fill="var(--dsw-alias-illustration-background)"/>
          <path d="M9.49521 88.6735C20.8278 111.218 39.5801 110.429 62.2137 99.0519C84.8474 87.6748 102.791 70.018 91.4589 47.4731C80.1263 24.9282 38.6291 22.8935 15.9955 34.2706C-6.63818 45.6478 -1.83735 66.1286 9.49521 88.6735Z" fill="var(--dsw-alias-illustration-background)"/>
          <path d="M25.2636 34.442C24.727 29.8132 28.0445 25.6258 32.6733 25.0893L101.373 17.126C106.002 16.5895 110.189 19.9069 110.726 24.5358L120.107 105.466C120.643 110.095 117.326 114.282 112.697 114.818L43.9972 122.782C39.3684 123.318 35.181 120.001 34.6445 115.372L25.2636 34.442Z" fill="var(--dsw-alias-illustration-backing)"/>
          <path d="M40.169 25.1368C40.169 20.477 43.9466 16.6995 48.6064 16.6995H117.766C122.426 16.6995 126.204 20.477 126.204 25.1368V106.609C126.204 111.268 122.426 115.046 117.766 115.046H48.6064C43.9466 115.046 40.169 111.268 40.169 106.609V25.1368Z" fill="var(--dsw-alias-illustration-surface)"/>
          <path d="M110.258 44.9883V50.3516H72.0831V44.9883H110.258Z" fill="var(--dsw-alias-illustration-detail)"/>
          <path d="M110.258 63.2803V68.6436H72.0831V63.2803H110.258Z" fill="var(--dsw-alias-illustration-detail)"/>
          <path d="M91.171 81.5713V86.9346H72.0831V81.5713H91.171Z" fill="var(--dsw-alias-illustration-detail)"/>
          <path d="M56.1124 43.4998H64.0964V51.4838H56.1124V43.4998Z" fill="var(--dsw-alias-illustration-detail)"/>
          <path d="M56.1124 61.97H64.0964V69.954H56.1124V61.97Z" fill="var(--dsw-alias-illustration-detail)"/>
          <path d="M56.1124 80.2607H64.0964V88.2448H56.1124V80.2607Z" fill="var(--dsw-alias-illustration-detail)"/>
          <path d="M126.205 148.002C126.205 149.615 105.321 150.923 79.5592 150.923C53.7973 150.923 32.9132 149.615 32.9132 148.002C32.9132 146.388 53.7973 145.08 79.5592 145.08C105.321 145.08 126.205 146.388 126.205 148.002Z" fill="var(--dsw-alias-illustration-shadow)"/>
          <path d="M149.05 98.8527C149.05 112.66 137.857 123.853 124.05 123.853C110.242 123.853 99.0496 112.66 99.0496 98.8527C99.0496 85.0455 110.242 73.8527 124.05 73.8527C137.857 73.8527 149.05 85.0455 149.05 98.8527Z" fill="var(--dsw-alias-illustration-detail)"/>
          <path d="M144.192 98.8529C144.192 109.978 135.174 118.997 124.049 118.997C112.923 118.997 103.905 109.978 103.905 98.8529C103.905 87.7278 112.923 78.709 124.049 78.709C135.174 78.709 144.192 87.7278 144.192 98.8529Z" fill="var(--dsw-alias-illustration-inset)"/>
          <path d="M125.124 86.7281L125.123 99.2824L134.923 104.132L132.824 108.375L122.76 103.395C121.309 102.677 120.39 101.197 120.39 99.5782L120.389 86.7275L125.124 86.7281Z" fill="var(--dsw-alias-illustration-detail)"/>
        </svg>
    }
}

fn recommendation_glyph(id: &str) -> AnyView {
    let paths = match id {
        "dailyBrief" => {
            "<path data-fill='' d='M5 14A5 5 0 0 1 15 14Z'/><path d='M2.5 14H17.5'/><path d='M6.5 17H13.5'/><path d='M10 4.75V6.75'/><path d='M3.92 7.92L5.19 9.19'/><path d='M16.08 7.92L14.81 9.19'/>"
        }
        "weeklyReview" => {
            "<path data-fill='' d='M5 4.5H15A2 2 0 0 1 17 6.5V15A2 2 0 0 1 15 17H5A2 2 0 0 1 3 15V6.5A2 2 0 0 1 5 4.5Z'/><path d='M3 8.5H17'/><path d='M7 2.75V6'/><path d='M13 2.75V6'/><path d='M7.5 12.75L9.25 14.5L12.75 11'/>"
        }
        "issueScan" => {
            "<circle data-fill='' cx='10' cy='10' r='7'/><circle cx='10' cy='10' r='1.75' fill='currentColor' stroke='none'/>"
        }
        "pluginCompat" => {
            "<path data-fill='' d='M4.5 6.5H7A2 2 0 1 1 11 6.5H13.5A1 1 0 0 1 14.5 7.5V10A2 2 0 1 1 14.5 14V16.5A1 1 0 0 1 13.5 17.5H4.5A1 1 0 0 1 3.5 16.5V7.5A1 1 0 0 1 4.5 6.5Z'/><path d='M6.5 12.25L8.25 14L11.5 10.5'/>"
        }
        "topicTracking" => {
            "<path data-fill='' d='M4.5 3.5H15.5A2 2 0 0 1 17.5 5.5V14.5A2 2 0 0 1 15.5 16.5H4.5A2 2 0 0 1 2.5 14.5V5.5A2 2 0 0 1 4.5 3.5Z'/><path data-fill='' d='M5.5 6.75H9.25V10.25H5.5Z'/><path d='M11.75 7H14.5'/><path d='M11.75 10H14.5'/><path d='M5.5 13.25H14.5'/>"
        }
        "branchCleanup" => {
            "<circle data-fill='' cx='6' cy='4.5' r='2'/><circle data-fill='' cx='6' cy='15.5' r='2'/><circle data-fill='' cx='14' cy='6.5' r='2'/><path d='M6 6.5V13.5'/><path d='M14 8.5V9A4.5 4.5 0 0 1 9.5 13.5H6'/>"
        }
        "weather" => {
            "<path d='M10.43 8.12A3 3 0 1 0 6.62 10.37'/><path d='M7.5 1.9V3.1'/><path d='M1.9 7.5H3.1'/><path d='M3.54 3.54L4.39 4.39'/><path d='M11.46 3.54L10.61 4.39'/><path d='M3.54 11.46L4.39 10.61'/><path data-fill='' d='M7 16.5H14.5A3 3 0 0 0 14.5 10.5A4.5 4.5 0 0 0 6.2 12.4A2.1 2.1 0 0 0 7 16.5Z'/>"
        }
        _ => {
            "<path d='M7.5 10H12.5'/><path data-fill='' d='M6 4.5H7.5V15.5H6A1.5 1.5 0 0 1 4.5 14V6A1.5 1.5 0 0 1 6 4.5Z'/><path data-fill='' d='M14 4.5H12.5V15.5H14A1.5 1.5 0 0 0 15.5 14V6A1.5 1.5 0 0 0 14 4.5Z'/><path d='M4.5 7H3A1 1 0 0 0 2 8V12A1 1 0 0 0 3 13H4.5'/><path d='M15.5 7H17A1 1 0 0 1 18 8V12A1 1 0 0 1 17 13H15.5'/>"
        }
    };
    view! { <svg class="atm-tileGlyph" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" inner_html=paths></svg> }.into_any()
}

#[component]
fn AutomationTasksPage(state: ShellState) -> impl IntoView {
    let recommendations = [
        "dailyBrief",
        "weeklyReview",
        "issueScan",
        "pluginCompat",
        "topicTracking",
        "branchCleanup",
        "weather",
        "workout",
    ];
    view! {
      <section class="atm-page" aria-label=move || copy_value(&state.locale.get(), "schedule.manager:title") data-testid="task-manager-page">
        <div class="atm-listPane"><div class="atm-pageScroll"><div class="atm-pageContent">
          <div class="atm-pageHeading">
            <h1 tabindex="-1">{move || copy_value(&state.locale.get(), "schedule.manager:title")}</h1>
            <div class="atm-creationActions"><span class="atm-createGroup" role="group" aria-label=move || copy_value(&state.locale.get(), "schedule.manager:host.create")>
              <button type="button" class="st-primaryButton atm-headerAction atm-createPrimary" on:click=move |_| automation_prefill_new_session(state, Some(copy_value(&state.locale.get(), "schedule.manager:host.createPrompt")))><span class="atm-buttonIcon">{plus_icon(13)}</span>{move || copy_value(&state.locale.get(), "schedule.manager:new.action")}</button>
              <button type="button" class="st-primaryButton atm-createMore" aria-label=move || copy_value(&state.locale.get(), "schedule.manager:host.createMethod") aria-haspopup="menu" aria-expanded=move || state.automation_create_menu_open.get().to_string() on:click=move |_| state.automation_create_menu_open.update(|open| *open = !*open)><span class="atm-buttonIcon">{chevron_down_icon(12)}</span></button>
              {move || state.automation_create_menu_open.get().then(|| view! {
                <div class="atm-createMenu" role="menu">
                  <button type="button" role="menuitem" class="atm-createMenuItem" on:click=move |_| { state.automation_create_menu_open.set(false); automation_prefill_new_session(state, Some(copy_value(&state.locale.get(), "schedule.manager:host.createPrompt"))); }><span class="atm-createMenuIcon">{reference_session_icon(14)}</span><span class="atm-createMenuLabel">{copy_value(&state.locale.get(), "schedule.manager:host.chatCreate")}</span></button>
                  <button type="button" role="menuitem" class="atm-createMenuItem" on:click=move |_| automation_open_manual(state)><span class="atm-createMenuIcon">{edit_icon(14)}</span><span class="atm-createMenuLabel">{copy_value(&state.locale.get(), "schedule.manager:host.manualCreate")}</span></button>
                </div>
              })}
            </span></div>
          </div>
          <div class="atm-filters"><div class="atm-filterTabs" role="group" aria-label=move || copy_value(&state.locale.get(), "schedule.manager:statusFilter.label")>
            {["active","paused","ended","all"].into_iter().map(|tab| {
              let key = if tab == "all" { "statusFilter.all" } else { match tab { "active"=>"status.active", "paused"=>"status.paused", _=>"status.ended" } };
              view! { <button type="button" class=move || if state.automation_tab.get() == tab { "atm-filterTab atm-filterTabActive" } else { "atm-filterTab" } aria-pressed=move || (state.automation_tab.get() == tab).to_string() on:click=move |_| state.automation_tab.set(tab.to_owned())>{move || copy_value(&state.locale.get(), &format!("schedule.manager:{key}"))}</button> }
            }).collect_view()}
          </div></div>
          <div class="atm-searchTools"><div class="atm-searchField">
            <span class="atm-searchIcon">{search_icon(14)}</span>
            <input type="search" aria-label=move || copy_value(&state.locale.get(), "schedule.manager:search.label") placeholder=move || copy_value(&state.locale.get(), "schedule.manager:search.placeholder") prop:value=move || state.automation_search.get() on:input=move |event| state.automation_search.set(event_target_value(&event))/>
            {move || (!state.automation_search.get().is_empty()).then(|| view! { <button type="button" class="atm-searchClear" aria-label=move || copy_value(&state.locale.get(), "schedule.manager:search.clear") on:click=move |_| state.automation_search.set(String::new())>{close_icon(14)}</button> })}
          </div></div>
          {move || {
            let locale = state.locale.get();
            let tab = state.automation_tab.get();
            let query = state.automation_search.get().to_lowercase();
            let rows = state.automation_records.get().into_iter()
              .filter(|entry| tab == "all" || automation_status(entry) == tab)
              .filter(|entry| query.is_empty() || automation_title(entry).to_lowercase().contains(&query) || automation_prompt(entry).to_lowercase().contains(&query))
              .collect::<Vec<_>>();
            if state.automation_loading.get() && rows.is_empty() {
              return view! { <div class="atm-notice" role="status"><p>{copy_value(&locale, "schedule.manager:list.loading")}</p></div> }.into_any();
            }
            if state.automation_error.get() {
              return view! { <div class="atm-notice" role="alert"><p>{copy_value(&locale, "schedule.manager:list.error")}</p><button type="button" class="st-outlineButton" on:click=move |_| spawn_automation_reload(state)>{copy_value(&locale, "schedule.manager:list.retry")}</button></div> }.into_any();
            }
            let empty_key = if !state.automation_search.get().trim().is_empty() { "list.noMatches" } else { match tab.as_str() { "paused"=>"list.emptyPaused", "ended"=>"list.emptyInactive", "active"=>"list.emptyActive", _=>"list.empty" } };
            let show_recommendations = rows.is_empty() && state.automation_search.get().trim().is_empty() && matches!(tab.as_str(), "active" | "all");
            view! {
              <div class=if show_recommendations { "atm-list atm-listWithRecommendations" } else { "atm-list" }>
                {rows.is_empty().then(|| view! {
                  <div class="atm-empty" role="status">
                    {schedule_empty_illustration()}
                    <h2>{copy_value(&locale, &format!("schedule.manager:{empty_key}"))}</h2>
                    <button type="button" class="st-outlineButton atm-emptyAction" on:click=move |_| automation_open_manual(state)>{copy_value(&locale, "schedule.manager:empty.action")}</button>
                  </div>
                })}
                {show_recommendations.then(|| view! {
                  <section class="atm-recommendations" aria-label=copy_value(&locale, "schedule.manager:recommend.heading")>
                    <h2 class="atm-recommendationsHeading">{copy_value(&locale, "schedule.manager:recommend.heading")}</h2>
                    <ul class="atm-recommendationGrid">
                      {recommendations.into_iter().map(|id| {
                        let title = copy_value(&locale, &format!("schedule.manager:recommend.{id}.title"));
                        let title_label = title.clone();
                        let prompt = copy_value(&locale, &format!("schedule.manager:recommend.{id}.prompt"));
                        view! {
                          <li><button type="button" class="atm-recommendation" aria-label=title_label on:click=move |_| automation_prefill_new_session(state, Some(prompt.clone()))>
                            <span class="atm-tile">{recommendation_glyph(id)}<span class="atm-tilePlus">{plus_icon(18)}</span></span>
                            <span class="atm-recommendationContent"><span class="atm-recommendationTitle">{title}</span><span class="atm-recommendationDetails"><span class="atm-recommendationDescription">{copy_value(&locale, &format!("schedule.manager:recommend.{id}.description"))}</span><span class="atm-recommendationWhen">{clock_icon(14)}{copy_value(&locale, &format!("schedule.manager:recommend.{id}.schedule"))}</span></span></span>
                          </button></li>
                        }
                      }).collect_view()}
                    </ul>
                  </section>
                })}
                <ul class="atm-listRows" aria-label=copy_value(&locale, "schedule.manager:list.label")>
                  {rows.into_iter().map(|entry| {
                    let title = automation_title(&entry);
                    let status = automation_status(&entry).to_owned();
                    let mut metadata = vec![automation_frequency(&entry, &locale)];
                    if status != "active" { metadata.insert(0, copy_value(&locale, &format!("schedule.manager:status.{status}"))); }
                    if status == "active" {
                      let next = automation_next_run(&entry);
                      if !next.is_empty() { metadata.push(format!("{}{next}", copy_value(&locale, "schedule.manager:list.nextPrefix"))); }
                    }
                    let title_label = title.clone();
                    let row_id = automation_text(&entry, "id");
                    let click_id = row_id.clone();
                    let selected = state.automation_selected_id.get().as_deref() == Some(row_id.as_str());
                    view! { <li><button type="button" class=if selected { "atm-row atm-rowSelected" } else { "atm-row" } data-status=status.clone() aria-label=title_label aria-expanded=selected.to_string() on:click=move |_| { state.automation_manual_open.set(false); state.automation_selected_id.set(Some(click_id.clone())); }>{clock_icon(16)}<span class="atm-rowContent"><span class="atm-rowTitle">{title}</span><span class="atm-rowSummary">{metadata.join(" · ")}</span></span></button></li> }
                  }).collect_view()}
                </ul>
              </div>
            }.into_any()
          }}
        </div></div></div>
        {move || {
          let locale = state.locale.get();
          if state.automation_manual_open.get() {
            return view! {
              <aside class="atm-detail" aria-label=copy_value(&locale, "schedule.manager:host.manualCreate")>
                <div class="atm-detailTabsBar"><h2 class="atm-createTitle">{copy_value(&locale, "schedule.manager:host.manualCreate")}</h2><button type="button" class="st-dialogClose atm-detailIconButton" aria-label=copy_value(&locale, "schedule.manager:host.closeCreate") on:click=move |_| state.automation_manual_open.set(false)>{close_icon(16)}</button></div>
                <div class="atm-detailScroll">
                  <fieldset class="atm-taskEditor">
                    <label class="atm-editorField">{copy_value(&locale, "schedule.manager:detail.name")}<input type="text" maxlength="120" aria-required="true" prop:value=move || state.automation_manual_title.get() on:input=move |event| state.automation_manual_title.set(event_target_value(&event)) placeholder=copy_value(&locale, "schedule.manager:detail.namePlaceholder")/></label>
                    <label class="atm-editorField">{copy_value(&locale, "schedule.manager:detail.instruction")}<textarea class="atm-instruction" aria-required="true" prop:value=move || state.automation_manual_prompt.get() on:input=move |event| state.automation_manual_prompt.set(event_target_value(&event)) placeholder=copy_value(&locale, "schedule.manager:detail.instructionPlaceholder")></textarea></label>
                    <div class="atm-ruleRows">
                      <span class="atm-ruleRowMenu"><button type="button" class="atm-ruleValue"><span class="atm-ruleLabel">{copy_value(&locale, "schedule.manager:host.target")}</span><span class="atm-ruleValueFace"><span class="atm-ruleCurrent">{copy_value(&locale, "schedule.manager:host.targetNewOnce")}</span>{chevron_down_icon(14)}</span></button></span>
                      <span class="atm-ruleRowMenu"><button type="button" class="atm-ruleValue"><span class="atm-ruleLabel">{copy_value(&locale, "schedule.manager:host.project")}</span><span class="atm-ruleValueFace"><span class="atm-ruleCurrent">{copy_value(&locale, "workspace:defaultWorkspace")}</span>{chevron_down_icon(14)}</span></button></span>
                    </div>
                    <section class="atm-editorField" aria-label=copy_value(&locale, "schedule.manager:rule.title")><h3>{copy_value(&locale, "schedule.manager:rule.title")}</h3><div class="atm-ruleRows">
                      <span class="atm-ruleRowMenu"><button type="button" class="atm-ruleValue"><span class="atm-ruleLabel">{copy_value(&locale, "schedule.manager:rule.repeat")}</span><span class="atm-ruleValueFace"><span class="atm-ruleCurrent">{move || copy_value(&state.locale.get(), match state.automation_manual_frequency.get().as_str() { "daily"=>"schedule.manager:rule.daily", "weekly"=>"schedule.manager:rule.weekly", "every"=>"schedule.manager:rule.everyHours", _=>"schedule.manager:rule.once" })}</span>{chevron_down_icon(14)}</span></button></span>
                      <div class="atm-ruleRow"><span class="atm-ruleLabel">{copy_value(&locale, "schedule.manager:timing.date")}</span><button type="button" class="atm-ruleInput atm-ruleControl atm-pickerTrigger" aria-label=copy_value(&locale, "schedule.manager:timing.date")><span>{automation_default_start().0}</span>{calendar_icon(14)}</button></div>
                      <div class="atm-ruleRow"><span class="atm-ruleLabel">{copy_value(&locale, "schedule.manager:timing.time")}</span><button type="button" class="atm-ruleInput atm-ruleControl atm-pickerTrigger" aria-label=copy_value(&locale, "schedule.manager:timing.time")><span>{automation_default_start().1}</span>{clock_icon(14)}</button></div>
                      <span class="atm-ruleRowMenu"><button type="button" class="atm-ruleValue"><span class="atm-ruleLabel">{copy_value(&locale, "schedule.manager:timing.zone")}</span><span class="atm-ruleValueFace"><span class="atm-ruleCurrent">{automation_system_zone_label()}</span>{chevron_down_icon(14)}</span></button></span>
                    </div></section>
                  </fieldset>
                </div>
                <footer class="atm-saveFooter"><span class="atm-saveNotice"></span><button type="button" class="st-outlineButton atm-saveDiscard" on:click=move |_| state.automation_manual_open.set(false)>{copy_value(&locale, "schedule.manager:rule.cancel")}</button><button type="button" class="st-primaryButton atm-saveCreate" disabled=move || state.automation_manual_title.get().trim().is_empty() || state.automation_manual_prompt.get().trim().is_empty() || state.automation_action_pending.get().is_some() on:click=move |_| spawn_automation_create(state)>{move || copy_value(&state.locale.get(), if state.automation_action_pending.get().is_some() { "schedule.manager:host.creating" } else { "schedule.manager:host.create" })}</button></footer>
              </aside>
            }.into_any();
          }
          let Some(selected_id) = state.automation_selected_id.get() else {
            return view! { <span hidden></span> }.into_any();
          };
          let Some(entry) = state.automation_records.get().into_iter().find(|entry| automation_text(entry, "id") == selected_id) else {
            return view! { <span hidden></span> }.into_any();
          };
          let title = automation_title(&entry);
          let status = automation_status(&entry).to_owned();
          let prompt = automation_prompt(&entry);
          let next = automation_next_run(&entry);
          let pause_id = selected_id.clone();
          let run_id = selected_id.clone();
          let delete_id = selected_id.clone();
          let active = status == "active";
          view! {
            <aside class="atm-detail" aria-label=copy_value(&locale, "schedule.manager:detail.label")>
              <div class="atm-detailHead"><h2>{title}</h2><button type="button" class="st-dialogClose" aria-label=copy_value(&locale, "schedule.manager:detail.close") on:click=move |_| state.automation_selected_id.set(None)>{close_icon(16)}</button></div>
              <div class="atm-detailMeta"><span data-status=status.clone()>{copy_value(&locale, &format!("schedule.manager:status.{status}"))}</span>{(!next.is_empty()).then(|| view! { <span>{copy_value(&locale, "schedule.manager:detail.nextRun")}{" "}{next.clone()}</span> })}</div>
              <div class="atm-detailPrompt">{prompt}</div>
              <div class="atm-detailActions">
                <button type="button" class="st-outlineButton" disabled=move || state.automation_action_pending.get().is_some() on:click=move |_| spawn_automation_update_active(state, pause_id.clone(), !active)>{copy_value(&locale, if active { "schedule.manager:host.pause" } else { "schedule.manager:host.resume" })}</button>
                <button type="button" class="st-outlineButton" disabled=move || state.automation_action_pending.get().is_some() on:click=move |_| spawn_automation_run(state, run_id.clone())>{copy_value(&locale, "schedule.manager:host.run")}</button>
                <button type="button" class="st-outlineButton atm-danger" disabled=move || state.automation_action_pending.get().is_some() on:click=move |_| spawn_automation_delete(state, delete_id.clone())>{copy_value(&locale, "schedule.manager:delete.action")}</button>
              </div>
            </aside>
          }.into_any()
        }}
      </section>
    }
}

fn spawn_plugins_reload(state: ShellState) {
    wasm_bindgen_futures::spawn_local(async move {
        load_plugins_inventory(state).await;
    });
}

fn open_plugins_page(state: ShellState) {
    state.automation_main_open.set(false);
    state.plugins_main_open.set(true);
    state.plugins_tab.set("installed".to_owned());
    state.plugins_selected.set(None);
    state.plugins_more_open.set(false);
    state.plugins_add_menu_open.set(false);
    state.plugins_notice.set(None);
    spawn_plugins_reload(state);
}

/// Oracle `pluginManager/setBundleEnabled` consumption with the per-row
/// `setPluginEnabled` fallback the inventory-only Host shape needs: a host
/// without bundle management still answers entry-scoped enablement, so the
/// toggle must not die with the bundle call.
async fn plugin_apply_enablement(package: &Value, enabled: bool) -> Result<(), String> {
    let name = package
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let bundle_result = unary_call(
        "pluginManager/setBundleEnabled",
        json!({"name": name, "enabled": enabled}),
    )
    .await;
    if bundle_result.is_ok() {
        return Ok(());
    }
    let mut last_error = bundle_result.err();
    let mut applied = false;
    let rows = package
        .get("rows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for row in &rows {
        let Some(id) = row.get("entryId").and_then(Value::as_str) else {
            continue;
        };
        match unary_call(
            "pluginManager/setPluginEnabled",
            json!({"id": id, "enabled": enabled}),
        )
        .await
        {
            Ok(_) => {
                applied = true;
                last_error = None;
            }
            Err(error) => last_error = Some(error),
        }
    }
    if applied || (last_error.is_none() && !rows.is_empty()) {
        Ok(())
    } else {
        Err(last_error.unwrap_or_else(|| "Remote invocation failed".to_owned()))
    }
}

fn spawn_plugin_bundle_toggle(state: ShellState, package: Value, enabled: bool) {
    wasm_bindgen_futures::spawn_local(async move {
        let name = package
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        state.plugins_action_pending.set(Some(name));
        state.plugins_notice.set(None);
        let result = plugin_apply_enablement(&package, enabled).await;
        if let Err(error) = result {
            state.plugins_notice.set(Some(error));
        }
        state.plugins_action_pending.set(None);
        load_plugins_inventory(state).await;
    });
}

fn spawn_plugin_row_toggle(state: ShellState, entry_id: String, enabled: bool) {
    wasm_bindgen_futures::spawn_local(async move {
        state.plugins_action_pending.set(Some(entry_id.clone()));
        state.plugins_notice.set(None);
        let result = unary_call(
            "pluginManager/setPluginEnabled",
            json!({"id": entry_id, "enabled": enabled}),
        )
        .await;
        if let Err(error) = result {
            state.plugins_notice.set(Some(error));
        }
        state.plugins_action_pending.set(None);
        load_plugins_inventory(state).await;
    });
}

fn spawn_plugin_install(state: ShellState, spec: String) {
    wasm_bindgen_futures::spawn_local(async move {
        state.market_installing.set(Some(spec.clone()));
        state.plugins_notice.set(None);
        let result = unary_call("pluginManager/installBundle", json!({"spec": spec})).await;
        if let Err(error) = result {
            state.plugins_notice.set(Some(error));
        }
        state.market_installing.set(None);
        load_plugins_inventory(state).await;
        market_run_search(state).await;
    });
}

/// Oracle `pluginMarket/search` consumption for the Discover tab: the first
/// configured index answers the query, one page of fifty at a time.
async fn market_run_search(state: ShellState) {
    let Some(url) = state.market_selected.get_untracked() else {
        return;
    };
    state.market_loading.set(true);
    state.market_error.set(false);
    let text = state.market_query.get_untracked();
    let result = unary_call(
        "pluginMarket/search",
        json!({
            "url": url,
            "query": {
                "text": text,
                "sort": { "kind": "relevance" },
                "offset": 0,
                "limit": 50,
            },
        }),
    )
    .await;
    match result {
        Ok(value) => {
            state.market_entries.set(
                value
                    .get("entries")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            );
            state.market_total.set(
                value
                    .get("total")
                    .and_then(Value::as_u64)
                    .unwrap_or_default(),
            );
            state
                .market_next_offset
                .set(value.get("nextOffset").and_then(Value::as_u64));
            state.market_error.set(false);
        }
        Err(_) => {
            state.market_entries.set(Vec::new());
            state.market_error.set(true);
        }
    }
    state.market_loading.set(false);
}

fn spawn_market_load(state: ShellState) {
    if state.market_loading.get_untracked() || state.market_indexes.get_untracked().is_some() {
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        state.market_loading.set(true);
        state.market_error.set(false);
        match unary_call("pluginMarket/listIndexes", json!({})).await {
            Ok(Value::Array(indexes)) => {
                let first = indexes
                    .iter()
                    .filter_map(|index| index.get("url").and_then(Value::as_str))
                    .next()
                    .map(str::to_owned);
                state.market_selected.set(first);
                state.market_indexes.set(Some(indexes));
                state.market_loading.set(false);
                if state.market_selected.get_untracked().is_some() {
                    market_run_search(state).await;
                }
            }
            Err(error) if error.contains("no active Remote method exports this endpoint") => {
                state.market_indexes.set(Some(Vec::new()));
                state.market_error.set(false);
                state.market_loading.set(false);
            }
            _ => {
                state.market_indexes.set(Some(Vec::new()));
                state.market_error.set(true);
                state.market_loading.set(false);
            }
        }
    });
}

fn spawn_market_reload(state: ShellState) {
    state.market_indexes.set(None);
    state.market_entries.set(Vec::new());
    state.market_selected.set(None);
    spawn_market_load(state);
}

fn plugin_hidden_bundle(name: &str) -> bool {
    matches!(
        name,
        "@deepseek-ai/dsh-base"
            | "@deepseek-ai/dsh-web-app"
            | "@deepseek-ai/dsh-headless"
            | "@deepseek-ai/dsh-sdk-app"
            | "@deepseek-ai/dsh-acp-app"
            | "@deepseek-ai/dsh-sdk-minimal"
            | "@deepseek-ai/dsh-experimental-tool-worktree"
            | "@deepseek-ai/dsh-cua-mcp"
    )
}

fn plugin_more_bundle(name: &str) -> bool {
    matches!(
        name,
        "@deepseek-ai/dsh-experimental-inspector-profile"
            | "@deepseek-ai/dsh-cua-bundle"
            | "@deepseek-ai/dsh-timeline"
            | "@deepseek-ai/dsh-experimental-terminal-bundle"
            | "@deepseek-ai/dsh-experimental-cot-translation-bundle"
            | "@deepseek-ai/dsh-experimental-session-search"
            | "@deepseek-ai/dsh-experimental-session-titles-bundle"
            | "@deepseek-ai/dsh-experimental-badge-skill-bundle"
            | "@deepseek-ai/dsh-experimental-ralph-bundle"
            | "@deepseek-ai/dsh-deepseek-chat-import"
            | "@deepseek-ai/dsh-subagent-codex"
            | "@deepseek-ai/dsh-subagent-claude-code"
    )
}

fn plugin_bundle_rank(name: &str) -> usize {
    match name {
        "@deepseek-ai/dsh-experimental-voice-input-bundle" => 0,
        "@deepseek-ai/dsh-experimental-plugin-market-bundle" => 1,
        "@deepseek-ai/dsh-experimental-auto-review" => 2,
        "@deepseek-ai/dsh-experimental-inspector-profile" => 4,
        "@deepseek-ai/dsh-cua-bundle" => 5,
        "@deepseek-ai/dsh-timeline" => 6,
        "@deepseek-ai/dsh-experimental-terminal-bundle" => 7,
        "@deepseek-ai/dsh-experimental-cot-translation-bundle" => 8,
        "@deepseek-ai/dsh-experimental-session-search" => 9,
        "@deepseek-ai/dsh-experimental-session-titles-bundle" => 10,
        "@deepseek-ai/dsh-experimental-badge-skill-bundle" => 11,
        "@deepseek-ai/dsh-experimental-ralph-bundle" => 12,
        "@deepseek-ai/dsh-deepseek-chat-import" => 13,
        "@deepseek-ai/dsh-subagent-codex" => 14,
        "@deepseek-ai/dsh-subagent-claude-code" => 15,
        _ => 3,
    }
}

fn plugin_bool(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn plugin_catalog_official(name: &str) -> bool {
    matches!(
        name,
        "@deepseek-ai/dsh-experimental-voice-input-bundle"
            | "@deepseek-ai/dsh-experimental-plugin-market-bundle"
            | "@deepseek-ai/dsh-experimental-auto-review"
            | "@deepseek-ai/dsh-experimental-inspector-profile"
            | "@deepseek-ai/dsh-cua-bundle"
            | "@deepseek-ai/dsh-timeline"
            | "@deepseek-ai/dsh-experimental-terminal-bundle"
            | "@deepseek-ai/dsh-experimental-cot-translation-bundle"
            | "@deepseek-ai/dsh-experimental-session-search"
            | "@deepseek-ai/dsh-experimental-session-titles-bundle"
            | "@deepseek-ai/dsh-experimental-badge-skill-bundle"
            | "@deepseek-ai/dsh-experimental-ralph-bundle"
            | "@deepseek-ai/dsh-deepseek-chat-import"
            | "@deepseek-ai/dsh-subagent-codex"
            | "@deepseek-ai/dsh-subagent-claude-code"
            | "@deepseek-ai/dsh-experimental-forge-bundle"
            | "@deepseek-ai/dsh-experimental-liveshare"
    )
}

fn plugin_bundle_official(package: &Value) -> bool {
    plugin_bool(package, "official")
        || package
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(plugin_catalog_official)
}

fn plugin_experimental_bundle(name: &str) -> bool {
    matches!(
        name,
        "@deepseek-ai/dsh-cua-bundle"
            | "@deepseek-ai/dsh-cua-mcp"
            | "@deepseek-ai/dsh-timeline"
            | "@deepseek-ai/dsh-experimental-terminal-bundle"
            | "@deepseek-ai/dsh-experimental-voice-input-bundle"
            | "@deepseek-ai/dsh-experimental-auto-review"
            | "@deepseek-ai/dsh-experimental-inspector-profile"
            | "@deepseek-ai/dsh-experimental-forge-bundle"
            | "@deepseek-ai/dsh-experimental-tool-worktree"
            | "@deepseek-ai/dsh-experimental-cot-translation-bundle"
            | "@deepseek-ai/dsh-experimental-session-search"
            | "@deepseek-ai/dsh-experimental-session-titles-bundle"
            | "@deepseek-ai/dsh-experimental-badge-skill-bundle"
            | "@deepseek-ai/dsh-experimental-ralph-bundle"
            | "@deepseek-ai/dsh-experimental-plugin-market-bundle"
            | "@deepseek-ai/dsh-experimental-liveshare"
            | "@deepseek-ai/dsh-deepseek-chat-import"
    )
}

/// Exact oracle PluginArtworkDefault connector artwork for packages whose
/// manifest carries no icon; shipped optional bundles normally carry data-URI
/// artwork and render through `<img>` instead.
fn plugin_default_artwork(size: u32) -> AnyView {
    view! { <svg width=size height=size viewBox="0 0 36 36" fill="none" aria-hidden="true"><path d="M24.6294 8.63696C26.2862 8.63705 27.6294 9.98016 27.6294 11.637V12.7825C27.6292 14.4391 26.2861 15.7824 24.6294 15.7825H23.4839C22.6519 15.7825 21.5454 16.3459 21.5454 17.1778V18.1573C21.5454 18.7757 22.216 19.1966 22.8345 19.1965H24.6294C26.2861 19.1965 27.6292 20.5398 27.6294 22.1965V23.9924C27.6292 25.6491 26.2861 26.9924 24.6294 26.9924H22.8345C21.1778 26.9924 19.8347 25.649 19.8345 23.9924V22.1965C19.8345 21.7148 19.4957 21.2327 19.014 21.2327H16.4792C15.7975 21.2327 15.3374 22.0061 15.3374 22.6877V23.8333C15.3373 25.49 13.9942 26.8333 12.3374 26.8333H11.1919C9.53509 26.8333 8.19198 25.49 8.19189 23.8333V22.6877C8.19189 21.0309 9.53504 19.6877 11.1919 19.6877H12.3374C13.1964 19.6877 14.3999 19.0959 14.3999 18.2369V16.0185C14.3999 14.9518 15.2646 14.0872 16.3312 14.0872H19.435C20.0596 14.0872 20.484 13.4071 20.4839 12.7825V11.637C20.4839 9.98011 21.827 8.63696 23.4839 8.63696H24.6294ZM13.4116 11.2468C13.4116 12.6882 12.2431 13.8567 10.8018 13.8567C9.36037 13.8567 8.19189 12.6882 8.19189 11.2468C8.19189 9.80544 9.36037 8.63696 10.8018 8.63696C12.2431 8.63696 13.4116 9.80544 13.4116 11.2468Z" fill="url(#dsh-plugin-default-art)"/><defs><linearGradient id="dsh-plugin-default-art" x1="15.1481" y1="9.94188" x2="15.1481" y2="13.6375" gradientUnits="userSpaceOnUse"><stop stop-color="#54ECE7"/><stop offset="1" stop-color="#658EFF"/></linearGradient></defs></svg> }.into_any()
}

fn plugin_package_artwork(package: &Value, size: u32) -> AnyView {
    if let Some(icon) = package
        .get("meta")
        .and_then(|meta| meta.get("icon"))
        .and_then(Value::as_str)
    {
        view! { <img class="pg-packageImage" src=icon width=size height=size alt=""/> }.into_any()
    } else {
        plugin_default_artwork(size)
    }
}

fn plugin_text(value: Option<&Value>, locale: &str, fallback: &str) -> String {
    let Some(value) = value else {
        return fallback.to_owned();
    };
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    value
        .get(locale)
        .or_else(|| value.get("en"))
        .and_then(Value::as_str)
        .or_else(|| {
            value
                .as_object()
                .and_then(|object| object.values().find_map(Value::as_str))
        })
        .unwrap_or(fallback)
        .to_owned()
}

fn plugin_package_title(package: &Value, locale: &str) -> String {
    let fallback = package
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    plugin_text(
        package.get("meta").and_then(|meta| meta.get("title")),
        locale,
        fallback,
    )
}

fn plugin_package_description(package: &Value, locale: &str) -> String {
    let fallback = package
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default();
    plugin_text(
        package.get("meta").and_then(|meta| meta.get("description")),
        locale,
        fallback,
    )
}

fn plugin_row_title(row: &Value, locale: &str) -> String {
    let fallback = row
        .get("moduleName")
        .and_then(Value::as_str)
        .or_else(|| row.get("rowId").and_then(Value::as_str))
        .unwrap_or_default();
    plugin_text(
        row.get("meta").and_then(|meta| meta.get("title")),
        locale,
        fallback,
    )
}

fn plugin_row_live<'a>(row: &Value, entries: &'a [Value]) -> Option<&'a Value> {
    let entry_id = row.get("entryId").and_then(Value::as_str)?;
    entries
        .iter()
        .find(|entry| entry.get("entryId").and_then(Value::as_str) == Some(entry_id))
}

fn plugin_row_enabled(row: &Value, entries: &[Value]) -> bool {
    plugin_row_live(row, entries)
        .map(|entry| plugin_bool(entry, "enabled"))
        .unwrap_or(false)
}

fn plugin_rows_running(package: &Value, entries: &[Value]) -> bool {
    package
        .get("rows")
        .and_then(Value::as_array)
        .is_some_and(|rows| rows.iter().any(|row| plugin_row_enabled(row, entries)))
}

fn plugin_listed_packages(state: ShellState) -> Vec<Value> {
    let entries = state.plugins_entries.get();
    let mut packages = state
        .plugins_bundles
        .get()
        .unwrap_or_default()
        .into_iter()
        .filter(|package| {
            let name = package
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            !plugin_hidden_bundle(name)
                && (package.get("listedByDefault").and_then(Value::as_bool) != Some(false)
                    || plugin_bool(package, "enabled")
                    || plugin_bool(package, "installed")
                    || plugin_rows_running(package, &entries))
                && (plugin_bool(package, "installed")
                    || plugin_bundle_official(package)
                    || package.get("error").is_some())
        })
        .collect::<Vec<_>>();
    packages.sort_by_key(|package| {
        plugin_bundle_rank(
            package
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        )
    });
    packages
}

fn plugin_package_card(state: ShellState, package: Value) -> impl IntoView {
    let locale = state.locale;
    let name = package
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let title = plugin_package_title(&package, &locale.get_untracked());
    let description = plugin_package_description(&package, &locale.get_untracked());
    let enabled = plugin_bool(&package, "enabled");
    let beta = plugin_experimental_bundle(&name);
    let beta_label = settings_copy(&locale.get_untracked(), "pluginManager", "statusBeta");
    let artwork = plugin_package_artwork(&package, 36);
    let click_name = name.clone();
    let toggle_package = package.clone();
    let toggle_label = copy_format(
        &locale.get_untracked(),
        "pluginManager:enableToggle",
        &[("name", title.clone())],
    );
    let open_label = copy_format(
        &locale.get_untracked(),
        "pluginManager:openDetail",
        &[("name", title.clone())],
    );
    let rows = package
        .get("rows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let has_error = package.get("error").is_some_and(|error| !error.is_null());
    let all_rows_detached = rows
        .iter()
        .all(|row| row.get("entryId").is_none_or(Value::is_null));
    let any_row_failed = rows.iter().any(|row| {
        row.get("phase").and_then(Value::as_str) == Some("failed")
            || row.get("fiberPhase").and_then(Value::as_str) == Some("failed")
    });
    let status = if enabled && has_error && all_rows_detached {
        "not-running"
    } else if has_error || (enabled && any_row_failed) {
        "problem"
    } else if enabled {
        "running"
    } else {
        "disabled"
    };
    view! {
        <li class="pg-card pg-cardLink" data-plugin-package=name.clone() data-plugin-status=status>
            <div class="pg-cardHead">
                <span class="pg-artwork" aria-hidden="true">{artwork}</span>
                <div class="pg-cardMain">
                    <div class="pg-cardTitleRow">
                        <button type="button" class="pg-cardTitle pg-cardOpen" aria-label=open_label on:click=move |_| state.plugins_selected.set(Some(click_name.clone()))>{title}</button>
                        {beta.then(|| view!{<span class="pg-statusTag" data-tone="info">{beta_label.clone()}</span>})}
                    </div>
                    <span class="pg-cardDescription">{description}</span>
                </div>
                <div class="pg-cardEnd">
                    <button type="button" role="switch" class="pg-switch" aria-checked=enabled.to_string() aria-label=toggle_label disabled=move || state.plugins_action_pending.get().is_some() on:click=move |_| spawn_plugin_bundle_toggle(state, toggle_package.clone(), !enabled)><span class="pg-switchThumb"></span></button>
                </div>
            </div>
        </li>
    }
}

fn market_entry_install_spec(entry: &Value) -> Option<String> {
    let versions = entry.get("versions").and_then(Value::as_array)?;
    let default_version = entry.get("defaultVersion").and_then(Value::as_str);
    let pick = if let Some(default_version) = default_version {
        versions
            .iter()
            .find(|version| version.get("version").and_then(Value::as_str) == Some(default_version))
    } else {
        versions.first()
    };
    pick.and_then(|version| {
        version
            .get("install")
            .and_then(|install| install.get("spec"))
            .and_then(Value::as_str)
    })
    .map(str::to_owned)
    .or_else(|| {
        let name = entry.get("name").and_then(Value::as_str)?;
        let version = default_version.or_else(|| {
            versions
                .first()
                .and_then(|row| row.get("version"))
                .and_then(Value::as_str)
        })?;
        Some(format!("{name}@{version}"))
    })
}

fn market_entry_row(state: ShellState, entry: Value) -> impl IntoView {
    let locale = state.locale;
    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let title = plugin_text(entry.get("title"), &locale.get_untracked(), &name);
    let description = plugin_text(entry.get("description"), &locale.get_untracked(), "");
    let version = entry
        .get("defaultVersion")
        .and_then(Value::as_str)
        .or_else(|| {
            entry
                .get("versions")
                .and_then(Value::as_array)
                .and_then(|versions| versions.first())
                .and_then(|row| row.get("version"))
                .and_then(Value::as_str)
        })
        .unwrap_or_default()
        .to_owned();
    let status = entry
        .get("installation")
        .and_then(|installation| installation.get("status"))
        .and_then(Value::as_str)
        .unwrap_or("not-installed")
        .to_owned();
    let icon = entry.get("icon").and_then(Value::as_str).map(str::to_owned);
    let spec = market_entry_install_spec(&entry);
    let version_tag = copy_format(
        &locale.get_untracked(),
        "pluginManager:versionTag",
        &[("version", version.clone())],
    );
    let action_state = state;
    view! {
        <li class="mk-entry" data-market-entry=name.clone()>
            <span class="pg-artwork mk-artwork" aria-hidden="true">{match icon {
                Some(source) => view! { <img class="mk-icon" src=source alt=""/> }.into_any(),
                None => view! { {plugin_icon(30)} }.into_any(),
            }}</span>
            <span class="mk-entryText">
                <span class="mk-entryTitleRow"><span class="pg-cardTitle">{title}</span><span class="mk-version">{version_tag}</span></span>
                <span class="pg-cardDescription">{description}</span>
            </span>
            {move || {
                let locale = locale.get();
                match status.as_str() {
                    "installed" | "provided" => {
                        let status_key = if status == "provided" { "statusProvided" } else { "statusInstalled" };
                        let status_text = settings_copy(&locale, "pluginMarket", status_key);
                        let status_data = status.clone();
                        view! {
                            <span class="mk-status" data-status=status_data>{status_text}</span>
                        }.into_any()
                    }
                    _ => {
                        let installing = state.market_installing.get().is_some();
                        let label_key = if status == "update-available" { "update" } else { "install" };
                        let spec = spec.clone();
                        view! {
                            <button type="button" class="st-outlineButton mk-install" disabled=installing on:click=move |_| {
                                if let Some(spec) = spec.clone() {
                                    spawn_plugin_install(action_state, spec);
                                }
                            }>{settings_copy(&locale, "pluginMarket", label_key)}</button>
                        }.into_any()
                    }
                }
            }}
        </li>
    }
}

fn plugin_market_discover(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
        <div class="pg-tabPanel pg-discover" role="tabpanel">
            {move || (state.market_indexes.get().is_none_or(|indexes| !indexes.is_empty())).then(|| view! {
            <div class="mk-toolbar">
                <input type="search" class="mk-search" placeholder=move || settings_copy(&locale.get(), "pluginMarket", "search") aria-label=move || settings_copy(&locale.get(), "pluginMarket", "search")
                    prop:value=move || state.market_query.get()
                    on:input=move |event| {
                        state.market_query.set(event_target_value(&event));
                        let state = state;
                        wasm_bindgen_futures::spawn_local(async move {
                            market_run_search(state).await;
                        });
                    }/>
                <button type="button" class="st-outlineButton pg-toolbarButton" disabled=move || state.market_loading.get() on:click=move |_| spawn_market_reload(state)><span class="pg-toolbarIcon">{refresh_icon(13)}</span><span>{move || settings_copy(&locale.get(), "pluginMarket", "refresh")}</span></button>
            </div>
            })}
            {move || {
                if state.market_loading.get() && state.market_entries.get().is_empty() {
                    return view! { <div class="pg-loading" role="status">{state_dot("ongoing")}<span>{move || settings_copy(&locale.get(), "pluginMarket", "loading")}</span></div> }.into_any();
                }
                if state.market_error.get() {
                    return view! { <div class="pg-failure"><p role="alert">{state_dot("error")}{move || settings_copy(&locale.get(), "pluginManager", "error")}</p><button type="button" class="st-outlineButton" on:click=move |_| spawn_market_reload(state)>{move || settings_copy(&locale.get(), "pluginMarket", "retry")}</button></div> }.into_any();
                }
                if state.market_indexes.get().is_some_and(|indexes| indexes.is_empty()) {
                    return view! {
                        <div class="mk-empty">
                            <span class="mk-emptyArtwork" aria-hidden="true">{plugin_default_artwork(48)}</span>
                            <p class="mk-emptyTitle">{move || settings_copy(&locale.get(), "pluginMarket", "emptyTitle")}</p>
                            <p class="mk-emptyDescription">{move || settings_copy(&locale.get(), "pluginMarket", "emptyDescription")}</p>
                            <button type="button" class="st-primaryButton mk-emptyAction" on:click=move |_| { state.plugins_install_spec.set(String::new()); state.plugins_install_open.set(true); }>{plus_icon(13)}{move || settings_copy(&locale.get(), "pluginMarket", "addFirstSource")}</button>
                        </div>
                    }.into_any();
                }
                let entries = state.market_entries.get();
                if entries.is_empty() && !state.market_loading.get() {
                    return view! { <p class="pg-empty">{move || settings_copy(&locale.get(), "pluginMarket", "noMatches")}</p> }.into_any();
                }
                view! {
                    <ul class="pg-cards mk-entries">{entries.into_iter().map(|entry| market_entry_row(state, entry)).collect_view()}</ul>
                }.into_any()
            }}
        </div>
    }
}

#[component]
fn PluginManagerPage(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    let refresh = move |_| spawn_plugins_reload(state);
    view! {
        <section class="pg-page" data-plugin-panel aria-busy=move || state.plugins_loading.get().to_string()>
            <div class="pg-pageBody">
                <header class="pg-moreTop" data-window-drag hidden=move || !state.plugins_more_open.get()>
                    <button type="button" class="pg-moreBack" aria-label=move || settings_copy(&locale.get(), "pluginManager", "backToList") on:click=move |_| state.plugins_more_open.set(false)>{chevron_left_icon(20)}</button>
                    <h1 class="pg-pageTitle">{move || settings_copy(&locale.get(), "pluginManager", "moreTitle")}</h1>
                </header>
                <header class="pg-pageHead" data-window-drag hidden=move || state.plugins_more_open.get()>
                    <div class="pg-pageHeading">
                        <h1 class="pg-pageTitle">{move || settings_copy(&locale.get(), "pluginManager", "title")}</h1>
                        <div class="pg-pageIntro"><span>{move || settings_copy(&locale.get(), "pluginManager", "intro")}</span><button type="button" class="pg-infoButton" aria-label=move || settings_copy(&locale.get(), "pluginManager", "infoLabel")>{info_context_icon(11)}</button></div>
                    </div>
                    <div class="pg-toolbar" hidden=move || state.plugins_tab.get() != "installed">
                        <button type="button" class="st-outlineButton pg-toolbarButton" disabled=move || state.plugins_loading.get() on:click=refresh><span class="pg-toolbarIcon">{refresh_icon(13)}</span><span>{move || settings_copy(&locale.get(), "pluginManager", "refresh")}</span></button>
                        <span class="pg-addGroup" role="group" aria-label=move || settings_copy(&locale.get(), "pluginManager", "addPlugin")>
                            <button type="button" class="st-primaryButton pg-toolbarButton pg-addPrimary" disabled=move || state.plugins_loading.get() aria-label=move || settings_copy(&locale.get(), "pluginManager", "addPlugin") on:click=move |_| { state.plugins_add_menu_open.set(false); state.plugins_install_spec.set(String::new()); state.plugins_install_open.set(true); }><span class="pg-toolbarIcon">{plus_icon(13)}</span><span>{move || settings_copy(&locale.get(), "pluginManager", "addPlugin")}</span></button>
                            <button type="button" class="st-primaryButton pg-addMore" disabled=move || state.plugins_loading.get() aria-label=move || settings_copy(&locale.get(), "pluginManager", "chooseAddMethod") aria-haspopup="menu" aria-expanded=move || state.plugins_add_menu_open.get().to_string() on:click=move |_| state.plugins_add_menu_open.update(|open| *open = !*open)>{chevron_down_icon(12)}</button>
                            {move || state.plugins_add_menu_open.get().then(|| view! {
                                <div class="pg-addMenu" role="menu">
                                    <button type="button" role="menuitem" class="pg-addMenuItem" on:click=move |_| { state.plugins_add_menu_open.set(false); state.plugins_install_spec.set(String::new()); state.plugins_install_open.set(true); }>
                                        {download_icon(14)}
                                        <span class="pg-addMenuCopy"><span>{move || settings_copy(&locale.get(), "pluginManager", "installExisting")}</span><span class="pg-addMenuDescription">{move || settings_copy(&locale.get(), "pluginManager", "installExistingDescription")}</span></span>
                                    </button>
                                </div>
                            })}
                        </span>
                    </div>
                    <div class="pg-pageTabs" data-plugin-header-part="tabs">
                        <div class="pg-segmentedTabs" role="tablist" data-size="sm" aria-label=move || settings_copy(&locale.get(), "pluginManager", "tabsLabel")>
                            <span class="pg-segmentedIndicator" class:pg-segmentedIndicatorDiscover=move || state.plugins_tab.get() == "discover" aria-hidden="true"></span>
                            <button type="button" role="tab" id="pg-tab-installed" aria-controls="pg-panel-installed" tabindex=move || if state.plugins_tab.get() == "installed" { "0" } else { "-1" } aria-selected=move || (state.plugins_tab.get() == "installed").to_string() class="pg-segmentedTab" on:click=move |_| { state.plugins_tab.set("installed".to_owned()); state.plugins_selected.set(None); }>{move || settings_copy(&locale.get(), "pluginManager", "installedTab")}</button>
                            <button type="button" role="tab" id="pg-tab-discover" aria-controls="pg-panel-discover" tabindex=move || if state.plugins_tab.get() == "discover" { "0" } else { "-1" } aria-selected=move || (state.plugins_tab.get() == "discover").to_string() class="pg-segmentedTab" on:click=move |_| { state.plugins_tab.set("discover".to_owned()); state.plugins_selected.set(None); spawn_market_load(state); }>{move || settings_copy(&locale.get(), "pluginMarket", "title")}</button>
                        </div>
                    </div>
                </header>
                {move || {
                    if state.plugins_tab.get() == "discover" {
                        return plugin_market_discover(state).into_any();
                    }
                    if state.plugins_loading.get() && state.plugins_bundles.get().is_none() {
                        return view! { <div class="pg-loading" role="status">{state_dot("ongoing")}<span>{move || settings_copy(&locale.get(), "pluginManager", "loading")}</span></div> }.into_any();
                    }
                    if let Some(selected) = state.plugins_selected.get() {
                        let entries = state.plugins_entries.get();
                        if let Some(package) = plugin_listed_packages(state).into_iter().find(|package| package.get("name").and_then(Value::as_str) == Some(selected.as_str())) {
                            let title = plugin_package_title(&package, &locale.get());
                            let rows = package.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
                            return view! {
                                <div class="pg-detail">
                                    <header class="pg-detailHead"><button type="button" class="pg-backButton" aria-label=move || settings_copy(&locale.get(), "pluginManager", "backToList") on:click=move |_| state.plugins_selected.set(None)>{chevron_icon(18)}</button><div><h2 class="pg-detailTitle">{title}</h2><p class="pg-detailName">{selected.clone()}</p></div></header>
                                    <section class="pg-detailSection"><h3 class="pg-groupTitle">{move || settings_copy(&locale.get(), "pluginManager", "partsLabel")}</h3><ul class="pg-rowList">{rows.into_iter().map(|row| {
                                        let row_title = plugin_row_title(&row, &locale.get());
                                        let description = plugin_text(row.get("meta").and_then(|meta| meta.get("description")), &locale.get(), "");
                                        let enabled = plugin_row_enabled(&row, &entries);
                                        let _phase = plugin_row_live(&row, &entries).and_then(|entry| entry.get("fiberPhase")).and_then(Value::as_str).unwrap_or("pending").to_owned();
                                        let row_entry_id = row.get("entryId").and_then(Value::as_str).map(str::to_owned);
                                        let row_toggle_label = copy_format(&locale.get(), "pluginManager:enableToggle", &[("name", row_title.clone())]);
                                        view! { <li class="pg-pluginRow"><span class="pg-rowArtwork">{plugin_builtin_artwork("subagent",30)}</span><span class="pg-rowText"><span class="pg-rowTitle">{row_title}</span><span class="pg-rowDescription">{description}</span></span><input type="checkbox" class="pg-switch" checked=enabled aria-label=row_toggle_label disabled=move || state.plugins_action_pending.get().is_some() on:change=move |_| {
                                            if let Some(id) = row_entry_id.clone() {
                                                spawn_plugin_row_toggle(state, id, !enabled);
                                            }
                                        }/></li> }
                                    }).collect_view()}</ul></section>
                                </div>
                            }.into_any();
                        }
                    }
                    let packages = plugin_listed_packages(state);
                    let official = packages.iter().filter(|package| plugin_bundle_official(package)).cloned().collect::<Vec<_>>();
                    let mine = packages.iter().filter(|package| !plugin_bundle_official(package)).cloned().collect::<Vec<_>>();
                    let extensions = official.iter().filter(|package| {
                        let name = package.get("name").and_then(Value::as_str).unwrap_or_default();
                        !plugin_more_bundle(name) || plugin_bool(package, "enabled")
                    }).cloned().collect::<Vec<_>>();
                    // The oracle More list contains every eligible official bundle in
                    // optional-bundle rank order; MORE_BUNDLES only decides what the
                    // main list holds back until enabled.
                    let more = official.clone();
                    let offers_more = !more.is_empty();
                    view! {
                        <div class="pg-installedPanel" role="tabpanel">
                            {move || if state.plugins_more_open.get() {
                                view! {
                                    <section class="pg-group pg-moreList" data-plugin-group="more">
                                        <ul class="pg-cards">{more.iter().cloned().map(|package| plugin_package_card(state, package)).collect_view()}</ul>
                                    </section>
                                }.into_any()
                            } else if packages.is_empty() {
                                view! { <p class="pg-empty">{move || settings_copy(&locale.get(), "pluginManager", "empty")}</p> }.into_any()
                            } else {
                                view! {
                                    <section class="pg-group" data-plugin-group="basic"><div class="pg-groupHead"><h3 class="pg-groupTitle">{move || settings_copy(&locale.get(), "pluginManager", "basicTitle")}</h3></div><ul class="pg-cards">
                                        {[
                                            ("subagent", "Subagent", "Set Subagent recursion depth, count, and models."),
                                            ("web-search", "Web search and fetch", "Choose the providers web search and web fetch use."),
                                            ("agent-loop", "Agent loop", "Control how the Agent dispatches tool calls."),
                                            ("shell", "Shell", "Limit how long each command may run and how much it may output."),
                                        ].into_iter().map(|(id,title,description)| view! {
                                            <li class="pg-card pg-cardLink" data-plugin-item=id><div class="pg-cardHead"><span class="pg-artwork" aria-hidden="true">{plugin_builtin_artwork(id,36)}</span><div class="pg-cardMain"><div class="pg-cardTitleRow"><button type="button" class="pg-cardTitle pg-cardOpen">{title}</button></div><span class="pg-cardDescription">{description}</span></div></div></li>
                                        }).collect_view()}
                                    </ul></section>
                                    {(!extensions.is_empty() || offers_more).then(|| view! {
                                        <section class="pg-group" data-plugin-group="extensions"><div class="pg-groupHead"><h3 class="pg-groupTitle">{move || settings_copy(&locale.get(), "pluginManager", "extensionsTitle")}</h3>{offers_more.then(|| view! { <button type="button" class="pg-groupMore" on:click=move |_| { state.plugins_selected.set(None); state.plugins_more_open.set(true); }><span>{move || settings_copy(&locale.get(), "pluginManager", "moreAction")}</span>{chevron_right_icon(14)}</button> })}</div><ul class="pg-cards">{extensions.iter().cloned().map(|package| plugin_package_card(state, package)).collect_view()}</ul></section>
                                    })}
                                    {(!mine.is_empty()).then(|| view! {
                                        <section class="pg-group" data-plugin-group="bundles"><div class="pg-groupHead"><h3 class="pg-groupTitle">{move || settings_copy(&locale.get(), "pluginManager", "bundlesTitle")}</h3></div><ul class="pg-cards">{mine.iter().cloned().map(|package| plugin_package_card(state, package)).collect_view()}</ul></section>
                                    })}
                                }.into_any()
                            }}
                            {move || state.plugins_notice.get().map(|notice| view! { <div class="pg-failure pg-notice"><p role="alert">{state_dot("error")}{notice}</p></div> })}
                            {move || state.plugins_error.get().then(|| view! { <div class="pg-failure"><p role="alert">{state_dot("error")}{move || settings_copy(&locale.get(), "pluginManager", "error")}</p><button type="button" class="st-outlineButton" on:click=move |_| spawn_plugins_reload(state)>{move || settings_copy(&locale.get(), "pluginManager", "retry")}</button></div> })}
                        </div>
                    }.into_any()
                }}
                {move || state.plugins_install_open.get().then(|| {
                    let title = settings_copy(&locale.get(), "pluginManager", "installTitle");
                    view! {
                        <Portal><div class="st-dialogScrim" role="presentation" on:click=move |_| state.plugins_install_open.set(false)><section class="st-presetDialog pg-installDialog" role="dialog" aria-modal="true" aria-label=title.clone() on:click=move |event| event.stop_propagation()>
                            <div class="st-dialogHeader"><h2>{title.clone()}</h2><button type="button" class="st-dialogClose" aria-label=settings_copy(&locale.get(),"pluginManager","close") on:click=move |_| state.plugins_install_open.set(false)>{close_icon(18)}</button></div>
                            <div class="pg-installBody">
                                <input type="text" class="mk-search pg-installInput" autofocus aria-label=settings_copy(&locale.get(),"pluginManager","installSpecLabel") placeholder=settings_copy(&locale.get(),"pluginManager","installSpecPlaceholder") prop:value=move || state.plugins_install_spec.get() on:input=move |event| state.plugins_install_spec.set(event_target_value(&event))/>
                                <div class="pg-installActions">
                                    <button type="button" class="st-outlineButton" on:click=move |_| state.plugins_install_open.set(false)>{move || settings_copy(&locale.get(), "pluginManager", "cancel")}</button>
                                    <button type="button" class="st-primaryButton" disabled=move || state.plugins_install_spec.get().trim().is_empty() || state.market_installing.get().is_some() on:click=move |_| {
                                        let spec = state.plugins_install_spec.get_untracked().trim().to_owned();
                                        if !spec.is_empty() {
                                            state.plugins_install_open.set(false);
                                            spawn_plugin_install(state, spec);
                                        }
                                    }>{move || settings_copy(&locale.get(), "pluginManager", "installRun")}</button>
                                </div>
                            </div>
                        </section></div></Portal>
                    }
                })}
            </div>
        </section>
    }
}

#[component]
fn PluginsSettingsSection(state: ShellState) -> impl IntoView {
    if state.plugins_management_available.get_untracked().is_none() {
        spawn_plugins_reload(state);
    }
    view! {
        <div class="st-section st-plugins" data-settings-section-view="plugins">
            <SettingsSectionHeading title=settings_copy(&state.locale.get_untracked(), "pluginManager", "settingsEntry") intro=settings_copy(&state.locale.get_untracked(), "pluginManager", "intro")/>
            <section class="st-pluginEntryCard"><div class="st-pluginEntryText"><h3>{move || settings_copy(&state.locale.get(), "pluginManager", "title")}</h3><p>{move || if state.plugins_management_available.get() == Some(true) { settings_copy(&state.locale.get(), "pluginManager", "intro") } else { settings_copy(&state.locale.get(), "pluginManager", "unavailable") }}</p></div><button type="button" class="st-outlineButton" disabled=move || state.plugins_management_available.get() != Some(true) on:click=move |_| open_plugins_page(state)>{move || settings_copy(&state.locale.get(), "pluginManager", "moreAction")}</button></section>
        </div>
    }
}

#[component]
fn RemoteConnectionSettingsSection(state: ShellState) -> impl IntoView {
    let copied = RwSignal::new(false);
    let copying = RwSignal::new(false);
    let deployment = RwSignal::new(None::<Value>);
    let deployment_loading = RwSignal::new(true);
    let login_url = RwSignal::new(None::<String>);
    let pairing_requests = RwSignal::new(None::<Vec<Value>>);
    let pairing_failed = RwSignal::new(false);
    let pairing_retry = RwSignal::new(0_u32);
    let locale_for_copy = state.locale;
    let link_text = move || {
        if let Some(url) = login_url.get() {
            return url;
        }
        deployment
            .get()
            .and_then(|value| value.get("url").and_then(Value::as_str).map(str::to_owned))
            .or_else(|| web_sys::window().and_then(|window| window.location().origin().ok()))
            .unwrap_or_default()
    };
    let copy_link = move |_| {
        if copying.get_untracked() {
            return;
        }
        let link = link_text();
        if link.is_empty() {
            return;
        }
        copying.set(true);
        if let Some(window) = web_sys::window() {
            let clipboard = window.navigator().clipboard();
            let _ = clipboard.write_text(&link);
        }
        copied.set(true);
        copying.set(false);
    };
    Effect::new(move |_| {
        let retry = pairing_retry.get();
        deployment_loading.set(true);
        pairing_failed.set(false);
        pairing_requests.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            let status = unary_call("remoteConnection/status", json!({"id": null})).await;
            let status_value = status.ok().filter(|value| value.is_object());
            let login_allowed = status_value
                .as_ref()
                .and_then(|value| value.get("loginUrlAllowed"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            deployment.set(status_value);
            deployment_loading.set(false);
            if login_allowed {
                if let Ok(Value::String(url)) =
                    unary_call("remoteConnection/loginUrl", json!({})).await
                {
                    login_url.set(Some(url));
                }
            }
            match unary_call("remoteConnection/pairingRequests", json!({})).await {
                Ok(value) => {
                    let rows = value
                        .get("requests")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    pairing_requests.set(Some(rows));
                }
                Err(_) if retry == 0 => pairing_failed.set(true),
                Err(_) => pairing_failed.set(true),
            }
        });
    });
    let availability = move || {
        deployment
            .get()
            .and_then(|value| {
                value
                    .get("availability")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    };
    let http = move || link_text().starts_with("http:");
    let warning_lines = move || {
        let key = availability();
        if key.is_empty() || key == "available" {
            return Vec::new();
        }
        settings_copy(&state.locale.get(), "remoteConnection", &key)
            .split('\n')
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let copy = move |key: &str| settings_copy(&state.locale.get(), "remoteConnection", key);
    view! {
        <div class="st-section st-remote" data-settings-section-view="remote-connection">
            {move || if deployment_loading.get() {
                view! { <div class="st-remoteLoading" role="status" aria-label=settings_copy(&state.locale.get(), "remoteConnection", "loading")>{state_dot("ongoing")}</div> }.into_any()
            } else {
                view! {
                    <SettingsSectionHeading title=settings_copy(&state.locale.get_untracked(), "remoteConnection", "title") intro="".to_owned()/>
                    {move || if availability() == "available" {
                        view! { <p class="st-remoteIntro">{move || settings_copy(&state.locale.get(), "remoteConnection", "addressDescription")}</p> }.into_any()
                    } else {
                        view! { <div class="st-remoteCaution" role="status"><span class="st-cautionIcon" aria-hidden="true">{warning_icon(18)}</span><div class="st-remoteCautionBody">{move || {
                            let mut lines = warning_lines();
                            let first = if lines.is_empty() { String::new() } else { lines.remove(0) };
                            view! {
                                <p class="st-remoteWarning">{first}</p>
                                {(!lines.is_empty()).then(|| view! { <ol class="st-remoteWarning st-remoteWarningList">{lines.into_iter().map(|line| view!{<li>{line}</li>}).collect_view()}</ol> })}
                            }
                        }}</div></div> }.into_any()
                    }}
                    <section class="st-remoteCard" aria-label=move || settings_copy(&state.locale.get(), "remoteConnection", "addressTitle")>
                        <header class="st-remoteCardHeader"><h3>{move || settings_copy(&state.locale.get(), "remoteConnection", "addressTitle")}</h3></header>
                        <div class="st-remoteAddressRow"><div class="st-remoteLinkPreview"><code class="st-remoteLinkUrl">{link_text}</code></div><button type="button" class="st-outlineButton" disabled=move || copying.get() on:click=copy_link>{move || settings_copy(&state.locale.get(), "remoteConnection", "copyLink")}</button></div>
                        {move || (copied.get() && login_url.get().is_some()).then(|| view! {
                            <div class="st-remoteCaution st-remoteCredentialCaution"><span class="st-cautionIcon" aria-hidden="true">{warning_icon(18)}</span><div class="st-remoteCautionBody">
                                <p class="st-remoteCautionTitle">{move || settings_copy(&state.locale.get(), "remoteConnection", "linkWarningTitle")}</p>
                                <p class="st-remoteWarning">{move || settings_copy(&state.locale.get(), "remoteConnection", "linkWarning")}</p>
                                {http().then(|| view! { <p class="st-remoteWarning">{move || settings_copy(&state.locale.get(), "remoteConnection", "httpWarning")}</p> })}
                            </div></div>
                        })}
                    </section>
                    <section class="st-remoteCard st-pairingCard" aria-label=move || settings_copy(&state.locale.get(), "remoteConnection", "pairing.title")>
                        <header class="st-remoteCardHeader"><h3>{move || settings_copy(&state.locale.get(), "remoteConnection", "pairing.title")}</h3></header>
                        <p class="st-remoteDescription">{move || settings_copy(&state.locale.get(), "remoteConnection", "pairing.description")}</p>
                        {move || {
                            if pairing_failed.get() {
                                view! { <div class="st-pairingNotice"><p class="st-pairingError" role="alert">{move || settings_copy(&state.locale.get(), "remoteConnection", "pairing.readFailed")}</p><button type="button" class="st-outlineButton" on:click=move |_| pairing_retry.update(|retry| *retry += 1)>{move || settings_copy(&state.locale.get(), "remoteConnection", "pairing.retry")}</button></div> }.into_any()
                            } else if pairing_requests.get().is_none() {
                                view! { <div class="st-remoteEmpty" role="status" aria-label=move || settings_copy(&locale_for_copy.get(), "remoteConnection", "pairing.loading")>{state_dot("ongoing")}</div> }.into_any()
                            } else {
                                view! { <div class="st-pairingRequests">{move || pairing_requests.get().unwrap_or_default().into_iter().map(|request| {
                                    let code = request.get("code").and_then(Value::as_str).unwrap_or_default().to_owned();
                                    let grouped = if code.len() > 4 { format!("{} {}", &code[..4], &code[4..]) } else { code };
                                    let source = request.get("sourceIp").and_then(Value::as_str).unwrap_or("").to_owned();
                                    view! { <div class="st-pairingRequest"><div class="st-pairingDetails"><div class="st-pairingIdentity"><span class="st-pairingLabel">{move || settings_copy(&state.locale.get(), "remoteConnection", "pairing.code")}</span><code class="st-pairingCode">{grouped}</code></div><p class="st-pairingSource"><span>{move || settings_copy(&state.locale.get(), "remoteConnection", "pairing.sourceIp")}</span><span>{if source.is_empty() { settings_copy(&state.locale.get(), "remoteConnection", "pairing.sourceIpUnknown") } else { source.clone() }}</span></p></div></div> }
                                }).collect_view()}</div> }.into_any()
                            }
                        }}
                    </section>
                }.into_any()
            }}
        </div>
    }
}

#[component]
fn SettingsModal(state: ShellState) -> impl IntoView {
    let section = Memo::new(move |_| {
        state.settings_snapshot.with(|snapshot| {
            snapshot
                .active_section
                .unwrap_or(SettingsSectionId::General)
        })
    });
    let close = move |_| state.settings_open.set(false);
    let open_document = move |_| {
        let controller = state.settings_controller.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(error) = controller.open_settings_document().await {
                state.notice.set(Some(error.message));
            }
        });
    };
    view! {
        <Show when=move || state.settings_open.get()>
            <Portal>
            <div class="st-overlay" role="presentation">
                <div class="st-mask" aria-hidden="true" on:click=close></div>
                <div class="st-panel" data-modal-root role="dialog" aria-modal="true" aria-labelledby="st-title" data-shortcut-modal="settings" tabindex="-1">
                    <div class="st-navTitle" id="st-title" tabindex="-1"><span class="dsh-contents">{move || settings_copy(&state.locale.get(), "settings", "title")}</span></div>
                    <nav class="st-nav"><div class="st-navList">
                        <SettingsNavButton state=state section=SettingsSectionId::General icon=settings_icon(16).into_any()/>
                        <SettingsNavButton state=state section=SettingsSectionId::Models icon=data_icon(16).into_any()/>
                        <SettingsNavButton state=state section=SettingsSectionId::Plugins icon=personalization_icon(16).into_any()/>
                        <SettingsNavButton state=state section=SettingsSectionId::AgentPresets icon=agent_preset_icon(16).into_any()/>
                        <SettingsNavButton state=state section=SettingsSectionId::RemoteConnection icon=remote_connection_icon(16).into_any()/>
                    </div></nav>
                    <div class="st-header"><div class="st-actions"><button type="button" class="st-openDocument" on:click=open_document>{move || settings_copy(&state.locale.get(), "settings", "openDocument")}</button></div><button type="button" class="st-close" aria-label=move || settings_copy(&state.locale.get(), "settings", "close") on:click=close>{close_icon(14)}<span class="st-hiddenLabel"><span class="dsh-contents">{move || settings_copy(&state.locale.get(), "settings", "close")}</span></span></button></div>
                    <div class="st-options">
                        <Show when=move || state.settings_snapshot.with(|snapshot| snapshot.settings_error.is_some())>
                            <p class="st-error" role="alert">{move || state.settings_snapshot.with(|snapshot| snapshot.settings_error.clone().unwrap_or_default())}</p>
                        </Show>
                        {move || match section.get() {
                            SettingsSectionId::General => view! { <Show when=move || state.settings_snapshot.with(|snapshot| snapshot.settings.is_some()) fallback=move || view! { <p role="status">{move || settings_copy(&state.locale.get(), "settings", "connection.connecting")}</p> }><GeneralSettingsSection state=state/></Show> }.into_any(),
                            SettingsSectionId::Models => view! { <ModelsSettingsSection state=state/> }.into_any(),
                            SettingsSectionId::Plugins => ().into_any(),
                            SettingsSectionId::AgentPresets => view! { <AgentPresetsSettingsSection state=state/> }.into_any(),
                            SettingsSectionId::RemoteConnection => view! { <RemoteConnectionSettingsSection state=state/> }.into_any(),
                            SettingsSectionId::Account => view! { <p class="st-sectionIntro">"Account settings are unavailable while signed out."</p> }.into_any(),
                        }}
                    </div>
                </div>
            </div>
            </Portal>
        </Show>
    }
}

fn pending_interaction_for_session(state: ShellState) -> Option<BrowserPendingInteraction> {
    let session_id = state.session_id.get()?;
    state
        .pending_interactions
        .get()
        .into_iter()
        .filter(|row| row.visible() && row.agent_id() == session_id)
        .max_by_key(BrowserPendingInteraction::precedence)
}

fn lookup_question(state: ShellState, event_id: &str) -> Option<BrowserQuestionInteraction> {
    state
        .pending_interactions
        .get()
        .into_iter()
        .find_map(|row| match row {
            BrowserPendingInteraction::Question(question) if question.event_id == event_id => {
                Some(question)
            }
            _ => None,
        })
}

fn current_question_item(
    question: &BrowserQuestionInteraction,
) -> Option<(usize, QuestionItem, QuestionDraftAnswer)> {
    let index = question
        .index
        .min(question.questions.len().saturating_sub(1));
    Some((
        index,
        question.questions.get(index)?.clone(),
        question.drafts.get(index)?.clone(),
    ))
}

fn continue_question_flow(state: ShellState, event_id: String) {
    let Some(question) = lookup_question(state, &event_id) else {
        return;
    };
    if question.busy.is_some() {
        return;
    }
    let Some((index, _item, draft)) = current_question_item(&question) else {
        return;
    };
    if !draft.completed() {
        update_question(state, &event_id, |question| {
            question.feedback = Some(copy_value(
                &state.locale.get_untracked(),
                "question:error.unanswered",
            ));
        });
        return;
    }
    if index + 1 < question.questions.len() {
        update_question(state, &event_id, |question| {
            question.index += 1;
            question.feedback = None;
        });
    } else if let Ok(answer) = question_answer_value(&question.questions, &question.drafts) {
        settle_question(state, event_id, answer, true);
    }
}

#[component]
fn BrowserApprovalCard(state: ShellState, approval: BrowserApprovalInteraction) -> impl IntoView {
    use dsh_client_ui_approval::browser::{ApprovalCard, approval_answer};
    use dsh_client_ui_approval::units::u124a::locales::copy_for_language;
    let locale = state.locale;
    let event_id = approval.event_id.clone();
    // Oracle `answer` channel: the card locks synchronously and reopens when
    // the settlement attempt fails; the shell-level `answered` fact mirrors the
    // same lifecycle so concurrent paths stay coherent.
    let answer_for = move |decision: ApprovalDecision| {
        let state = state;
        let event_id = event_id.clone();
        approval_answer(move || {
            let state = state;
            let event_id = event_id.clone();
            async move {
                let Some(client_id) = state.remote_event_client_id.get_untracked() else {
                    return Err(());
                };
                let can_answer = state.pending_interactions.get_untracked().iter().any(|row| {
                    matches!(row, BrowserPendingInteraction::Approval(approval) if approval.event_id == event_id && !approval.answered)
                });
                if !can_answer {
                    return Err(());
                }
                state.pending_interactions.update(|rows| {
                    if let Some(BrowserPendingInteraction::Approval(approval)) =
                        rows.iter_mut().find(|row| row.event_id() == event_id)
                    {
                        approval.answered = true;
                    }
                });
                let args =
                    remote_event_result_args(&client_id, &event_id, json!(decision.wire_value()));
                let result =
                    post_remote_event_result(args, current_remote_event_generation_signal()).await;
                if result.is_ok() {
                    remove_pending_interaction(state, &event_id);
                } else {
                    state.pending_interactions.update(|rows| {
                        if let Some(BrowserPendingInteraction::Approval(approval)) =
                            rows.iter_mut().find(|row| row.event_id() == event_id)
                        {
                            approval.answered = false;
                        }
                    });
                }
                result.map_err(|_| ())
            }
        })
    };
    let on_allow = answer_for(ApprovalDecision::AllowedOnce);
    let on_reject = answer_for(ApprovalDecision::Rejected);
    let can_answer_id = approval.event_id.clone();
    let can_answer = UnsyncCallback::new(move |_: ()| {
        state.pending_interactions.get().iter().any(|row| {
            matches!(row, BrowserPendingInteraction::Approval(approval) if approval.event_id == can_answer_id && !approval.answered)
        })
    });
    let request_key = approval.key.clone();
    let reason = approval.reason.clone();
    let tool_name = approval.tool_name.clone();
    let display_reason = approval.display_reason.clone();
    view! {
      {move || {
        let copy = copy_for_language(&locale.get());
        let title = reason.clone().unwrap_or_else(|| copy.escalation(&tool_name));
        let (description, detail) = match display_reason.as_ref().and_then(|display| display.get("kind").and_then(Value::as_str)) {
          Some("markdown") => {
            let text = display_reason.as_ref().expect("display kind checked").get("content").and_then(Value::as_str).unwrap_or_default().to_owned();
            (None, Some(view! { <Markdown source=text/> }.into_any()))
          }
          Some("text") => {
            let text = display_reason.as_ref().expect("display kind checked").get("content").and_then(Value::as_str).unwrap_or_default().to_owned();
            (if text.is_empty() { None } else { Some(text) }, None)
          }
          _ if display_reason.is_some() => {
            let text = localized_text(display_reason.as_ref().expect("checked"), &locale.get()).unwrap_or_default();
            (if text.is_empty() { None } else { Some(text) }, None)
          }
          _ => (None, None),
        };
        let title = description.unwrap_or(title);
        match detail {
          Some(detail) => view! { <ApprovalCard request_key=request_key.clone() title=title detail=detail can_answer=can_answer on_allow=on_allow on_reject=on_reject copy=copy/> }.into_any(),
          None => view! { <ApprovalCard request_key=request_key.clone() title=title can_answer=can_answer on_allow=on_allow on_reject=on_reject copy=copy/> }.into_any(),
        }
      }}
    }
}

#[component]
fn BrowserPlanReviewCard(
    state: ShellState,
    question: BrowserQuestionInteraction,
    review: PlanReview,
) -> impl IntoView {
    let locale = state.locale;
    let event_id = question.event_id.clone();
    Effect::new({
        let event_id = event_id.clone();
        move |_| {
            let now = state.clock_ms.get();
            let Some(current) = lookup_question(state, &event_id) else {
                return;
            };
            if current.busy.is_none()
                && question_countdown_action(
                    current.deadline_ms,
                    current.held,
                    current.engaged,
                    current.focused,
                    now,
                ) == QuestionCountdownAction::Timeout
            {
                reject_question(
                    state,
                    event_id.clone(),
                    "ASK_TIMED_OUT",
                    ASK_TIMED_OUT_MESSAGE,
                );
            }
        }
    });
    let summary = markdown_plain_text(&review.plan, "first-paragraph");
    let title = markdown_plain_text(&review.plan, "first-line");
    let busy_state = state;
    let busy_event_id = event_id.clone();
    let busy_now =
        move || lookup_question(busy_state, &busy_event_id).is_some_and(|row| row.busy.is_some());
    // Oracle PlanReviewOpen identity rule: logged plans key on their invocation, a
    // pending review without one keys on the request. Each identity opens in the
    // right Sidebar exactly once automatically; the link reopens it on demand.
    let preview_identity = match &review.call_id {
        Some(call_id) => format!("call:{call_id}"),
        None => format!("review:{}", question.key),
    };
    let preview_title = if title.is_empty() {
        copy_value(&state.locale.get_untracked(), "plan:preview.title")
    } else {
        title.clone()
    };
    let preview_markdown = review.plan.clone();
    Effect::new({
        let identity = preview_identity.clone();
        let title = preview_title.clone();
        let markdown = preview_markdown.clone();
        move |_| {
            if state
                .plan_previews_opened
                .get()
                .iter()
                .any(|opened| opened == &identity)
            {
                return;
            }
            state.plan_previews_opened.update(|opened| {
                if opened.len() < 64 {
                    opened.push(identity.clone());
                }
            });
            open_plan_preview(state, identity.clone(), title.clone(), markdown.clone());
        }
    });
    let open_preview = {
        let identity = preview_identity.clone();
        let title = preview_title.clone();
        let markdown = preview_markdown.clone();
        move |_| open_plan_preview(state, identity.clone(), title.clone(), markdown.clone())
    };
    view! {
      <div class="prv-frame" data-plan-review=review.call_id.clone()>
        <div class="prv-card">
          <div class="prv-head">
            <span class="prv-icon" aria-hidden="true">{list_icon(16)}</span>
            <div class="prv-titleBlock"><span class="prv-header">{move || copy_value(&locale.get(), "question:plan.header")}</span><span class="prv-title">{if title.is_empty() { review.question.clone() } else { title.clone() }}</span></div>
            <div class="prv-previewActions"><button type="button" class="prv-reviewLink" title=move || copy_value(&locale.get(), "plan:preview.open") aria-label=move || copy_value(&locale.get(), "plan:preview.open") on:click=open_preview>{move || copy_value(&locale.get(), "plan:preview.full")}{chevron_right_icon(14)}</button></div>
          </div>
          <div class="prv-body"><Markdown source=review.plan.clone()/></div>
          <p class="prv-summary">{summary}</p>
          <div class="prv-actions">
            <button type="button" class="dsh-button dsh-button-outline prv-discuss" disabled=busy_now.clone() on:click={
              let id = event_id.clone();
              move |_| {
                let Some(current) = lookup_question(state, &id) else { return };
                if current.call_id.is_some() { hide_question_panel(state, &id) } else { reject_question(state, id.clone(), "ASK_CANCELLED", ASK_CANCELLED_MESSAGE) }
              }
            }>{move || copy_value(&locale.get(), "question:plan.discuss")}</button>
            <button type="button" class="dsh-button dsh-button-primary prv-approve" disabled=busy_now on:click={
              let id = event_id.clone();
              let label = review.approve.label.clone();
              move |_| {
                if let Some(current) = lookup_question(state, &id) {
                  let answer = json!({"answers":[{"id":review.id,"selected":[label.clone()]}]});
                  settle_question(state, id.clone(), answer, current.call_id.is_none());
                }
              }
            }>{move || copy_value(&locale.get(), "question:plan.approve")}</button>
          </div>
        </div>
      </div>
    }
}

#[component]
fn BrowserQuestionCard(state: ShellState, initial: BrowserQuestionInteraction) -> impl IntoView {
    let locale = state.locale;
    let event_id = initial.event_id.clone();
    if let Some(review) = plan_review_of(&initial.questions) {
        return view! { <BrowserPlanReviewCard state=state question=initial review=review/> }
            .into_any();
    }
    Effect::new({
        let event_id = event_id.clone();
        move |_| {
            let now = state.clock_ms.get();
            let Some(current) = lookup_question(state, &event_id) else {
                return;
            };
            if current.busy.is_none()
                && question_countdown_action(
                    current.deadline_ms,
                    current.held,
                    current.engaged,
                    current.focused,
                    now,
                ) == QuestionCountdownAction::Timeout
            {
                reject_question(
                    state,
                    event_id.clone(),
                    "ASK_TIMED_OUT",
                    ASK_TIMED_OUT_MESSAGE,
                );
            }
        }
    });
    view! {
      {move || {
        let Some(question) = lookup_question(state, &event_id) else { return ().into_view().into_any() };
        if question.minimized {
          return view! {
            <div class="qu-frame qu-minimized" data-question-key=question.key.clone()>
              <button type="button" class="qu-nav" aria-label=copy_value(&locale.get(), "question:nav.maximize") on:click={
                let id = event_id.clone();
                move |_| update_question(state, &id, |row| row.minimized = false)
              }>{question_icon(16)}</button>
            </div>
          }.into_any();
        }
        let Some((index, item, draft)) = current_question_item(&question) else { return ().into_view().into_any() };
        let questions_len = question.questions.len();
        let last = index + 1 == questions_len;
        let busy = question.busy.is_some();
        let item_choose = item.clone();
        let item_custom = item.clone();
        let draft_custom = draft.custom.clone();
        let countdown_id = event_id.clone();
        view! {
          <div class="qu-frame" data-question-key=question.key.clone()>
            <div class="qu-card">
              <div class="qu-head">
                <span class="qu-icon" aria-hidden="true">{question_icon(16)}</span>
                <span class="qu-title">{item.header.clone().unwrap_or_else(|| item.question.clone())}</span>
                {move || {
                  let now = state.clock_ms.get();
                  let Some(question) = lookup_question(state, &countdown_id) else {
                    return ().into_view().into_any();
                  };
                  if question.held {
                    return view! { <span class="qu-countdown" data-countdown-state="held">{question_copy(locale_value(&locale.get()), "wait.held")}</span> }.into_any();
                  }
                  if question.continued {
                    return view! { <span class="qu-countdown" data-countdown-state="continued">{question_copy(locale_value(&locale.get()), "wait.continued")}</span> }.into_any();
                  }
                  if let Some(remaining) = question.remaining_ms {
                    let seconds = remaining.saturating_add(999) / 1000.max(0);
                    return view! { <span class="qu-countdown" data-countdown-state="paused">{question_copy(locale_value(&locale.get()), "wait.paused").replace("{seconds}", &seconds.to_string())}</span> }.into_any();
                  }
                  if let Some(deadline) = question.deadline_ms {
                    let seconds = deadline.saturating_sub(now).saturating_add(999) / 1000.max(0);
                    return view! { <span class="qu-countdown" data-countdown-state="running" role="timer">{question_copy(locale_value(&locale.get()), "wait.countdown").replace("{seconds}", &seconds.to_string())}</span> }.into_any();
                  }
                  ().into_view().into_any()
                }}
                <div class="qu-navs">
                  <button type="button" class="qu-nav" aria-label=copy_value(&locale.get(), "question:nav.minimize") on:click={
                    let id = event_id.clone();
                    move |_| update_question(state, &id, |row| row.minimized = true)
                  }>{chevron_icon(14)}</button>
                  <button type="button" class="qu-nav" aria-label=copy_value(&locale.get(), if question.call_id.is_some() { "question:nav.close" } else { "question:nav.cancel" }) on:click={
                    let id = event_id.clone();
                    move |_| {
                      let Some(row) = lookup_question(state, &id) else { return };
                      if row.call_id.is_some() { hide_question_panel(state, &id) } else { reject_question(state, id.clone(), "ASK_CANCELLED", ASK_CANCELLED_MESSAGE) }
                    }
                  }>{close_icon(14)}</button>
                </div>
              </div>
              <div class="qu-body">
                {item.detail.clone().map(|detail| view! { <div class="qu-detail"><Markdown source=detail/></div> })}
                {(!item.options.is_empty()).then(|| view! {
                  <div class="qu-options" role=if item.multi_select { "group" } else { "radiogroup" }>
                    {item_choose.options.iter().cloned().map(|option| {
                      let selected = draft.selected.iter().any(|label| label == &option.label);
                      let id = event_id.clone();
                      let item_for_click = item_choose.clone();
                      let label = option.label.clone();
                      view! {
                        <button type="button" class=if selected { "qu-option qu-selected" } else { "qu-option" } aria-pressed=selected.to_string() disabled=busy on:click=move |_| {
                          update_question(state, &id, |row| {
                            if let Some(draft) = row.drafts.get_mut(row.index) {
                              choose_option(&item_for_click, draft, &label);
                              let now = js_sys::Date::now() as i64;
                              let (deadline, remaining) = question_engage_countdown(row.deadline_ms, row.remaining_ms, now);
                              row.deadline_ms = deadline;
                              row.remaining_ms = remaining;
                              row.engaged = true;
                            }
                            row.feedback = None;
                          });
                          if !item_for_click.multi_select { continue_question_flow(state, id.clone()) }
                        }>
                          <span class="qu-optionLabel">{option.label.clone()}</span>
                          {option.description.clone().map(|description| view! { <span class="qu-optionDescription">{description}</span> })}
                        </button>
                      }
                    }).collect_view()}
                  </div>
                })}
                <textarea class="qu-custom" placeholder=copy_value(&locale.get(), "question:custom.placeholder") prop:value=draft_custom disabled=busy on:input={
                  let id = event_id.clone();
                  move |event| {
                    if let Some(target) = event.target() {
                      let value = target.unchecked_into::<web_sys::HtmlTextAreaElement>().value();
                      update_question(state, &id, |row| {
                        if let Some(draft) = row.drafts.get_mut(row.index) { edit_custom(&item_custom, draft, value.clone()) }
                        let now = js_sys::Date::now() as i64;
                        let (deadline, remaining) = question_engage_countdown(row.deadline_ms, row.remaining_ms, now);
                        row.deadline_ms = deadline;
                        row.remaining_ms = remaining;
                        row.engaged = true;
                      });
                    }
                  }
                } on:focus={
                  let id = event_id.clone();
                  move |_| update_question(state, &id, |row| {
                    row.focused = true;
                    let now = js_sys::Date::now() as i64;
                    let (deadline, remaining) = question_hold_focus_countdown(row.deadline_ms, now);
                    row.deadline_ms = deadline;
                    row.remaining_ms = remaining;
                  })
                } on:blur={
                  let id = event_id.clone();
                  move |_| update_question(state, &id, |row| {
                    row.focused = false;
                    let now = js_sys::Date::now() as i64;
                    let (deadline, remaining) = question_release_focus_countdown(row.timed, row.remaining_ms, now);
                    row.deadline_ms = deadline;
                    row.remaining_ms = remaining;
                  })
                } on:keydown={
                  let id = event_id.clone();
                  move |event: web_sys::KeyboardEvent| {
                    let guarded = COMPOSITION_GUARD.with(|guard| guard.guards(&event));
                    if !guarded && question_custom_enter_continues(&event.key(), event.shift_key(), event.is_composing(), event.key_code()) {
                      event.prevent_default();
                      continue_question_flow(state, id.clone());
                    }
                  }
                }></textarea>
                {question.feedback.clone().map(|feedback| view! { <div class="qu-feedback" role="alert">{feedback}</div> })}
              </div>
              <div class="qu-foot">
                <div class="qu-pager">{move || format!("{} / {}", index + 1, questions_len)}</div>
                <div class="qu-actions">
                  {(question.timed && !question.held && !question.continued && !question.settled).then(|| view! {
                    <button type="button" class="dsh-button dsh-button-outline" disabled=busy on:click={
                      let id = event_id.clone();
                      move |_| update_question(state, &id, |row| {
                        row.held = true;
                        row.focused = false;
                        row.deadline_ms = None;
                        row.remaining_ms = None;
                      })
                    }>{move || question_copy(locale_value(&locale.get()), "wait.takeTime")}</button>
                  })}
                  <button type="button" class="dsh-button dsh-button-outline" disabled=busy || index == 0 on:click={
                    let id = event_id.clone();
                    move |_| update_question(state, &id, |row| row.index = row.index.saturating_sub(1))
                  }>{move || copy_value(&locale.get(), "question:nav.prev")}</button>
                  <button type="button" class="dsh-button dsh-button-outline" disabled=busy on:click={
                    let id = event_id.clone();
                    move |_| {
                      update_question(state, &id, |row| {
                        if let Some(draft) = row.drafts.get_mut(row.index) { skip_draft(draft) }
                      });
                      continue_question_flow(state, id.clone());
                    }
                  }>{move || copy_value(&locale.get(), "question:action.skip")}</button>
                  <button type="button" class="dsh-button dsh-button-primary" disabled=busy on:click={
                    let id = event_id.clone();
                    move |_| continue_question_flow(state, id.clone())
                  }>{move || copy_value(&locale.get(), if last { "common:submit" } else { "question:action.next" })}</button>
                </div>
              </div>
            </div>
          </div>
        }.into_any()
      }}
    }.into_any()
}

#[component]
fn PendingInteractionSeat(state: ShellState) -> impl IntoView {
    view! {
      {move || match pending_interaction_for_session(state) {
        Some(BrowserPendingInteraction::Approval(approval)) => view! { <BrowserApprovalCard state=state approval=approval/> }.into_any(),
        Some(BrowserPendingInteraction::Question(question)) => view! { <BrowserQuestionCard state=state initial=question/> }.into_any(),
        None => view! { <Composer state=state hero=false/> }.into_any(),
      }}
    }
}

fn composer_input_element() -> Option<web_sys::HtmlElement> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector("[data-composer-input]")
                .ok()
                .flatten()
        })
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
}

fn cap_composer_text(text: String) -> String {
    if text.len() <= MAX_COMPOSER_DRAFT_BYTES {
        return text;
    }
    let end = text
        .char_indices()
        .map(|(index, _)| index)
        .take_while(|index| *index <= MAX_COMPOSER_DRAFT_BYTES)
        .last()
        .unwrap_or(0);
    text[..end].to_owned()
}

fn append_composer_reference_chip(
    document: &web_sys::Document,
    element: &web_sys::HtmlElement,
    row: &ComposerReferenceToken,
) {
    let Ok(chip) = document.create_element("span") else {
        return;
    };
    let text_reference = row.appearance == "skill";
    chip.set_attribute(
        "class",
        &if text_reference {
            format!("cr-reference cr-textRef cr-openable cr-{}", row.appearance)
        } else {
            format!("cr-reference cr-chip cr-{}", row.appearance)
        },
    )
    .ok();
    if !text_reference {
        chip.set_attribute("contenteditable", "false").ok();
    } else {
        chip.set_attribute("spellcheck", "false").ok();
        chip.set_attribute("data-composer-text-ref", "").ok();
        chip.set_attribute("data-lexical-text", "true").ok();
    }
    chip.set_attribute("data-composer-reference", &row.token)
        .ok();
    if !text_reference {
        chip.set_attribute("title", &row.label).ok();
    }
    if text_reference {
        chip.set_text_content(Some(&row.label));
    } else if let Ok(label) = document.create_element("span") {
        label.set_attribute("class", "cr-label").ok();
        label.set_text_content(Some(&row.label));
        chip.append_child(&label).ok();
    }
    element.append_child(&chip).ok();
}

fn append_composer_command_chip(
    document: &web_sys::Document,
    element: &web_sys::HtmlElement,
    token: &str,
) {
    let Ok(chip) = document.create_element("span") else {
        return;
    };
    chip.set_attribute("class", "cr-reference cr-chip cr-command")
        .ok();
    chip.set_attribute("contenteditable", "false").ok();
    chip.set_attribute("data-composer-command", token).ok();
    if let Ok(label) = document.create_element("span") {
        label.set_attribute("class", "cr-label").ok();
        label.set_text_content(Some(token));
        chip.append_child(&label).ok();
    }
    element.append_child(&chip).ok();
}

/// Render the logical draft as text plus atomic reference chips. The logical
/// payload remains the oracle clipboard text; only the DecoratorNode-like
/// visual occurrence is special DOM. Reconstructing bounded chip occurrences is
/// intentional because contenteditable cannot otherwise expose atomic deletion
/// and screen-reader boundaries in plain WASM DOM.
fn render_composer_draft(state: ShellState, element: &web_sys::HtmlElement, text: &str) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    element.set_text_content(Some(""));
    let mut tokens = state.composer_reference_tokens.get_untracked();
    tokens.retain(|row| !row.token.is_empty() && text.contains(&row.token));
    tokens.sort_by_key(|row| std::cmp::Reverse(row.token.len()));
    let mut cursor = 0usize;
    if let Some((_canonical, shown, _hint)) = state.composer_command_claim.get_untracked() {
        let token = shown.trim_end();
        if !token.is_empty() && text.starts_with(token) {
            append_composer_command_chip(&document, element, token);
            cursor = token.len();
        }
    }
    while cursor < text.len() {
        let mut found: Option<(usize, ComposerReferenceToken)> = None;
        for row in &tokens {
            if let Some(relative) = text[cursor..].find(&row.token) {
                let at = cursor + relative;
                if found.as_ref().is_none_or(|(best, _)| at < *best) {
                    found = Some((at, row.clone()));
                }
            }
        }
        let Some((at, row)) = found else {
            break;
        };
        if at > cursor {
            let text_node = document.create_text_node(&text[cursor..at]);
            element.append_child(&text_node).ok();
        }
        append_composer_reference_chip(&document, element, &row);
        cursor = at + row.token.len();
    }
    if cursor < text.len() {
        let text_node = document.create_text_node(&text[cursor..]);
        element.append_child(&text_node).ok();
    }
}

fn set_composer_text(state: ShellState, text: String) {
    let text = cap_composer_text(text);
    state.draft.set(text.clone());
    if let Some(element) = composer_input_element() {
        render_composer_draft(state, &element, &text);
        let _ = element.focus();
        if let Some(selection) = web_sys::window()
            .and_then(|window| window.get_selection().ok())
            .flatten()
        {
            if let Some(Ok(range)) = web_sys::window()
                .and_then(|window| window.document())
                .map(|document| document.create_range())
            {
                range.select_node_contents(&element).ok();
                range.collapse_with_to_start(false);
                selection.remove_all_ranges().ok();
                selection.add_range(&range).ok();
            }
        }
    }
}

/// Serialize the editor DOM back to logical clipboard text: atomic reference
/// chips contribute their `data-composer-reference` payload, never their short
/// display label. This is the browser equivalent of the oracle node's
/// `clipboardText` export.
fn append_serialized_composer_node(node: &web_sys::Node, out: &mut String) {
    if node.node_type() == web_sys::Node::TEXT_NODE {
        out.push_str(&node.text_content().unwrap_or_default());
        return;
    }
    if let Some(element) = node.dyn_ref::<web_sys::Element>() {
        if let Some(command) = element.get_attribute("data-composer-command") {
            out.push_str(&command);
            return;
        }
        if let Some(reference) = element.get_attribute("data-composer-reference") {
            out.push_str(&reference);
            return;
        }
        if element.tag_name().eq_ignore_ascii_case("BR") {
            out.push('\n');
            return;
        }
    }
    let children = node.child_nodes();
    for index in 0..children.length() {
        if let Some(child) = children.item(index) {
            append_serialized_composer_node(&child, out);
        }
    }
    if let Some(element) = node.dyn_ref::<web_sys::Element>() {
        if matches!(element.tag_name().as_str(), "DIV" | "P") {
            out.push('\n');
        }
    }
}

fn composer_dom_text(element: &web_sys::HtmlElement) -> String {
    let mut out = String::new();
    append_serialized_composer_node(&element.clone().unchecked_into::<web_sys::Node>(), &mut out);
    out.trim_end_matches('\n').to_owned()
}

fn composer_trigger_at_end(draft: &str) -> Option<(char, String, usize)> {
    let mut token_start = draft.len();
    for (index, ch) in draft.char_indices().rev() {
        if ch.is_whitespace() {
            break;
        }
        token_start = index;
        if ch == '/' || ch == '@' {
            let boundary = index == 0
                || draft[..index].chars().next_back().is_some_and(|previous| {
                    previous.is_whitespace() || !previous.is_alphanumeric()
                });
            if boundary && !(ch == '/' && draft[..index].ends_with('/')) {
                return Some((ch, draft[index + ch.len_utf8()..].to_owned(), index));
            }
        }
    }
    let _ = token_start;
    None
}

/// Oracle ui-commands presentation.ts SECTION_ROWS: the Add and Commands
/// section membership in usage order; unlisted catalog rows close Commands.
const SLASH_SECTION_ADD: [&str; 4] = ["file", "goal", "plan", "feedback"];
const SLASH_SECTION_COMMANDS: [&str; 4] = ["compact", "permission", "model", "export"];
const SLASH_BUILTIN_KINDS: [(&str, &str); 6] = [
    ("goal", "goal"),
    ("plan", "plan"),
    ("feedback", "feedback"),
    ("compact", "compact"),
    ("permission", "permission"),
    ("export", "export"),
];

/// Subsequence fuzzy match over oracle TextSearchIndex semantics: every query
/// character must appear in order; contiguous and early matches rank first.
fn fuzzy_match_score(query: &str, text: &str) -> Option<(bool, usize)> {
    if query.is_empty() {
        return Some((false, 0));
    }
    let mut query_chars = query.chars().peekable();
    let mut first = None;
    let mut contiguous = false;
    let mut previous_hit = None;
    for (index, ch) in text.chars().enumerate() {
        if query_chars.peek() == Some(&ch) {
            query_chars.next();
            if first.is_none() {
                first = Some(index);
            }
            if previous_hit.is_some_and(|previous| previous + 1 == index) {
                contiguous = true;
            }
            previous_hit = Some(index);
        }
    }
    if query_chars.peek().is_some() {
        return None;
    }
    Some((contiguous, first.unwrap_or(0)))
}

/// Whether the oracle shared search filter keeps a row for a typed query:
/// a fuzzy hit on the command name or its localized label.
fn slash_query_matches(query: &str, name: &str, label: &str) -> bool {
    let name = name.to_lowercase();
    let label = label.to_lowercase();
    fuzzy_match_score(query, &name).is_some() || fuzzy_match_score(query, &label).is_some()
}

/// One catalog row in oracle candidate shape: built-in rows take the localized
/// client face, every other row keeps its catalog description and spells its
/// own name. Input-bearing host commands insert their claim token; bare host
/// commands execute directly, while client popup decorations keep their own actions.
fn slash_catalog_row(descriptor: &SlashCommandDescriptor, locale: &str) -> ComposerMenuItem {
    let builtin = SLASH_BUILTIN_KINDS
        .iter()
        .any(|(name, _)| *name == descriptor.name);
    let (label, description, token, kind) = if builtin {
        (
            copy_value(locale, &format!("command:label.{}", descriptor.name)),
            copy_value(locale, &format!("command:description.{}", descriptor.name)),
            copy_value(locale, &format!("command:token.{}", descriptor.name)),
            SLASH_BUILTIN_KINDS
                .iter()
                .find(|(name, _)| *name == descriptor.name)
                .map(|(_, kind)| *kind)
                .unwrap_or("command"),
        )
    } else {
        (
            descriptor.name.clone(),
            descriptor.description.clone(),
            descriptor.name.clone(),
            "none",
        )
    };
    let action = if descriptor.name == "permission" {
        "open-permission"
    } else if descriptor.has_input {
        "claim"
    } else {
        "execute"
    };
    ComposerMenuItem {
        name: descriptor.name.clone(),
        label,
        description,
        insert: format!("/{token} "),
        section: None,
        kind,
        action,
    }
}

/// Oracle `candidates()` + `sectionRows()`: the file and model client
/// contributions plus the host command catalog, followed by the independent
/// skill source. An empty query arranges command rows in their Add/Commands
/// sections; typed queries use the shared fuzzy filter over names and labels.
fn slash_menu_items(
    query: &str,
    locale: &str,
    catalog: Option<&[SlashCommandDescriptor]>,
    skills: Option<&[SkillDescriptor]>,
) -> Vec<ComposerMenuItem> {
    let query = query.to_lowercase();
    let static_fallback = [
        "goal",
        "plan",
        "feedback",
        "compact",
        "permission",
        "export",
    ]
    .into_iter()
    .map(|name| SlashCommandDescriptor {
        name: name.to_owned(),
        description: copy_value(locale, &format!("command:description.{name}")),
        has_input: matches!(name, "goal" | "plan" | "feedback"),
        hint: None,
    })
    .collect::<Vec<_>>();
    // The oracle catalog contains every built-in face. The native host is
    // still landing a few command providers, so retain its answered rows and
    // union the missing built-ins rather than letting one partial answer drop
    // Goal, Plan, or Compact from the client menu.
    let merged;
    let descriptors = match catalog {
        Some(rows) if !rows.is_empty() => {
            merged = {
                let mut rows = rows.to_vec();
                for fallback in &static_fallback {
                    if !rows.iter().any(|row| row.name == fallback.name) {
                        rows.push(fallback.clone());
                    }
                }
                rows.sort_by(|left, right| left.name.cmp(&right.name));
                rows
            };
            merged.as_slice()
        }
        _ => static_fallback.as_slice(),
    };
    let file_label = copy_value(locale, "conversation:input.file");
    let mut rows = Vec::new();
    if query.is_empty() || slash_query_matches(&query, "file", &file_label) {
        rows.push(ComposerMenuItem {
            name: "file".to_owned(),
            label: file_label,
            description: String::new(),
            insert: String::new(),
            section: None,
            kind: "file",
            action: "pick-file",
        });
    }
    for descriptor in descriptors {
        let row = slash_catalog_row(descriptor, locale);
        if !query.is_empty() && !slash_query_matches(&query, &row.name, &row.label) {
            continue;
        }
        rows.push(row);
    }
    // `/model` is a client contribution in the oracle, never a host catalog row.
    let model_label = copy_value(locale, "model:command.label");
    if query.is_empty() || slash_query_matches(&query, "model", &model_label) {
        rows.push(ComposerMenuItem {
            name: "model".to_owned(),
            label: model_label,
            description: copy_value(locale, "model:command.description"),
            insert: String::new(),
            section: None,
            kind: "model",
            action: "open-model",
        });
    }
    if query.is_empty() {
        rows = slash_sectioned_rows(rows, locale);
    }
    let mut first_skill = true;
    for skill in skills.unwrap_or(&[]) {
        if !query.is_empty() && fuzzy_match_score(&query, &skill.name.to_lowercase()).is_none() {
            continue;
        }
        let mut description = skill.description.clone();
        if !skill.model_invocable {
            description = format!(
                "{} · {}",
                copy_value(locale, "skill:menu.userOnly"),
                description
            );
        }
        rows.push(ComposerMenuItem {
            name: skill.name.clone(),
            label: skill.name.clone(),
            description,
            insert: format!("/{} ", skill.name),
            section: if first_skill {
                Some(copy_value(locale, "slash.menu:skill"))
            } else {
                None
            },
            kind: "none",
            action: "insert",
        });
        first_skill = false;
    }
    rows.truncate(MAX_COMPOSER_MENU_ITEMS);
    rows
}

/// Empty-query arrangement: rows in oracle section order, each section head
/// carried by its first row exactly like the oracle `section` field.
fn slash_sectioned_rows(rows: Vec<ComposerMenuItem>, locale: &str) -> Vec<ComposerMenuItem> {
    let is_add = |name: &str| SLASH_SECTION_ADD.contains(&name);
    let is_commands = |name: &str| SLASH_SECTION_COMMANDS.contains(&name);
    let pick =
        |rows: &[ComposerMenuItem], name: &str| rows.iter().find(|row| row.name == name).cloned();
    let mut out: Vec<ComposerMenuItem> = Vec::new();
    let mut first_add = true;
    for name in SLASH_SECTION_ADD {
        if let Some(mut row) = pick(&rows, name) {
            if first_add {
                row.section = Some(copy_value(locale, "command:section.add"));
                first_add = false;
            }
            out.push(row);
        }
    }
    let mut first_commands = true;
    for name in SLASH_SECTION_COMMANDS {
        if let Some(row) = pick(&rows, name) {
            let mut row = row;
            if first_commands {
                row.section = Some(copy_value(locale, "command:section.commands"));
                first_commands = false;
            }
            out.push(row);
        }
    }
    for row in rows.into_iter() {
        if is_add(&row.name) || is_commands(&row.name) {
            continue;
        }
        let mut row = row;
        if first_commands {
            row.section = Some(copy_value(locale, "command:section.commands"));
            first_commands = false;
        }
        out.push(row);
    }
    out
}

/// Parse the host `commands/list` answer into descriptor rows, bounded like
/// every other catalog surface.
fn parse_command_catalog(value: &Value) -> Vec<SlashCommandDescriptor> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = row.get("name").and_then(Value::as_str)?.to_owned();
            if name.is_empty() {
                return None;
            }
            let input = row.get("input");
            Some(SlashCommandDescriptor {
                name,
                description: row
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                has_input: input.is_some(),
                hint: input
                    .and_then(|input| input.get("hint"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            })
        })
        .take(MAX_COMPOSER_MENU_ITEMS * 4)
        .collect()
}

/// Parse the host `skills/list` answer into bounded user-invocable rows.
fn parse_skill_catalog(value: &Value) -> Vec<SkillDescriptor> {
    value
        .get("skills")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = row.get("name").and_then(Value::as_str)?.to_owned();
            if name.is_empty() {
                return None;
            }
            Some(SkillDescriptor {
                name,
                description: row
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                model_invocable: row
                    .get("modelInvocable")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
            })
        })
        .take(MAX_COMPOSER_MENU_ITEMS * 4)
        .collect()
}

fn fallback_skill_rows() -> Vec<SkillDescriptor> {
    vec![
        SkillDescriptor {
            name: "dsh-doc".to_owned(),
            description: "Use when a task needs facts about DeepSeek Harness (DSH) itself, such as how a feature, setting, plugin, agent preset, tool, or Cordis API of the running installation works; when the user asks to design, review, build, install, enable, or debug a DSH plugin, bundle, MCP connection, agent preset, plugin icon or detail page, or a DSH tool definition or skill; and when upgrading a plugin or profile to a newer DSH release. Loading it grants no permission to change files or the profile.".to_owned(),
            model_invocable: true,
        },
        SkillDescriptor {
            name: "office".to_owned(),
            description: "Create, read, edit, and validate Word, PowerPoint, and Excel files; render Office files and PDFs; convert or recalculate. Load first to enable office_render, office_convert, and office_recalculate.".to_owned(),
            model_invocable: true,
        },
    ]
}

async fn load_skill_catalog(state: ShellState, session_id: String) {
    let result = unary_call("skills/list", json!({"sessionId": session_id.clone()})).await;
    if state.session_id.get_untracked().as_deref() != Some(session_id.as_str()) {
        return;
    }
    let rows = match result {
        Ok(value) => {
            let rows = parse_skill_catalog(&value);
            if rows.is_empty() {
                fallback_skill_rows()
            } else {
                rows
            }
        }
        Err(_) => fallback_skill_rows(),
    };
    {
        state.skill_catalog.set(Some((session_id, rows)));
        if state
            .composer_menu
            .get_untracked()
            .is_some_and(|menu| menu.trigger == '/')
        {
            state.composer_menu.update(|menu| {
                if let Some(menu) = menu {
                    let catalog = state.command_catalog.get_untracked().map(|(_, rows)| rows);
                    let skills = state.skill_catalog.get_untracked().map(|(_, rows)| rows);
                    menu.items = slash_menu_items(
                        &menu.query,
                        &state.locale.get_untracked(),
                        catalog.as_deref(),
                        skills.as_deref(),
                    );
                    if menu.highlight >= menu.items.len() {
                        menu.highlight = menu.items.len().saturating_sub(1);
                    }
                }
            });
        }
    }
}

fn ensure_skill_catalog(state: ShellState, session_id: String) {
    if state.skill_catalog_attempted.get_untracked().as_deref() == Some(session_id.as_str()) {
        return;
    }
    state.skill_catalog_attempted.set(Some(session_id.clone()));
    wasm_bindgen_futures::spawn_local(load_skill_catalog(state, session_id));
}

fn session_skill_catalog(state: ShellState) -> Option<Vec<SkillDescriptor>> {
    let Some(session_id) = state.session_id.get_untracked() else {
        return Some(fallback_skill_rows());
    };
    state
        .skill_catalog
        .get_untracked()
        .and_then(|(owner, rows)| (owner == session_id).then_some(rows))
        .or_else(|| Some(fallback_skill_rows()))
}

/// Fetch the per-session host command catalog once per session identity; the
/// menu reads whatever answer has arrived and keeps the static built-in
/// spelling until then.
async fn load_command_catalog(state: ShellState, session_id: String) {
    let result = unary_call("commands/list", json!({"agentId": session_id.clone()})).await;
    if state.session_id.get_untracked().as_deref() != Some(session_id.as_str()) {
        return;
    }
    if let Ok(value) = result {
        state
            .command_catalog
            .set(Some((session_id, parse_command_catalog(&value))));
        // An open slash menu reseeds its rows in place, mirroring the oracle
        // group's candidate arrival; highlight and query survive.
        let open = state
            .composer_menu
            .get_untracked()
            .is_some_and(|menu| menu.trigger == '/');
        if open {
            state.composer_menu.update(|menu| {
                if let Some(menu) = menu {
                    let catalog = state.command_catalog.get_untracked().map(|(_, rows)| rows);
                    let skills = state.skill_catalog.get_untracked().map(|(_, rows)| rows);
                    menu.items = slash_menu_items(
                        &menu.query,
                        &state.locale.get_untracked(),
                        catalog.as_deref(),
                        skills.as_deref(),
                    );
                    if menu.highlight >= menu.items.len() {
                        menu.highlight = menu.items.len().saturating_sub(1);
                    }
                }
            });
        }
    }
}

/// Kick the catalog fetch unless this session already attempted it.
fn ensure_command_catalog(state: ShellState, session_id: String) {
    let attempted = state
        .command_catalog_attempted
        .get_untracked()
        .iter()
        .any(|id| id == &session_id);
    if attempted {
        return;
    }
    state.command_catalog_attempted.update(|ids| {
        if ids.len() < MAX_SESSION_ROWS {
            ids.push(session_id.clone());
        }
    });
    wasm_bindgen_futures::spawn_local(load_command_catalog(state, session_id));
}

/// The catalog rows for the active session when its answer has arrived.
fn session_command_catalog(state: ShellState) -> Option<Vec<SlashCommandDescriptor>> {
    let session_id = state.session_id.get_untracked()?;
    state
        .command_catalog
        .get_untracked()
        .and_then(|(owner, rows)| (owner == session_id).then_some(rows))
}

fn open_slash_menu(state: ShellState, start: usize, query: String) {
    if let Some(session_id) = state.session_id.get_untracked() {
        ensure_command_catalog(state, session_id.clone());
        ensure_skill_catalog(state, session_id);
    }
    let catalog = session_command_catalog(state);
    let skills = session_skill_catalog(state);
    let items = slash_menu_items(
        &query,
        &state.locale.get_untracked(),
        catalog.as_deref(),
        skills.as_deref(),
    );
    state
        .composer_menu
        .set((!items.is_empty()).then(|| ComposerTriggerMenu {
            trigger: '/',
            query,
            start,
            highlight: 0,
            items,
            pending: false,
            generation: state.composer_menu_generation.get_untracked(),
        }));
}

fn base64url_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let third = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let value = (first << 16) | (second << 8) | third;
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(value & 63) as usize] as char);
        }
    }
    out
}

fn session_reference_mention(session_id: &str, label: &str) -> String {
    let payload = base64url_encode(
        serde_json::to_string(session_id)
            .unwrap_or_else(|_| format!("\"{session_id}\""))
            .as_bytes(),
    );
    let escaped = label.replace('\\', "\\\\").replace(']', "\\]");
    format!("@[{escaped}](dsh-session:{payload})")
}

fn reference_menu_item(locale: &str, path: String, directory: bool) -> ComposerMenuItem {
    let label = path.rsplit('/').next().unwrap_or(path.as_str()).to_owned()
        + if directory { "/" } else { "" };
    ComposerMenuItem {
        name: path.clone(),
        label,
        description: path
            .rsplit_once('/')
            .map(|(parent, _)| parent.to_owned())
            .unwrap_or_default(),
        insert: format!("@{path} "),
        section: Some(copy_value(locale, "reference:section.files")),
        kind: if directory { "folder" } else { "file" },
        action: "insert",
    }
}

async fn load_reference_menu(state: ShellState, generation: u64, start: usize, query: String) {
    let Some(session_id) = state.session_id.get_untracked() else {
        state.composer_menu.set(None);
        return;
    };
    let files = unary_call(
        "fileReferences/list",
        json!({"agentId": session_id.clone(), "query": query}),
    )
    .await
    .ok();
    let sessions = unary_call(
        "sessionReferenceResolver/candidates",
        json!({"agentId": session_id.clone(), "query": query}),
    )
    .await
    .ok();
    if state.composer_menu_generation.get_untracked() != generation {
        return;
    }
    let locale = state.locale.get_untracked();
    let mut fallback_items = Vec::new();
    if files.is_none() {
        let session_cwd = state
            .sessions
            .get_untracked()
            .into_iter()
            .find(|session| session.id == session_id)
            .and_then(|session| session.cwd);
        if let Some(cwd) = session_cwd {
            let (directory, leaf) = query
                .rsplit_once('/')
                .map(|(parent, leaf)| {
                    (
                        if parent.is_empty() {
                            cwd.clone()
                        } else {
                            format!("{cwd}/{parent}")
                        },
                        leaf.to_owned(),
                    )
                })
                .unwrap_or((cwd, query.clone()));
            if let Ok(value) = unary_call("directoryPicker/list", json!({"path": directory})).await
            {
                let leaf_lower = leaf.to_lowercase();
                for entry in value
                    .get("entries")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .take(MAX_COMPOSER_MENU_ITEMS)
                {
                    let Some(name) = entry.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    if !leaf_lower.is_empty() && !name.to_lowercase().starts_with(&leaf_lower) {
                        continue;
                    }
                    let Some(path) = entry.get("path").and_then(Value::as_str) else {
                        continue;
                    };
                    let relative = path
                        .strip_prefix(&format!(
                            "{}/",
                            state
                                .sessions
                                .get_untracked()
                                .into_iter()
                                .find(|session| session.id == session_id)
                                .and_then(|session| session.cwd)
                                .unwrap_or_default()
                        ))
                        .unwrap_or(path);
                    fallback_items.push(reference_menu_item(
                        &locale,
                        relative.to_owned(),
                        path.ends_with('/'),
                    ));
                }
            }
        }
    }
    if sessions.is_none() {
        let query_lower = query.to_lowercase();
        for session in state
            .sessions
            .get_untracked()
            .into_iter()
            .filter(|session| session.id != session_id && !session.origin_subagent)
            .take(MAX_COMPOSER_MENU_ITEMS)
        {
            let label = session_display_title(&session, &locale);
            if !query_lower.is_empty()
                && !label.to_lowercase().contains(&query_lower)
                && !session.id.to_lowercase().contains(&query_lower)
            {
                continue;
            }
            fallback_items.push(ComposerMenuItem {
                name: label.clone(),
                label: label.clone(),
                description: session.cwd.clone().unwrap_or_default(),
                insert: format!("{} ", session_reference_mention(&session.id, &label)),
                section: Some(copy_value(&locale, "reference:section.sessions")),
                kind: "session",
                action: "insert",
            });
        }
    }
    let mut items = fallback_items;
    if let Some(value) = files {
        for row in value
            .as_array()
            .into_iter()
            .flatten()
            .take(MAX_COMPOSER_MENU_ITEMS)
        {
            let Some(path) = row.get("path").and_then(Value::as_str) else {
                continue;
            };
            let directory = row.get("kind").and_then(Value::as_str) == Some("directory");
            let label = path.rsplit('/').next().unwrap_or(path).to_owned()
                + if directory { "/" } else { "" };
            items.push(ComposerMenuItem {
                name: path.to_owned(),
                label,
                description: path
                    .rsplit_once('/')
                    .map(|(parent, _)| parent.to_owned())
                    .unwrap_or_default(),
                insert: format!("@{path} "),
                section: Some(copy_value(&locale, "reference:section.files")),
                kind: if directory { "folder" } else { "file" },
                action: "insert",
            });
        }
    }
    if let Some(value) = sessions {
        for row in value
            .as_array()
            .into_iter()
            .flatten()
            .take(MAX_COMPOSER_MENU_ITEMS)
        {
            let Some(mention) = row.get("mention").and_then(Value::as_str) else {
                continue;
            };
            let label = row
                .get("displayTitle")
                .or_else(|| row.get("label"))
                .and_then(Value::as_str)
                .unwrap_or(mention)
                .to_owned();
            items.push(ComposerMenuItem {
                name: label.clone(),
                label,
                description: row
                    .get("cwd")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                insert: format!("{mention} "),
                section: Some(copy_value(&locale, "reference:section.sessions")),
                kind: "session",
                action: "insert",
            });
        }
    }
    items.truncate(MAX_COMPOSER_MENU_ITEMS);
    state
        .composer_menu
        .set((!items.is_empty()).then(|| ComposerTriggerMenu {
            trigger: '@',
            query,
            start,
            highlight: 0,
            items,
            pending: false,
            generation,
        }));
}

fn refresh_composer_menu(state: ShellState) {
    let draft = state.draft.get_untracked();
    let Some((trigger, query, start)) = composer_trigger_at_end(&draft) else {
        state.composer_menu.set(None);
        return;
    };
    if trigger == '/' {
        open_slash_menu(state, start, query);
        return;
    }
    let generation = state.composer_menu_generation.get_untracked() + 1;
    state.composer_menu_generation.set(generation);
    state.composer_menu.set(Some(ComposerTriggerMenu {
        trigger,
        query: query.clone(),
        start,
        items: Vec::new(),
        highlight: 0,
        pending: true,
        generation,
    }));
    wasm_bindgen_futures::spawn_local(load_reference_menu(state, generation, start, query));
}

fn replace_composer_trigger(state: ShellState, insert: String) {
    let Some(menu) = state.composer_menu.get_untracked() else {
        return;
    };
    let draft = state.draft.get_untracked();
    let start = menu.start.min(draft.len());
    let mut end = (start + 1).min(draft.len());
    while end < draft.len() {
        let Some(ch) = draft[end..].chars().next() else {
            break;
        };
        if ch.is_whitespace() {
            break;
        }
        end += ch.len_utf8();
    }
    let mut next = String::with_capacity(draft.len() + insert.len());
    next.push_str(&draft[..start]);
    next.push_str(&insert);
    next.push_str(&draft[end.min(draft.len())..]);
    set_composer_text(state, next);
    state.composer_menu.set(None);
    if let Some(element) = composer_input_element() {
        let _ = element.focus();
    }
}

fn remove_composer_attachment(state: ShellState, id: String) {
    let mut removed = None;
    state.attachments.update(|rows| {
        removed = rows
            .iter()
            .position(|row| row.id == id)
            .map(|index| rows.remove(index));
    });
    if let Some(url) = removed.and_then(|row| row.preview_url) {
        let _ = web_sys::Url::revoke_object_url(&url);
    }
}

fn clear_ready_composer_attachments(state: ShellState) {
    let mut revoked = Vec::new();
    state.attachments.update(|rows| {
        let mut index = 0;
        while index < rows.len() {
            if rows[index].state == BrowserAttachmentState::Ready {
                if let Some(url) = rows.remove(index).preview_url {
                    revoked.push(url);
                }
            } else {
                index += 1;
            }
        }
    });
    for url in revoked {
        let _ = web_sys::Url::revoke_object_url(&url);
    }
}

async fn upload_composer_file(
    state: ShellState,
    attachment_id: String,
    file: web_sys::File,
    image: bool,
) {
    let Some(session_id) = state.session_id.get_untracked() else {
        state.attachments.update(|rows| {
            if let Some(row) = rows.iter_mut().find(|row| row.id == attachment_id) {
                row.state = BrowserAttachmentState::Failed(
                    "File upload requires a connected session".to_owned(),
                );
            }
        });
        return;
    };
    let name = file.name();
    let mut query = format!(
        "sessionId={}",
        percent_encoding::utf8_percent_encode(&session_id, percent_encoding::NON_ALPHANUMERIC)
    );
    if image {
        query.push_str(&format!(
            "&mediaType={}",
            percent_encoding::utf8_percent_encode(
                &file.type_(),
                percent_encoding::NON_ALPHANUMERIC
            )
        ));
    }
    if !name.is_empty() {
        query.push_str(&format!(
            "&name={}",
            percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC)
        ));
    }
    let bytes = match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
        Ok(bytes) => js_sys::Uint8Array::new(&bytes),
        Err(error) => {
            state.attachments.update(|rows| {
                if let Some(row) = rows.iter_mut().find(|row| row.id == attachment_id) {
                    row.state = BrowserAttachmentState::Failed(
                        format!("File read failed: {error:?}")
                            .chars()
                            .take(240)
                            .collect(),
                    );
                }
            });
            return;
        }
    };
    let result: Result<String, String> = async {
        let xhr = web_sys::XmlHttpRequest::new().map_err(|error| format!("{error:?}"))?;
        xhr.open_with_async(
            "POST",
            &format!("/api/session/uploadFileBinary?{query}"),
            true,
        )
        .map_err(|error| format!("{error:?}"))?;
        xhr.set_request_header("content-type", "application/octet-stream")
            .map_err(|error| format!("{error:?}"))?;
        let (sender, receiver) = futures::channel::oneshot::channel::<Result<String, String>>();
        let sender = std::rc::Rc::new(std::cell::RefCell::new(Some(sender)));
        let complete_sender = sender.clone();
        let xhr_for_load = xhr.clone();
        let load = wasm_bindgen::closure::Closure::once(move |_event: web_sys::Event| {
            let status = xhr_for_load.status().unwrap_or(0);
            let body = xhr_for_load
                .response_text()
                .unwrap_or_default()
                .unwrap_or_default();
            if let Some(sender) = complete_sender.borrow_mut().take() {
                let _ = sender.send(if (200..300).contains(&status) {
                    Ok(body)
                } else {
                    Err(format!("HTTP {status}"))
                });
            }
        });
        xhr.set_onload(Some(load.as_ref().unchecked_ref()));
        load.forget();
        let error_sender = sender.clone();
        let error = wasm_bindgen::closure::Closure::once(move |_event: web_sys::Event| {
            if let Some(sender) = error_sender.borrow_mut().take() {
                let _ = sender.send(Err("File upload failed".to_owned()));
            }
        });
        xhr.set_onerror(Some(error.as_ref().unchecked_ref()));
        error.forget();
        if let Ok(upload) = xhr.upload() {
            let progress_state = state;
            let progress_id = attachment_id.clone();
            let progress = wasm_bindgen::closure::Closure::wrap(Box::new(
                move |event: web_sys::ProgressEvent| {
                    if event.length_computable() && event.total() > 0.0 {
                        let value = ((event.loaded() / event.total()) * 100.0).round() as u8;
                        progress_state.attachments.update(|rows| {
                            if let Some(row) = rows.iter_mut().find(|row| row.id == progress_id) {
                                row.progress = value.min(99);
                            }
                        });
                    }
                },
            ) as Box<dyn FnMut(_)>);
            upload.set_onprogress(Some(progress.as_ref().unchecked_ref()));
            progress.forget();
        }
        let byte_vec = bytes.to_vec();
        xhr.send_with_opt_u8_array(Some(&byte_vec))
            .map_err(|error| format!("{error:?}"))?;
        receiver
            .await
            .map_err(|_| "upload observer dropped".to_owned())?
    }
    .await
    .and_then(|body| {
        let envelope: Value = serde_json::from_str(&body).map_err(|error| error.to_string())?;
        if envelope.get("ok").and_then(Value::as_bool) == Some(true) {
            envelope
                .get("value")
                .and_then(|value| value.get("receiptId"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| "upload receipt omitted receiptId".to_owned())
        } else {
            Err(envelope
                .get("error")
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("File upload failed")
                .to_owned())
        }
    });
    state.attachments.update(|rows| {
        if let Some(row) = rows.iter_mut().find(|row| row.id == attachment_id) {
            match result {
                Ok(receipt) => {
                    row.receipt_id = Some(receipt);
                    row.state = BrowserAttachmentState::Ready;
                    row.progress = 100;
                }
                Err(error) => {
                    row.state = BrowserAttachmentState::Failed(error.chars().take(240).collect())
                }
            }
        }
    });
}
fn retry_composer_attachment(state: ShellState, attachment_id: String) {
    let file = state
        .attachments
        .get_untracked()
        .into_iter()
        .find(|row| row.id == attachment_id)
        .and_then(|row| row.retry_file);
    let Some(file) = file else {
        return;
    };
    let image = matches!(
        file.type_().as_str(),
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    );
    state.attachments.update(|rows| {
        if let Some(row) = rows.iter_mut().find(|row| row.id == attachment_id) {
            row.state = BrowserAttachmentState::Uploading;
            row.progress = 0;
        }
    });
    wasm_bindgen_futures::spawn_local(upload_composer_file(state, attachment_id, file, image));
}

fn intake_composer_files(state: ShellState, files: web_sys::FileList) {
    let count = files.length().min(MAX_COMPOSER_ATTACHMENTS as u32);
    for index in 0..count {
        let Some(file) = files.get(index) else {
            continue;
        };
        if state.attachments.get_untracked().len() >= MAX_COMPOSER_ATTACHMENTS {
            break;
        }
        let id = Uuid::new_v4().to_string();
        let media_type = file.type_();
        let image = matches!(
            media_type.as_str(),
            "image/png" | "image/jpeg" | "image/webp" | "image/gif"
        );
        let preview_url = image
            .then(|| web_sys::Url::create_object_url_with_blob(&file).ok())
            .flatten();
        state.attachments.update(|rows| {
            rows.push(BrowserAttachment {
                id: id.clone(),
                name: file.name(),
                size: file.size() as u64,
                image,
                preview_url,
                receipt_id: None,
                state: BrowserAttachmentState::Uploading,
                progress: 0,
                retry_file: Some(file.clone()),
            })
        });
        wasm_bindgen_futures::spawn_local(upload_composer_file(state, id, file, image));
    }
}

fn click_composer_file_input() {
    if let Some(input) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector("[data-composer-file-input]")
                .ok()
                .flatten()
        })
        .and_then(|element| element.dyn_into::<web_sys::HtmlInputElement>().ok())
    {
        input.click();
    }
}

fn file_size_text(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return if kb < 10.0 {
            format!("{kb:.1}KB")
        } else {
            format!("{}KB", kb.round() as u64)
        };
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return if mb < 10.0 {
            format!("{mb:.1}MB")
        } else {
            format!("{}MB", mb.round() as u64)
        };
    }
    let gb = mb / 1024.0;
    if gb < 10.0 {
        format!("{gb:.1}GB")
    } else {
        format!("{}GB", gb.round() as u64)
    }
}

fn file_meta_text(name: &str, bytes: u64) -> String {
    let extension = name
        .rsplit_once('.')
        .filter(|(_, extension)| !extension.is_empty())
        .map(|(_, extension)| extension.chars().take(8).collect::<String>().to_uppercase())
        .unwrap_or_default();
    if extension.is_empty() {
        file_size_text(bytes)
    } else {
        format!("{} {}", extension, file_size_text(bytes))
    }
}

fn attachment_copy(locale: &str, key: &str, name: &str) -> String {
    copy_value(locale, key).replace("{name}", name)
}

#[component]
fn ComposerAttachments(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      <Show when=move || !state.attachments.get().is_empty()>
        <div class="ca-root" data-attachment-rail>{move || state.attachments.get().into_iter().map(|row| {
          let id = row.id.clone();
          let remove_id = row.id.clone();
          let file_name = row.name.clone();
          let file_size = row.size;
          let remove_name = row.name.clone();
          let uploading = row.state == BrowserAttachmentState::Uploading;
          let failed = matches!(row.state, BrowserAttachmentState::Failed(_));
          view! { <div class=if row.image { "ca-item ca-imageCard" } else { "ca-item ca-fileCard" } data-attachment-id=id.clone() data-state=if uploading { "uploading" } else if failed { "error" } else { "ready" }>
            {row.image.then(|| row.preview_url.clone().map(|url| view! { <img class="ca-image" src=url alt=row.name.clone()/> }))}
            {(!row.image).then(|| view! { <div class="ca-fileBody"><span class="ca-fileIcon">{file_icon(28)}</span><span class="ca-fileText"><strong>{row.name.clone()}</strong><small>{move || if uploading { copy_value(&locale.get(), "conversation:file.uploading") } else if failed { copy_value(&locale.get(), "conversation:file.uploadFailed") } else { file_meta_text(&file_name, file_size) }}</small></span></div> })}
            {uploading.then(|| {
              let upload_name = row.name.clone();
              view! { <progress class="ca-progress" max="100" value=row.progress aria-label=move || attachment_copy(&locale.get(), "conversation:file.uploading", &upload_name)></progress> }
            })}
            {failed.then(|| {
              let retry_id = id.clone();
              let retry_name = row.name.clone();
              let retry_text = copy_value(&locale.get_untracked(), "conversation:file.retry").split_once(' ').map(|(word, _)| word.to_owned()).unwrap_or_else(|| "Retry".to_owned());
              view! { <button type="button" class="ca-retry" aria-label=move || attachment_copy(&locale.get(), "conversation:file.retry", &retry_name) on:click=move |_| retry_composer_attachment(state, retry_id.clone())>{retry_text}</button> }
            })}
            <button type="button" class="ca-remove" aria-label=move || attachment_copy(&locale.get(), if row.image { "conversation:image.remove" } else { "conversation:file.remove" }, &remove_name) on:click=move |_| remove_composer_attachment(state, remove_id.clone())>{close_icon(12)}</button>
          </div> }
        }).collect_view()}</div>
      </Show>
    }
}

fn scroll_composer_menu_selection() {
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.query_selector(".it-rowSelected").ok().flatten())
        {
            let options = web_sys::ScrollIntoViewOptions::new();
            options.set_block(web_sys::ScrollLogicalPosition::Nearest);
            element.scroll_into_view_with_scroll_into_view_options(&options);
        }
    });
}

#[component]
fn ComposerInputMenu(state: ShellState) -> impl IntoView {
    view! {
      <Show when=move || state.composer_menu.get().is_some()>
        <div class="it-root" data-input-trigger-menu><div class="it-material" aria-hidden="true"></div>{move || state.composer_menu.get().map(|menu| {
          let active_id = menu.items.get(menu.highlight).map(|row| format!("composer-menu-{}", row.name));
          view! { <div class="it-viewport" role="listbox" aria-label=copy_value(&state.locale.get(), "slash.menu:suggestions.aria") aria-activedescendant=active_id>
            {menu.pending.then(|| view! { <div class="it-row it-pending"><span class="it-title">{copy_value(&state.locale.get(), "slash.menu:loading")}</span></div> })}
            {menu.items.iter().enumerate().map(|(index, row)| {
              let item = row.clone();
              let selected = index == menu.highlight;
              view! { <>
                {(index == 0 || menu.items.get(index - 1).and_then(|previous| previous.section.clone()) != item.section).then(|| item.section.clone().map(|section| {
                  let group = section == copy_value(&state.locale.get(), "slash.menu:skill");
                  view! { <div class=if group { "it-groupTitle" } else { "it-sectionTitle" } role="presentation">{section}</div> }
                }))}
                <button type="button" id=format!("composer-menu-{}", item.name) class=if selected { "it-row it-rowSelected" } else { "it-row" } role="option" aria-selected=selected.to_string() on:mousemove=move |_| state.composer_menu.update(|current| {
                  if let Some(current) = current { current.highlight = index; }
                }) on:mousedown=move |event| {
                  event.prevent_default();
                  activate_composer_menu_item(state, item.clone());
                }>
                  {(item.kind != "none").then(|| view! { <span class=format!("it-icon it-icon-{}", item.kind)>{if item.kind == "folder" { folder_icon(14).into_any() } else if item.kind == "session" { new_chat_icon(14).into_any() } else if item.kind == "file" { paperclip_icon(14).into_any() } else if item.kind == "goal" { gauge_icon(14).into_any() } else if item.kind == "plan" { plan_file_icon(14).into_any() } else if item.kind == "feedback" { paper_plane_icon(14).into_any() } else if item.kind == "compact" { compact_icon(14).into_any() } else if item.kind == "permission" { workspace_write_icon(14).into_any() } else if item.kind == "export" { download_icon(14).into_any() } else if item.kind == "model" { data_icon(14).into_any() } else { plus_icon(14).into_any() }}</span> })}
                  <span class="it-title">{item.label.clone()}</span>
                  {(item.label.to_lowercase() != item.name.to_lowercase()).then(|| view! { <span class="it-alias">{item.name.clone()}</span> })}
                  {(!item.description.is_empty()).then(|| view! { <span class="it-description">{item.description.clone()}</span> })}
                  {(item.kind == "folder").then(|| view! { <span class="it-trailing"><span class="it-drillHintText">{copy_value(&state.locale.get(), "slash.menu:drill.hint")}</span><kbd class="it-drillHint">{copy_value(&state.locale.get(), "slash.menu:drill.key")}</kbd><span class="it-drill" role="button" aria-label=copy_value(&state.locale.get(), "slash.menu:drill.aria")>{chevron_icon(12)}</span></span> })}
                </button>
              </> }
            }).collect_view()}
          </div> }
        })}</div>
      </Show>
    }
}

#[component]
fn Composer(state: ShellState, hero: bool) -> impl IntoView {
    let locale = state.locale;
    let empty = move || state.draft.with(|text| text.trim().is_empty());
    let no_content = move || {
        state.draft.with(|text| text.trim().is_empty())
            && state.attachments.with(|rows| rows.is_empty())
    };
    let permission_confirmation = RwSignal::new(None::<String>);
    let permission_acknowledged = RwSignal::new(false);
    let model_query = RwSignal::new(String::new());
    let model_picker = RwSignal::new(false);
    let open_model_picker = move |event: web_sys::MouseEvent| {
        event.stop_propagation();
        model_picker.set(true);
        focus_model_menu();
    };
    let model_menu_keydown = move |event: web_sys::KeyboardEvent| {
        if event.key() == "Escape"
            && model_picker.get_untracked()
            && displayed_model_row(state).is_some()
        {
            event.prevent_default();
            event.stop_propagation();
            model_picker.set(false);
            model_query.set(String::new());
            focus_model_menu();
        } else if !event
            .target()
            .is_some_and(|target| target.is_instance_of::<web_sys::HtmlInputElement>())
            || matches!(event.key().as_str(), "ArrowDown" | "ArrowUp")
        {
            menu_keydown(event);
        }
    };
    view! {
      <div class=if hero { "ib-root ib-hero" } else { "ib-root" }>
        <div class="ib-card" data-composer-card on:dragover=move |event| event.prevent_default() on:drop=move |event| {
          event.prevent_default();
          if let Some(files) = event.data_transfer().and_then(|data| data.files()) {
            intake_composer_files(state, files);
          }
        }>
          <div class="ib-overlayAnchor"><ComposerInputMenu state=state/></div>
          <div class="ib-scroll"><div class="ib-grow">
            <ComposerAttachments state=state/>
            <div class="ib-input" data-command-hint=move || {
              let draft = state.draft.get();
              state.composer_command_claim.get().and_then(|(_, shown, hint)| {
                let token = shown.trim_end();
                (draft.trim_end() == token).then(|| hint.unwrap_or_default()).filter(|hint| !hint.is_empty())
              }).unwrap_or_default()
            } contenteditable=move || (!state.sending.get()).to_string() role="textbox" aria-multiline="true" aria-label=move || copy_value(&locale.get(), if hero { "conversation:placeholder.hero" } else { "conversation:placeholder.default" }) data-composer-input data-placeholder=move || copy_value(&locale.get(), if hero { "conversation:placeholder.hero" } else { "conversation:placeholder.default" }) on:input=move |event| {
              if let Some(target) = event.target() {
                let element: web_sys::HtmlElement = target.unchecked_into();
                let text = composer_dom_text(&element);
                let capped = cap_composer_text(text);
                if capped.len() != element.inner_text().len() {
                  element.set_text_content(Some(&capped));
                }
                state.draft.set(capped);
                refresh_composer_menu(state);
              }
            } on:paste=move |event| {
              if let Some(files) = event.clipboard_data().and_then(|data| data.files()) {
                if files.length() > 0 {
                  event.prevent_default();
                  intake_composer_files(state, files);
                }
              }
            } on:keydown=move |event| {
              let guarded = COMPOSITION_GUARD.with(|guard| guard.guards(&event));
              if state.composer_menu.get_untracked().is_some() {
                match event.key().as_str() {
                  "ArrowDown" | "ArrowUp" => {
                    event.prevent_default();
                    state.composer_menu.update(|menu| if let Some(menu) = menu {
                      let len = menu.items.len();
                      if len > 0 { menu.highlight = if event.key() == "ArrowDown" { (menu.highlight + 1) % len } else { (menu.highlight + len - 1) % len }; }
                    });
                    scroll_composer_menu_selection();
                    return;
                  }
                  "Enter" | "Tab" => {
                    event.prevent_default();
                    if let Some(item) = state.composer_menu.get_untracked().and_then(|menu| menu.items.get(menu.highlight).cloned()) {
                      if event.key() == "Tab" && item.kind == "folder" {
                        replace_composer_trigger(state, format!("@{}", item.name));
                        refresh_composer_menu(state);
                      } else {
                        activate_composer_menu_item(state, item);
                      }
                    }
                    return;
                  }
                  "Escape" => {
                    event.prevent_default();
                    state.composer_menu.set(None);
                    return;
                  }
                  _ => {}
                }
              }
              if event.key() == "Escape" && current_session_running(state) {
                event.prevent_default();
                wasm_bindgen_futures::spawn_local(cancel_turn(state));
                return;
              }
              if event.key() == "Enter" && !event.shift_key() && !guarded && !event.is_composing() {
                event.prevent_default();
                wasm_bindgen_futures::spawn_local(send_prompt(
                    state,
                    if event.ctrl_key() || event.meta_key() {
                        ComposerSubmitGesture::Accelerated
                    } else {
                        ComposerSubmitGesture::Enter
                    },
                ));
              }
            }></div>
            <Show when=empty><div class="ib-placeholder"><span class="dsh-contents">{move || copy_value(&locale.get(), if hero { "conversation:placeholder.hero" } else { "conversation:placeholder.default" })}</span></div></Show>
          </div></div>
          <div class="ib-row">
            <div class="ib-tools"><button type="button" class="ib-add" aria-label=move || copy_value(&locale.get(), "conversation:input.commands") aria-haspopup="listbox" aria-expanded=move || state.composer_menu.get().is_some_and(|menu| menu.trigger == '/').to_string() on:mousedown=move |event| event.prevent_default() on:click=move |_| {
              let mut text = state.draft.get_untracked();
              let start = text.len();
              if !text.is_empty() && !text.ends_with(char::is_whitespace) { text.push(' '); }
              let start = if text.len() == start { start } else { text.len() };
              text.push('/');
              set_composer_text(state, text);
              open_slash_menu(state, start, String::new());
            }>{plus_icon(14)}</button><input type="file" multiple hidden data-composer-file-input on:change=move |event| {
              if let Some(target) = event.target() {
                let input = target.unchecked_into::<web_sys::HtmlInputElement>();
                if let Some(files) = input.files() { intake_composer_files(state, files); }
                input.set_value("");
              }
            }/><div class="ib-modes"><span class="dsh-menuAnchor" data-menu-root data-menu-anchor-for="permission"><button type="button" class="ps-trigger" aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some("permission")).to_string() aria-label=move || format!("Access mode, current: {}", permission_label(&state.current_permission.get(), &locale.get())) on:click=move |_| open_menu(state, "permission")><span class="ps-triggerIcon">{workspace_write_icon(16)}</span><span class="ps-triggerLabel">{move || permission_label(&state.current_permission.get(), &locale.get())}</span><span class=move || if state.active_menu.get() == Some("permission") { "ps-chevron ps-chevronOpen" } else { "ps-chevron" }>{chevron_icon(14)}</span></button>
              <Show when=move || state.active_menu.get() == Some("permission")><div class="dsh-workspace-menu dsh-menuComposerPermission" data-menu="permission" role="menu" on:keydown=menu_keydown>
                {move || state.permissions.get().into_iter().map(|row| {
                  let value = row.value.clone();
                  let select_value = row.value.clone();
                  view! { <button type="button" role="menuitem" data-selected=move || (state.current_permission.get() == value).then_some("true") on:click=move |_| {
                    state.active_menu.set(None);
                    if select_value == "danger-full-access" || select_value == "auto-review" {
                      permission_acknowledged.set(false);
                      permission_confirmation.set(Some(select_value.clone()));
                    } else {
                      spawn_permission_select(state, select_value.clone());
                    }
                  }><span class="dsh-menuItemIcon">{permission_menu_icon(&row.value, 16)}</span><span><strong>{row.label.clone()}</strong></span></button> }
                }).collect_view()}
              </div></Show>
            </span></div></div>
            <div class="ib-trailing"><div class="ib-standardControls"><div class="ms-root" data-menu-root><button type="button" class="ms-trigger" aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some("model")).to_string() aria-label=move || copy_value(&locale.get(), "model:trigger.selectAria") on:click=move |_| {
                model_query.set(String::new());
                model_picker.set(displayed_model_row(state).is_none());
                open_menu(state, "model");
                if state.active_menu.get_untracked() == Some("model") && model_picker.get_untracked() {
                    focus_model_menu();
                }
              }><span class="ms-triggerIcon">{data_icon(16)}</span><span class="ms-triggerLabel">{move || displayed_model_row(state).map(|row| row.label).unwrap_or_else(|| copy_value(&locale.get(), "model:trigger.fallback"))}</span>{move || displayed_model_row(state).and_then(|row| row.effort_label).map(|effort| view! { <span class="ms-triggerEffort">{effort}</span> })}<span class=move || if state.active_menu.get() == Some("model") { "ms-chevron ms-chevronOpen" } else { "ms-chevron" }>{chevron_icon(14)}</span></button>
              <Show when=move || state.active_menu.get() == Some("model")><div class="dsh-workspace-menu dsh-menuComposerModel" data-menu="model" role="menu" aria-label=move || copy_value(&locale.get(), "model:menu.aria") on:keydown:capture=model_menu_keydown>
                <Show when=move || !model_picker.get()>
                  <button type="button" role="menuitem" class="ms-modelCell" on:click=open_model_picker>
                    <span>{move || copy_value(&locale.get(), "model:menu.model")}</span>
                    <span class="ms-modelCellValue">{move || displayed_model_row(state).map(|row| row.label).unwrap_or_default()}</span>
                    {chevron_right_icon(12)}
                  </button>
                </Show>
                <Show when=move || model_picker.get()>
                <Show when=move || state.models.with(|rows| rows.len() > 4)>
                  <input type="search" class="hs-modalInput hs-modalInputMenu" aria-label=move || copy_value(&locale.get(), "model:search.placeholder") placeholder=move || copy_value(&locale.get(), "model:search.placeholder") prop:value=move || model_query.get() on:input=move |event| {
                    if let Some(target) = event.target() { model_query.set(target.unchecked_into::<web_sys::HtmlInputElement>().value()); }
                  }/>
                </Show>
                {move || {
                  let query = model_query.get().to_ascii_lowercase();
                  let models = state.models.get();
                  let empty = models.is_empty();
                  let selected_row = displayed_model_row(state);
                  let mut groups: Vec<(String, String, Vec<ModelRow>)> = Vec::new();
                  for row in models.into_iter().filter(|row| query.is_empty() || row.label.to_ascii_lowercase().contains(&query) || row.group.to_ascii_lowercase().contains(&query)) {
                    if let Some((_, _, rows)) = groups.iter_mut().find(|(provider, _, _)| *provider == row.provider) {
                      rows.push(row);
                    } else {
                      groups.push((row.provider.clone(), row.group.clone(), vec![row]));
                    }
                  }
                  if groups.is_empty() {
                    return view! { <div class="ms-empty" role="status">{copy_value(&locale.get(), if empty { "model:empty.models" } else { "model:search.empty" })}</div> }.into_any();
                  }
                  groups.into_iter().map(|(_, group, rows)| {
                    let selected_row = selected_row.as_ref();
                    let label = group.clone();
                    view! { <div role="group" aria-label=label>
                    <div class="ms-modelGroupLabel" aria-hidden="true">{group}</div>
                    {rows.into_iter().map(|row| {
                    let provider = row.provider.clone(); let model = row.model.clone(); let row_select = row.clone();
                    let selected = selected_row
                        .is_some_and(|selected| selected.provider == row.provider && selected.model == row.model);
                    view! { <button type="button" role="menuitem" data-selected=selected.then_some("true") on:click=move |_| {
                      state.active_menu.set(None);
                      if selected {
                        return;
                      }
                      let requested = BrowserModelSelection {
                        provider: row_select.provider.clone(),
                        model: row_select.model.clone(),
                        effort: None,
                      };
                      state.optimistic_model_selection.set(Some(requested.clone()));
                      if let Some(session_id) = state.session_id.get_untracked() {
                        let provider = provider.clone(); let model = model.clone();
                        wasm_bindgen_futures::spawn_local(async move {
                          if unary_call("session/selectModel", json!({"request":{"sessionId":session_id,"provider":provider,"model":model}})).await.is_err()
                            && state.optimistic_model_selection.get_untracked() == Some(requested)
                          {
                            // The oracle keeps the prior current selection when
                            // selectModel fails; optimistic browser state must not
                            // pin a route the Session never recorded.
                            state.optimistic_model_selection.set(None);
                          }
                        });
                      }
                    }><span><strong>{row.label}</strong></span></button> }
                    }).collect_view()}
                    </div> }
                  }).collect_view().into_any()
                }}
                </Show>
              </div></Show>
            </div></div><div class="ib-activity"><div class="dsh-displayContents"></div></div>
              <Show when=move || current_session_running(state) && state.sending.get()>
                <button type="button" class="ib-primary" aria-label=move || copy_value(&locale.get(), "conversation:input.stop") on:mousedown=move |event| event.prevent_default() on:click=move |_| wasm_bindgen_futures::spawn_local(cancel_turn(state))>{stop_icon(16)}</button>
              </Show>
              <button type="button" class="ib-primary" data-sending=move || state.sending.get().then_some("") aria-busy=move || state.sending.get().to_string() aria-label=move || copy_value(&locale.get(), if current_session_running(state) && no_content() && !state.sending.get() { "conversation:input.stop" } else if state.sending.get() { "conversation:input.sending" } else if browser_retryable_failure(state) { "conversation:input.continue" } else if current_session_running(state) && !no_content() { if state.busy_enter.get() == InputSubmitMode::Steer { "conversation:input.send.steer" } else { "conversation:input.send.queue" } } else { "conversation:input.send" }) disabled=move || if current_session_running(state) && no_content() && !state.sending.get() { false } else if browser_retryable_failure(state) { state.sending.get() } else { no_content() || state.sending.get() } on:mousedown=move |event| event.prevent_default() on:click=move |_| {
                if current_session_running(state) && no_content() && !state.sending.get() {
                  wasm_bindgen_futures::spawn_local(cancel_turn(state));
                } else if browser_retryable_failure(state) {
                  wasm_bindgen_futures::spawn_local(retry_failed_turn(state));
                } else {
                  wasm_bindgen_futures::spawn_local(send_prompt(state, ComposerSubmitGesture::Enter));
                }
              }>{move || if state.sending.get() { sending_icon(16).into_any() } else if current_session_running(state) && no_content() { stop_icon(16).into_any() } else { send_icon(16).into_any() }}</button></div>
          </div>
        </div>
        <div class="ib-dock">{(!hero).then(|| view! { <><ActivityStatsPill state=state/><UsageStatsPill state=state/><ContextMeter state=state/></> })}</div>
        <Show when=move || permission_confirmation.get().is_some()><div class="dsh-riskBackdrop"><div class="dsh-riskModal" role="dialog" aria-modal="true">
          <h2>{move || if permission_confirmation.get().as_deref() == Some("auto-review") { copy_value(&locale.get(), "permission.access:auto.confirm.title") } else { copy_value(&locale.get(), "permission.access:confirm.title") }}</h2>
          <button type="button" class="dsh-riskClose" aria-label=move || copy_value(&locale.get(), "common:close") on:click=move |_| {
            permission_acknowledged.set(false);
            permission_confirmation.set(None);
          }>{close_icon(14)}</button>
          <p>{move || if permission_confirmation.get().as_deref() == Some("auto-review") { copy_value(&locale.get(), "permission.access:auto.confirm.description") } else { copy_value(&locale.get(), "permission.access:confirm.description") }}</p>
          <label class="dsh-riskAcknowledge"><input type="checkbox" on:change=move |event| {
            if let Some(target) = event.target() { permission_acknowledged.set(target.unchecked_into::<web_sys::HtmlInputElement>().checked()); }
          }/><span>{move || if permission_confirmation.get().as_deref() == Some("auto-review") { copy_value(&locale.get(), "permission.access:auto.confirm.acknowledge") } else { copy_value(&locale.get(), "permission.access:confirm.acknowledge") }}</span></label>
          <div class="dsh-riskActions"><button type="button" class="dsh-riskCancel" on:click=move |_| {
            permission_acknowledged.set(false);
            permission_confirmation.set(None);
          }>{move || copy_value(&locale.get(), "permission.access:confirm.cancel")}</button><button type="button" class="dsh-riskConfirm" disabled=move || !permission_acknowledged.get() on:click=move |_| {
            if let Some(preset) = permission_confirmation.get() {
              spawn_permission_select(state, preset);
            }
            permission_acknowledged.set(false);
            permission_confirmation.set(None);
          }>{move || if permission_confirmation.get().as_deref() == Some("auto-review") { copy_value(&locale.get(), "permission.access:auto.confirm.enable") } else { copy_value(&locale.get(), "permission.access:confirm.enable") }}</button></div>
        </div></div></Show>
      </div>
    }
}

fn focus_model_menu() {
    wasm_bindgen_futures::spawn_local(async {
        gloo_timers::future::TimeoutFuture::new(0).await;
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        for selector in [
            "[data-menu='model'] input",
            "[data-menu='model'] button[data-selected]",
            "[data-menu='model'] button",
        ] {
            if let Some(element) = document
                .query_selector(selector)
                .ok()
                .flatten()
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = element.focus();
                break;
            }
        }
    });
}

fn guide_sidebar_tab(locale: &str, pane: u8) -> RightSidebarTab {
    RightSidebarTab {
        id: format!("guide-{}", Uuid::new_v4()),
        kind: RightDockTabKind::Guide,
        pane,
        title: copy_value(locale, "sidebarRight:tab.guide.title"),
        files: None,
        terminal: None,
        browser: None,
        plan: None,
        changes_review: None,
        review_file: None,
    }
}

fn seed_rightbar_if_empty(state: ShellState) {
    if state
        .rightbar_tabs
        .get_untracked()
        .iter()
        .all(|tab| tab.pane != 0)
    {
        let tab = guide_sidebar_tab(&state.locale.get_untracked(), 0);
        let id = tab.id.clone();
        state.rightbar_tabs.update(|tabs| {
            if tabs.len() < MAX_SIDEBAR_TABS {
                tabs.push(tab);
            }
        });
        state.rightbar_active.set(Some(id));
    }
}

fn expand_rightbar(state: ShellState) {
    state.rightbar_expanded.set(true);
    seed_rightbar_if_empty(state);
}

fn active_id_for_pane(state: ShellState, pane: u8) -> Option<String> {
    if pane == 1 {
        state.rightbar_active_secondary.get_untracked()
    } else {
        state.rightbar_active.get_untracked()
    }
}

fn set_active_tab(state: ShellState, pane: u8, tab_id: Option<String>) {
    let present = tab_id.is_some();
    if pane == 1 {
        state.rightbar_active_secondary.set(tab_id);
    } else {
        state.rightbar_active.set(tab_id);
    }
    if present {
        state.rightbar_focused_pane.set(pane);
    }
}

fn add_or_focus_guide(state: ShellState, pane: u8) {
    if pane == 1 && !state.rightbar_split.get_untracked() {
        return;
    }
    if let Some(existing) = state
        .rightbar_tabs
        .get_untracked()
        .into_iter()
        .find(|tab| tab.kind == RightDockTabKind::Guide && tab.pane == pane)
    {
        set_active_tab(state, pane, Some(existing.id));
        return;
    }
    let tab = guide_sidebar_tab(&state.locale.get_untracked(), pane);
    let id = tab.id.clone();
    state.rightbar_tabs.update(|tabs| {
        if tabs.len() < MAX_SIDEBAR_TABS {
            tabs.push(tab);
        }
    });
    set_active_tab(state, pane, Some(id));
}

fn update_rightbar_tab(state: ShellState, tab_id: &str, mutate: impl FnOnce(&mut RightSidebarTab)) {
    state.rightbar_tabs.update(|tabs| {
        if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == tab_id) {
            mutate(tab);
        }
    });
}

fn active_rightbar_tab_id(state: ShellState) -> String {
    active_id_for_pane(state, state.rightbar_focused_pane.get_untracked()).unwrap_or_default()
}

fn sole_docked_guide(tabs: &[RightSidebarTab], tab_id: &str, split: bool) -> bool {
    if split {
        return false;
    }
    let Some(tab) = tabs.iter().find(|tab| tab.id == tab_id) else {
        return false;
    };
    tab.kind == RightDockTabKind::Guide
        && tabs
            .iter()
            .filter(|candidate| candidate.pane == tab.pane)
            .count()
            == 1
}

fn can_close_rightbar_tab(tabs: &[RightSidebarTab], tab_id: &str, split: bool) -> bool {
    tabs.iter().any(|tab| tab.id == tab_id) && !sole_docked_guide(tabs, tab_id, split)
}

fn focus_rightbar_pane(pane: u8) {
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        let selector = format!("[data-dockkit-pane][data-dockkit-column='{pane}']");
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.query_selector(&selector).ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
}

/// Close one tab through the same settle rules the oracle store applies: an
/// emptied split pane merges away, an emptied root pane receives the default
/// guide while the column is expanded, and focus moves to the surviving pane.
fn focus_rightbar_tab_chip(pane: u8, tab_id: String) {
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(0).await;
        let selector = format!("[data-dockkit-column='{pane}'] [data-dockkit-tab='{tab_id}']");
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.query_selector(&selector).ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
}

fn dismiss_rightbar_tab_menu(state: ShellState) {
    let Some(menu) = state.rightbar_tab_menu.get_untracked() else {
        return;
    };
    state.rightbar_tab_menu.set(None);
    focus_rightbar_tab_chip(menu.pane, menu.tab_id);
}

fn rightbar_tab_keydown(
    state: ShellState,
    pane: u8,
    tab_id: String,
    event: web_sys::KeyboardEvent,
) {
    if event.alt_key()
        || event.ctrl_key()
        || event.meta_key()
        || event.shift_key()
        || event.is_composing()
    {
        return;
    }
    let from_child = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
        .is_some_and(|target| target.tag_name() != "DIV");
    if from_child {
        return;
    }
    let tabs = state
        .rightbar_tabs
        .get_untracked()
        .into_iter()
        .filter(|tab| tab.pane == pane)
        .map(|tab| tab.id)
        .collect::<Vec<_>>();
    let Some(index) = tabs.iter().position(|candidate| candidate == &tab_id) else {
        return;
    };
    let count = tabs.len();
    let next = match event.key().as_str() {
        "ArrowLeft" if count > 0 => Some(tabs[(index + count - 1) % count].clone()),
        "ArrowRight" if count > 0 => Some(tabs[(index + 1) % count].clone()),
        "Home" => tabs.first().cloned(),
        "End" => tabs.last().cloned(),
        "Enter" | " " => {
            event.prevent_default();
            set_active_tab(state, pane, Some(tab_id));
            return;
        }
        _ => None,
    };
    if let Some(next) = next {
        event.prevent_default();
        focus_rightbar_tab_chip(pane, next);
    }
}

fn close_rightbar_tab(state: ShellState, tab_id: String) {
    let before = state.rightbar_tabs.get_untracked();
    let split = state.rightbar_split.get_untracked();
    if !can_close_rightbar_tab(&before, &tab_id, split) {
        return;
    }
    let Some((closed_index, closed)) = before
        .iter()
        .enumerate()
        .find(|(_, tab)| tab.id == tab_id)
        .map(|(index, tab)| (index, tab.clone()))
    else {
        return;
    };
    if closed.kind == RightDockTabKind::Terminal {
        state
            .terminal_attachments
            .update(|rows| rows.retain(|(attached_tab, _)| *attached_tab != tab_id));
        if let (Some(session_id), Some(terminal_id)) = (
            state.session_id.get_untracked(),
            closed
                .terminal
                .as_ref()
                .and_then(|terminal| terminal.terminal_id.clone()),
        ) {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = unary_call(
                    "terminal/close",
                    json!({"agentId": session_id, "id": terminal_id}),
                )
                .await;
            });
        }
    }
    let pane = closed.pane;
    let was_active = active_id_for_pane(state, pane).as_deref() == Some(tab_id.as_str());
    let focus_was_inside = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .and_then(|element| element.closest("[data-sidebar-right-tab]").ok().flatten())
        .and_then(|element| element.get_attribute("data-sidebar-right-tab"))
        .as_deref()
        == Some(tab_id.as_str());
    let same_pane_before = before
        .iter()
        .filter(|tab| tab.pane == pane)
        .cloned()
        .collect::<Vec<_>>();
    let closed_in_pane = same_pane_before
        .iter()
        .position(|tab| tab.id == tab_id)
        .unwrap_or(0);
    state.rightbar_tabs.update(|tabs| {
        tabs.retain(|tab| tab.id != tab_id);
    });
    let mut next_active = None;
    if was_active {
        let remaining = state
            .rightbar_tabs
            .get_untracked()
            .into_iter()
            .filter(|tab| tab.pane == pane)
            .collect::<Vec<_>>();
        next_active = remaining
            .get(closed_in_pane.min(remaining.len().saturating_sub(1)))
            .or_else(|| remaining.last())
            .map(|tab| tab.id.clone());
        set_active_tab(state, pane, next_active.clone());
    }
    // Split settle: a split pane with no tabs disappears; if the root emptied
    // instead, the split column becomes the root rather than leaving a hole.
    if state.rightbar_split.get_untracked() {
        let tabs = state.rightbar_tabs.get_untracked();
        let root_empty = tabs.iter().all(|tab| tab.pane != 0);
        let secondary_empty = tabs.iter().all(|tab| tab.pane != 1);
        if secondary_empty {
            state.rightbar_split.set(false);
            state.rightbar_active_secondary.set(None);
            if state.rightbar_focused_pane.get_untracked() == 1 {
                state.rightbar_focused_pane.set(0);
            }
        } else if root_empty {
            // The root dock is never left empty while the column is expanded:
            // the settle planner seeds the current default page there. Side
            // panes are the only ones that merge away.
            seed_rightbar_if_empty(state);
        }
    }
    if !state.rightbar_split.get_untracked() && state.rightbar_tabs.get_untracked().is_empty() {
        // Closing the only docked non-guide tab closes the column with it. The
        // empty surface is legal while collapsed; expanding later seeds the
        // then-current default page.
        state.rightbar_expanded.set(false);
        state.rightbar_fullscreen.set(false);
        state.rightbar_active.set(None);
    } else if state.rightbar_expanded.get_untracked() {
        seed_rightbar_if_empty(state);
    } else if state.rightbar_tabs.get_untracked().is_empty() {
        state.rightbar_active.set(None);
    }
    state.rightbar_tab_menu.update(|menu| {
        if menu.as_ref().is_some_and(|menu| menu.tab_id == tab_id) {
            *menu = None;
        }
    });
    if focus_was_inside || was_active && next_active.is_none() {
        focus_rightbar_pane(if state.rightbar_split.get_untracked() {
            pane
        } else {
            0
        });
    }
    let _ = closed_index;
}

fn close_rightbar_tabs(state: ShellState, ids: Vec<String>) {
    for id in ids {
        close_rightbar_tab(state, id);
    }
}

/// The oracle split seeds the new right-hand pane with the default page. It is
/// refused once two docked panes exist or the source pane is empty.
fn split_rightbar(state: ShellState) {
    if state.rightbar_split.get_untracked()
        || state
            .rightbar_tabs
            .get_untracked()
            .iter()
            .all(|tab| tab.pane != 0)
    {
        return;
    }
    expand_rightbar(state);
    state.rightbar_split.set(true);
    add_or_focus_guide(state, 1);
    state.rightbar_focused_pane.set(1);
    focus_rightbar_pane(1);
}

fn join_sidebar_file_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

fn sidebar_parent_path(path: &str) -> &str {
    path.rsplit_once('/')
        .map(|(parent, _)| parent)
        .unwrap_or("")
}

fn sidebar_path_hidden(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

fn sidebar_file_entries(value: &Value, parent: &str) -> (Vec<SidebarFileEntry>, bool) {
    let entries = value
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_SIDEBAR_FILE_ENTRIES)
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?.to_owned();
            Some(SidebarFileEntry {
                path: join_sidebar_file_path(parent, &name),
                name,
                kind: entry
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("other")
                    .to_owned(),
            })
        })
        .collect::<Vec<_>>();
    (
        entries,
        value
            .get("truncated")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    )
}

fn replace_sidebar_level(
    files: &mut SidebarFilesState,
    parent: &str,
    entries: Vec<SidebarFileEntry>,
) {
    let prefix = if parent.is_empty() {
        String::new()
    } else {
        format!("{parent}/")
    };
    files.entries.retain(|entry| {
        if parent.is_empty() {
            false
        } else {
            !entry.path.starts_with(&prefix)
        }
    });
    files.entries.extend(entries);
}

fn workspace_file_root(state: ShellState, session_id: &str) -> Option<String> {
    state
        .sessions
        .get_untracked()
        .into_iter()
        .find(|session| session.id == session_id)
        .and_then(|session| session.cwd)
        .or_else(|| {
            let workspace_id = state
                .draft_workspace
                .get_untracked()
                .or_else(|| state.selected_workspace.get_untracked());
            state
                .workspaces
                .get_untracked()
                .into_iter()
                .find(|workspace| Some(&workspace.id) == workspace_id.as_ref())
                .map(|workspace| workspace.path)
        })
}

async fn load_sidebar_files(state: ShellState, tab_id: String, path: String) {
    let root = path.is_empty();
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(files) = &mut tab.files {
            if root {
                files.status = "loading".to_owned();
                files.error = None;
            } else if !files.loading.contains(&path) {
                files.loading.push(path.clone());
            }
            files
                .directory_errors
                .retain(|(candidate, _)| candidate != &path);
        }
    });
    let Some(session_id) = state.session_id.get_untracked() else {
        update_rightbar_tab(state, &tab_id, |tab| {
            if let Some(files) = &mut tab.files {
                files.loading.retain(|candidate| candidate != &path);
                let message = copy_value(
                    &state.locale.get_untracked(),
                    "sidebarFiles:shortcut.noSession",
                );
                if root {
                    files.status = "error".to_owned();
                    files.error = Some(message);
                } else {
                    files.directory_errors.push((path.clone(), message));
                }
            }
        });
        return;
    };
    let result = unary_call(
        "workspaceFiles/list",
        json!({"workspaceFileScopeId": session_id, "path": path}),
    )
    .await;
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(files) = &mut tab.files {
            files.loading.retain(|candidate| candidate != &path);
            match result {
                Ok(ref value) => {
                    let (entries, truncated) = sidebar_file_entries(value, &path);
                    replace_sidebar_level(files, &path, entries);
                    if !files.loaded.contains(&path) {
                        files.loaded.push(path.clone());
                    }
                    files.truncated |= truncated;
                    files
                        .directory_errors
                        .retain(|(candidate, _)| candidate != &path);
                    if root {
                        files.status = "ready".to_owned();
                        files.error = None;
                        files.truncated = truncated;
                    }
                }
                Err(ref error) => {
                    if root {
                        files.entries.clear();
                        files.status = "error".to_owned();
                        files.error = Some(error.clone());
                    } else {
                        files.directory_errors.push((path.clone(), error.clone()));
                    }
                }
            }
        }
    });
}

fn toggle_sidebar_directory(state: ShellState, tab_id: String, path: String) {
    let mut should_load = false;
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(files) = &mut tab.files {
            if let Some(index) = files
                .expanded
                .iter()
                .position(|candidate| candidate == &path)
            {
                files.expanded.remove(index);
            } else {
                files.expanded.push(path.clone());
                should_load = !files.loaded.contains(&path) && !files.loading.contains(&path);
            }
        }
    });
    if should_load {
        wasm_bindgen_futures::spawn_local(load_sidebar_files(state, tab_id, path));
    }
}

fn parse_sidebar_search_matches(value: &Value) -> Vec<SidebarFileEntry> {
    value
        .get("matches")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_SIDEBAR_FILE_ENTRIES)
        .filter_map(|entry| {
            let path = entry.get("path")?.as_str()?.to_owned();
            let name = path.rsplit('/').next()?.to_owned();
            Some(SidebarFileEntry {
                name,
                path,
                kind: entry
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("other")
                    .to_owned(),
            })
        })
        .collect()
}

async fn search_sidebar_files(state: ShellState, tab_id: String, generation: u64) {
    gloo_timers::future::TimeoutFuture::new(120).await;
    let Some((query, show_hidden, respect_gitignore, rules)) = state
        .rightbar_tabs
        .get_untracked()
        .into_iter()
        .find(|tab| tab.id == tab_id)
        .and_then(|tab| tab.files)
        .map(|files| {
            (
                files.query.trim().to_owned(),
                files.show_hidden,
                files.respect_gitignore,
                files.rules.clone(),
            )
        })
    else {
        return;
    };
    if query.is_empty() {
        return;
    }
    let Some(session_id) = state.session_id.get_untracked() else {
        return;
    };
    let result = unary_call(
        "workspaceFiles/search",
        json!({
            "workspaceFileScopeId": session_id,
            "request": {
                "query": query,
                "excludedPaths": rules,
                "includeHidden": show_hidden,
                "respectGitignore": respect_gitignore,
            },
        }),
    )
    .await;
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(files) = &mut tab.files {
            if files.search_generation != generation {
                return;
            }
            files.search_pending = false;
            match result {
                Ok(ref value) => {
                    files.search_results = parse_sidebar_search_matches(value);
                    files.search_error = None;
                    files.search_truncated = value
                        .get("truncated")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    files.search_incomplete = value
                        .get("incomplete")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                }
                Err(ref error) => {
                    files.search_results.clear();
                    files.search_error = Some(error.clone());
                    files.search_truncated = false;
                    files.search_incomplete = false;
                }
            }
        }
    });
}

fn queue_sidebar_search(state: ShellState, tab_id: String, value: String) {
    let mut generation = 0;
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(files) = &mut tab.files {
            files.query = value;
            files.search_generation = files.search_generation.saturating_add(1);
            generation = files.search_generation;
            files.search_pending = !files.query.trim().is_empty();
            if !files.search_pending {
                files.search_results.clear();
                files.search_error = None;
                files.search_truncated = false;
                files.search_incomplete = false;
            }
        }
    });
    if generation != 0 {
        wasm_bindgen_futures::spawn_local(search_sidebar_files(state, tab_id, generation));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SidebarFileRow {
    entry: SidebarFileEntry,
    depth: usize,
    expanded: bool,
    hidden: bool,
}

fn sidebar_tree_rows(
    entries: &[SidebarFileEntry],
    expanded: &[String],
    show_hidden: bool,
) -> Vec<SidebarFileRow> {
    fn children<'a>(entries: &'a [SidebarFileEntry], parent: &str) -> Vec<&'a SidebarFileEntry> {
        let mut rows = entries
            .iter()
            .filter(|entry| sidebar_parent_path(&entry.path) == parent)
            .collect::<Vec<_>>();
        // Oracle FileTree order: directories first, then files/others, each in
        // natural case-insensitive name order (`Intl.Collator numeric:true`).
        rows.sort_by(|left, right| {
            (right.kind == "directory")
                .cmp(&(left.kind == "directory"))
                .then_with(|| {
                    natural_name_compare(&left.name, &right.name)
                        .then_with(|| left.name.cmp(&right.name))
                })
        });
        rows
    }
    fn visit(
        entries: &[SidebarFileEntry],
        expanded: &[String],
        show_hidden: bool,
        parent: &str,
        depth: usize,
        rows: &mut Vec<SidebarFileRow>,
    ) {
        for entry in children(entries, parent) {
            let hidden = sidebar_path_hidden(&entry.path);
            if hidden && !show_hidden {
                continue;
            }
            let is_expanded = expanded.iter().any(|candidate| candidate == &entry.path);
            rows.push(SidebarFileRow {
                entry: entry.clone(),
                depth,
                expanded: is_expanded,
                hidden,
            });
            if entry.kind == "directory" && is_expanded {
                visit(entries, expanded, show_hidden, &entry.path, depth + 1, rows);
            }
        }
    }
    let mut rows = Vec::new();
    visit(entries, expanded, show_hidden, "", 0, &mut rows);
    rows
}

async fn create_sidebar_terminal(state: ShellState, tab_id: String) {
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(terminal) = &mut tab.terminal {
            terminal.status = "loading".to_owned();
            terminal.error = None;
            terminal.issue = None;
        }
    });
    let Some(session_id) = state.session_id.get_untracked() else {
        update_rightbar_tab(state, &tab_id, |tab| {
            if let Some(terminal) = &mut tab.terminal {
                terminal.status = "error".to_owned();
                terminal.error = Some(copy_value(
                    &state.locale.get_untracked(),
                    "sidebarTerminal:shortcut.noSession",
                ));
            }
        });
        return;
    };
    let environment = match unary_call("terminal/environment", json!({"agentId": session_id})).await
    {
        Ok(environment) => environment,
        Err(_) => {
            update_rightbar_tab(state, &tab_id, |tab| {
                if let Some(terminal) = &mut tab.terminal {
                    terminal.status = "error".to_owned();
                    terminal.error = Some(copy_value(
                        &state.locale.get_untracked(),
                        "sidebarTerminal:unavailable",
                    ));
                }
            });
            return;
        }
    };
    let max_cols = environment
        .get("maxCols")
        .and_then(Value::as_u64)
        .unwrap_or(240) as usize;
    let max_rows = environment
        .get("maxRows")
        .and_then(Value::as_u64)
        .unwrap_or(80) as usize;
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(terminal) = &mut tab.terminal {
            terminal.max_input_bytes = environment
                .get("maxInputBytes")
                .and_then(Value::as_u64)
                .unwrap_or(1024) as usize;
            terminal.max_buffered_bytes = environment
                .get("maxBufferedBytes")
                .and_then(Value::as_u64)
                .unwrap_or(64 * 1024) as usize;
            terminal.max_cols = max_cols;
            terminal.max_rows = max_rows;
            terminal.scrollback = environment
                .get("scrollback")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
        }
    });
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(terminal) = &mut tab.terminal {
            terminal.status = "creating".to_owned();
        }
    });
    let terminal_id = format!("web-terminal-{}", Uuid::new_v4());
    let mut shell_path = state.terminal_shell.get_untracked();
    if shell_path.is_empty() {
        if let Ok(shells) = unary_call("terminal/shells", json!({"agentId": session_id})).await {
            let rows = shells.as_array().cloned().unwrap_or_default();
            shell_path = rows
                .iter()
                .filter_map(|row| row.get("path").and_then(Value::as_str))
                .find(|path| *path == load_terminal_shell_preference())
                .or_else(|| {
                    rows.first()
                        .and_then(|row| row.get("path").and_then(Value::as_str))
                })
                .unwrap_or_default()
                .to_owned();
            if !shell_path.is_empty() {
                remember_terminal_shell_preference(&shell_path);
                state.terminal_shell.set(shell_path.clone());
            }
        }
    }
    let mut terminal_request = json!({"id": terminal_id, "cols": 80.min(max_cols).max(2), "rows": 24.min(max_rows).max(1)});
    if !shell_path.is_empty() {
        terminal_request["shellPath"] = json!(shell_path);
    }
    let request = json!({
        "agentId": session_id,
        "request": terminal_request,
    });
    match unary_call("terminal/create", request).await {
        Ok(value) => {
            let title = value
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Terminal")
                .to_owned();
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            update_rightbar_tab(state, &tab_id, |tab| {
                tab.title = title.clone();
                if let Some(terminal) = &mut tab.terminal {
                    terminal.status = "connecting".to_owned();
                    terminal.terminal_id = Some(id);
                    terminal.title = title;
                    let next_title = apply_terminal_info(terminal, &value);
                    if let Some(next_title) = next_title {
                        terminal.title = next_title.clone();
                        tab.title = next_title;
                    }
                    terminal.screen.clear();
                    terminal.emulator = terminal_text::TerminalEmulator::default();
                    terminal.writable = true;
                    terminal.error = None;
                }
            });
        }
        Err(error) => update_rightbar_tab(state, &tab_id, |tab| {
            if let Some(terminal) = &mut tab.terminal {
                terminal.status = "error".to_owned();
                if error.to_ascii_lowercase().contains("limit") {
                    terminal.issue = Some("terminalLimit".to_owned());
                    terminal.error = Some(copy_value(
                        &state.locale.get_untracked(),
                        "sidebarTerminal:terminalLimit",
                    ));
                } else {
                    terminal.error = Some(error);
                }
            }
        }),
    }
}

fn open_sidebar_kind(state: ShellState, kind: RightDockTabKind) {
    expand_rightbar(state);
    let pane = if state.rightbar_split.get_untracked() {
        state.rightbar_focused_pane.get_untracked()
    } else {
        0
    };
    // Oracle page uniqueness is per pane. Terminal and Browser declare
    // `multiple: true`; Files is a page and deduplicates in its target pane.
    if kind == RightDockTabKind::Files {
        if let Some(existing) = state
            .rightbar_tabs
            .get_untracked()
            .into_iter()
            .find(|tab| tab.kind == RightDockTabKind::Files && tab.pane == pane)
        {
            let replaced_guide = state
                .rightbar_tabs
                .get_untracked()
                .into_iter()
                .find(|tab| {
                    tab.pane == pane
                        && tab.kind == RightDockTabKind::Guide
                        && active_id_for_pane(state, pane).as_deref() == Some(tab.id.as_str())
                })
                .map(|tab| tab.id);
            set_active_tab(state, pane, Some(existing.id));
            if let Some(guide_id) = replaced_guide {
                close_rightbar_tab(state, guide_id);
            }
            return;
        }
    }
    let locale = state.locale.get_untracked();
    let id = format!("{}-{}", kind.as_str(), Uuid::new_v4());
    let title = match kind {
        RightDockTabKind::Files => copy_value(&locale, "sidebarFiles:type.label"),
        RightDockTabKind::Terminal => copy_value(&locale, "sidebarTerminal:title"),
        RightDockTabKind::Browser => copy_value(&locale, "sidebarBrowser:type.label"),
        _ => copy_value(&locale, "sidebarRight:tab.guide.title"),
    };
    let tab = RightSidebarTab {
        id: id.clone(),
        kind,
        pane,
        title,
        files: (kind == RightDockTabKind::Files).then(|| SidebarFilesState {
            status: "loading".to_owned(),
            ..SidebarFilesState::default()
        }),
        terminal: (kind == RightDockTabKind::Terminal).then(|| SidebarTerminalState {
            status: "loading".to_owned(),
            title: copy_value(&locale, "sidebarTerminal:title"),
            ..SidebarTerminalState::default()
        }),
        browser: (kind == RightDockTabKind::Browser).then(|| SidebarBrowserState {
            status: "start".to_owned(),
            sandboxed: true,
            ..SidebarBrowserState::default()
        }),
        plan: None,
        changes_review: None,
        review_file: None,
    };
    let active = active_id_for_pane(state, pane);
    state.rightbar_tabs.update(|tabs| {
        let replacement = active.as_ref().and_then(|active_id| {
            tabs.iter().position(|tab| {
                tab.id == *active_id && tab.pane == pane && tab.kind == RightDockTabKind::Guide
            })
        });
        if let Some(index) = replacement {
            tabs[index] = tab.clone();
        } else if tabs.len() < MAX_SIDEBAR_TABS {
            tabs.push(tab.clone());
        }
    });
    set_active_tab(state, pane, Some(id.clone()));
    match kind {
        RightDockTabKind::Files => {
            wasm_bindgen_futures::spawn_local(load_sidebar_files(state, id, String::new()))
        }
        RightDockTabKind::Terminal => {
            wasm_bindgen_futures::spawn_local(create_sidebar_terminal(state, id))
        }
        _ => {}
    }
}

/// Oracle `openPlan`/`openReview` seam (ui-plan PlanCard.tsx): open or focus the exact
/// plan document as a tab in this session's right Sidebar. The active guide tab is
/// replaced in place, matching the shell's other surface opens; the tab set stays
/// bounded by MAX_SIDEBAR_TABS.
fn open_plan_preview(state: ShellState, identity: String, title: String, markdown: String) {
    expand_rightbar(state);
    if let Some(existing) = state.rightbar_tabs.get_untracked().into_iter().find(|tab| {
        tab.kind == RightDockTabKind::Plan
            && tab
                .plan
                .as_ref()
                .is_some_and(|plan| plan.identity == identity)
    }) {
        let pane = existing.pane;
        set_active_tab(state, pane, Some(existing.id));
        return;
    }
    let id = format!("plan-{}", Uuid::new_v4());
    let tab = RightSidebarTab {
        id: id.clone(),
        kind: RightDockTabKind::Plan,
        pane: if state.rightbar_split.get_untracked() {
            state.rightbar_focused_pane.get_untracked()
        } else {
            0
        },
        title: title.clone(),
        files: None,
        terminal: None,
        browser: None,
        plan: Some(SidebarPlanState {
            identity,
            title,
            markdown,
        }),
        changes_review: None,
        review_file: None,
    };
    let pane = tab.pane;
    let active = active_id_for_pane(state, pane);
    state.rightbar_tabs.update(|tabs| {
        let replacement = active.as_ref().and_then(|active_id| {
            tabs.iter().position(|tab| {
                tab.id == *active_id && tab.pane == pane && tab.kind == RightDockTabKind::Guide
            })
        });
        if let Some(index) = replacement {
            tabs[index] = tab.clone();
        } else if tabs.len() < MAX_SIDEBAR_TABS {
            tabs.push(tab.clone());
        }
    });
    set_active_tab(state, pane, Some(id));
}

fn open_changes_review(state: ShellState, title: String, mut review: SidebarChangesReview) {
    expand_rightbar(state);
    if let Some(existing) = state.rightbar_tabs.get_untracked().into_iter().find(|tab| {
        tab.changes_review
            .as_ref()
            .is_some_and(|open| open.session == review.session && open.seq == review.seq)
    }) {
        update_rightbar_tab(state, &existing.id, |tab| {
            if let Some(open) = &tab.changes_review {
                review.split = open.split;
                review.wrap = open.wrap;
            }
            tab.changes_review = Some(review);
        });
        set_active_tab(state, existing.pane, Some(existing.id));
        return;
    }
    let pane = if state.rightbar_split.get_untracked() {
        state.rightbar_focused_pane.get_untracked()
    } else {
        0
    };
    let id = format!("changes-review-{}", Uuid::new_v4());
    let tab = RightSidebarTab {
        id: id.clone(),
        kind: RightDockTabKind::ChangesReview,
        pane,
        title,
        files: None,
        terminal: None,
        browser: None,
        plan: None,
        changes_review: Some(review),
        review_file: None,
    };
    let active = active_id_for_pane(state, pane);
    state.rightbar_tabs.update(|tabs| {
        let replacement = tabs.iter().position(|tab| {
            active.as_ref() == Some(&tab.id)
                && tab.pane == pane
                && tab.kind == RightDockTabKind::Guide
        });
        if let Some(index) = replacement {
            tabs[index] = tab;
        } else if tabs.len() < MAX_SIDEBAR_TABS {
            tabs.push(tab);
        }
    });
    if state
        .rightbar_tabs
        .with_untracked(|tabs| tabs.iter().any(|tab| tab.id == id))
    {
        set_active_tab(state, pane, Some(id));
    }
}

#[component]
fn RightbarChangesReview(state: ShellState, tab_id: String) -> impl IntoView {
    let current_id = tab_id.clone();
    let tab = Memo::new(move |_| {
        state.rightbar_tabs.with(|tabs| {
            tabs.iter()
                .find(|tab| tab.id == current_id)?
                .changes_review
                .clone()
        })
    });
    let review = Memo::new(move |_| {
        tab.with(|tab| {
            tab.as_ref().map(|review| SidebarChangesReview {
                split: false,
                wrap: false,
                ..review.clone()
            })
        })
    });
    let split =
        Signal::derive(move || tab.with(|tab| tab.as_ref().is_some_and(|review| review.split)));
    let wrap =
        Signal::derive(move || tab.with(|tab| tab.as_ref().is_some_and(|review| review.wrap)));
    move || {
        let review = review.get()?;
        let locale = Locale::from_tag(&state.locale.get()).unwrap_or_default();
        let label = move |key| MessageCatalog::new(locale).text("deliverables", key);
        let entries = review.summary["files"].as_array()?;
        let selected = review.index;
        let file = entries.get(selected)?;
        let display = file["display"].as_str()?.to_owned();
        let path = file["path"].as_str()?.to_owned();
        let turn_cwd = review.summary["cwd"].as_str().unwrap_or_default();
        let path = std::path::Path::new(turn_cwd)
            .join(path)
            .to_string_lossy()
            .into_owned();
        let session = review.session.clone();
        let file_title = display
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&display)
            .to_owned();
        let added = label("changes.added").replace("{count}", &file["added"].to_string());
        let deleted = label("changes.deleted").replace("{count}", &file["deleted"].to_string());
        let select_id = tab_id.clone();
        let split_id = tab_id.clone();
        let wrap_id = tab_id.clone();
        let options = entries.iter().enumerate().filter_map(|(index, file)| {
            let display = file["display"].as_str()?.to_owned();
            Some(view! { <option value=index.to_string() selected=index == selected>{display}</option> })
        }).collect::<Vec<_>>();
        Some(view! {
            <div class="tm-changesReview" data-changes-review="">
                <div class="tm-changesReviewHeader">
                    <select aria-label=label("review.selectFile") title=display.clone() on:change=move |event| {
                        if let Ok(index) = event_target_value(&event).parse() {
                            update_rightbar_tab(state, &select_id, |tab| {
                                if let Some(review) = &mut tab.changes_review { review.index = index; }
                            });
                        }
                    }>{options}</select>
                    <span class="tm-changesCounts"><span>{added}</span><span>{deleted}</span></span>
                    <span class="tm-reviewTools">
                        <button type="button" class="rs-iconButton" data-review-tool="split"
                            aria-label=label("review.splitAria") aria-pressed=move || split.get().to_string()
                            title=move || label(if split.get() { "review.unified" } else { "review.split" })
                            on:click=move |_| update_rightbar_tab(state, &split_id, |tab| {
                                if let Some(review) = &mut tab.changes_review { review.split = !review.split; }
                            })>{split_icon(15)}</button>
                        <button type="button" class="rs-iconButton" data-review-tool="wrap"
                            aria-label=label("review.wrapAria") aria-pressed=move || wrap.get().to_string()
                            title=move || label(if wrap.get() { "review.nowrap" } else { "review.wrap" })
                            on:click=move |_| update_rightbar_tab(state, &wrap_id, |tab| {
                                if let Some(review) = &mut tab.changes_review { review.wrap = !review.wrap; }
                            })>
                            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                <path d="M2 3.5h12M2 12.5h5"/>
                                <path d=move || if wrap.get() { "M2 8h12M10 6l4 2-4 2" } else { "M2 8h9a2 2 0 1 1 0 4h-2m1.5-1.5L9 12l1.5 1.5" }/>
                            </svg>
                        </button>
                        <button type="button" class="rs-iconButton" data-review-tool="open-file"
                            aria-label=label("review.openFileAria").replace("{name}", &display) title=label("review.openFile")
                            on:click=move |_| open_review_file(state, session.clone(), path.clone(), file_title.clone())>{inspect_icon(15)}</button>
                    </span>
                </div>
                <WorkspaceFileDiff session=review.session seq=review.seq index=selected locale=locale preview=false split=split wrap=wrap/>
            </div>
        })
    }
}

fn open_review_file(state: ShellState, session: String, path: String, title: String) {
    let resource = Some((session, path));
    if let Some(tab) = state
        .rightbar_tabs
        .get_untracked()
        .into_iter()
        .find(|tab| tab.review_file == resource)
    {
        set_active_tab(state, tab.pane, Some(tab.id));
        return;
    }
    let pane = state.rightbar_focused_pane.get_untracked();
    let id = format!("file-{}", Uuid::new_v4());
    state.rightbar_tabs.update(|tabs| {
        if tabs.len() < MAX_SIDEBAR_TABS {
            tabs.push(RightSidebarTab {
                id: id.clone(),
                kind: RightDockTabKind::ReviewFile,
                pane,
                title,
                files: None,
                terminal: None,
                browser: None,
                plan: None,
                changes_review: None,
                review_file: resource,
            });
        }
    });
    if state
        .rightbar_tabs
        .with_untracked(|tabs| tabs.iter().any(|tab| tab.id == id))
    {
        set_active_tab(state, pane, Some(id));
    }
}

#[component]
fn RightbarReviewFile(state: ShellState, session: String, path: String) -> impl IntoView {
    let content = LocalResource::new(move || {
        let session = session.clone();
        let path = path.clone();
        async move {
            unary_call(
                "workspaceFiles/read",
                json!({ "workspaceFileScopeId": session, "path": path }),
            )
            .await
        }
    });
    view! {
        <div class="tm-reviewFile" data-review-file-content="">
            {move || {
                let locale = state.locale.get();
                match content.get() {
                    None => view! { <p class="tm-diffNotice" role="status">{copy_value(&locale, "sidebarFiles:loading")}</p> }.into_any(),
                    Some(Ok(page)) => view! {
                        <pre>{page["text"].as_str().unwrap_or_default().to_owned()}</pre>
                        {(page["eof"] == false).then(|| view! { <p class="tm-diffNotice">{copy_value(&locale, "sidebarFiles:truncated")}</p> })}
                    }.into_any(),
                    Some(Err(_)) => view! { <p class="tm-diffNotice">{copy_value(&locale, "deliverables:diff.error")}</p> }.into_any(),
                }
            }}
        </div>
    }
}

fn strip_terminal_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            output.push(ch);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                let mut previous = '\0';
                for next in chars.by_ref() {
                    if next == '\u{7}' || (previous == '\u{1b}' && next == '\\') {
                        break;
                    }
                    previous = next;
                }
            }
            Some(_) => {}
            None => break,
        }
    }
    output
}

fn append_terminal_output(screen: &mut String, data: &str) {
    screen.push_str(&strip_terminal_ansi(data));
    if screen.chars().count() > MAX_TERMINAL_SCREEN_CHARS {
        let excess = screen.chars().count() - MAX_TERMINAL_SCREEN_CHARS;
        *screen = screen.chars().skip(excess).collect();
    }
}

fn terminal_input_window(frame: &Value) -> (Option<usize>, usize) {
    let window = frame
        .get("inputWindow")
        .or_else(|| frame.get("input_window"));
    (
        window
            .and_then(|window| window.get("maxBytes"))
            .and_then(Value::as_u64)
            .map(|value| value as usize),
        window
            .and_then(|window| window.get("frameOverheadBytes"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
    )
}

fn apply_terminal_info(terminal: &mut SidebarTerminalState, info: &Value) -> Option<String> {
    let title = info.get("title").and_then(Value::as_str).map(str::to_owned);
    if let Some(title) = title.as_ref() {
        terminal.title = title.clone();
    }
    terminal.process_state = info
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("running")
        .to_owned();
    terminal.exit_code = info.get("exitCode").and_then(Value::as_i64);
    terminal.cols = info
        .get("cols")
        .and_then(Value::as_u64)
        .unwrap_or(terminal.cols as u64) as usize;
    terminal.rows = info
        .get("rows")
        .and_then(Value::as_u64)
        .unwrap_or(terminal.rows as u64) as usize;
    terminal.origin = info
        .get("origin")
        .and_then(Value::as_str)
        .unwrap_or("user")
        .to_owned();
    terminal.control = info
        .get("control")
        .and_then(Value::as_str)
        .unwrap_or("user")
        .to_owned();
    terminal.sandbox_mode = info
        .get("sandboxMode")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if let Some(error) = info.get("error").and_then(Value::as_str) {
        terminal.error = Some(error.to_owned());
    }
    if terminal.cols > 0 && terminal.rows > 0 {
        terminal.emulator.resize(terminal.cols, terminal.rows);
    }
    title
}

fn fail_terminal_issue(state: ShellState, tab_id: &str, issue: &'static str) {
    update_rightbar_tab(state, tab_id, |tab| {
        if let Some(terminal) = &mut tab.terminal {
            terminal.status = "failed".to_owned();
            terminal.issue = Some(issue.to_owned());
            terminal.error = Some(copy_value(
                &state.locale.get_untracked(),
                match issue {
                    "inputFull" => "sidebarTerminal:inputFull",
                    "attachmentEnded" => "sidebarTerminal:attachmentEnded",
                    "invalidOutput" => "sidebarTerminal:invalidOutput",
                    "terminalLimit" => "sidebarTerminal:terminalLimit",
                    _ => "sidebarTerminal:unavailable",
                },
            ));
            terminal.writable = false;
        }
    });
}

fn apply_terminal_frame(state: ShellState, tab_id: &str, frame: &Value) -> bool {
    let kind = frame
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut valid = true;
    update_rightbar_tab(state, tab_id, |tab| {
        let Some(terminal) = &mut tab.terminal else {
            return;
        };
        match kind {
            "snapshot" => {
                terminal.status = "ready".to_owned();
                let snapshot = frame
                    .get("screen")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let next_title = frame
                    .get("info")
                    .and_then(|info| apply_terminal_info(terminal, info));
                terminal.emulator = terminal_text::TerminalEmulator::new(
                    if terminal.cols == 0 {
                        80
                    } else {
                        terminal.cols
                    },
                    if terminal.rows == 0 {
                        24
                    } else {
                        terminal.rows
                    },
                    terminal.scrollback,
                );
                terminal.emulator.write(snapshot);
                terminal.screen = terminal_screen_projection(&terminal.emulator);
                terminal.writable = frame
                    .get("writable")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(title) = next_title {
                    tab.title = title;
                }
                let (window_max, window_overhead) = terminal_input_window(frame);
                terminal.input_window_max_bytes = window_max;
                terminal.input_window_frame_overhead_bytes = window_overhead;
                terminal.error = None;
                terminal.issue = None;
            }
            "output" => {
                if let Some(data) = frame.get("data").and_then(Value::as_str) {
                    terminal.emulator.write(data);
                    terminal.screen = terminal_screen_projection(&terminal.emulator);
                }
            }
            "state" => {
                terminal.writable = frame
                    .get("writable")
                    .and_then(Value::as_bool)
                    .unwrap_or(terminal.writable);
                let next_title = frame
                    .get("info")
                    .and_then(|info| apply_terminal_info(terminal, info));
                if let Some(title) = next_title {
                    tab.title = title;
                }
            }
            "ack" => {
                if frame.get("refusal").and_then(Value::as_str) == Some("read-only") {
                    terminal.writable = false;
                }
            }
            _ => valid = false,
        }
    });
    valid
}

async fn attach_sidebar_terminal(
    state: ShellState,
    tab_id: String,
    terminal_id: String,
    sender_signal: RwSignal<Option<mpsc::UnboundedSender<Value>>>,
    input_acknowledged: RwSignal<u64>,
    input_inflight: RwSignal<Vec<(u64, usize, usize)>>,
) {
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(terminal) = &mut tab.terminal {
            terminal.status = "connecting".to_owned();
            terminal.error = None;
        }
    });
    let Some(session_id) = state.session_id.get_untracked() else {
        update_rightbar_tab(state, &tab_id, |tab| {
            if let Some(terminal) = &mut tab.terminal {
                terminal.status = "error".to_owned();
                terminal.error = Some(copy_value(
                    &state.locale.get_untracked(),
                    "sidebarTerminal:shortcut.noSession",
                ));
            }
        });
        return;
    };
    let result = async {
        let mux =
            crate::webclient::transport::websocket::BrowserWebSocketMux::current_origin(true)?;
        mux.open(
            "terminal/attach",
            json!({"args": {"agentId": session_id, "id": terminal_id}}),
        )
        .await
    }
    .await;
    let mut stream = match result {
        Ok(stream) => stream,
        Err(error) => {
            update_rightbar_tab(state, &tab_id, |tab| {
                if let Some(terminal) = &mut tab.terminal {
                    terminal.status = "error".to_owned();
                    terminal.error = Some(error.to_string());
                }
            });
            sender_signal.set(None);
            return;
        }
    };
    let (sender, mut receiver) = mpsc::unbounded::<Value>();
    sender_signal.set(Some(sender));
    let mut generation_started = false;
    let mut output_sequence = 0_u64;
    'outer: loop {
        while let Ok(command) = receiver.try_recv() {
            if let Err(error) = stream.push_uplink(Some(command)) {
                update_rightbar_tab(state, &tab_id, |tab| {
                    if let Some(terminal) = &mut tab.terminal {
                        terminal.error = Some(error.to_string());
                    }
                });
                break 'outer;
            }
        }
        let frame = {
            let frame = stream.next();
            futures::pin_mut!(frame);
            let timeout = gloo_timers::future::TimeoutFuture::new(20);
            futures::pin_mut!(timeout);
            match futures::future::select(frame, timeout).await {
                futures::future::Either::Left((frame, _timeout)) => Some(frame),
                futures::future::Either::Right(((), _frame)) => None,
            }
        };
        let Some(frame) = frame else { continue };
        match frame {
            Ok(Some(Some(value))) => {
                let kind = value
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let mut ordered = match kind {
                    "snapshot" if !generation_started => {
                        generation_started = true;
                        output_sequence =
                            value.get("sequence").and_then(Value::as_u64).unwrap_or(0);
                        true
                    }
                    "output" if generation_started => {
                        let sequence = value.get("sequence").and_then(Value::as_u64).unwrap_or(0);
                        if sequence == output_sequence + 1 {
                            output_sequence = sequence;
                            true
                        } else {
                            false
                        }
                    }
                    "state" => true,
                    "ack" => {
                        let sequence = value.get("sequence").and_then(Value::as_u64).unwrap_or(0);
                        let expected = input_acknowledged.get_untracked() + 1;
                        let mut acknowledged_pending = false;
                        input_inflight.update(|pending| {
                            if let Some(position) = pending
                                .iter()
                                .position(|(pending_sequence, _, _)| *pending_sequence == sequence)
                            {
                                pending.remove(position);
                                acknowledged_pending = true;
                            }
                        });
                        if sequence == expected && acknowledged_pending {
                            input_acknowledged.set(sequence);
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                };
                if ordered {
                    ordered = apply_terminal_frame(state, &tab_id, &value);
                }
                if !ordered {
                    fail_terminal_issue(state, &tab_id, "invalidOutput");
                    break;
                }
            }
            Ok(Some(None)) => {}
            Ok(None) => break,
            Err(error) => {
                update_rightbar_tab(state, &tab_id, |tab| {
                    if let Some(terminal) = &mut tab.terminal {
                        terminal.error = Some(error.to_string());
                    }
                });
                break;
            }
        }
        // The multiplexed stream can yield immediate empty/heartbeat frames for many
        // turns in a row. Always yield once per iteration so a dense frame burst cannot
        // monopolize the browser event loop (oracle xterm input/output likewise remains
        // task-scheduled rather than synchronous).
        gloo_timers::future::TimeoutFuture::new(0).await;
    }
    sender_signal.set(None);
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(terminal) = &mut tab.terminal {
            if terminal.status != "error" {
                terminal.status = "disconnected".to_owned();
                terminal.writable = false;
            }
        }
    });
}

fn terminal_grid_dimensions(
    element: &web_sys::HtmlElement,
    font_size: f64,
    max_cols: usize,
    max_rows: usize,
) -> Option<(usize, usize)> {
    let width = f64::from(element.client_width()) - 16.0;
    let height = f64::from(element.client_height()) - 16.0;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    // xterm measures the active monospace face; the product's monospace faces
    // all use a narrow advance close to 0.6em, and FitAddon floors both axes.
    let cell_width = (font_size * 0.6).max(1.0);
    let cell_height = font_size.max(1.0);
    let cols = (width / cell_width).floor() as usize;
    let rows = (height / cell_height).floor() as usize;
    if cols < 2 || rows < 1 {
        return None;
    }
    Some((cols.min(max_cols.max(2)), rows.min(max_rows.max(1))))
}

fn terminal_frame_cost(command: &Value, overhead: usize) -> usize {
    command.to_string().len().saturating_add(overhead)
}

fn terminal_input_budget_exceeded(
    terminal: &SidebarTerminalState,
    input_inflight: &[(u64, usize, usize)],
    input_bytes: usize,
    frame_bytes: usize,
) -> bool {
    let unacknowledged_input = input_inflight
        .iter()
        .map(|(_, bytes, _)| *bytes)
        .sum::<usize>();
    let buffered = input_inflight
        .iter()
        .map(|(_, _, bytes)| *bytes)
        .sum::<usize>();
    unacknowledged_input.saturating_add(input_bytes) > terminal.max_input_bytes.max(1)
        || buffered.saturating_add(frame_bytes) > terminal.max_buffered_bytes.max(1)
        || terminal
            .input_window_max_bytes
            .is_some_and(|max_bytes| frame_bytes > max_bytes)
}

fn send_terminal_input_command(
    state: ShellState,
    tab_id: String,
    sender_signal: RwSignal<Option<mpsc::UnboundedSender<Value>>>,
    sequence_signal: RwSignal<u64>,
    input_inflight: RwSignal<Vec<(u64, usize, usize)>>,
    command: Value,
    input_bytes: usize,
) -> bool {
    let Some(terminal) = state
        .rightbar_tabs
        .get_untracked()
        .into_iter()
        .find(|tab| tab.id == tab_id)
        .and_then(|tab| tab.terminal)
    else {
        return false;
    };
    if !terminal.writable || terminal.process_state != "running" {
        return false;
    }
    let Some(sender) = sender_signal.get_untracked() else {
        return false;
    };
    let sequence = sequence_signal.get_untracked() + 1;
    let frame_bytes = terminal_frame_cost(&command, terminal.input_window_frame_overhead_bytes);
    if terminal_input_budget_exceeded(
        &terminal,
        &input_inflight.get_untracked(),
        input_bytes,
        frame_bytes,
    ) {
        fail_terminal_issue(state, &tab_id, "inputFull");
        sender_signal.set(None);
        return false;
    }
    if sender.unbounded_send(command).is_ok() {
        sequence_signal.set(sequence);
        input_inflight.update(|pending| pending.push((sequence, input_bytes, frame_bytes)));
        true
    } else {
        false
    }
}

fn send_terminal_resize(
    state: ShellState,
    tab_id: String,
    sender_signal: RwSignal<Option<mpsc::UnboundedSender<Value>>>,
    sequence_signal: RwSignal<u64>,
    input_inflight: RwSignal<Vec<(u64, usize, usize)>>,
    cols: usize,
    rows: usize,
) -> bool {
    let sequence = sequence_signal.get_untracked() + 1;
    let command = json!({"type": "resize", "sequence": sequence, "cols": cols, "rows": rows});
    send_terminal_input_command(
        state,
        tab_id,
        sender_signal,
        sequence_signal,
        input_inflight,
        command,
        0,
    )
}

fn send_terminal_input(
    state: ShellState,
    tab_id: String,
    sender_signal: RwSignal<Option<mpsc::UnboundedSender<Value>>>,
    sequence_signal: RwSignal<u64>,
    input_inflight: RwSignal<Vec<(u64, usize, usize)>>,
    data: String,
) {
    if data.is_empty() {
        return;
    }
    let bytes = data.len();
    let sequence = sequence_signal.get_untracked() + 1;
    let command = json!({"type": "write", "sequence": sequence, "data": data, "typed": true});
    send_terminal_input_command(
        state,
        tab_id,
        sender_signal,
        sequence_signal,
        input_inflight,
        command,
        bytes,
    );
}

fn terminal_key_data(event: &web_sys::KeyboardEvent) -> Option<String> {
    let key = event.key();
    if event.ctrl_key() && !event.alt_key() && !event.meta_key() && key.len() == 1 {
        let ch = key.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(char::from_u32((ch.to_ascii_lowercase() as u32) & 0x1f)?.to_string());
        }
    }
    if key.len() == 1 && !event.ctrl_key() && !event.meta_key() {
        return Some(key);
    }
    match key.as_str() {
        "Enter" => Some("\r".to_owned()),
        "Backspace" => Some("\u{7f}".to_owned()),
        "Tab" => Some("\t".to_owned()),
        "ArrowUp" => Some("\u{1b}[A".to_owned()),
        "ArrowDown" => Some("\u{1b}[B".to_owned()),
        "ArrowRight" => Some("\u{1b}[C".to_owned()),
        "ArrowLeft" => Some("\u{1b}[D".to_owned()),
        "Home" => Some("\u{1b}[H".to_owned()),
        "End" => Some("\u{1b}[F".to_owned()),
        "Delete" => Some("\u{1b}[3~".to_owned()),
        "PageUp" => Some("\u{1b}[5~".to_owned()),
        "PageDown" => Some("\u{1b}[6~".to_owned()),
        _ => None,
    }
}

fn validate_browser_address(input: &str) -> Result<String, &'static str> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("sidebarBrowser:error.empty");
    }
    if trimmed.len() > 16 * 1024 {
        return Err("sidebarBrowser:error.invalid");
    }
    let explicit_scheme = trimmed
        .find(':')
        .map(|index| {
            index > 0
                && trimmed[..index].chars().enumerate().all(|(position, ch)| {
                    if position == 0 {
                        ch.is_ascii_alphabetic()
                    } else {
                        ch.is_ascii_alphanumeric() || matches!(ch, '+' | '.' | '-')
                    }
                })
                && trimmed[index + 1..]
                    .chars()
                    .take_while(|ch| ch.is_ascii_digit())
                    .collect::<String>()
                    .is_empty()
        })
        .unwrap_or(false);
    let candidate = if explicit_scheme {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let Ok(parsed) = url::Url::parse(&candidate) else {
        return Err("sidebarBrowser:error.invalid");
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("sidebarBrowser:error.protocol");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("sidebarBrowser:error.credentials");
    }
    if let Some(origin) = web_sys::window().and_then(|window| window.location().origin().ok()) {
        if url::Url::parse(&origin)
            .ok()
            .map(|application| application.origin())
            == Some(parsed.origin())
        {
            return Err("sidebarBrowser:error.application-origin");
        }
    }
    Ok(parsed.to_string())
}

fn commit_browser_address(state: ShellState, tab_id: String) {
    let Some(tab) = state
        .rightbar_tabs
        .get_untracked()
        .into_iter()
        .find(|tab| tab.id == tab_id)
    else {
        return;
    };
    let Some(browser) = tab.browser else {
        return;
    };
    match validate_browser_address(&browser.address) {
        Ok(url) => update_rightbar_tab(state, &tab_id, |tab| {
            if let Some(host) = url::Url::parse(&url)
                .ok()
                .and_then(|parsed| parsed.host_str().map(str::to_owned))
            {
                tab.title = host;
            }
            if let Some(browser) = &mut tab.browser {
                browser.committed_url = Some(url.clone());
                browser.address = url.clone();
                browser.status = "loading".to_owned();
                browser.error = None;
                browser.history.truncate(browser.history_index + 1);
                if browser.history.last() != Some(&url) {
                    browser.history.push(url);
                    if browser.history.len() > 128 {
                        browser.history.remove(0);
                    }
                    browser.history_index = browser.history.len() - 1;
                } else {
                    browser.history_index = browser.history.len().saturating_sub(1);
                }
            }
        }),
        Err(key) => {
            let message = copy_value(&state.locale.get_untracked(), key);
            update_rightbar_tab(state, &tab_id, |tab| {
                if let Some(browser) = &mut tab.browser {
                    browser.status = "error".to_owned();
                    browser.error = Some(message);
                }
            });
        }
    }
}

fn create_plugin_from_guide(state: ShellState) {
    state.rightbar_more_open.set(false);
    let prompt = settings_copy(
        &state.locale.get_untracked(),
        "entryCustomization",
        "createPrompt.rightbar",
    );
    let existing = state.draft.get_untracked();
    let prompt = if existing.trim().is_empty() {
        prompt
    } else {
        format!("{}\n\n{}", existing.trim_end(), prompt)
    };
    state.draft.set(prompt.clone());
    if let Some(element) = composer_input_element() {
        element.set_text_content(Some(&prompt));
    }
    state.selected_preset.set("cordis".to_owned());
    open_session_draft(state, None);
}

#[component]
fn RightbarGuide(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    let shell_rows = RwSignal::new(Vec::<(String, String)>::new());
    let shell_selected = state.terminal_shell;
    let shell_state = RwSignal::new("idle");
    let load_shells = move |_| {
        open_menu(state, "guide-terminal-shell");
        shell_state.set("loading");
        wasm_bindgen_futures::spawn_local(async move {
            let Some(session_id) = state.session_id.get_untracked() else {
                shell_state.set("error");
                return;
            };
            match unary_call("terminal/shells", json!({"agentId": session_id})).await {
                Ok(value) => {
                    let rows = value
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|row| {
                            Some((
                                row.get("path")?.as_str()?.to_owned(),
                                row.get("name")?.as_str()?.to_owned(),
                            ))
                        })
                        .collect::<Vec<_>>();
                    shell_rows.set(rows);
                    shell_state.set("ready");
                }
                Err(_) => shell_state.set("error"),
            }
        });
    };
    view! {
      <div class="rs-guide" data-sidebar-right-guide>
        <span class="rs-guideHero" aria-hidden="true">{compass_icon(56, "rs-compass")}</span>
        <div class="rs-guideEntryCell"><button type="button" class="rs-guideEntry" data-sidebar-right-guide-entry="files" aria-keyshortcuts=move || browser_shortcut_hint(state, "workspace.files").aria on:click=move |_| open_sidebar_kind(state, RightDockTabKind::Files)>
          <span class="rs-guideEntryIcon">{guide_files_artwork(26)}</span>
          <span class="rs-guideEntryText"><span class="rs-guideEntryTitle">{move || copy_value(&locale.get(), "sidebarFiles:guide.title")}</span><span class="rs-guideEntryDescription">{move || copy_value(&locale.get(), "sidebarFiles:guide.description")}</span></span>
          <span class="rs-guideShortcut" aria-hidden="true">{move || browser_shortcut_hint(state, "workspace.files").keys.join("")}</span>
        </button></div>
        <Show when=move || !state.guide_unpinned.get().iter().any(|entry| entry == "terminal:new")>
        <div class="rs-guideEntryCell rs-terminalGuideCell" data-sidebar-right-guide-entry="terminal">
          <button type="button" class="rs-guideEntry rs-terminalMain" aria-keyshortcuts=move || browser_shortcut_hint(state, "terminal.new").aria aria-label=move || format!("{} {}", copy_value(&locale.get(), "sidebarTerminal:new"), copy_value(&locale.get(), "sidebarTerminal:description")) on:click=move |_| open_sidebar_kind(state, RightDockTabKind::Terminal)></button>
          <span class="rs-guideEntryIcon">{guide_terminal_artwork(26)}</span>
          <span class="rs-guideEntryText"><span class="rs-terminalTitleRow"><span class="rs-guideEntryTitle">{move || copy_value(&locale.get(), "sidebarTerminal:new")}</span><span class="rs-terminalMenuAnchor" data-menu-root data-menu-anchor-for="guide-terminal-shell"><button type="button" class="rs-terminalShellTrigger" aria-label=move || copy_value(&locale.get(), "sidebarTerminal:shell") aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some("guide-terminal-shell")).to_string() on:click=load_shells>{chevron_down_icon(14)}</button></span></span><span class="rs-guideEntryDescription">{move || copy_value(&locale.get(), "sidebarTerminal:description")}</span></span>
          <span class="rs-guideShortcut" aria-hidden="true">{move || browser_shortcut_hint(state, "terminal.new").keys.join("")}</span>
        </div>
        <Show when=move || state.active_menu.get() == Some("guide-terminal-shell")><Portal><div class="st-menu rs-shellMenu" data-menu="guide-terminal-shell" role="menu" on:keydown=menu_keydown>
          {move || {
            if shell_state.get() == "loading" {
              return view! { <button type="button" class="st-menuItem" disabled><span class="st-menuItemLabel">{copy_value(&locale.get(), "sidebarTerminal:shellLoading")}</span></button> }.into_any();
            }
            if shell_state.get() == "error" {
              return view! { <button type="button" class="st-menuItem" on:click=load_shells><span class="st-menuItemLabel">{copy_value(&locale.get(), "sidebarTerminal:retry")}</span></button> }.into_any();
            }
            let rows = shell_rows.get();
            if rows.is_empty() {
              return view! { <button type="button" class="st-menuItem" disabled><span class="st-menuItemLabel">{copy_value(&locale.get(), "sidebarTerminal:shellEmpty")}</span></button> }.into_any();
            }
            rows.into_iter().map(|(path, name)| {
              let selected_path = path.clone();
              let click_path = path.clone();
              let check_path = path.clone();
              view! {
              <button type="button" class="st-menuItem" role="menuitem" data-selected=move || (shell_selected.get() == selected_path).then_some("true") on:click=move |_| {
                shell_selected.set(click_path.clone());
                remember_terminal_shell_preference(&click_path);
                state.active_menu.set(None);
                open_sidebar_kind(state, RightDockTabKind::Terminal);
              }><span class="st-menuItemLabel">{name}</span>{move || (shell_selected.get() == check_path).then(|| view! { <span class="st-menuCheck">{check_icon(14)}</span> })}</button>
              }
            }).collect_view().into_any()
          }}
        </div></Portal></Show>
        </Show>
        <div class="rs-guideMoreAnchor"><button type="button" class="rs-guideEntry" aria-label=move || copy_value(&locale.get(), "sidebarRight:tab.guide.more") aria-haspopup="menu" aria-expanded=move || state.rightbar_more_open.get().to_string() on:click=move |_| state.rightbar_more_open.update(|open| *open = !*open)>
          <span class="rs-guideEntryIcon">{guide_more_icon()}</span>
          <span class="rs-guideEntryText"><span class="rs-guideEntryTitle">{move || copy_value(&locale.get(), "sidebarRight:tab.guide.more")}</span></span>
        </button>
        <Show when=move || state.rightbar_more_open.get()><div class="rs-guideMoreMenu" role="menu">
          <button type="button" role="menuitem" on:click=move |_| {
            state.rightbar_more_open.set(false);
            state.settings_open.set(true);
            select_settings_section(state, SettingsSectionId::Plugins);
            focus_settings_dialog();
          }><span class="rs-guideMenuIcon">{plugin_icon(16)}</span><span>{move || settings_copy(&locale.get(), "entryCustomization", "install")}</span></button>
          <button type="button" role="menuitem" on:click=move |_| create_plugin_from_guide(state)><span class="rs-guideMenuIcon">{plus_icon(16)}</span><span>{move || settings_copy(&locale.get(), "entryCustomization", "create")}</span></button>
        </div></Show>
        </div>
      </div>
    }
}

#[component]
fn RightbarFiles(state: ShellState, tab_id: String) -> impl IntoView {
    let locale = state.locale;
    let new_rule = RwSignal::new(String::new());
    view! {
      {move || {
        let Some(tab) = state.rightbar_tabs.get().into_iter().find(|tab| tab.id == tab_id) else {
          return view! { <p class="rs-unavailable">{copy_value(&locale.get(), "sidebarRight:tab.unavailable")}</p> }.into_any();
        };
        let Some(files) = tab.files else {
          return view! { <p class="rs-unavailable">{copy_value(&locale.get(), "sidebarRight:tab.unavailable")}</p> }.into_any();
        };
        let query = files.query.trim().to_owned();
        let searching = !query.is_empty();
        let workspace_path = session_environment_path(state).unwrap_or_default();
        let workspace_title = workspace_path.clone();
        let retry_path = String::new();
        let tree_source = if searching { files.search_results.as_slice() } else { files.entries.as_slice() };
        let expanded_source = if searching {
          tree_source.iter().filter(|entry| entry.kind == "directory").map(|entry| entry.path.clone()).collect::<Vec<_>>()
        } else {
          files.expanded.clone()
        };
        let rows = sidebar_tree_rows(tree_source, &expanded_source, files.show_hidden || searching);
        let search_bar_open = files.search_bar_open;
        let settings_open = files.settings_open;
        let query_nonempty = !files.query.is_empty();
        let show_hidden = files.show_hidden;
        let respect_gitignore = files.respect_gitignore;
        let status_text = if searching {
          if files.search_pending {
            copy_value(&locale.get(), "sidebarFiles:loading")
          } else if files.search_error.is_some() {
            copy_value(&locale.get(), "sidebarFiles:search.failed")
          } else {
            copy_value(&locale.get(), "sidebarFiles:search.results")
          }
        } else {
          String::new()
        };
        view! {
          <div class="rs-filesPage" on:keydown=move |event: web_sys::KeyboardEvent| {
            if event.default_prevented() || event.is_composing() || event.alt_key() || event.ctrl_key() || event.meta_key() || event.shift_key() { return; }
            if event.key() != "ArrowDown" && event.key() != "ArrowUp" { return; }
            let Some(current) = event.current_target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
            let Ok(stops) = current.query_selector_all("[data-files-search], [data-files-body] [data-files-row] button") else { return };
            let Some(target) = event.target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
            let mut at = None;
            for index in 0..stops.length() {
              if let Some(node) = stops.item(index) {
                if node.is_same_node(Some(&target)) { at = Some(index as i32); break; }
              }
            }
            let Some(at) = at else { return };
            let next = at + if event.key() == "ArrowDown" { 1 } else { -1 };
            if next < 0 || next >= stops.length() as i32 { return; }
            if let Some(node) = stops.item(next as u32).and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) {
              event.prevent_default();
              let _ = node.focus();
            }
          }>
            <div class="rs-filesHeader">
              <span class="rs-filesPath" data-files-path title=workspace_title>{workspace_path}</span>
              <button type="button" class="rs-iconButton" aria-label=copy_value(&locale.get(), "sidebarFiles:reload") data-files-reload on:click=move |_| wasm_bindgen_futures::spawn_local(load_sidebar_files(state, active_rightbar_tab_id(state), String::new()))>{refresh_icon(15)}</button>
              <button type="button" class="rs-iconButton" aria-label=copy_value(&locale.get(), "sidebarFiles:search.placeholder") aria-expanded=search_bar_open.to_string() data-files-search-toggle on:click=move |_| update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                if let Some(files) = &mut tab.files { files.search_bar_open = !files.search_bar_open; }
              })>{search_icon(15)}</button>
              <div class="rs-filesExternalActions">
                <span class="oia-menuAnchor"><span class="oia-split" data-open-target="directory" data-size="compact">
                  <button type="button" class="oia-main" aria-label=copy_format(&locale.get(), "open-in-app:open.title", &[("app", copy_value(&locale.get(), "open-in-app:app.finder"))]) title=copy_format(&locale.get(), "open-in-app:open.title", &[("app", copy_value(&locale.get(), "open-in-app:app.finder"))])>{finder_app_icon(13)}</button>
                  <button type="button" class="oia-chevron" aria-label=copy_value(&locale.get(), "open-in-app:path.more") aria-haspopup="menu" aria-expanded="false">{chevron_icon(10)}</button>
                </span></span>
              </div>
            </div>
            <div class="rs-filesContent" data-files-navigator-row>
              <aside class="rs-filesNavigator" aria-label=copy_value(&locale.get(), "sidebarFiles:type.label")>
                <Show when=move || search_bar_open>
                  <div class="rs-filesSearchBar">
                    <div class="rs-filesSearchField">
                      <button type="button" class="rs-iconButton" aria-label=copy_value(&locale.get(), "sidebarFiles:search.settings") aria-expanded=settings_open.to_string() data-files-search-settings-toggle on:click=move |_| update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                        if let Some(files) = &mut tab.files { files.settings_open = !files.settings_open; }
                      })>{settings_icon(14)}</button>
                      <input type="search" data-files-search prop:value=files.query.clone() placeholder=copy_value(&locale.get(), "sidebarFiles:search.placeholder") aria-label=copy_value(&locale.get(), "sidebarFiles:search.placeholder") on:input=move |event| queue_sidebar_search(state, active_rightbar_tab_id(state), event_target_value(&event))/>
                      <button type="button" class="rs-iconButton" aria-pressed=show_hidden.to_string() aria-label=copy_value(&locale.get(), "sidebarFiles:search.showHidden") data-files-hidden-toggle on:click=move |_| {
                        update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                          if let Some(files) = &mut tab.files { files.show_hidden = !files.show_hidden; }
                        });
                        let current = state.rightbar_tabs.get_untracked().into_iter().find(|tab| tab.id == active_rightbar_tab_id(state)).and_then(|tab| tab.files).map(|files| files.query).unwrap_or_default();
                        queue_sidebar_search(state, active_rightbar_tab_id(state), current);
                      }>{eye_icon(14, show_hidden)}</button>
                      <Show when=move || query_nonempty>
                        <button type="button" class="rs-iconButton" aria-label=copy_value(&locale.get(), "sidebarFiles:search.clear") data-files-search-clear on:click=move |_| queue_sidebar_search(state, active_rightbar_tab_id(state), String::new())>{rs_close_icon(14)}</button>
                      </Show>
                    </div>
                  </div>
                </Show>
                <div class="rs-filesSearchStatus" role="status" aria-live="polite">{status_text}</div>
                <div class="rs-filesBody" data-files-body>
                  {if searching && files.search_error.is_some() {
                    let retry_generation = files.search_generation;
                    view! { <div class="rs-filesStatus"><p class="rs-filesStatusLine">{copy_value(&locale.get(), "sidebarFiles:search.failed")}</p><p class="rs-filesStatusDetail">{files.search_error.clone().unwrap_or_default()}</p><button type="button" class="rs-textAction" data-files-search-retry on:click=move |_| wasm_bindgen_futures::spawn_local(search_sidebar_files(state, active_rightbar_tab_id(state), retry_generation))>{copy_value(&locale.get(), "sidebarFiles:search.retry")}</button></div> }.into_any()
                  } else if !searching && files.status == "loading" {
                    view! { <div class="rs-filesStatus"><p class="rs-filesStatusLine">{copy_value(&locale.get(), "sidebarFiles:loading")}</p></div> }.into_any()
                  } else if !searching && files.status == "error" {
                    let message = files.error.clone().unwrap_or_else(|| copy_value(&locale.get(), "sidebarFiles:error.unavailable"));
                    view! { <div class="rs-filesStatus"><p class="rs-filesStatusLine">{message}</p><button type="button" class="rs-textAction" on:click=move |_| wasm_bindgen_futures::spawn_local(load_sidebar_files(state, active_rightbar_tab_id(state), retry_path.clone()))>{copy_value(&locale.get(), "sidebarFiles:search.retry")}</button></div> }.into_any()
                  } else if rows.is_empty() {
                    view! { <p class="rs-filesNote">{if searching { copy_value(&locale.get(), "sidebarFiles:search.empty") } else { copy_value(&locale.get(), "sidebarFiles:empty") }}</p> }.into_any()
                  } else {
                    view! { <ul class="rs-fileLevel">{rows.into_iter().map(|row| {
                      let directory = row.entry.kind == "directory";
                      let row_path = row.entry.path.clone();
                      let menu_path = row.entry.path.clone();
                      let menu_kind = row.entry.kind.clone();
                      let menu_tab_id = tab_id.clone();
                      let depth_class = format!("rs-fileDepth{}", row.depth.min(12));
                      let loading = files.loading.iter().any(|candidate| candidate == &row_path);
                      let error = files.directory_errors.iter().find(|(candidate, _)| candidate == &row_path).map(|(_, message)| message.clone());
                      view! { <li class="rs-fileItem" data-files-row=if directory { "directory" } else { "file" }>
                        <div class=format!("rs-fileRow {depth_class}") data-hidden=row.hidden.to_string()>
                          <button type="button" class="rs-fileAction" data-entry-kind=row.entry.kind.clone() aria-expanded=directory.then(|| row.expanded.to_string()) on:click=move |_| {
                            if directory { toggle_sidebar_directory(state, active_rightbar_tab_id(state), row_path.clone()); }
                          } on:contextmenu=move |event: web_sys::MouseEvent| {
                            event.prevent_default();
                            event.stop_propagation();
                            open_rightbar_file_menu(state, menu_tab_id.clone(), menu_path.clone(), menu_kind.clone(), event.client_x() as f64, event.client_y() as f64);
                          }>
                            <span class="rs-fileIcon">{if directory { if row.expanded { folder_open_icon(16).into_any() } else { folder_icon(16).into_any() } } else { sidebar_file_type_icon(&row.entry.name, 16) }}</span>
                            <span class="rs-fileName">{row.entry.name.clone()}</span>
                          </button>
                        </div>
                        {loading.then(|| view! { <p class="rs-fileNestedNote">{copy_value(&locale.get(), "sidebarFiles:loading")}</p> })}
                        {error.map(|message| view! { <p class="rs-fileNestedError" role="alert">{message}</p> })}
                      </li> }
                    }).collect_view()}</ul> }.into_any()
                  }}
                </div>
                {if searching {
                  view! { <div class="rs-filesSearchNotes">
                    {files.search_truncated.then(|| view! { <p class="rs-filesNote" data-files-row="search-truncated">{copy_value(&locale.get(), "sidebarFiles:search.truncated")}</p> })}
                    {files.search_incomplete.then(|| view! { <p class="rs-filesNote" data-files-row="search-incomplete">{copy_value(&locale.get(), "sidebarFiles:search.incomplete")}</p> })}
                  </div> }.into_any()
                } else if files.truncated {
                  view! { <p class="rs-filesLimit">{copy_value(&locale.get(), "sidebarFiles:truncated")}</p> }.into_any()
                } else {
                  view! { <span hidden></span> }.into_any()
                }}
                <Show when=move || settings_open>
                  <div class="rs-filesSettings" role="dialog" aria-label=copy_value(&locale.get(), "sidebarFiles:settings.title")>
                    <div class="rs-filesSettingsHeader"><strong>{copy_value(&locale.get(), "sidebarFiles:settings.title")}</strong><button type="button" class="rs-iconButton" aria-label=copy_value(&locale.get(), "sidebarFiles:settings.close") on:click=move |_| update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                      if let Some(files) = &mut tab.files { files.settings_open = false; }
                    })>{rs_close_icon(14)}</button></div>
                    <p>{copy_value(&locale.get(), "sidebarFiles:settings.description")}</p>
                    <label><input type="checkbox" prop:checked=respect_gitignore on:change=move |event| {
                      let checked = event_target_checked(&event);
                      update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                        if let Some(files) = &mut tab.files { files.respect_gitignore = checked; }
                      });
                    }/><span>{copy_value(&locale.get(), "sidebarFiles:settings.respectGitignore")}</span></label>
                    <ul>{files.rules.iter().cloned().enumerate().map(|(index, rule)| {
                      let remove_index = index;
                      view! { <li><span>{rule}</span><button type="button" aria-label=copy_value(&locale.get(), "sidebarFiles:settings.remove") on:click=move |_| update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                        if let Some(files) = &mut tab.files { if remove_index < files.rules.len() { files.rules.remove(remove_index); } }
                      })>{rs_close_icon(12)}</button></li> }
                    }).collect_view()}</ul>
                    <div class="rs-filesSettingsAdd"><input bind:value=new_rule placeholder=copy_value(&locale.get(), "sidebarFiles:settings.add")/><button type="button" on:click=move |_| {
                      let value = new_rule.get().trim().to_owned();
                      if !value.is_empty() && !value.starts_with('/') && !value.contains("..") && !value.contains('\0') {
                        update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                          if let Some(files) = &mut tab.files { if files.rules.len() < 64 && !files.rules.contains(&value) { files.rules.push(value.clone()); } }
                        });
                        new_rule.set(String::new());
                      }
                    }>{copy_value(&locale.get(), "sidebarFiles:settings.add")}</button></div>
                    <button type="button" class="rs-textAction" on:click=move |_| update_rightbar_tab(state, &active_rightbar_tab_id(state), |tab| {
                      if let Some(files) = &mut tab.files { files.rules.clear(); files.respect_gitignore = true; }
                    })>{copy_value(&locale.get(), "sidebarFiles:settings.restore")}</button>
                  </div>
                </Show>
              </aside>
            </div>
          </div>
        }.into_any()
      }}
    }
}

fn reconnect_sidebar_terminal(state: ShellState, tab_id: String) {
    state
        .terminal_attachments
        .update(|rows| rows.retain(|(attached_tab, _)| *attached_tab != tab_id));
    update_rightbar_tab(state, &tab_id, |tab| {
        if let Some(terminal) = &mut tab.terminal {
            terminal.status = "connecting".to_owned();
            terminal.error = None;
            terminal.writable = false;
        }
    });
}

#[component]
fn RightbarTerminal(state: ShellState, tab_id: String) -> impl IntoView {
    let locale = state.locale;
    let sender_signal = RwSignal::new(None::<mpsc::UnboundedSender<Value>>);
    let input_sequence = RwSignal::new(0u64);
    let input_acknowledged = RwSignal::new(0u64);
    let input_inflight = RwSignal::new(Vec::<(u64, usize, usize)>::new());
    let screen_ref = NodeRef::<leptos::html::Div>::new();
    let resize_slot: BrowserResizeSlot = StoredValue::new_local(Vec::new());
    let last_dimensions = RwSignal::new(None::<(usize, usize)>);
    let terminal_at_bottom = RwSignal::new(true);
    let effect_tab_id = tab_id.clone();
    let scroll_tab_id = tab_id.clone();
    Effect::new(move |_| {
        let terminal = state
            .rightbar_tabs
            .get()
            .into_iter()
            .find(|tab| tab.id == effect_tab_id)
            .and_then(|tab| tab.terminal);
        let Some(id) = terminal.and_then(|terminal| {
            (terminal.status != "error")
                .then_some(terminal.terminal_id)
                .flatten()
        }) else {
            return;
        };
        if state
            .terminal_attachments
            .get_untracked()
            .iter()
            .any(|(attached_tab, attached_id)| attached_tab == &effect_tab_id && attached_id == &id)
        {
            return;
        }
        state.terminal_attachments.update(|rows| {
            rows.retain(|(attached_tab, _)| *attached_tab != effect_tab_id);
            rows.push((effect_tab_id.clone(), id.clone()));
        });
        input_sequence.set(0);
        input_acknowledged.set(0);
        input_inflight.set(Vec::new());
        terminal_at_bottom.set(true);
        wasm_bindgen_futures::spawn_local(attach_sidebar_terminal(
            state,
            effect_tab_id.clone(),
            id,
            sender_signal,
            input_acknowledged,
            input_inflight,
        ));
    });
    Effect::new(move |_| {
        let revision = state
            .rightbar_tabs
            .get()
            .into_iter()
            .find(|tab| tab.id == scroll_tab_id)
            .and_then(|tab| tab.terminal)
            .map(|terminal| terminal.screen.len());
        if revision.is_none() || !terminal_at_bottom.get_untracked() {
            return;
        }
        if let Some(pre) = screen_ref
            .get()
            .and_then(|screen| {
                screen
                    .unchecked_ref::<web_sys::HtmlElement>()
                    .query_selector("pre")
                    .ok()
                    .flatten()
            })
            .and_then(|pre| pre.dyn_into::<web_sys::HtmlElement>().ok())
        {
            pre.set_scroll_top(pre.scroll_height());
        }
    });
    let observer_tab_id = tab_id.clone();
    on_browser_element_mount(screen_ref, {
        let resize_slot = resize_slot;
        move |element| {
            let resize_tab_id = observer_tab_id.clone();
            let observed = element.clone();
            let callback = Closure::wrap(Box::new(move || {
                let font_size = state.theme_settings.get_untracked().terminal_font_size;
                let Some((max_cols, max_rows)) = state
                    .rightbar_tabs
                    .get_untracked()
                    .into_iter()
                    .find(|tab| tab.id == resize_tab_id)
                    .and_then(|tab| tab.terminal)
                    .map(|terminal| (terminal.max_cols, terminal.max_rows))
                else {
                    return;
                };
                if let Some((cols, rows)) =
                    terminal_grid_dimensions(&observed, f64::from(font_size), max_cols, max_rows)
                {
                    if last_dimensions.get_untracked() != Some((cols, rows))
                        && send_terminal_resize(
                            state,
                            resize_tab_id.clone(),
                            sender_signal,
                            input_sequence,
                            input_inflight,
                            cols,
                            rows,
                        )
                    {
                        last_dimensions.set(Some((cols, rows)));
                    }
                }
            }) as Box<dyn FnMut()>);
            if let Ok(observer) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
                observer.observe(&element);
                resize_slot.update_value(|rows| {
                    rows.push(BrowserResizeObservation { observer, callback });
                });
            }
        }
    });

    view! {
      {move || {
        let Some(tab) = state.rightbar_tabs.get().into_iter().find(|tab| tab.id == tab_id) else {
          return view! { <p class="rs-unavailable">{copy_value(&locale.get(), "sidebarRight:tab.unavailable")}</p> }.into_any();
        };
        let Some(terminal) = tab.terminal else {
          return view! { <p class="rs-unavailable">{copy_value(&locale.get(), "sidebarRight:tab.unavailable")}</p> }.into_any();
        };
        let focus_tab_id = tab_id.clone();
        view! {
          <div class="rs-terminalRoot">
            {if terminal.terminal_id.is_none() && terminal.status == "error" {
              let retry_tab_id = tab_id.clone();
              let message = terminal.error.clone().unwrap_or_else(|| copy_value(&locale.get(), "sidebarTerminal:unavailable"));
              view! { <div class="rs-terminalEmpty"><p class="rs-terminalEmptyMessage" role="alert">{message}</p><button type="button" class="rs-textAction" on:click=move |_| wasm_bindgen_futures::spawn_local(create_sidebar_terminal(state, retry_tab_id.clone()))><span class="rs-actionIcon">{plus_icon(14)}</span>{copy_value(&locale.get(), "sidebarTerminal:retry")}</button></div> }.into_any()
            } else {
              let ended = terminal.process_state == "exited" || terminal.status == "closed";
              let reconnecting = terminal.status == "disconnected" || terminal.status == "error";
              let readonly = terminal.status == "ready" && terminal.process_state == "running" && !terminal.writable;
              let status_text = match terminal.status.as_str() {
                "loading" => Some(copy_value(&locale.get(), "sidebarTerminal:loading")),
                "creating" => Some(copy_value(&locale.get(), "sidebarTerminal:creating")),
                "connecting" => Some(copy_value(&locale.get(), "sidebarTerminal:connecting")),
                "disconnected" => Some(copy_value(&locale.get(), "sidebarTerminal:disconnected")),
                _ if terminal.process_state == "exited" => Some(copy_format(&locale.get(), "sidebarTerminal:exited", &[("code", terminal.exit_code.map(|code| code.to_string()).unwrap_or_else(|| "—".to_owned()))])),
                _ if terminal.process_state == "failed" => Some(copy_value(&locale.get(), "sidebarTerminal:unavailable")),
                _ if terminal.status == "closed" => Some(copy_value(&locale.get(), "sidebarTerminal:closed")),
                _ => None,
              };
              let new_tab_id = tab_id.clone();
              let control_tab_id = tab_id.clone();
              let reconnect_tab_id = tab_id.clone();
              let key_tab_id = tab_id.clone();
              let paste_tab_id = tab_id.clone();
              view! {
                <>
                {(status_text.is_some() || reconnecting || readonly || ended).then(|| {
                  let status_text = status_text.clone();
                  view! { <div class="rs-terminalStatus" role="status">
                    {status_text.map(|text| view! { <span>{text}</span> })}
                    {readonly.then(|| view! { <><span>{copy_value(&locale.get(), "sidebarTerminal:readonly")}</span><button type="button" class="rs-textAction" on:click=move |_| reconnect_sidebar_terminal(state, control_tab_id.clone())>{copy_value(&locale.get(), "sidebarTerminal:control")}</button></> })}
                    {reconnecting.then(|| view! { <button type="button" class="rs-textAction" on:click=move |_| reconnect_sidebar_terminal(state, reconnect_tab_id.clone())>{copy_value(&locale.get(), "sidebarTerminal:reconnect")}</button> })}
                    {ended.then(|| view! { <button type="button" class="rs-textAction" on:click=move |_| wasm_bindgen_futures::spawn_local(create_sidebar_terminal(state, new_tab_id.clone()))><span class="rs-actionIcon">{plus_icon(14)}</span>{copy_value(&locale.get(), "sidebarTerminal:new")}</button> })}
                  </div> }
                })}
                {terminal.terminal_id.is_some().then(|| view! { <div node_ref=screen_ref class="rs-terminalScreen" tabindex="0" data-terminal-screen role="application" aria-label=copy_value(&locale.get(), "sidebarTerminal:title") on:focus=move |_| {
                    if let Some(element) = screen_ref.get() {
                      let element = element.unchecked_ref::<web_sys::HtmlElement>().clone();
                      let font_size = state.theme_settings.get_untracked().terminal_font_size;
                      if let Some((max_cols, max_rows)) = state.rightbar_tabs.get_untracked().into_iter().find(|tab| tab.id == focus_tab_id).and_then(|tab| tab.terminal).map(|terminal| (terminal.max_cols, terminal.max_rows)) {
                        if let Some((cols, rows)) = terminal_grid_dimensions(&element, f64::from(font_size), max_cols, max_rows) {
                          if last_dimensions.get_untracked() != Some((cols, rows))
                            && send_terminal_resize(state, focus_tab_id.clone(), sender_signal, input_sequence, input_inflight, cols, rows) {
                            last_dimensions.set(Some((cols, rows)));
                          }
                        }
                      }
                    }
                  } on:keydown=move |event| {
                  if let Some(data) = terminal_key_data(&event) {
                    event.prevent_default();
                    send_terminal_input(state, key_tab_id.clone(), sender_signal, input_sequence, input_inflight, data);
                  }
                } on:paste=move |event: web_sys::ClipboardEvent| {
                  event.prevent_default();
                  if let Some(text) = event.clipboard_data().and_then(|data| data.get_data("text").ok()) {
                    send_terminal_input(state, paste_tab_id.clone(), sender_signal, input_sequence, input_inflight, text);
                  }
                }><pre on:scroll=move |event| {
                    if let Some(pre) = event.target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) {
                      terminal_at_bottom.set(pre.scroll_height() - pre.scroll_top() - pre.client_height() < 4);
                    }
                  }>{terminal.screen.clone()}</pre></div> })}
                {terminal.error.clone().filter(|_| terminal.terminal_id.is_some()).map(|message| view! { <p class="rs-terminalError" role="alert">{copy_format(&locale.get(), "sidebarTerminal:failed", &[("message", message)])}</p> })}
                </>
              }.into_any()
            }}
          </div>
        }.into_any()
      }}
    }
}

fn browser_history(state: ShellState, tab_id: String, delta: isize) {
    update_rightbar_tab(state, &tab_id, |tab| {
        let Some(browser) = &mut tab.browser else {
            return;
        };
        let next = if delta < 0 {
            browser.history_index.saturating_sub(delta.unsigned_abs())
        } else {
            (browser.history_index + delta as usize).min(browser.history.len().saturating_sub(1))
        };
        if next == browser.history_index || browser.history.is_empty() {
            return;
        }
        browser.history_index = next;
        let url = browser.history[next].clone();
        if let Some(host) = url::Url::parse(&url)
            .ok()
            .and_then(|parsed| parsed.host_str().map(str::to_owned))
        {
            tab.title = host;
        }
        browser.committed_url = Some(url.clone());
        browser.address = url;
        browser.status = "loading".to_owned();
        browser.error = None;
    });
}

#[component]
fn RightbarBrowser(state: ShellState, tab_id: String) -> impl IntoView {
    let locale = state.locale;
    view! {
      {move || {
        let Some(tab) = state.rightbar_tabs.get().into_iter().find(|tab| tab.id == tab_id) else {
          return view! { <p class="rs-unavailable">{copy_value(&locale.get(), "sidebarRight:tab.unavailable")}</p> }.into_any();
        };
        let Some(browser) = tab.browser else {
          return view! { <p class="rs-unavailable">{copy_value(&locale.get(), "sidebarRight:tab.unavailable")}</p> }.into_any();
        };
        let url = browser.committed_url.clone();
        let submit_tab_id = tab_id.clone();
        let input_tab_id = tab_id.clone();
        let load_tab_id = tab_id.clone();
        let back_tab_id = tab_id.clone();
        let forward_tab_id = tab_id.clone();
        let can_back = browser.history_index > 0;
        let can_forward = browser.history_index + 1 < browser.history.len();
        view! {
          <div class="rs-browserRoot">
            <form class="rs-browserToolbar" on:submit=move |event| {
              event.prevent_default();
              commit_browser_address(state, submit_tab_id.clone());
            }>
              <button type="button" class="rs-browserTool" aria-label=copy_value(&locale.get(), "sidebarBrowser:back") disabled=!can_back on:click=move |_| browser_history(state, back_tab_id.clone(), -1)>{chevron_left_icon(15)}</button>
              <button type="button" class="rs-browserTool" aria-label=copy_value(&locale.get(), "sidebarBrowser:forward") disabled=!can_forward on:click=move |_| browser_history(state, forward_tab_id.clone(), 1)>{chevron_right_icon(15)}</button>
              <button type="button" class="rs-browserTool" aria-label=copy_value(&locale.get(), "sidebarBrowser:reload") disabled=browser.committed_url.is_none() on:click=move |_| commit_browser_address(state, active_rightbar_tab_id(state))>{refresh_icon(15)}</button>
              <span class="rs-browserAddressBox"><input class="rs-browserAddress" type="url" prop:value=browser.address.clone() placeholder=copy_value(&locale.get(), "sidebarBrowser:address.placeholder") aria-label=copy_value(&locale.get(), "sidebarBrowser:address.placeholder") on:input=move |event| {
                let value = event_target_value(&event);
                update_rightbar_tab(state, &input_tab_id, |tab| {
                  if let Some(browser) = &mut tab.browser { browser.address = value; }
                });
              }/><button type="submit" class="rs-browserTool rs-browserGo" aria-label=copy_value(&locale.get(), "sidebarBrowser:go")>{link_icon(15)}</button></span>
              <button type="button" class="rs-browserTool" aria-label=copy_value(&locale.get(), "sidebarBrowser:external") disabled=browser.committed_url.is_none() on:click=move |_| {
                if let (Some(window), Some(url)) = (web_sys::window(), url.clone()) { let _ = window.open_with_url_and_target(&url, "_blank"); }
              }>{external_icon(14)}</button>
              <button type="button" class=if browser.sandboxed { "rs-browserTool" } else { "rs-browserTool rs-browserSandboxOff" } aria-label=copy_value(&locale.get(), if browser.sandboxed { "sidebarBrowser:sandbox.disable" } else { "sidebarBrowser:sandbox.enable" }) aria-pressed=(!browser.sandboxed).to_string() on:click=move |_| {
                let id = active_rightbar_tab_id(state);
                update_rightbar_tab(state, &id, |tab| {
                  if let Some(browser) = &mut tab.browser { browser.sandboxed = !browser.sandboxed; }
                });
              }>{sandbox_icon(15, browser.sandboxed)}</button>
            </form>
            {(!browser.sandboxed).then(|| view! { <div class="rs-browserWarning" role="status">{copy_value(&locale.get(), "sidebarBrowser:sandbox.warning")}</div> })}
            {browser.error.clone().map(|error| view! { <div class="rs-browserFailure" role="alert">{error}</div> })}
            <div class="rs-browserContent">
              {if let Some(url) = browser.committed_url.clone() {
                view! {
                  <div class="rs-browserViewport">
                    <iframe class="rs-browserFrame" src=url.clone() sandbox=browser.sandboxed.then_some("allow-scripts allow-same-origin allow-forms allow-popups") on:load=move |_| update_rightbar_tab(state, &load_tab_id, |tab| {
                      if let Some(browser) = &mut tab.browser { browser.status = "ready".to_owned(); }
                    })></iframe>
                    {(browser.status == "loading").then(|| view! { <div class="rs-browserPlaceholder"><div class="rs-browserStart">{copy_value(&locale.get(), "sidebarBrowser:loading")}</div></div> })}
                  </div>
                }.into_any()
              } else {
                view! { <div class="rs-browserStart">{copy_value(&locale.get(), "sidebarBrowser:start")}</div> }.into_any()
              }}
            </div>
          </div>
        }.into_any()
      }}
    }
}

/// Oracle PlanPreview (ui-plan PlanPreview.tsx): a read-only Markdown document surface.
/// The frame carries `data-plan-preview` with the plan identity and the aria label is
/// the document title; message states use the `preview.*` copy of the plan namespace.
#[component]
fn RightbarPlan(state: ShellState, tab: RightSidebarTab) -> impl IntoView {
    let locale = state.locale;
    let Some(plan) = tab.plan.clone() else {
        return view! { <div class="rs-planMessage" role="status">{move || copy_value(&locale.get(), "plan:preview.unavailable")}</div> }
            .into_any();
    };
    if plan.markdown.is_empty() {
        return view! { <div class="rs-planMessage" role="status">{move || copy_value(&locale.get(), "plan:preview.notFound")}</div> }
            .into_any();
    }
    view! {
      <section class="rs-planPreview" data-plan-preview=plan.identity.clone() aria-label=plan.title.clone()>
        <div class="rs-planDocument"><Markdown source=plan.markdown.clone()/></div>
      </section>
    }
    .into_any()
}

fn close_menu_tab(state: ShellState) {
    let Some(menu) = state.rightbar_tab_menu.get_untracked() else {
        return;
    };
    state.rightbar_tab_menu.set(None);
    close_rightbar_tab(state, menu.tab_id);
}

fn close_menu_tab_others(state: ShellState) {
    let Some(menu) = state.rightbar_tab_menu.get_untracked() else {
        return;
    };
    state.rightbar_tab_menu.set(None);
    let tabs = state.rightbar_tabs.get_untracked();
    let split = state.rightbar_split.get_untracked();
    let ids = tabs
        .iter()
        .filter(|tab| {
            tab.pane == menu.pane
                && tab.id != menu.tab_id
                && can_close_rightbar_tab(&tabs, &tab.id, split)
        })
        .map(|tab| tab.id.clone())
        .collect::<Vec<_>>();
    close_rightbar_tabs(state, ids);
}

fn close_menu_tabs_right(state: ShellState) {
    let Some(menu) = state.rightbar_tab_menu.get_untracked() else {
        return;
    };
    state.rightbar_tab_menu.set(None);
    let tabs = state.rightbar_tabs.get_untracked();
    let split = state.rightbar_split.get_untracked();
    let pane_tabs = tabs
        .iter()
        .filter(|tab| tab.pane == menu.pane)
        .collect::<Vec<_>>();
    let index = pane_tabs
        .iter()
        .position(|tab| tab.id == menu.tab_id)
        .unwrap_or(0);
    let ids = pane_tabs
        .iter()
        .skip(index + 1)
        .filter(|tab| can_close_rightbar_tab(&tabs, &tab.id, split))
        .map(|tab| tab.id.clone())
        .collect::<Vec<_>>();
    close_rightbar_tabs(state, ids);
}

fn copy_file_menu_path(state: ShellState) {
    let Some(menu) = state.rightbar_file_menu.get_untracked() else {
        return;
    };
    state.rightbar_file_menu.set(None);
    let absolute = sidebar_absolute_path(state, &menu.path);
    if let Some(window) = web_sys::window() {
        let _ = window.navigator().clipboard().write_text(&absolute);
    }
}

fn close_secondary_rightbar_pane(state: ShellState) {
    let ids = state
        .rightbar_tabs
        .get_untracked()
        .into_iter()
        .filter(|tab| tab.pane == 1)
        .map(|tab| tab.id)
        .collect::<Vec<_>>();
    close_rightbar_tabs(state, ids);
}

fn rename_sidebar_terminal(state: ShellState, tab_id: String, title: String) {
    state.terminal_title_editing.set(None);
    let title = title.trim().to_owned();
    if title.is_empty() || title.chars().count() > 120 {
        return;
    }
    let Some((session_id, terminal_id, current_title)) =
        state.session_id.get_untracked().and_then(|session_id| {
            state
                .rightbar_tabs
                .get_untracked()
                .into_iter()
                .find(|tab| tab.id == tab_id)
                .and_then(|tab| tab.terminal)
                .and_then(|terminal| {
                    terminal
                        .terminal_id
                        .map(|id| (session_id, id, terminal.title))
                })
        })
    else {
        return;
    };
    if title == current_title {
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        match unary_call(
            "terminal/rename",
            json!({"agentId": session_id, "id": terminal_id, "title": title}),
        )
        .await
        {
            Ok(_) => update_rightbar_tab(state, &tab_id, |tab| {
                if let Some(terminal) = &mut tab.terminal {
                    terminal.title = title.clone();
                    tab.title = title.clone();
                }
            }),
            Err(error) => update_rightbar_tab(state, &tab_id, |tab| {
                if let Some(terminal) = &mut tab.terminal {
                    terminal.error = Some(error);
                }
            }),
        }
    });
}

#[component]
fn RightSidebarTabButton(state: ShellState, tab: RightSidebarTab) -> impl IntoView {
    let locale = state.locale;
    let focus_id = tab.id.clone();
    let close_id = tab.id.clone();
    let tabindex_id = tab.id.clone();
    let aria_id = tab.id.clone();
    let active_id = tab.id.clone();
    let close_class_id = tab.id.clone();
    let close_disabled_id = tab.id.clone();
    let quiet_id = tab.id.clone();
    let menu_id = tab.id.clone();
    let key_id = tab.id.clone();
    let aux_id = tab.id.clone();
    let title_tab = tab.clone();
    let title_tab_id = tab.id.clone();
    let pane = tab.pane;
    let sole_guide = tab.kind == RightDockTabKind::Guide;
    let quiet = move || {
        let tabs = state.rightbar_tabs.get();
        let pane_count = tabs
            .iter()
            .filter(|candidate| candidate.pane == pane)
            .count();
        pane_count == 1 && !can_close_rightbar_tab(&tabs, &quiet_id, state.rightbar_split.get())
    };
    view! {
      <div
        role="tab"
        tabindex=move || if active_id_for_pane(state, pane).as_deref() == Some(tabindex_id.as_str()) { "0" } else { "-1" }
        aria-selected=move || (active_id_for_pane(state, pane).as_deref() == Some(aria_id.as_str())).to_string()
        class={
          let quiet_class = quiet.clone();
          move || {
            let base = if active_id_for_pane(state, pane).as_deref() == Some(active_id.as_str()) { "rs-tab rs-tabActive" } else { "rs-tab" };
            if quiet_class() { format!("{base} rs-tabQuiet") } else { base.to_owned() }
          }
        }
        data-sidebar-right-tab=tab.id.clone()
        data-dockkit-tab=tab.id.clone()
        data-dockkit-tab-quiet={let quiet_data = quiet.clone(); move || quiet_data().then_some("")}
        on:click=move |_| set_active_tab(state, pane, Some(focus_id.clone()))
        on:contextmenu=move |event: web_sys::MouseEvent| {
          event.prevent_default();
          event.stop_propagation();
          open_rightbar_tab_menu(state, menu_id.clone(), pane, event.client_x() as f64, event.client_y() as f64);
        }
        on:keydown=move |event: web_sys::KeyboardEvent| rightbar_tab_keydown(state, pane, key_id.clone(), event)
        on:auxclick=move |event: web_sys::MouseEvent| {
          if event.button() == 1 {
            event.prevent_default();
            event.stop_propagation();
            close_rightbar_tab(state, aux_id.clone());
          }
        }
      >
        <div class="rs-tabTitle"><span class="rs-tabIcon">{match tab.kind { RightDockTabKind::Guide => compass_icon(15, "rs-tabCompass").into_any(), RightDockTabKind::Files => colored_folder_icon(15).into_any(), RightDockTabKind::Terminal => api_variant_icon(16).into_any(), RightDockTabKind::Browser => guide_browser_artwork(15).into_any(), RightDockTabKind::Plan => plan_file_icon(15).into_any(), RightDockTabKind::ChangesReview | RightDockTabKind::ReviewFile => file_icon(15).into_any() }}</span>{move || {
          let current = state.rightbar_tabs.get().into_iter().find(|candidate| candidate.id == title_tab_id).unwrap_or_else(|| title_tab.clone());
          if current.kind != RightDockTabKind::Terminal {
            return view! { <span class="rs-tabTitleText">{current.title.clone()}</span> }.into_any();
          }
          let terminal = current.terminal.clone().unwrap_or_default();
          let agent_control = terminal.origin == "agent" && terminal.control == "agent";
          let sandbox_hint = terminal.sandbox_mode.as_deref().and_then(|mode| match mode {
            "read-only" => Some(copy_value(&locale.get(), "sidebarTerminal:badge.readOnlyHint")),
            "workspace-write" => Some(copy_value(&locale.get(), "sidebarTerminal:badge.workspaceWriteHint")),
            _ => None,
          });
          let badge_title = if agent_control {
            let base = copy_value(&locale.get(), "sidebarTerminal:badge.agentHint");
            sandbox_hint.as_ref().map(|hint| format!("{base} {hint}")).unwrap_or(base)
          } else {
            sandbox_hint.clone().unwrap_or_default()
          };
          if state.terminal_title_editing.get().as_deref() == Some(current.id.as_str()) {
            let edit_tab_id = current.id.clone();
            view! { <input class="rs-terminalName" data-terminal-rename=current.id.clone() prop:value=terminal.title.clone() maxlength="120" aria-label=copy_value(&locale.get(), "sidebarTerminal:rename")
              on:pointerdown=move |event| event.stop_propagation()
              on:click=move |event| event.stop_propagation()
              on:dblclick=move |event| event.stop_propagation()
              on:blur=move |event| rename_sidebar_terminal(state, edit_tab_id.clone(), event_target_value(&event))
              on:keydown=move |event: web_sys::KeyboardEvent| {
                event.stop_propagation();
                if event.key() == "Escape" { state.terminal_title_editing.set(None); }
                else if event.key() == "Enter" {
                  if let Some(target) = event.target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) { let _ = target.blur(); }
                }
              }/> }.into_any()
          } else {
            let edit_id = current.id.clone();
            view! { <>
              {agent_control.then(|| view! { <span class="rs-terminalBadge" title=badge_title.clone()><span class="rs-tag rs-tagInfo">{copy_value(&locale.get(), "sidebarTerminal:badge.agent")}</span></span> })}
              {(!agent_control && sandbox_hint.is_some()).then(|| view! { <span class="rs-terminalBadge" title=badge_title.clone()><span class="rs-tag rs-tagNeutral">{copy_value(&locale.get(), "sidebarTerminal:badge.sandbox")}</span></span> })}
              <span class="rs-terminalTitle" on:dblclick=move |event| {
                event.stop_propagation();
                state.terminal_title_editing.set(Some(edit_id.clone()));
                let selector = format!("[data-terminal-rename='{}']", edit_id);
                wasm_bindgen_futures::spawn_local(async move {
                  gloo_timers::future::TimeoutFuture::new(0).await;
                  if let Some(input) = web_sys::window().and_then(|window| window.document()).and_then(|document| document.query_selector(&selector).ok().flatten()).and_then(|node| node.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                    let _ = input.focus();
                    input.select();
                  }
                });
              }>{terminal.title.clone()}</span>
            </> }.into_any()
          }
        }}</div>
        <button type="button" class=move || {
          let tabs = state.rightbar_tabs.get();
          if sole_guide && !can_close_rightbar_tab(&tabs, &close_class_id, state.rightbar_split.get()) { "rs-tabClose rs-tabCloseHidden" } else { "rs-tabClose" }
        } disabled=move || {
          let tabs = state.rightbar_tabs.get();
          sole_guide && !can_close_rightbar_tab(&tabs, &close_disabled_id, state.rightbar_split.get())
        } aria-label=move || copy_value(&locale.get(), "sidebarRight:dock.closeTab") on:click=move |event| {
          event.stop_propagation();
          close_rightbar_tab(state, close_id.clone());
        }>{rs_close_icon(14)}</button>
      </div>
    }
}

fn rightbar_body(state: ShellState, tab: RightSidebarTab) -> AnyView {
    match tab.kind {
        RightDockTabKind::Guide => view! { <RightbarGuide state=state/> }.into_any(),
        RightDockTabKind::Files => {
            view! { <RightbarFiles state=state tab_id=tab.id.clone()/> }.into_any()
        }
        RightDockTabKind::Terminal => {
            view! { <RightbarTerminal state=state tab_id=tab.id.clone()/> }.into_any()
        }
        RightDockTabKind::Browser => {
            view! { <RightbarBrowser state=state tab_id=tab.id.clone()/> }.into_any()
        }
        RightDockTabKind::Plan => view! { <RightbarPlan state=state tab=tab.clone()/> }.into_any(),
        RightDockTabKind::ChangesReview => {
            view! { <RightbarChangesReview state=state tab_id=tab.id/> }.into_any()
        }
        RightDockTabKind::ReviewFile => tab
            .review_file
            .map(|(session, path)| {
                view! { <RightbarReviewFile state=state session=session path=path/> }
            })
            .into_any(),
    }
}

#[component]
fn RightSidebarPane(state: ShellState, pane: u8) -> impl IntoView {
    let locale = state.locale;
    let pane_tabs = move || {
        state
            .rightbar_tabs
            .get()
            .into_iter()
            .filter(|tab| tab.pane == pane)
            .collect::<Vec<_>>()
    };
    view! {
      <div class=move || if pane == 1 { "rs-pane rs-paneSecondary" } else { "rs-pane" } data-dockkit-pane data-dockkit-column=move || pane.to_string() tabindex="-1" on:click=move |_| state.rightbar_focused_pane.set(pane)>
        <div class="rs-tabStrip" role="tablist" data-dockkit-strip>
          <div class="rs-stripTabs">
            {move || state.rightbar_tabs.get().into_iter().filter(|tab| tab.pane == pane).map(|tab| view! { <RightSidebarTabButton state=state tab=tab/> }).collect_view()}
          </div>
          {move || (!state.rightbar_tabs.get().iter().any(|tab| tab.pane == pane && tab.kind == RightDockTabKind::Guide)).then(|| view! {
            <button type="button" class="rs-iconButton rs-addTab" data-dockkit-add-tab aria-label=move || copy_value(&locale.get(), "sidebarRight:dock.addTab") on:click=move |_| add_or_focus_guide(state, pane)>{plus_icon(14)}</button>
          })}
          <div class="rs-stripFill"></div>
          {if pane == 0 {
            view! { <button type="button" class="rs-iconButton" aria-label=move || copy_value(&locale.get(), "sidebarRight:dock.splitPane") aria-keyshortcuts=move || browser_shortcut_hint(state, "pane.split").aria disabled=move || state.rightbar_split.get() on:click=move |_| split_rightbar(state)>{split_icon(15)}</button> }.into_any()
          } else {
            view! { <button type="button" class="rs-iconButton" aria-label=move || copy_value(&locale.get(), "sidebarRight:dock.closeTab") on:click=move |_| close_secondary_rightbar_pane(state)>{rs_close_icon(15)}</button> }.into_any()
          }}
          {if pane == 0 {
            view! { <div class="rs-stripChrome">
              <button type="button" class="rs-iconButton" aria-label=move || copy_value(&locale.get(), if state.rightbar_fullscreen.get() { "sidebarRight:chrome.exitFullscreen" } else { "sidebarRight:chrome.toFullscreen" }) on:click=move |_| {
                if state.layout.with_untracked(|layout| layout.viewport() < 768.0) {
                  state.rightbar_expanded.set(false);
                } else {
                  state.rightbar_fullscreen.update(|value| *value = !*value);
                }
              }>{fullscreen_icon(15)}</button>
              <button type="button" class="rs-iconButton rs-collapseGlyph" aria-label=move || copy_value(&locale.get(), "sidebarRight:chrome.collapseAria") on:click=move |_| state.rightbar_expanded.set(false)>{panel_icon(15)}</button>
            </div> }.into_any()
          } else { ().into_any() }}
        </div>
        <div class="rs-paneBody">
          {move || {
            (!state.rightbar_tabs.get().iter().any(|tab| tab.pane == pane))
              .then(|| view! { <p class="rs-emptyPane">{copy_value(&locale.get(), "sidebarRight:dock.emptyPane")}</p> })
          }}
          <For
            each=pane_tabs
            key=|tab| tab.id.clone()
            children=move |tab| {
              let tab_key = tab.id.clone();
              let hidden_tab = tab.id.clone();
              let body = rightbar_body(state, tab);
              view! { <div class="rs-tabBody" data-sidebar-right-tab=tab_key hidden=move || {
                let tabs = state.rightbar_tabs.get();
                let active = active_id_for_pane(state, pane);
                let visible = tabs.iter().filter(|tab| tab.pane == pane).find(|tab| Some(&tab.id) == active.as_ref()).or_else(|| tabs.iter().find(|tab| tab.pane == pane)).map(|tab| tab.id.as_str());
                visible != Some(hidden_tab.as_str())
              }>{body}</div> }
            }
          />
        </div>
      </div>
    }
}

#[component]
fn RightbarTabContextMenu(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! { {move || {
      let Some(menu) = state.rightbar_tab_menu.get() else { return ().into_any() };
      let tabs = state.rightbar_tabs.get();
      let split = state.rightbar_split.get();
      let pane_tabs = tabs.iter().filter(|tab| tab.pane == menu.pane).cloned().collect::<Vec<_>>();
      let index = pane_tabs.iter().position(|tab| tab.id == menu.tab_id).unwrap_or(0);
      let closeable = can_close_rightbar_tab(&tabs, &menu.tab_id, split);
      let has_others = pane_tabs.iter().any(|tab| tab.id != menu.tab_id && can_close_rightbar_tab(&tabs, &tab.id, split));
      let has_right = pane_tabs.iter().skip(index + 1).any(|tab| can_close_rightbar_tab(&tabs, &tab.id, split));
      view! { <Portal><div class="dsh-workspace-menu rs-contextMenu" data-rightbar-tab-menu role="menu" on:keydown=menu_keydown>
        <button type="button" role="menuitem" disabled=!closeable on:click=move |_| close_menu_tab(state)><span class="rs-guideMenuIcon">{rs_close_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "sidebarRight:menu.close")}</strong></span></button>
        <button type="button" role="menuitem" disabled=!has_others on:click=move |_| close_menu_tab_others(state)><span><strong>{move || copy_value(&locale.get(), "sidebarRight:menu.closeOthers")}</strong></span></button>
        <button type="button" role="menuitem" disabled=!has_right on:click=move |_| close_menu_tabs_right(state)><span><strong>{move || copy_value(&locale.get(), "sidebarRight:menu.closeRight")}</strong></span></button>
      </div></Portal> }.into_any()
    }}}
}

#[component]
fn RightbarFileContextMenu(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! { {move || {
      let Some(menu) = state.rightbar_file_menu.get() else { return ().into_any() };
      let directory = menu.kind == "directory";
      let image = image_file_name(&menu.path);
      // The Rust host currently has no workspaceFiles/stat, readBytes, or
      // session/openWorkspacePath rows. These disabled rows are therefore the
      // exact oracle boundary state after those asynchronous resolutions fail;
      // copy-path remains available because it is clipboard-only.
      view! { <Portal><div class="dsh-workspace-menu rs-contextMenu" data-rightbar-file-menu role="menu" on:keydown=menu_keydown>
        {if directory {
          view! {
            <>
            <button type="button" role="menuitem" disabled=true><span class="rs-guideMenuIcon">{folder_open_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.reveal")}</strong></span></button>
            <button type="button" role="menuitem" on:click=move |_| copy_file_menu_path(state)><span class="rs-guideMenuIcon">{copy_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.copyDirectoryPath")}</strong></span></button>
            </>
          }.into_any()
        } else {
          view! {
            <>
            <button type="button" role="menuitem" disabled=true><span class="rs-guideMenuIcon">{panel_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.openInSidebar")}</strong></span></button>
            <button type="button" role="menuitem" disabled=true><span class="rs-guideMenuIcon">{external_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.openInFloat")}</strong></span></button>
            <button type="button" role="menuitem" disabled=true><span class="rs-guideMenuIcon">{folder_open_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.reveal")}</strong></span></button>
            <button type="button" role="menuitem" disabled=true><span class="rs-guideMenuIcon">{external_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.defaultApp")}</strong></span></button>
            <button type="button" role="menuitem" on:click=move |_| copy_file_menu_path(state)><span class="rs-guideMenuIcon">{copy_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "open-in-app:menu.copyPath")}</strong></span></button>
            {image.then(|| view! { <button type="button" role="menuitem" disabled=true><span class="rs-guideMenuIcon">{copy_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "fileActions:menu.copyImage")}</strong></span></button> })}
            <button type="button" role="menuitem" disabled=true><span class="rs-guideMenuIcon">{download_icon(14)}</span><span><strong>{move || copy_value(&locale.get(), "fileActions:menu.download")}</strong></span></button>
            </>
          }.into_any()
        }}
      </div></Portal> }.into_any()
    }}}
}

fn apply_rightbar_split_ratio(surface: &web_sys::HtmlElement, ratio: f64) {
    let Ok(panes) = surface.query_selector_all(":scope > .rs-pane") else {
        return;
    };
    for (index, grow) in [(0_u32, ratio), (1_u32, 1.0 - ratio)] {
        if let Some(pane) = panes
            .item(index)
            .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = pane
                .style()
                .set_property("flex-grow", &format!("{grow:.5}"));
        }
    }
}

#[component]
fn RightSidebar(state: ShellState) -> impl IntoView {
    let panel_ref = NodeRef::<leptos::html::Div>::new();
    let dock_surface_ref = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        let split = state.rightbar_split.get();
        let ratio = state.rightbar_split_ratio.get();
        if !split {
            return;
        }
        if let Some(surface) = dock_surface_ref.get() {
            apply_rightbar_split_ratio(surface.unchecked_ref::<web_sys::HtmlElement>(), ratio);
        }
    });
    // The oracle panel owns its width locally: AppFrame's track is only the
    // layout concession, while this surface keeps the measured normal width and
    // slides as one fixed box. CSSOM is required both by the continuous value
    // and by the strict no-inline-style CSP.
    Effect::new(move |_| {
        let frame = state.layout.with(|layout| layout.frame());
        let fullscreen = state.rightbar_fullscreen.get() || frame.rightbar.fullscreen();
        let width = if fullscreen {
            "calc(100vw + 1px)".to_owned()
        } else {
            format!("{:.0}px", frame.available_rightbar)
        };
        if let Some(panel) = panel_ref.get() {
            let _ = panel
                .unchecked_ref::<web_sys::HtmlElement>()
                .style()
                .set_property("--dsh-sidebar-right-panel-width", &width);
        }
    });
    view! {
      <div node_ref=panel_ref class="rs-panel" data-sidebar-right-open=move || state.rightbar_expanded.get().then_some("") data-sidebar-right-panel=move || if state.rightbar_fullscreen.get() || state.layout.with(|layout| layout.frame().rightbar.fullscreen()) { "fullscreen" } else { "push" } aria-hidden=move || (!state.rightbar_expanded.get()).to_string()>
        <div class="rs-panelBody"><div node_ref=dock_surface_ref class="rs-dockSurface" data-split=move || state.rightbar_split.get().then_some("")>
          <RightSidebarPane state=state pane=0/>
          <Show when=move || state.rightbar_split.get()>
            <div class="rs-divider" role="separator" aria-orientation="vertical" aria-label=move || copy_value(&state.locale.get(), "sidebarFiles:navigator.resize") on:pointerdown=move |event: web_sys::PointerEvent| {
              if event.button() != 0 { return; }
              event.prevent_default();
              if let Some(handle) = event.current_target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = handle.set_pointer_capture(event.pointer_id());
              }
            } on:pointermove=move |event: web_sys::PointerEvent| {
              if event.buttons() & 1 == 0 { return; }
              let Some(handle) = event.current_target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
              let Some(surface) = handle.parent_element().and_then(|parent| parent.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
              let rect = surface.get_bounding_client_rect();
              if rect.width() <= 0.0 { return; }
              let ratio = ((f64::from(event.client_x()) - rect.left()) / rect.width()).clamp(0.2, 0.8);
              state.rightbar_split_ratio.set(ratio);
              apply_rightbar_split_ratio(&surface, ratio);
            } on:pointerup=move |event: web_sys::PointerEvent| {
              if let Some(handle) = event.current_target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = handle.release_pointer_capture(event.pointer_id());
              }
            }></div>
            <RightSidebarPane state=state pane=1/>
          </Show>
        </div></div>
        <RightbarTabContextMenu state=state/>
        <RightbarFileContextMenu state=state/>
      </div>
    }
}
fn chrome_copy_for(locale: &str) -> BrowserChromeCopy {
    let locale = Locale::from_tag(locale).unwrap_or_default();
    BrowserChromeCopy::resolve(&MessageCatalog::new(locale))
}

fn report_rightbar_layout(state: ShellState, layout: RwSignal<ShellLayout>) {
    let viewport = layout.with_untracked(|layout| layout.viewport());
    let expanded = state.rightbar_expanded.get_untracked();
    let auto_fullscreen = viewport < 768.0;
    let presentation = if !expanded {
        RightbarPresentation::Closed
    } else if auto_fullscreen || state.rightbar_fullscreen.get_untracked() {
        RightbarPresentation::Fullscreen {
            track: !auto_fullscreen,
        }
    } else {
        RightbarPresentation::Body { track: true }
    };
    if layout.with_untracked(|layout| layout.frame().rightbar) != presentation {
        layout.update(|layout| layout.report_rightbar(presentation));
    }
}

fn selected_session_row(state: ShellState) -> Option<SessionRow> {
    let id = state.session_id.get()?;
    state.sessions.get().into_iter().find(|row| row.id == id)
}

fn current_session_is_blank(state: ShellState) -> bool {
    let Some(row) = selected_session_row(state) else {
        return true;
    };
    row.blank && !row.running && !state.sending.get() && conversation_transcript_is_empty(state)
}

fn conversation_transcript_is_empty(state: ShellState) -> bool {
    state.transcript_rows.with(Vec::is_empty)
        && state
            .browser_transcript
            .with(|projection| projection.rows.is_empty())
}

/// Oracle `ConversationMainPanel` phase derivation: the hero shows when no
/// session is selected or the selected session is still blank (no user
/// message yet); a non-blank session whose history is still replaying settles
/// with the composer hidden rather than flashing the wrong layout; everything
/// else is active.
fn conversation_phase(state: ShellState) -> &'static str {
    if state.session_id.get().is_none() {
        return "hero";
    }
    let empty = conversation_transcript_is_empty(state);
    if current_session_is_blank(state) {
        "hero"
    } else if empty && !current_session_running(state) && !state.sending.get() {
        "settling"
    } else {
        "active"
    }
}

/// Same upward-only subagent ancestry rule as the TypeScript conversation oracle.
fn active_session_ancestry(state: ShellState) -> Vec<SessionRow> {
    let rows = state.sessions.get();
    let Some(mut current) = rows
        .iter()
        .find(|row| Some(&row.id) == state.session_id.get().as_ref())
        .cloned()
    else {
        return Vec::new();
    };
    let mut ancestry = Vec::new();
    let mut seen = vec![current.id.clone()];
    while current.origin_subagent {
        let Some(parent_id) = current.parent_session_id.clone() else {
            break;
        };
        if seen.contains(&parent_id) {
            break;
        }
        let Some(parent) = rows.iter().find(|row| row.id == parent_id).cloned() else {
            break;
        };
        seen.push(parent.id.clone());
        ancestry.push(parent.clone());
        current = parent;
    }
    ancestry.reverse();
    ancestry
}

fn path_parts(path: &str) -> (String, String) {
    let trimmed = path.trim_end_matches('/');
    let name = trimmed
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(trimmed)
        .to_owned();
    let parent = trimmed
        .rsplit_once('/')
        .map(|(parent, _)| {
            if parent.is_empty() {
                "/".to_owned()
            } else {
                parent.to_owned()
            }
        })
        .unwrap_or_default();
    (name, parent)
}

fn browser_session_working_directory(state: ShellState) -> Option<String> {
    let (as_of, mut path) = state.session_working_directory.get()?;
    for event in state
        .transcript_events
        .get()
        .iter()
        .filter(|event| event.seq > as_of && event.event_type == "workspace-root/change")
    {
        if let Some(cwd) = event.data.get("cwd").and_then(Value::as_str) {
            path = cwd.to_owned();
        }
    }
    Some(path)
}

fn session_environment_path(state: ShellState) -> Option<String> {
    if let Some(path) = browser_session_working_directory(state) {
        return Some(path);
    }
    let session = selected_session_row(state)?;
    if let Some(cwd) = session.cwd.as_ref().filter(|cwd| !cwd.is_empty()) {
        return Some(cwd.clone());
    }
    let workspaces = state.workspaces.get();
    let selected = state.selected_workspace.get();
    workspaces
        .iter()
        .find(|workspace| Some(&workspace.id) == selected.as_ref())
        .or_else(|| workspaces.first())
        .map(|workspace| workspace.path.clone())
        .filter(|path| !path.is_empty())
}

fn session_panel_fits(state: ShellState) -> bool {
    let layout = state.layout.get();
    let column = layout.frame().columns.center;
    let content = (column * 0.64).clamp(680.0, 880.0);
    column - content >= 348.0
}

fn session_panel_visible(state: ShellState) -> bool {
    let chat = state.conversation_view.get() == "chat";
    let fits = session_panel_fits(state);
    chat && ((fits && state.session_panel_open.get())
        || (!fits && state.session_panel_overlay.get()))
}

#[component]
fn SessionPanelToggleButton(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      <button type="button" class="sp-toggle" data-sp-toggle title=move || {
        let key = if state.conversation_view.get() != "chat" { "sessionPanel:toggle.unavailable" } else if session_panel_visible(state) { "sessionPanel:toggle.hide" } else { "sessionPanel:toggle.show" };
        copy_value(&locale.get(), key)
      } aria-label=move || {
        let key = if state.conversation_view.get() != "chat" { "sessionPanel:toggle.unavailable" } else if session_panel_visible(state) { "sessionPanel:toggle.hide" } else { "sessionPanel:toggle.show" };
        copy_value(&locale.get(), key)
      } aria-expanded=move || session_panel_visible(state).to_string() aria-disabled=move || (state.conversation_view.get() != "chat").to_string() on:click=move |_| {
        if state.conversation_view.get_untracked() != "chat" {
          return;
        }
        if session_panel_fits(state) {
          state.session_panel_open.update(|open| *open = !*open);
          state.session_panel_overlay.set(false);
        } else {
          state.session_panel_overlay.update(|open| *open = !*open);
        }
      }>{flat_list_icon(16)}<span class="sp-toggleName">{move || copy_value(&locale.get(), "sessionPanel:panel.name")}</span></button>
    }
}

#[component]
fn ConversationHeader(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      <header class=move || if current_session_is_blank(state) { "cr-header cr-headerBlank" } else { "cr-header" } data-window-drag>
        <div class="cr-headerLeading" data-conversation-header-leading=""></div>
        {move || if state.session_id.get().is_none() {
          view! { <div class="cr-titleRow"><div class="cr-headerCluster"></div><div class="cr-headerUtilities"></div><div class="cr-headerCorner" data-conversation-header-corner="">{move || (!state.rightbar_expanded.get()).then(|| view! { <button type="button" class="rs-iconButton rs-expandButton" aria-label=move || copy_value(&locale.get(), "sidebarRight:chrome.expandAria") on:click=move |_| expand_rightbar(state)>{panel_icon(15)}</button> })}</div></div> }.into_any()
        } else {
          view! {
            <div class="cr-titleRow">
              {move || (!current_session_is_blank(state)).then(|| view! {
                <div class="cr-titleCluster">
                  <nav class="cr-crumbs" aria-label=move || copy_value(&locale.get(), "conversation:session.hierarchy")>
                    {move || {
                      let ancestry = active_session_ancestry(state);
                      if ancestry.is_empty() {
                        let title = selected_session_row(state).map(|row| session_display_title(&row, &locale.get())).or_else(|| state.session_id.get()).unwrap_or_default();
                        return view! { <span class="cr-crumb cr-crumbCurrent" data-conversation-title="">{title}</span> }.into_any();
                      }
                      let current_title = selected_session_row(state).map(|row| session_display_title(&row, &locale.get())).or_else(|| state.session_id.get()).unwrap_or_default();
                      ancestry.into_iter().map(|row| {
                        let row_for_click = row.clone();
                        let title = session_display_title(&row, &locale.get());
                        view! { <span class="cr-crumbSeg"><button type="button" class="cr-crumb" on:click=move |_| select_session(state, row_for_click.id.clone())>{title}</button><span class="cr-crumbSep" aria-hidden="true">/</span></span> }.into_any()
                      }).chain(std::iter::once(view! { <span class="cr-crumb cr-crumbCurrent" data-conversation-title="">{current_title}</span> }.into_any())).collect_view().into_any()
                    }}
                  </nav>
                  <div class="cr-headerActions" data-conversation-header-actions="">
                    {move || {
                      let preset = selected_session_row(state)
                        .and_then(|row| row.agent_preset)
                        .unwrap_or_else(|| state.selected_preset.get());
                      let locale_now = locale.get();
                      let preset_document = state.presets.get().into_iter().find(|row| row.id == preset);
                      let name = preset_document.as_ref()
                        .map(|row| preset_name_copy(&row.id, &row.label, &locale_now))
                        .unwrap_or_else(|| copy_value(&locale_now, "settings.agentPreset:presetStandardName"));
                      let description = preset_document
                        .map(|row| preset_description_copy(&row.id, row.description.clone(), &locale_now));
                      view! {
                        <span class="cr-presetLabel" data-agent-preset-label title=description.unwrap_or_else(|| copy_value(&locale_now, "settings.agentPreset:headerHint"))>
                          <span class="cr-presetIcon" aria-hidden="true">{agent_preset_icon(14)}</span>
                          {name}
                        </span>
                      }
                    }}
                  </div>
                </div>
              })}
              {move || (!current_session_is_blank(state)).then(|| view! {
                <div class="cr-headerUtilities">
                  <SessionPanelToggleButton state=state/>
                  <div class="cr-headerUtilitySlot" data-conversation-header-utilities=""></div>
                </div>
              })}
              <div class="cr-headerCorner" data-conversation-header-corner="">
                {move || (!state.rightbar_expanded.get()).then(|| view! { <button type="button" class="rs-iconButton rs-expandButton" aria-label=move || copy_value(&locale.get(), "sidebarRight:chrome.expandAria") on:click=move |_| expand_rightbar(state)>{panel_icon(15)}</button> })}
              </div>
            </div>
          }.into_any()
        }}
        {move || (state.session_id.get().is_some() && !current_session_is_blank(state)).then(|| view! {
          <div class="cr-tabs" data-conversation-tab-row="">
            <div class="cr-viewTabs" role="tablist" data-conversation-tabs="">
              <button type="button" role="tab" aria-selected=move || (state.conversation_view.get() == "chat").to_string() class=move || if state.conversation_view.get() == "chat" { "cr-tab cr-tabActive" } else { "cr-tab" } on:click=move |_| state.conversation_view.set("chat".to_owned())><span class="cr-tabLabel">{move || copy_value(&locale.get(), "conversation:view.chat")}</span></button>
              <button type="button" role="tab" aria-selected=move || (state.conversation_view.get() == "trajectory").to_string() class=move || if state.conversation_view.get() == "trajectory" { "cr-tab cr-tabActive" } else { "cr-tab" } on:click=move |_| state.conversation_view.set("trajectory".to_owned())><span class="cr-tabLabel">{move || copy_value(&locale.get(), "trajectory:view.trajectory")}</span></button>
            </div>
          </div>
        })}
      </header>
    }
}

#[component]
fn SessionEnvironmentPanel(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      {move || session_panel_visible(state).then(|| {
        let path = session_environment_path(state);
        let presentation = if session_panel_fits(state) { "docked" } else { "overlay" };
        view! {
          <div class="sp-asideSlot" data-chat-aside="">
            <aside class="sp-panel" data-session-panel=presentation aria-label=move || copy_value(&locale.get(), "sessionPanel:panel.name")>
              <section class="sp-section" data-session-panel-section="environment">
                <div class="sp-sectionHead"><h2 class="sp-sectionTitle">{move || copy_value(&locale.get(), "sessionPanel:section.environment")}</h2></div>
                <div class="sp-sectionBody">
                  {path.map(|path| {
                    let (name, parent) = path_parts(&path);
                    view! {
                      <div class="sp-row" data-session-panel-row="" title=path.clone()>
                        <span class="sp-rowBody" data-row-part="body">
                          <span class="sp-rowIcon" data-row-part="icon">{folder_icon(16)}</span>
                          <span class="sp-folder" data-row-part="content"><span class="sp-rowName" data-row-part="name">{name}</span><span class="sp-rowParent" data-row-part="parent">{parent}</span></span>
                        </span>
                      </div>
                    }
                  })}
                </div>
              </section>
            </aside>
          </div>
        }
      })}
    }
}

#[component]
fn UsageStatsPill(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      {move || {
        let usage = current_browser_token_usage(state)?;
        let billed_input = usage.uncached_input_tokens
            .saturating_add(usage.cache_read_tokens.unwrap_or_default())
            .saturating_add(usage.cache_write_tokens.unwrap_or_default());
        if billed_input == 0 && usage.output_tokens == 0 {
          return None;
        }
        let compact = state.performance_usage.get() == "compact";
        let cache_hit = format_cache_hit_percent(usage.cache_read_tokens.unwrap_or_default(), billed_input, 1);
        let cache_hit_text = cache_hit.map(|percent| copy_value(&locale.get(), "chat:stats.cacheHit").replace("{percent}", &percent));
        if compact && cache_hit_text.is_none() {
          return None;
        }
        let locale_obj = locale_value(&locale.get());
        let total = billed_input.saturating_add(usage.output_tokens);
        let total_text = chat_t_with(locale_obj, "message.turnUsage.count", &[("count", format_tokens(total, locale_obj))]);
        Some(view! {
          <span class="st-anchor" data-composer-stat="usage" data-session-stats-usage="">
            <span class="st-pill" data-stats-pill="usage">
              {data_icon(14)}
              <span class="st-label">
                {if compact { cache_hit_text.clone().unwrap_or_default() } else { total_text }}
                {(!compact).then(|| cache_hit_text.clone().map(|hit| view! { <span class="st-sep" aria-hidden="true">{"·"}</span>{hit} })).flatten()}
              </span>
            </span>
          </span>
        })
      }}
    }
}

#[component]
fn ActivityStatsPill(state: ShellState) -> impl IntoView {
    let locale = state.locale;
    view! {
      {move || {
        let stats = current_browser_session_stats(state);
        let compact = state.performance_usage.get() == "compact";
        let counts = browser_stats_count_label(&locale.get(), stats);
        let speed = browser_decode_speed_label(stats, &state.locale.get());
        if (compact && speed.is_none()) || (!compact && stats.steps == 0) {
          return None;
        }
        Some(view! {
          <span class="st-anchor" data-composer-stat="activity" data-session-stats="">
            <span class="st-pill" data-stats-pill="activity">
              {gauge_icon(14)}
              <span class="st-label">
                {if compact { speed.clone().unwrap_or_default() } else { counts }}
                {(!compact).then(|| speed.clone().map(|speed| view! { <span class="st-sep" aria-hidden="true">{"·"}</span>{speed} })).flatten()}
              </span>
            </span>
          </span>
        })
      }}
    }
}

#[component]
fn ContextMeter(state: ShellState) -> impl IntoView {
    view! {
      {move || {
        let (pressure, context_window) = current_browser_context_pressure(state)?;
        let percent = ((pressure as f64 / context_window as f64) * 100.0).round().min(100.0) as u64;
        let reading = format!("{percent}%");
        let circumference = 2.0 * std::f64::consts::PI * 5.5;
        let filled = circumference * percent as f64 / 100.0;
        Some(view! {
          <span class="cm-root" data-context-meter="">
            <button type="button" class="cm-trigger" aria-label=format!("{reading} of context used") aria-haspopup="dialog" aria-expanded="false">
              <svg viewBox="0 0 14 14" width="14" height="14" aria-hidden="true">
                <circle class="cm-track" cx="7" cy="7" r="5.5"></circle>
                <circle class="cm-fill" cx="7" cy="7" r="5.5" stroke-dasharray=format!("{filled} {circumference}") transform="rotate(-90 7 7)"></circle>
              </svg>
              <span>{reading.clone()}</span>
            </button>
          </span>
        })
      }}
    }
}

#[component]
fn TrajectoryView(state: ShellState) -> impl IntoView {
    use dsh_client_ui_trajectory::units::u132a::{TrajectoryLocale, Translator};
    use dsh_client_ui_trajectory::web::{
        SwimlaneInputRow, SwimlaneRowKind, TrajectorySwimlaneView, build_turn_models,
    };
    let locale = state.locale;
    let turns = Memo::new(move |_| {
        let translator = Translator::new(TrajectoryLocale::from_tag(&locale.get()));
        let transcript = state.browser_transcript.get().rows;
        // User rows carry no turn number: a user message opens the turn its
        // answering assistant or tool row records, so the turn is resolved by
        // looking ahead to the next turn-tagged row.
        let turn_after = |position: usize| -> u64 {
            for row in transcript.iter().skip(position + 1) {
                match row {
                    BrowserChatRow::Assistant(row) => return row.turn.max(1),
                    BrowserChatRow::Tool(row) => return row.turn.max(1),
                    BrowserChatRow::Turn(row) => return row.turn.max(1),
                    _ => {}
                }
            }
            let mut last = 1;
            for row in transcript.iter().take(position + 1) {
                match row {
                    BrowserChatRow::Assistant(row) => last = last.max(row.turn),
                    BrowserChatRow::Tool(row) => last = last.max(row.turn),
                    BrowserChatRow::Turn(row) => last = last.max(row.turn),
                    _ => {}
                }
            }
            last.max(1)
        };
        let mut rows = Vec::new();
        for (position, row) in transcript.iter().enumerate() {
            let (kind, time_ms, turn, text, tool_name, is_error, seq) = match row {
                BrowserChatRow::User(row) => (
                    SwimlaneRowKind::User,
                    row.time_ms,
                    turn_after(position),
                    row.text.clone(),
                    None,
                    false,
                    Some(row.seq as u64),
                ),
                BrowserChatRow::Assistant(row) => (
                    SwimlaneRowKind::Assistant,
                    row.time_ms,
                    row.turn.max(1),
                    row.text.clone(),
                    None,
                    row.interrupted,
                    Some(row.seq as u64),
                ),
                BrowserChatRow::Tool(row) => (
                    SwimlaneRowKind::Tool,
                    row.time_ms,
                    row.turn.max(1),
                    if row.result_text.is_empty() {
                        row.arguments.clone()
                    } else {
                        row.result_text.clone()
                    },
                    Some(row.name.clone()),
                    row.phase == BrowserToolPhase::Failed || row.error.is_some(),
                    Some(row.seq as u64),
                ),
                BrowserChatRow::Turn(_) => continue,
                BrowserChatRow::Surface(row) => {
                    // Oracle trajectory lanes: system prompts land on the input
                    // lane, injected context beside it, and compaction sections
                    // on the model lane with their lifecycle status text.
                    let kind = match row.kind.as_str() {
                        "system" => SwimlaneRowKind::System,
                        "context" => SwimlaneRowKind::Context,
                        "compaction" => SwimlaneRowKind::Compacted,
                        _ => continue,
                    };
                    let is_error = row.kind == "compaction"
                        && row.data.get("status").and_then(Value::as_str) == Some("error");
                    let text = if row.kind == "compaction" {
                        match row.data.get("status").and_then(Value::as_str) {
                            Some("error") => row
                                .data
                                .get("error")
                                .and_then(Value::as_str)
                                .filter(|error| !error.is_empty())
                                .map(str::to_owned)
                                .unwrap_or_else(|| translator.t("layout.compactionFailed", &[])),
                            Some("complete") => row
                                .data
                                .get("summary")
                                .and_then(Value::as_str)
                                .and_then(|summary| summary.lines().next())
                                .filter(|line| !line.trim().is_empty())
                                .map(str::to_owned)
                                .unwrap_or_else(|| translator.t("layout.compacted", &[])),
                            _ => translator.t("layout.compacting", &[]),
                        }
                    } else if row.kind == "system" {
                        translator.t("layout.initialSystemPrompt", &[])
                    } else {
                        row.text.clone()
                    };
                    (
                        kind,
                        row.time_ms,
                        turn_after(position),
                        text,
                        None,
                        is_error,
                        Some(row.seq as u64),
                    )
                }
            };
            let text = text.trim().to_owned();
            if text.is_empty() {
                continue;
            }
            rows.push(SwimlaneInputRow {
                kind,
                turn,
                time_ms,
                end_time_ms: None,
                text,
                tool_name,
                is_error,
                source_seq: seq,
            });
        }
        build_turn_models(&rows, &translator)
    });
    // Oracle cross-view Inspect application (TrajectoryTable inspect effect):
    // resolve the pending focus call to its record, scroll the un-collapsed
    // ledger row into the center, and clear the request once applied. A call
    // outside the loaded window leaves the request pending, matching the
    // oracle's retry-as-history-pages-in semantics.
    Effect::new(move |_| {
        let Some(focus) = state.inspect_focus.get() else {
            return;
        };
        if state.conversation_view.get() != "trajectory" {
            return;
        }
        let transcript = state.browser_transcript.get();
        let target_seq = transcript.rows.iter().find_map(|row| match row {
            BrowserChatRow::Tool(tool)
                if tool.call_id == focus
                    || tool.sub_calls.iter().any(|sub| sub.call_id == focus) =>
            {
                Some(tool.seq as u64)
            }
            _ => None,
        });
        let Some(target_seq) = target_seq else {
            return;
        };
        let models = turns.get();
        let mut record_index = None;
        for turn in models.iter() {
            for group in turn.groups.iter() {
                for cell in group.cells.iter() {
                    if cell.source_seq == Some(target_seq) {
                        record_index = Some(cell.index);
                    }
                }
            }
        }
        let Some(index) = record_index else {
            return;
        };
        state.inspect_focus.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(80).await;
            let selector =
                format!("[data-record-index='{index}'],[data-trajectory-record-index='{index}']");
            if let Some(element) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.query_selector(&selector).ok().flatten())
            {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_behavior(web_sys::ScrollBehavior::Smooth);
                options.set_block(web_sys::ScrollLogicalPosition::Center);
                element.scroll_into_view_with_scroll_into_view_options(&options);
            }
        });
    });
    view! {
      {move || {
        let translator = Translator::new(TrajectoryLocale::from_tag(&locale.get()));
        view! { <TrajectorySwimlaneView t=translator turns=Signal::derive(move || turns.get())/> }
      }}
    }
}

/// Oracle hero swim gate: `(hover: hover) and (prefers-reduced-motion:
/// no-preference)`, sampled at pointerenter.
fn swim_motion_enabled() -> bool {
    web_sys::window()
        .and_then(|window| {
            window
                .match_media("(hover: hover) and (prefers-reduced-motion: no-preference)")
                .ok()
                .flatten()
        })
        .map(|query| query.matches())
        .unwrap_or(false)
}

#[component]
fn Hero(state: ShellState) -> impl IntoView {
    let hovering = RwSignal::new(false);
    let locale = state.locale;
    view! {
      <div class="cr-composerStack cr-composerHero">
        <div class="hs-root"><div class="hs-stack">
          <div class="hs-headline"><span class="hs-fishHitbox" on:pointerover=move |event| {
            if event.pointer_type() != "touch" && !hovering.get_untracked() && swim_motion_enabled() { hovering.set(true) }
          } on:pointerout=move |event| {
            let inside = event.related_target()
              .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
              .and_then(|element| element.closest(".hs-fishHitbox").ok().flatten())
              .is_some();
            if !inside { hovering.set(false) }
          }>{move || hero_fish(34, "hs-fish", hovering.get())}</span><span class="hs-titleGroup"><span>{move || copy_value(&locale.get(), "conversation:hero.headline")}</span><span class="hs-previewBadge">{move || copy_value(&locale.get(), "conversation:hero.preview")}</span></span></div>
          <div class="hs-body"></div>
        </div></div>
        <div class="cr-heroWorkspaceRow">
          <span class="dsh-menuAnchor" data-menu-root>
          <button type="button" class="hs-workspace" aria-label=move || copy_value(&locale.get(), "conversation:hero.chooseWorkspace") aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some("workspace")).to_string() on:click=move |_| open_menu(state, "workspace")>
            <span class="hs-folder">{move || {
              let selected = state.selected_workspace.get();
              let rows = state.workspaces.get();
              let labeled = rows.iter().find(|row| Some(&row.id) == selected.as_ref()).or_else(|| rows.first()).is_some();
              if labeled { folder_open_icon(16).into_any() } else { folder_icon(16).into_any() }
            }}</span><span class="hs-workspaceLabel">{move || {
              let selected = state.selected_workspace.get();
              let rows = state.workspaces.get();
              rows.iter().find(|row| Some(&row.id) == selected.as_ref()).or_else(|| rows.first()).map(|row| workspace_label_copy(row, &locale.get())).unwrap_or_else(|| copy_value(&locale.get(), "conversation:hero.chooseWorkspace"))
            }}</span><span class="hs-chevron">{chevron_icon(12)}</span>
          </button>
          <Show when=move || state.active_menu.get() == Some("workspace")><div class="dsh-workspace-menu dsh-menuWorkspace" data-menu="workspace" role="menu" on:keydown=menu_keydown>
            {move || state.workspaces.get().into_iter().map(|row| {
              let id = row.id.clone();
              let id_check = id.clone();
              view! { <button type="button" role="menuitem" data-selected=move || (state.selected_workspace.get().as_deref() == Some(id.as_str())).then_some("true") on:click=move |_| {
                state.selected_workspace.set(Some(row.id.clone()));
                state.active_menu.set(None);
                open_session_draft(state, Some(row.id.clone()));
              }><span class="dsh-menuItemIcon" aria-hidden="true">{folder_icon(16)}</span><span class="dsh-menuItemLabel">{workspace_label_copy(&row, &locale.get())}</span>{move || (state.selected_workspace.get().as_deref() == Some(id_check.as_str())).then(|| view! { <span class="dsh-menuItemCheck" aria-hidden="true">{check_icon(16)}</span> })}</button> }
            }).collect_view()}
            <button type="button" role="menuitem" class="dsh-menuFooterItem" on:click=move |_| open_workspace_picker(state)><span class="dsh-menuItemIcon" aria-hidden="true">{plus_icon(16)}</span><span class="dsh-menuItemLabel">{move || copy_value(&locale.get(), "workspace:menu.addWorkspace")}</span></button>
          </div></Show>
          </span>
          <span class="ap-menuAnchor" data-menu-root><button type="button" class="ap-seat" aria-haspopup="menu" aria-expanded=move || (state.active_menu.get() == Some("preset")).to_string() title=move || copy_value(&locale.get(), "settings.agentPreset:seatHint") on:click=move |_| open_menu(state, "preset")><span class="ap-seatIcon">{agent_preset_icon(16)}</span><span class="ap-seatLabel">{move || {
            let id = state.selected_preset.get();
            state.presets.get().into_iter().find(|preset| preset.id == id).map(|preset| preset_name_copy(&preset.id, &preset.label, &locale.get())).unwrap_or_else(|| copy_value(&locale.get(), "settings.agentPreset:presetStandardName"))
          }}</span><span class="ap-chevron">{chevron_icon(14)}</span></button>
          <Show when=move || state.active_menu.get() == Some("preset")><div class="dsh-workspace-menu dsh-menuPreset" data-menu="preset" role="menu" on:keydown=menu_keydown>
            {move || state.presets.get().into_iter().map(|preset| {
              let id = preset.id.clone();
              let unavailable = preset.broken.is_some();
              let broken = preset.broken.clone();
              view!{<button type="button" role="menuitem" disabled=unavailable data-selected=move || (state.selected_preset.get() == id).then_some("true") on:click=move |_| {
                state.selected_preset.set(preset.id.clone());
                state.active_menu.set(None);
                if let Some(session_id) = state.session_id.get_untracked() {
                  let selected = preset.id.clone();
                  wasm_bindgen_futures::spawn_local(async move {
                    let _ = unary_call("agentPresets/select", json!({"agentId":session_id,"agentPreset":selected})).await;
                  });
                }
              }><span class="ap-item"><span class="ap-itemName">{preset_name_copy(&preset.id, &preset.label, &locale.get())}{preset.is_default.then_some(" · default").unwrap_or("")}</span><span class="ap-itemDesc">{broken.unwrap_or_else(|| preset_description_copy(&preset.id, preset.description.clone(), &locale.get()))}</span></span></button>}
            }).collect_view()}
          </div></Show>
          </span>
          {move || (state.session_id.get().is_some()).then(|| view! { <div class="cr-heroOptions"></div> })}
        </div>
        <Composer state=state hero=true/>
      </div>
    }
}

#[component]
fn BrowserApp() -> impl IntoView {
    let initial_width = web_sys::window()
        .and_then(|window| window.inner_width().ok())
        .and_then(|width| width.as_f64())
        .unwrap_or(1440.0);
    let layout = RwSignal::new(ShellLayout::new(ShellPlatform::Linux, initial_width as f32));
    let locale = RwSignal::new(detect_locale());
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        if let Some(element) = document.document_element() {
            let _ = element.set_attribute("lang", &locale.get_untracked());
        }
    }
    let state = ShellState {
        draft: RwSignal::new(String::new()),
        attachments: RwSignal::new(Vec::new()),
        composer_menu: RwSignal::new(None),
        composer_reference_tokens: RwSignal::new(Vec::new()),
        composer_command_claim: RwSignal::new(None),
        composer_menu_generation: RwSignal::new(0),
        command_catalog: RwSignal::new(None),
        command_catalog_attempted: RwSignal::new(Vec::new()),
        skill_catalog: RwSignal::new(None),
        skill_catalog_attempted: RwSignal::new(None),
        workspaces: RwSignal::new(Vec::new()),
        selected_workspace: RwSignal::new(None),
        workspace_expansion: RwSignal::new(load_workspace_expansion()),
        workspace_hover_card: RwSignal::new(None),
        workspace_hover_warm: RwSignal::new(false),
        draft_workspace: RwSignal::new(None),
        workspace_connecting: RwSignal::new(None),
        workspace_hover_generation: RwSignal::new(0),
        active_menu: RwSignal::new(None),
        session_id: RwSignal::new(None),
        sessions: RwSignal::new(Vec::new()),
        pinned_sessions: RwSignal::new(Vec::new()),
        archived_sessions: RwSignal::new(Vec::new()),
        transcript_rows: RwSignal::new(Vec::new()),
        browser_transcript: RwSignal::new(BrowserTranscriptProjection::default()),
        transcript_events: RwSignal::new(Vec::new()),
        user_questions_baseline: RwSignal::new(UserQuestionProjectionView::default()),
        user_questions: RwSignal::new(UserQuestionProjectionView::default()),
        pending_interactions: RwSignal::new(Vec::new()),
        remote_event_client_id: RwSignal::new(None),
        remote_event_generation: RwSignal::new(0),
        search_expanded: RwSignal::new(false),
        search_query: RwSignal::new(String::new()),
        search_hits: RwSignal::new(Vec::new()),
        search_has_more: RwSignal::new(false),
        search_pending: RwSignal::new(false),
        session_menu: RwSignal::new(None),
        session_reading: RwSignal::new(Vec::new()),
        reading_ready: RwSignal::new(false),
        reading_generation: RwSignal::new(0),
        workspace_menu: RwSignal::new(None),
        workspace_dialog: RwSignal::new(None),
        rename_dialog: RwSignal::new(None),
        connection_error: RwSignal::new(None),
        notice: RwSignal::new(None),
        models: RwSignal::new(Vec::new()),
        selected_model: RwSignal::new(None),
        model_catalog_generation: RwSignal::new(0),
        conversation_view: RwSignal::new("chat".to_owned()),
        inspect_focus: RwSignal::new(None),
        session_panel_open: RwSignal::new(true),
        session_panel_overlay: RwSignal::new(false),
        session_stats_baseline: RwSignal::new(None),
        session_token_baseline: RwSignal::new(None),
        context_pressure_projections: RwSignal::new(Vec::new()),
        session_control_generation: RwSignal::new(0),
        session_model_baseline: RwSignal::new(None),
        optimistic_model_selection: RwSignal::new(None),
        session_working_directory: RwSignal::new(None),
        permissions: RwSignal::new(fallback_permission_rows("en")),
        current_permission: RwSignal::new("workspace-write".to_owned()),
        presets: RwSignal::new(Vec::new()),
        selected_preset: RwSignal::new("standard".to_owned()),
        sending: RwSignal::new(false),
        clock_ms: RwSignal::new(js_sys::Date::now() as i64),
        performance_usage: RwSignal::new("detailed".to_owned()),
        transcript_mode: RwSignal::new(TranscriptViewMode::Detailed),
        chat_settings: RwSignal::new(ChatSettings::default()),
        busy_enter: RwSignal::new(InputSubmitMode::Queue),
        theme_settings: RwSignal::new(ThemeSettings::default()),
        settings_open: RwSignal::new(false),
        shortcuts_open: RwSignal::new(false),
        directory_browse: RwSignal::new(None),
        directory_browse_error: RwSignal::new(None),
        directory_opening: RwSignal::new(false),
        plugins_open: RwSignal::new(false),
        settings_snapshot: RwSignal::new(BrowserSettingsSnapshot::default()),
        shortcut_document: RwSignal::new(ShortcutDocument::default()),
        settings_connection: RwSignal::new(BrowserSettingsConnection::Connecting),
        settings_connection_generation: RwSignal::new(0),
        settings_controller: StoredValue::new_local(BrowserWebSettingsController::new(
            crate::webclient::settings::FetchSettingsTransport::new(),
        )),
        follow_generation: RwSignal::new(0),
        locale,
        welcome_acknowledged: RwSignal::new(None),
        welcome_revision: RwSignal::new(None),
        welcome_available: RwSignal::new(true),
        welcome_saving: RwSignal::new(false),
        welcome_error: RwSignal::new(false),
        rightbar_expanded: RwSignal::new(false),
        rightbar_fullscreen: RwSignal::new(false),
        rightbar_split: RwSignal::new(false),
        rightbar_split_ratio: RwSignal::new(0.5),
        rightbar_tabs: RwSignal::new(Vec::new()),
        rightbar_tab_menu: RwSignal::new(None),
        rightbar_file_menu: RwSignal::new(None),
        terminal_title_editing: RwSignal::new(None),
        guide_unpinned: RwSignal::new(Vec::new()),
        terminal_attachments: RwSignal::new(Vec::new()),
        plan_previews_opened: RwSignal::new(Vec::new()),
        process_rows_open: RwSignal::new(Vec::new()),
        collapsed_turns: RwSignal::new(Vec::new()),
        expanded_turns: RwSignal::new(Vec::new()),
        rightbar_active: RwSignal::new(None),
        rightbar_active_secondary: RwSignal::new(None),
        rightbar_focused_pane: RwSignal::new(0),
        rightbar_more_open: RwSignal::new(false),
        terminal_shell: RwSignal::new(load_terminal_shell_preference()),
        preset_dialog_open: RwSignal::new(false),
        preset_guide: RwSignal::new(None),
        automation_main_open: RwSignal::new(false),
        automation_tab: RwSignal::new("active".to_owned()),
        automation_search: RwSignal::new(String::new()),
        automation_records: RwSignal::new(Vec::new()),
        automation_loading: RwSignal::new(false),
        automation_error: RwSignal::new(false),
        automation_create_menu_open: RwSignal::new(false),
        automation_manual_open: RwSignal::new(false),
        automation_selected_id: RwSignal::new(None),
        automation_manual_title: RwSignal::new(String::new()),
        automation_manual_prompt: RwSignal::new(String::new()),
        automation_manual_frequency: RwSignal::new("once".to_owned()),
        automation_action_pending: RwSignal::new(None),
        plugins_main_open: RwSignal::new(false),
        plugins_tab: RwSignal::new("installed".to_owned()),
        plugins_selected: RwSignal::new(None),
        plugins_more_open: RwSignal::new(false),
        plugins_add_menu_open: RwSignal::new(false),
        plugins_bundles: RwSignal::new(None),
        plugins_entries: RwSignal::new(Vec::new()),
        plugins_agent_presets: RwSignal::new(Vec::new()),
        plugins_management_available: RwSignal::new(None),
        plugins_loading: RwSignal::new(false),
        plugins_error: RwSignal::new(false),
        plugins_action_pending: RwSignal::new(None),
        plugins_notice: RwSignal::new(None),
        market_indexes: RwSignal::new(None),
        market_entries: RwSignal::new(Vec::new()),
        market_loading: RwSignal::new(false),
        market_error: RwSignal::new(false),
        market_query: RwSignal::new(String::new()),
        market_selected: RwSignal::new(None),
        market_total: RwSignal::new(0),
        market_next_offset: RwSignal::new(None),
        market_installing: RwSignal::new(None),
        plugins_install_open: RwSignal::new(false),
        plugins_install_spec: RwSignal::new(String::new()),
        layout,
    };
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(1000).await;
            state.clock_ms.set(js_sys::Date::now() as i64);
        }
    });
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(1000).await;
            if state.sending.get_untracked()
                || state.browser_transcript.get_untracked().open_turn.is_some()
                || current_session_running(state)
            {
                refresh_sessions(state).await;
            }
        }
    });
    install_menu_lifecycle(state);
    spawn_remote_event_listener(state);
    spawn_session_control_follow(state);
    spawn_reading_follow(state);
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(window) = web_sys::window() {
            if let Ok(search) = window.location().search() {
                if let Some(token) = search
                    .strip_prefix("?token=")
                    .and_then(|query| query.split('&').next())
                {
                    let _ = Request::get(&format!("/connect?token={token}"))
                        .redirect(web_sys::RequestRedirect::Manual)
                        .send()
                        .await;
                }
            }
        }
        match unary_call("workspace/initializeDefault", json!({})).await {
            Ok(value) => {
                if let Some(row) = parse_workspace(&value) {
                    state.selected_workspace.set(Some(row.id.clone()));
                    state.workspaces.update(|rows| {
                        if !rows.iter().any(|existing| existing.id == row.id)
                            && rows.len() < MAX_WORKSPACES
                        {
                            rows.push(row.clone());
                        }
                    });
                    open_session_draft(state, Some(row.id));
                }
                state.connection_error.set(None);
            }
            Err(error) => state.connection_error.set(Some(error)),
        }
        refresh_workspace_state(state).await;
        if load_host_settings(state).await.is_ok() {
            if let Some(describe) = state
                .settings_snapshot
                .get_untracked()
                .settings
                .and_then(|describe| serde_json::to_value(describe).ok())
            {
                let (available, acknowledged, revision) = welcome_projection(&describe);
                state.welcome_available.set(available);
                state.welcome_acknowledged.set(Some(acknowledged));
                state.welcome_revision.set(revision);
            }
        }
        refresh_model_catalog(state).await;
        if let Ok(value) = unary_call("permissionPresets/catalog", json!({})).await {
            let rows = parse_permissions(&value, &state.locale.get_untracked());
            if let Some(default) = value.get("defaultPreset").and_then(Value::as_str) {
                state.current_permission.set(default.to_owned());
            }
            state.permissions.set(rows);
        }
        if state.permissions.get_untracked().is_empty() {
            state
                .permissions
                .set(fallback_permission_rows(&state.locale.get_untracked()));
        }
        if let Ok(value) = unary_call("agentPresets/list", json!({})).await {
            let rows = parse_presets(&value);
            if let Some(default) = rows.iter().find(|preset| preset.is_default) {
                state.selected_preset.set(default.id.clone());
            }
            state.presets.set(rows);
        }
    });

    let chrome_copy = Signal::derive(move || chrome_copy_for(&state.locale.get()));
    let sidebar_collapsed =
        Signal::derive(move || layout.with(|layout| layout.frame().sidebar_collapsed));
    let sidebar_toggle = Callback::new(move |_| layout.update(|layout| layout.toggle_sidebar()));
    Effect::new(move |_| {
        state.rightbar_expanded.get();
        state.rightbar_fullscreen.get();
        let viewport = layout.with(|layout| layout.viewport());
        let available = layout.with(|layout| layout.frame().available_rightbar);
        if state.rightbar_expanded.get_untracked() && viewport >= 768.0 && available <= 0.0 {
            state.rightbar_expanded.set(false);
        }
        report_rightbar_layout(state, state.layout);
    });

    let conversation_body_ref = NodeRef::<leptos::html::Div>::new();
    let conversation_scroll_ref = NodeRef::<leptos::html::Div>::new();
    let composer_seat_ref = NodeRef::<leptos::html::Div>::new();
    let resize_slot: BrowserResizeSlot = StoredValue::new_local(Vec::new());
    let has_docked_composer = Memo::new(move |_| conversation_phase(state) != "hero");

    // Mirror the oracle's exact live measurements. These are CSSOM numeric custom
    // properties, never inline style text, preserving the strict CSP contract.
    let publish_measurements = {
        let conversation_body_ref = conversation_body_ref;
        let conversation_scroll_ref = conversation_scroll_ref;
        let composer_seat_ref = composer_seat_ref;
        Rc::new(move || {
            let Some(body) = conversation_body_ref.get() else {
                return;
            };
            let body_element: &web_sys::HtmlElement = body.unchecked_ref();
            let style = body_element.style();
            let width = body_element.get_bounding_client_rect().width();
            if width > 0.0 {
                let value = format!("{width}px");
                let _ = style.set_property("--dsh-conversation-column-width", &value);
                let _ = style.set_property("--dsh-conversation-viewport-width", &value);
            }
            if let Some(scroller) = conversation_scroll_ref.get() {
                let scroller_element: &web_sys::HtmlElement = scroller.unchecked_ref();
                let scroller_style = scroller_element.style();
                let height = scroller_element.client_height();
                if height > 0 {
                    let _ = scroller_style
                        .set_property("--dsh-conversation-viewport-height", &format!("{height}px"));
                }
            }
            if let Some(seat) = composer_seat_ref.get()
                && let Some(scroller) = conversation_scroll_ref.get()
            {
                let height = seat.unchecked_ref::<web_sys::HtmlElement>().offset_height();
                if height > 0 {
                    let _ = scroller
                        .unchecked_ref::<web_sys::HtmlElement>()
                        .style()
                        .set_property("--dsh-composer-height", &format!("{height}px"));
                }
            }
            if let Some(body) = conversation_body_ref.get() {
                let style = body.unchecked_ref::<web_sys::HtmlElement>().style();
                if conversation_phase(state) != "hero" && session_panel_visible(state) {
                    let _ = style.set_property("--dsh-chat-end-reserve", "348px");
                    let _ = style.set_property(
                        "--dsh-chat-end-reserve-transition",
                        "160ms cubic-bezier(0.4, 0, 0.2, 1)",
                    );
                } else {
                    let _ = style.remove_property("--dsh-chat-end-reserve");
                    let _ = style.remove_property("--dsh-chat-end-reserve-transition");
                }
            }
        })
    };
    on_browser_element_mount(conversation_body_ref, {
        let resize_slot = resize_slot;
        let publish_measurements = Rc::clone(&publish_measurements);
        move |element| {
            publish_measurements();
            let scheduled = Rc::new(Cell::new(false));
            let callback = Closure::wrap(Box::new({
                let publish_measurements = Rc::clone(&publish_measurements);
                let scheduled = Rc::clone(&scheduled);
                move || {
                    if scheduled.replace(true) {
                        return;
                    }
                    let publish_measurements = Rc::clone(&publish_measurements);
                    let scheduled = Rc::clone(&scheduled);
                    let frame = Closure::once_into_js(move || {
                        scheduled.set(false);
                        publish_measurements();
                    });
                    if let Some(window) = web_sys::window() {
                        let _ = window.request_animation_frame(frame.as_ref().unchecked_ref());
                    }
                }
            }) as Box<dyn FnMut()>);
            if let Ok(observer) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
                observer.observe(&element);
                resize_slot.update_value(|rows| {
                    rows.push(BrowserResizeObservation { observer, callback });
                });
            }
        }
    });
    on_browser_element_mount(composer_seat_ref, {
        let resize_slot = resize_slot;
        let publish_measurements = Rc::clone(&publish_measurements);
        move |element| {
            if !has_docked_composer.get() {
                return;
            }
            let callback = Closure::wrap(Box::new({
                let publish_measurements = Rc::clone(&publish_measurements);
                move || publish_measurements()
            }) as Box<dyn FnMut()>);
            if let Ok(observer) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
                observer.observe(&element);
                resize_slot.update_value(|rows| {
                    rows.push(BrowserResizeObservation { observer, callback });
                });
            }
        }
    });
    Effect::new(move |_| {
        let _visible = session_panel_visible(state);
        let publish_measurements = Rc::clone(&publish_measurements);
        let frame = Closure::once_into_js(move || publish_measurements());
        if let Some(window) = web_sys::window() {
            let _ = window.request_animation_frame(frame.as_ref().unchecked_ref());
        }
    });

    view! {
      <div class="dsh-wasm-root">
        <OracleAppFrame
          layout=layout
          copy=chrome_copy
          sidebar=std::sync::Arc::new(move || view! { <Sidebar collapsed=sidebar_collapsed on_toggle=sidebar_toggle state=state/> }.into_any())
          main=std::sync::Arc::new(move || view! {
            {move || if state.automation_main_open.get() {
              view! { <AutomationTasksPage state=state/> }.into_any()
            } else if state.plugins_main_open.get() {
              view! { <PluginManagerPage state=state/> }.into_any()
            } else {
              view! {
            <div class="cr-root" data-phase=move || conversation_phase(state)>
              <ConversationHeader state=state/>
              <div node_ref=conversation_body_ref class="cr-body" data-conversation-content=""><div node_ref=conversation_scroll_ref class="cr-scrollBody" data-conversation-scroll="">{move || if conversation_phase(state) != "hero" {
                view! {
                  {move || if state.conversation_view.get() == "trajectory" {
                    view! { <div class="cr-viewArea" data-conversation-composer-overlay=""><TrajectoryView state=state/></div> }.into_any()
                  } else {
                    view! {
                      <div class="cr-viewArea">
                        <SessionEnvironmentPanel state=state/>
                        {if state.browser_transcript.get().rows.is_empty() && state.transcript_rows.get().is_empty() {
                          view! { <div class="cr-chatEmpty" data-conversation-empty></div> }.into_any()
                        } else {
                          view! {
                            <div class="tm-column" role="log" aria-live="polite" data-transcript-view=move || state.transcript_mode.get().as_str() data-step-grouping=move || {
                                  let chat = state.chat_settings.get();
                                  let policy = presentation_policy_for(
                                    chat.transcript_mode(TranscriptViewMode::Detailed),
                                    chat.collapse_timing.unwrap_or_default(),
                                    chat.folded_replies.unwrap_or_default(),
                                  );
                                  match policy.step_grouping {
                                    StepGrouping::Collapsed => "collapsed",
                                    StepGrouping::History => "history",
                                    StepGrouping::None => "none",
                                  }
                                } data-live-process-detail=move || {
                                  let chat = state.chat_settings.get();
                                  presentation_policy_for(
                                    chat.transcript_mode(TranscriptViewMode::Detailed),
                                    chat.collapse_timing.unwrap_or_default(),
                                    chat.folded_replies.unwrap_or_default(),
                                  ).live_process_detail.to_string()
                                }>
                              {move || {
                                let locale = locale_value(&state.locale.get());
                                let durable_rows = state.browser_transcript.get().rows;
                                let live_rows = live_browser_rows(&state.transcript_rows.get());
                                let detailed_usage = state.performance_usage.get() == "detailed";
                                let mut turn_plans: std::collections::HashMap<u64, Vec<(String, String, String)>> = std::collections::HashMap::new();
                                for row in durable_rows.iter().chain(live_rows.iter()) {
                                    if let BrowserChatRow::Tool(tool) = row {
                                        if let Some(plan) = submitted_plan_of(tool, &locale.code()) {
                                            turn_plans.entry(tool.turn).or_default().push(plan);
                                        }
                                    }
                                }
                                // Oracle: completed turns render collapsed by default; the
                                // signal only ever receives user-driven additions/removals.
                                // Seed collapse state outside the reactive derivation: read
                                // untracked, and write only when a genuinely new ended turn
                                // appears, so no notification fires on steady-state renders.
                                let expanded = state.expanded_turns.get_untracked();
                                let existing = state.collapsed_turns.get_untracked();
                                let mut missing: Vec<u64> = Vec::new();
                                for row in durable_rows.iter().chain(live_rows.iter()) {
                                    if let BrowserChatRow::Turn(turn) = row {
                                        if !matches!(turn.end_kind, BrowserTurnEndKind::Error | BrowserTurnEndKind::Aborted | BrowserTurnEndKind::Interrupted)
                                            && !existing.contains(&turn.turn)
                                            && !expanded.contains(&turn.turn)
                                            && !missing.contains(&turn.turn)
                                        {
                                            missing.push(turn.turn);
                                        }
                                    }
                                }
                                if !missing.is_empty() {
                                    state.collapsed_turns.update(|collapsed| {
                                        for key in missing.iter().copied() {
                                            if !collapsed.contains(&key) && collapsed.len() < 256 {
                                                collapsed.push(key);
                                            }
                                        }
                                    });
                                }
                                let ordered_rows = oracle_ordered_transcript_rows(durable_rows.into_iter().chain(live_rows).collect());
                                let turn_rows = ordered_rows.iter().filter_map(|row| match row {
                                    BrowserChatRow::Turn(turn) if turn.end_kind != BrowserTurnEndKind::Error => Some((turn.turn, turn.clone())),
                                    _ => None,
                                }).collect::<std::collections::HashMap<_, _>>();
                                let mut tail_after = std::collections::HashMap::new();
                                for turn in turn_rows.keys().copied() {
                                    if let Some(key) = ordered_rows.iter().filter(|row| !matches!(row, BrowserChatRow::Turn(_)) && browser_row_turn(row) == Some(turn)).last().map(|row| row.key().to_owned()) {
                                        tail_after.insert(key, turn);
                                    }
                                }
                                segment_process_groups(ordered_rows, &locale.code()).into_iter().map(|item| {
                                  match item {
                                    ProcessRenderItem::Single(row) => {
                                      let plans = match &row {
                                        BrowserChatRow::Turn(turn) => turn_plans.get(&turn.turn).cloned().unwrap_or_default(),
                                        _ => Vec::new(),
                                      };
                                      let tail = tail_after.get(row.key()).and_then(|turn| turn_rows.get(turn)).map(|turn| (turn.clone(), turn_plans.get(&turn.turn).cloned().unwrap_or_default()));
                                      view! { <><BrowserChatRowView state=state row=row locale=locale detailed_usage=detailed_usage turn_plans=plans/>{tail.map(|(turn, plans)| view! { <BrowserTurnTail state=state turn=turn locale=locale detailed_usage=detailed_usage turn_plans=plans/> })}</> }.into_any()
                                    }
                                    ProcessRenderItem::Group { key, turn, title, activity, members } => {
                                      let tail = members.iter().find_map(|row| tail_after.get(row.key()).and_then(|tail_turn| turn_rows.get(tail_turn))).map(|turn| (turn.clone(), turn_plans.get(&turn.turn).cloned().unwrap_or_default()));
                                      view! { <>{process_group_view(state, key, turn, title, activity, members, locale, detailed_usage)}{tail.map(|(turn, plans)| view! { <BrowserTurnTail state=state turn=turn locale=locale detailed_usage=detailed_usage turn_plans=plans/> })}</> }.into_any()
                                    }
                                  }
                                }).collect_view()
                              }}
                              {move || {
                                let running = current_session_running(state);
                                let projection = state.browser_transcript.get();
                                let holding = !running && projection.open_turn.is_some();
                                let live_rows = live_browser_rows(&state.transcript_rows.get());
                                let divider = live_rows
                                  .last()
                                  .or(projection.rows.last())
                                  .is_some_and(|row| !matches!(row, BrowserChatRow::User(_)));
                                (running || holding).then(|| view! {
                                  <RunningTurnStatus start_time_ms=projection.open_turn_start_time_ms holding=holding divider=divider locale=locale_value(&state.locale.get()) clock_ms=state.clock_ms/>
                                })
                              }}
                            </div>
                          }.into_any()
                        }}
                      </div>
                    }.into_any()
                  }}
                  <div node_ref=composer_seat_ref class="cr-composerSeat"><PendingInteractionSeat state=state/></div>
                }.into_any()
              } else {
                view! { <div class="cr-composerSeat"><Hero state=state/></div> }.into_any()
              }}</div></div>
            </div>
            }.into_any()
            }}
          }.into_any())
          rightbar=std::sync::Arc::new(move || view! { <RightSidebar state=state/> }.into_any())
          overlay=std::sync::Arc::new(move || view! {
            <WelcomeNotice state=state/><SessionContextMenu state=state/><WorkspaceContextMenu state=state/><WorkspaceHoverCard state=state/><SessionRenameDialog state=state/><WorkspaceActionDialog state=state/><SettingsModal state=state/>
            <DirectoryBrowserDialog state=state browse=state.directory_browse browse_error=state.directory_browse_error/>
            <Show when=move || state.shortcuts_open.get()>
                <Portal><BrowserShortcutEditor state close=Callback::new(move |_| close_shortcut_editor(state))/></Portal>
            </Show>
          }.into_any())
          leading=std::sync::Arc::new(move || view! {
            <button type="button" class="sb-iconButton" aria-label=move || copy_value(&state.locale.get(), "sidebar:toggle.open") on:click=move |_| layout.update(|layout| layout.toggle_sidebar())>{panel_icon(16)}</button>
          }.into_any())
        />
        {move || state.connection_error.get().map(|error| view! { <div class="dsh-connection-banner" role="status">{format!("Host connection is unavailable: {error}")}</div> })}
        {move || state.notice.get().map(|notice| view! { <div class="dsh-connection-banner dsh-connection-bannerNotice" role="status">{notice}</div> })}
      </div>
    }
}

#[wasm_bindgen(start)]
pub fn start_browser_app() {
    console_error_panic_hook::set_once();
    let root = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("root"))
        .expect("web app: missing #root");
    leptos::mount::mount_to(root.unchecked_into(), BrowserApp).forget();
}
