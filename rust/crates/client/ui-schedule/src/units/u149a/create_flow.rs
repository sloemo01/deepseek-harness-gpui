//! Creation gestures shared by the task manager's split button, empty state,
//! recommendation cards, and manual form.
//!
//! The oracle owns these transitions in `TaskManagerPage.tsx` and the composer
//! handoff in `index.ts`. Keeping them here gives browser and native adapters
//! one behavior source while leaving focus return, popover placement, Session
//! creation, and remote submission to integration.

use std::rc::Rc;

use dsh_ui_prelude::{
    ActiveTheme, FocusRing,
    gpui::{App, ClickEvent, Div, ElementId, Hsla, Stateful, Window, canvas, prelude::*, relative},
    icon,
    metrics::radius,
    px,
};

use crate::units::u148a::editor_timing::timing_from_draft;
use crate::units::u148a::model::ScheduleId;
use crate::units::u148a::text::Translate;
use crate::units::u160b::vector::{VectorShape, paint_vector_shapes};

use super::task_editor::{
    EditorInputs, ProjectChoices, TaskEditorDispatch, TaskEditorDraft, draft_target,
    render_task_editor_fields_with, task_draft_issue,
};
use super::wire::ScheduleCreateRequest;

/// Entries of the split chevron's creation-method menu, in oracle order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateMethod {
    /// Start a Session and let the model create the task there.
    Session,
    /// Open the manual task form in the detail pane.
    Manual,
}

/// Static presentation contract of one creation-method row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateMethodItem {
    pub method: CreateMethod,
    pub label_key: &'static str,
    pub icon: &'static str,
}

/// Exact menu order and iconography: Session reference first, edit second.
pub const CREATE_METHOD_ITEMS: [CreateMethodItem; 2] = [
    CreateMethodItem {
        method: CreateMethod::Session,
        label_key: "host.chatCreate",
        icon: "reference-session",
    },
    CreateMethodItem {
        method: CreateMethod::Manual,
        label_key: "host.manualCreate",
        icon: "edit-outline",
    },
];

/// Append one prefilled request to a reused blank-composer draft exactly as the
/// oracle's `whenDraftExists: 'append'` handoff does: only a completely empty
/// draft is replaced; any existing text is kept verbatim and the prompt starts
/// on the next paragraph.
pub fn append_prompt(existing: &str, prompt: &str) -> String {
    if existing.is_empty() {
        prompt.to_owned()
    } else {
        format!("{existing}\n{prompt}")
    }
}

/// Transient state owned by the page for the creation affordances.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateFlowState {
    pub menu_open: bool,
    pub manual_open: bool,
}

/// User gestures that change creation state. `New` is the primary half of the
/// split button; `CreateInSession` is its identical menu item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateFlowGesture {
    New,
    ToggleMenu,
    CloseMenu,
    CreateInSession,
    CreateManually,
    UseRecommendation(String),
    DiscardManual,
    Created(ScheduleId),
    CloseDetails,
}

/// Integration-visible effects. The reducer never opens a Session itself and
/// never aliases recommendation text to the generic creation prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateFlowEffect {
    StartSessionWithPrompt { prompt: String },
    OpenManual,
    ClearManualDraft,
    ClearSearch,
    ShowAllStatuses,
    SelectTask(ScheduleId),
}

impl CreateFlowState {
    /// Reduce one gesture using the oracle's state writes. Focus capture and
    /// the rule tab selection that accompany manual opening are adapter-local
    /// parts of `OpenManual`.
    pub fn reduce(
        &mut self,
        gesture: CreateFlowGesture,
        create_prompt: &str,
    ) -> Vec<CreateFlowEffect> {
        match gesture {
            CreateFlowGesture::New => vec![CreateFlowEffect::StartSessionWithPrompt {
                prompt: create_prompt.to_owned(),
            }],
            CreateFlowGesture::ToggleMenu => {
                self.menu_open = !self.menu_open;
                Vec::new()
            }
            CreateFlowGesture::CloseMenu => {
                self.menu_open = false;
                Vec::new()
            }
            CreateFlowGesture::CreateInSession => {
                self.menu_open = false;
                vec![CreateFlowEffect::StartSessionWithPrompt {
                    prompt: create_prompt.to_owned(),
                }]
            }
            CreateFlowGesture::CreateManually => {
                self.menu_open = false;
                self.manual_open = true;
                vec![CreateFlowEffect::OpenManual]
            }
            CreateFlowGesture::UseRecommendation(prompt) => {
                vec![CreateFlowEffect::StartSessionWithPrompt { prompt }]
            }
            CreateFlowGesture::DiscardManual => {
                self.manual_open = false;
                vec![CreateFlowEffect::ClearManualDraft]
            }
            CreateFlowGesture::Created(id) => {
                self.manual_open = false;
                vec![
                    CreateFlowEffect::ClearSearch,
                    CreateFlowEffect::ShowAllStatuses,
                    CreateFlowEffect::SelectTask(id),
                ]
            }
            CreateFlowGesture::CloseDetails => {
                self.manual_open = false;
                Vec::new()
            }
        }
    }
}

/// Apply the manual form's live default-project rule: until a Workspace is
/// chosen, a new form follows the Workspace list as it arrives.
pub fn effective_manual_draft(
    draft: &TaskEditorDraft,
    projects: &ProjectChoices,
) -> TaskEditorDraft {
    if draft.workspace_id.is_empty() && draft.cwd.is_empty() {
        TaskEditorDraft {
            workspace_id: projects.default_workspace_id.clone(),
            ..draft.clone()
        }
    } else {
        draft.clone()
    }
}

/// Dirty predicate of a new form. The oracle compares JSON values after the
/// same default-project substitution on both sides.
pub fn manual_create_dirty(
    draft: &TaskEditorDraft,
    initial: &TaskEditorDraft,
    projects: &ProjectChoices,
) -> bool {
    effective_manual_draft(draft, projects) != effective_manual_draft(initial, projects)
}

/// Convert a valid manual draft into the Host creation request. Title and
/// instruction are trimmed here exactly once; timing uses the creation-time
/// interval anchoring (`intervalFromNow: true`). The request uses the same
/// live default project as the displayed form.
pub fn create_request_from_draft(
    draft: &TaskEditorDraft,
    projects: &ProjectChoices,
) -> ScheduleCreateRequest {
    let draft = effective_manual_draft(draft, projects);
    ScheduleCreateRequest {
        title: draft.title.trim().to_owned(),
        prompt: draft.prompt.trim().to_owned(),
        timing: timing_from_draft(&draft.timing, true),
        target: Some(draft_target(&draft, None)),
    }
}

/// Whether the primary creation action may submit. Incomplete forms only
/// disable the button, while every other correction is shown beside the form.
pub fn create_submission_ready(draft: &TaskEditorDraft, busy: bool, dirty: bool) -> bool {
    !busy && dirty && task_draft_issue(draft, None).is_none()
}

/// Inline session-reference artwork used by the oracle instead of a product
/// icon asset (`ReferenceIconRegular kind="session"`).
fn reference_session_icon(color: Hsla) -> impl IntoElement {
    let shapes = vec![
        VectorShape {
            data: "M5 6.75H11",
            fill: None,
            stroke: Some((1.0, color)),
        },
        VectorShape {
            data: "M5 9H8",
            fill: None,
            stroke: Some((1.0, color)),
        },
        VectorShape {
            data: "M2.37067 11.2497C1.5872 9.89252 1.32042 8.29798 1.61945 6.7597C1.91847 5.22141 2.76317 3.84293 3.99801 2.87809C5.23285 1.91325 6.7747 1.427 8.33964 1.50888C9.90458 1.59076 11.3873 2.23526 12.5147 3.32369C13.6422 4.41232 14.3384 5.8717 14.4751 7.43304C14.6118 8.99438 14.1797 10.5525 13.2585 11.8205C12.3372 13.0885 10.9889 13.9809 9.4617 14.3334C8.18666 14.6277 6.8587 14.529 5.64964 14.0601C5.17095 13.8745 4.76937 13.4929 4.26509 13.3963C3.67389 13.2832 2.95232 13.5595 2.0377 14.3334",
            fill: None,
            stroke: Some((1.0, color)),
        },
    ];
    canvas(
        move |_, _, _| shapes.clone(),
        move |bounds, shapes, window, _| {
            paint_vector_shapes(bounds, (16.0, 16.0), &shapes, window);
        },
    )
    .size(px(14.))
    .flex_none()
}

/// Click target behind the creation chevron menu.
pub type CreateMethodDispatch = Rc<dyn Fn(CreateFlowGesture, &mut Window, &mut App)>;

/// Render the oracle menu's two rows. Integration supplies anchoring, portal
/// layering, outside dismissal, and typeahead focus; the row order, icons,
/// copy, padding, gap, radius, hover, and click gestures are owned here.
pub fn render_create_method_menu(
    dispatch: &CreateMethodDispatch,
    t: &dyn Translate,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let mut menu = dsh_ui_prelude::div()
        .id("schedule-create-method-menu")
        .flex()
        .flex_col()
        .min_w(px(144.))
        .max_w(px(360.))
        .p(px(4.))
        .rounded(px(radius::LG))
        .backdrop_filter(px(40.), 1.5)
        .bg(p.menu_surface_fill)
        .text_color(p.alias_label_primary)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l1));
    for item in CREATE_METHOD_ITEMS {
        let gesture = match item.method {
            CreateMethod::Session => CreateFlowGesture::CreateInSession,
            CreateMethod::Manual => CreateFlowGesture::CreateManually,
        };
        let click = dispatch.clone();
        menu = menu.child(
            dsh_ui_prelude::div()
                .id(ElementId::Name(
                    format!("schedule-create-method-{}", item.label_key).into(),
                ))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(12.))
                .py(px(6.))
                .h(px(34.))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .tab_index(0)
                .focus_ring(cx)
                .text_size(px(13.))
                .line_height(px(20.))
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(match item.method {
                    CreateMethod::Session => {
                        reference_session_icon(p.alias_label_primary.into()).into_any_element()
                    }
                    CreateMethod::Manual => icon(item.icon)
                        .size(14.)
                        .color(p.alias_label_primary)
                        .into_any_element(),
                })
                .child(t.t0(item.label_key))
                .on_click(move |_: &ClickEvent, window, cx| click(gesture.clone(), window, cx)),
        );
    }
    menu
}

/// Footer and close gestures of the manual creation detail pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualCreatePanelGesture {
    Close,
    Discard,
    Create,
}

pub type ManualCreatePanelDispatch = Rc<dyn Fn(ManualCreatePanelGesture, &mut Window, &mut App)>;

fn manual_button(
    id: &'static str,
    label: String,
    primary: bool,
    enabled: bool,
    gesture: ManualCreatePanelGesture,
    dispatch: &ManualCreatePanelDispatch,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let click = dispatch.clone();
    let mut button = dsh_ui_prelude::div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(32.))
        .px(px(14.))
        .rounded(px(radius::MD))
        .text_size(px(13.))
        .line_height(px(22.))
        .gap(px(4.))
        .child(label);
    if primary {
        button = button
            .bg(p.alias_button_primary_fill)
            .text_color(p.alias_label_primary_foreground);
    } else {
        button = button.text_color(p.alias_label_primary);
    }
    if enabled {
        button = button
            .cursor_pointer()
            .tab_index(0)
            .focus_ring(cx)
            .hover(move |style| {
                if primary {
                    style.bg(p.alias_button_primary_hover)
                } else {
                    style.bg(p.alias_interactive_bg_hover)
                }
            })
            .on_click(move |_: &ClickEvent, window, cx| click(gesture, window, cx));
    } else if primary {
        button =
            button.bg(dsh_ui_prelude::gpui::Hsla::from(p.alias_button_primary_fill).opacity(0.4));
    } else {
        button = button.opacity(0.4);
    }
    button
}

/// Render manual creation as the oracle's right detail pane: 47% column,
/// 44px title strip, scrolling form with a 24px gutter, and the Discard /
/// Create footer below the scrollport. Input entities and picker popovers are
/// integration-owned replacements for the static shells emitted by
/// [`render_task_editor_fields`].
pub fn render_manual_create_panel(
    id_prefix: &str,
    draft: &TaskEditorDraft,
    projects: &ProjectChoices,
    busy: bool,
    dirty: bool,
    failure_key: Option<&str>,
    editor_dispatch: &TaskEditorDispatch,
    inputs: EditorInputs,
    dispatch: &ManualCreatePanelDispatch,
    t: &dyn Translate,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    let effective_draft = effective_manual_draft(draft, projects);
    let draft = &effective_draft;
    let close = dispatch.clone();
    let mut scroll = dsh_ui_prelude::div()
        .id(ElementId::Name(format!("{id_prefix}-scroll").into()))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .px(px(24.))
        .pt(px(24.))
        .pb(px(28.));
    if let Some(key) = failure_key {
        scroll = scroll.child(
            dsh_ui_prelude::div()
                .pt(px(12.))
                .text_size(px(12.))
                .line_height(px(19.2))
                .text_color(p.alias_state_error_primary)
                .child(t.t0(key)),
        );
    }
    scroll = scroll.child(render_task_editor_fields_with(
        id_prefix,
        draft,
        projects,
        busy,
        false,
        None,
        editor_dispatch,
        inputs,
        t,
        cx,
    ));
    if failure_key.is_none()
        && let Some(issue) = task_draft_issue(draft, None).and_then(|issue| issue.key())
    {
        scroll = scroll.child(
            dsh_ui_prelude::div()
                .pt(px(12.))
                .text_size(px(12.))
                .line_height(px(19.2))
                .text_color(p.alias_state_error_primary)
                .child(t.t0(issue)),
        );
    }

    let valid = create_submission_ready(draft, busy, dirty) && failure_key != Some("host.conflict");
    dsh_ui_prelude::div()
        .flex()
        .flex_col()
        .flex_none()
        .flex_basis(relative(0.47))
        .min_w(px(0.))
        .min_h(px(0.))
        .border_l(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l4)
        .bg(p.alias_bg_base)
        .text_color(p.alias_label_primary)
        .child(
            dsh_ui_prelude::div()
                .flex()
                .flex_none()
                .items_start()
                .justify_between()
                .gap(px(20.))
                .pt(px(28.))
                .px(px(24.))
                .child(
                    dsh_ui_prelude::div()
                        .flex_1()
                        .min_w(px(0.))
                        .py(px(2.))
                        .text_size(px(20.))
                        .line_height(px(28.))
                        .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
                        .child(t.t0("host.createTitle")),
                )
                .child(
                    dsh_ui_prelude::div()
                        .id("schedule-manual-create-close")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.))
                        .mt(px(2.))
                        .rounded(px(radius::SM))
                        .cursor_pointer()
                        .tab_index(0)
                        .focus_ring(cx)
                        .text_color(p.alias_label_tertiary)
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .child(icon("close-outline").size(16.))
                        .on_click(move |_: &ClickEvent, window, cx| {
                            if !busy {
                                close(ManualCreatePanelGesture::Close, window, cx)
                            }
                        }),
                ),
        )
        .child(scroll)
        .child(
            dsh_ui_prelude::div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .px(px(24.))
                .py(px(20.))
                .border_t(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_base)
                .child(
                    dsh_ui_prelude::div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(p.alias_label_tertiary)
                        .child(if dirty {
                            t.t0("rule.unsaved")
                        } else {
                            String::new()
                        }),
                )
                .child(manual_button(
                    "schedule-manual-create-discard",
                    t.t0("host.cancelCreate"),
                    false,
                    !busy,
                    ManualCreatePanelGesture::Discard,
                    dispatch,
                    cx,
                ))
                .child(manual_button(
                    "schedule-manual-create-submit",
                    t.t0(if busy { "host.creating" } else { "host.create" }),
                    true,
                    valid,
                    ManualCreatePanelGesture::Create,
                    dispatch,
                    cx,
                )),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u148a::editor_timing::default_timing_at;
    use crate::units::u149a::task_editor::{DraftTargetKind, new_task_draft};

    #[test]
    fn menu_items_match_oracle_order_copy_and_icons() {
        assert_eq!(CREATE_METHOD_ITEMS[0].label_key, "host.chatCreate");
        assert_eq!(CREATE_METHOD_ITEMS[0].icon, "reference-session");
        assert_eq!(CREATE_METHOD_ITEMS[1].label_key, "host.manualCreate");
        assert_eq!(CREATE_METHOD_ITEMS[1].icon, "edit-outline");
    }

    #[test]
    fn prompt_append_preserves_existing_draft_before_prefill() {
        assert_eq!(append_prompt("", "task prompt"), "task prompt");
        assert_eq!(append_prompt("  \n", "task prompt"), "  \n\ntask prompt");
        assert_eq!(
            append_prompt("existing draft  \n", "task prompt"),
            "existing draft  \n\ntask prompt"
        );
        assert_eq!(
            append_prompt("existing ", "next\nline"),
            "existing \nnext\nline"
        );
    }

    #[test]
    fn chevron_menu_selections_close_before_their_effect() {
        let mut state = CreateFlowState::default();
        assert!(
            state
                .reduce(CreateFlowGesture::ToggleMenu, "generic")
                .is_empty()
        );
        assert!(state.menu_open);
        let effects = state.reduce(CreateFlowGesture::CreateInSession, "generic");
        assert!(!state.menu_open);
        assert_eq!(
            effects,
            vec![CreateFlowEffect::StartSessionWithPrompt {
                prompt: "generic".into()
            }]
        );

        state.menu_open = true;
        let effects = state.reduce(CreateFlowGesture::CreateManually, "generic");
        assert!(!state.menu_open);
        assert!(state.manual_open);
        assert_eq!(effects, vec![CreateFlowEffect::OpenManual]);
    }

    #[test]
    fn created_task_follows_oracle_list_reset() {
        let mut state = CreateFlowState {
            menu_open: false,
            manual_open: true,
        };
        let effects = state.reduce(CreateFlowGesture::Created("task-1".into()), "generic");
        assert!(!state.manual_open);
        assert_eq!(
            effects,
            vec![
                CreateFlowEffect::ClearSearch,
                CreateFlowEffect::ShowAllStatuses,
                CreateFlowEffect::SelectTask("task-1".into())
            ]
        );
    }

    #[test]
    fn manual_request_trims_and_targets_new_once_by_default() {
        let mut draft = new_task_draft();
        draft.timing = default_timing_at(0, "UTC");
        draft.title = "  Daily brief  ".into();
        draft.prompt = "  Summarize the workspace  ".into();
        let request = create_request_from_draft(&draft, &ProjectChoices::default());
        assert_eq!(request.title, "Daily brief");
        assert_eq!(request.prompt, "Summarize the workspace");
        assert!(matches!(
            request.target,
            Some(super::super::wire::ScheduleTargetRequest::NewOnce { .. })
        ));
    }

    #[test]
    fn new_form_follows_default_project_until_directory_choice() {
        let projects = ProjectChoices {
            items: vec![],
            default_workspace_id: "w-default".into(),
            loaded: true,
        };
        let initial = new_task_draft();
        assert_eq!(effective_manual_draft(&initial, &projects).workspace_id, "w-default");
        assert!(!manual_create_dirty(&initial, &initial, &projects));
        let chosen = TaskEditorDraft {
            workspace_id: "w-chosen".into(),
            ..initial.clone()
        };
        assert!(manual_create_dirty(&chosen, &initial, &projects));
    }

    #[test]
    fn submission_requires_complete_valid_input() {
        let mut draft = new_task_draft();
        assert!(!create_submission_ready(&draft, false, false));
        draft.title = "Daily brief".into();
        draft.prompt = "Summarize".into();
        draft.target = DraftTargetKind::NewOnce;
        assert!(!create_submission_ready(&draft, false, false));
        assert!(create_submission_ready(&draft, false, true));
        assert!(!create_submission_ready(&draft, true, true));
    }
}
