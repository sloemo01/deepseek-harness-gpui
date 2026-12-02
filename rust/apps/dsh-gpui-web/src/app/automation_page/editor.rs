//! Live text inputs and picker popovers for the task editor fields.
//!
//! The shared schedule renderer draws static shells and reports trigger clicks
//! as gestures. This module fills the shells with `ComposerInput` entities
//! and opens the select, date and clock popovers at the clicked trigger.

use std::cell::RefCell;

use dsh_client_ui_schedule::units::u149a::EditorInputs;
use dsh_client_ui_schedule::units::u149a::clock_picker::{
    ClockCursor, ClockKeyOutcome, ClockPickerGesture, clock_option_key, picked_clock,
    render_clock_panel,
};
use dsh_client_ui_schedule::units::u149a::date_picker::{
    DateKeyOutcome, DatePickerGesture, MonthView, date_cell_key, iso_of, render_date_panel,
    shift_month, view_of,
};
use wasm_bindgen::JsCast;

use super::*;

/// Which editor owns a popover or the live inputs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Detail,
    Manual,
}

pub(super) enum Kind {
    /// Rows with the gesture each one applies; the index is the current row.
    Select(Vec<(String, TaskEditorGesture)>, Option<usize>),
    Date(MonthView),
    Clock(ClockCursor),
}

/// The one open popover and the point it hangs from.
pub(super) struct Open {
    scope: Scope,
    at: gpui::Point<gpui::Pixels>,
    field: &'static str,
    kind: Kind,
}

/// The trigger a popover gesture came from.
fn field_of(gesture: &TaskEditorGesture) -> &'static str {
    match gesture {
        TaskEditorGesture::Target(_) => "editor-target",
        TaskEditorGesture::Project(_) => "editor-project",
        TaskEditorGesture::Frequency(_) => "editor-frequency",
        TaskEditorGesture::Interval(_) => "editor-interval",
        TaskEditorGesture::MonthDay(_) => "editor-month-day",
        TaskEditorGesture::Zone(_) => "editor-zone",
        TaskEditorGesture::OpenDate => "editor-date",
        TaskEditorGesture::OpenClock => "editor-clock",
        _ => "editor",
    }
}

/// The three live inputs of one editor session.
pub(super) struct Fields {
    key: String,
    title: Entity<ComposerInput>,
    prompt: Entity<ComposerInput>,
    rrule: Entity<ComposerInput>,
    /// Text last reported by each input, so external draft changes can be told apart.
    emitted: Rc<RefCell<[String; 3]>>,
    _subscriptions: Vec<Subscription>,
}

fn today() -> jiff::civil::Date {
    let now = js_sys::Date::new_0();
    jiff::civil::Date::new(
        now.get_full_year() as i16,
        (now.get_month() + 1) as i8,
        now.get_date() as i8,
    )
    .unwrap_or(jiff::civil::Date::constant(2000, 1, 1))
}

/// IANA zone names the browser knows, the zone `current` first.
fn zone_names(current: &str) -> Vec<String> {
    let mut names = Vec::new();
    let intl = js_sys::Reflect::get(&js_sys::global(), &"Intl".into()).ok();
    if let Some(intl) = intl
        && let Ok(function) = js_sys::Reflect::get(&intl, &"supportedValuesOf".into())
        && let Ok(function) = function.dyn_into::<js_sys::Function>()
        && let Ok(list) = function.call1(&intl, &"timeZone".into())
    {
        names = js_sys::Array::from(&list)
            .iter()
            .filter_map(|value| value.as_string())
            .collect();
    }
    if !names.iter().any(|name| name == "UTC") {
        names.insert(0, "UTC".to_owned());
    }
    if !current.is_empty() && !names.iter().any(|name| name == current) {
        names.insert(0, current.to_owned());
    }
    names
}

impl AutomationPage {
    fn scope(&self) -> Option<Scope> {
        if self.manual.is_some() {
            Some(Scope::Manual)
        } else if self.detail.is_some() {
            Some(Scope::Detail)
        } else {
            None
        }
    }

    fn editor_draft(&self, cx: &App) -> Option<TaskEditorDraft> {
        if let Some((draft, _, _)) = &self.manual {
            return Some(draft.clone());
        }
        let detail = self.detail.as_ref()?;
        detail
            .draft
            .clone()
            .or_else(|| self.task(&detail.id).map(task_draft))
            .map(|draft| {
                let _ = cx;
                draft
            })
    }

    fn fields_key(&self) -> Option<String> {
        if self.manual.is_some() {
            Some("manual".to_owned())
        } else {
            self.detail
                .as_ref()
                .map(|detail| format!("detail:{}", detail.id))
        }
    }

    /// Apply a gesture to the editor that is showing, bypassing popover opening.
    fn apply_gesture(&mut self, gesture: TaskEditorGesture, cx: &mut Context<Self>) {
        match self.scope() {
            Some(Scope::Manual) => self.manual_apply(gesture, cx),
            Some(Scope::Detail) => self.detail_apply(gesture, cx),
            None => {}
        }
    }

    /// Entry for trigger and chip gestures from the shared renderer.
    pub(super) fn editor_gesture(
        &mut self,
        scope: Scope,
        gesture: TaskEditorGesture,
        at: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.editor_draft(cx) else {
            return;
        };
        let t = copy(cx);
        let kind = match &gesture {
            TaskEditorGesture::Target(current) => {
                let mut rows = Vec::new();
                if *current == DraftTargetKind::Session {
                    rows.push((
                        t.t_key("host.currentConversation", None),
                        TaskEditorGesture::Target(DraftTargetKind::Session),
                    ));
                }
                rows.push((
                    t.t_key("host.targetNewOnce", None),
                    TaskEditorGesture::Target(DraftTargetKind::NewOnce),
                ));
                rows.push((
                    t.t_key("host.targetNew", None),
                    TaskEditorGesture::Target(DraftTargetKind::New),
                ));
                let selected = rows.iter().position(|(_, g)| g == &gesture);
                Some(Kind::Select(rows, selected))
            }
            TaskEditorGesture::Project(current) => {
                let rows: Vec<_> = self
                    .projects(cx)
                    .items
                    .iter()
                    .map(|choice| {
                        (
                            choice.label.clone(),
                            TaskEditorGesture::Project(choice.value.clone()),
                        )
                    })
                    .collect();
                let selected = rows
                    .iter()
                    .position(|(_, g)| g == &TaskEditorGesture::Project(current.clone()));
                Some(Kind::Select(rows, selected))
            }
            TaskEditorGesture::Frequency(current) => {
                let rows: Vec<_> = [
                    ("weekly", "rule.weekly"),
                    ("weekdays", "rule.weekdays"),
                    ("daily", "rule.daily"),
                    ("hourly", "rule.everyHours"),
                    ("minutely", "rule.everyMinutes"),
                    ("monthly", "host.frequency.monthly"),
                    ("once", "rule.once"),
                    ("advanced", "host.frequency.advanced"),
                ]
                .into_iter()
                .map(|(value, key)| {
                    (
                        t.t_key(key, None),
                        TaskEditorGesture::Frequency(value.to_owned()),
                    )
                })
                .collect();
                let selected = rows
                    .iter()
                    .position(|(_, g)| g == &TaskEditorGesture::Frequency(current.clone()));
                Some(Kind::Select(rows, selected))
            }
            TaskEditorGesture::Interval(current) => {
                let rows: Vec<_> = (1..=60u32)
                    .map(|n| (n.to_string(), TaskEditorGesture::Interval(n)))
                    .collect();
                Some(Kind::Select(
                    rows,
                    Some((*current as usize).clamp(1, 60) - 1),
                ))
            }
            TaskEditorGesture::MonthDay(current) => {
                let rows: Vec<_> = (1..=31u32)
                    .map(|n| (n.to_string(), TaskEditorGesture::MonthDay(n)))
                    .collect();
                Some(Kind::Select(
                    rows,
                    Some((*current as usize).clamp(1, 31) - 1),
                ))
            }
            TaskEditorGesture::Zone(current) => {
                let rows: Vec<_> = zone_names(current)
                    .into_iter()
                    .map(|name| (name.clone(), TaskEditorGesture::Zone(name)))
                    .collect();
                let selected = rows
                    .iter()
                    .position(|(_, g)| g == &TaskEditorGesture::Zone(current.clone()));
                Some(Kind::Select(rows, selected))
            }
            TaskEditorGesture::OpenDate => Some(Kind::Date(view_of(
                draft.timing.start.get(..10).unwrap_or(""),
                today(),
            ))),
            TaskEditorGesture::OpenClock => {
                Some(Kind::Clock(ClockCursor::for_clock(&clock_of(&draft))))
            }
            _ => None,
        };
        match kind {
            Some(kind) => {
                let field = field_of(&gesture);
                if crate::app::press::closed_at(field, at) {
                    return;
                }
                self.popover = Some(Open {
                    scope,
                    at,
                    field,
                    kind,
                });
                cx.notify();
            }
            None => self.apply_gesture(gesture, cx),
        }
    }

    /// Create or refresh the inputs for the editor that is showing.
    pub(super) fn sync_fields(&mut self, cx: &mut Context<Self>) {
        let (Some(key), Some(draft)) = (self.fields_key(), self.editor_draft(cx)) else {
            self.fields = None;
            return;
        };
        if self.fields.as_ref().is_none_or(|fields| fields.key != key) {
            let t = copy(cx);
            let emitted = Rc::new(RefCell::new([
                draft.title.clone(),
                draft.prompt.clone(),
                draft.timing.rrule.clone(),
            ]));
            let make = |initial: &str, placeholder: String, cx: &mut Context<Self>| {
                cx.new(|cx| ComposerInput::new(Draft::new(initial), placeholder, cx))
            };
            let title = make(&draft.title, t.t_key("detail.namePlaceholder", None), cx);
            let prompt = make(
                &draft.prompt,
                t.t_key("detail.instructionPlaceholder", None),
                cx,
            );
            let rrule = make(&draft.timing.rrule, String::new(), cx);
            title.update(cx, |input, _| input.set_can_submit(|_| false));
            rrule.update(cx, |input, _| input.set_can_submit(|_| false));
            prompt.update(cx, |input, _| input.set_can_submit(|_| true));
            let mut subscriptions = Vec::new();
            for (index, input) in [&title, &prompt, &rrule].into_iter().enumerate() {
                let emitted = emitted.clone();
                subscriptions.push(cx.subscribe(
                    input,
                    move |page, input, event, cx| match event {
                        ComposerInputEvent::DraftChanged => {
                            let text = input.read(cx).draft().text().to_owned();
                            emitted.borrow_mut()[index] = text.clone();
                            page.apply_gesture(
                                match index {
                                    0 => TaskEditorGesture::Title(text),
                                    1 => TaskEditorGesture::Prompt(text),
                                    _ => TaskEditorGesture::CustomRule(text),
                                },
                                cx,
                            );
                        }
                        ComposerInputEvent::Submit { .. } if index == 1 => {
                            input.update(cx, |input, cx| input.insert_text("\n", cx));
                        }
                        _ => {}
                    },
                ));
            }
            self.fields = Some(Fields {
                key,
                title,
                prompt,
                rrule,
                emitted,
                _subscriptions: subscriptions,
            });
            return;
        }
        let Some(fields) = &self.fields else { return };
        let current = [
            draft.title.clone(),
            draft.prompt.clone(),
            draft.timing.rrule.clone(),
        ];
        for (index, input) in [&fields.title, &fields.prompt, &fields.rrule]
            .into_iter()
            .enumerate()
        {
            if fields.emitted.borrow()[index] != current[index] {
                fields.emitted.borrow_mut()[index] = current[index].clone();
                let text = current[index].clone();
                input.update(cx, |input, cx| input.set_draft(Draft::new(&text), cx));
            }
        }
    }

    /// The live inputs to place in the editor field shells.
    pub(super) fn editor_inputs(&self) -> EditorInputs {
        match &self.fields {
            Some(fields) => EditorInputs {
                title: Some(fields.title.clone().into_any_element()),
                prompt: Some(fields.prompt.clone().into_any_element()),
                rrule: Some(fields.rrule.clone().into_any_element()),
            },
            None => EditorInputs::default(),
        }
    }

    /// Render the open popover above the page.
    pub(super) fn render_popover(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.popover.as_ref()?;
        let draft = self.editor_draft(cx)?;
        let t = copy(cx);
        let p = cx.theme().palette;
        let close = cx.listener(|page, event: &gpui::MouseDownEvent, _, cx| {
            if let Some(open) = page.popover.take() {
                crate::app::press::dismissed(open.field, event.position);
            }
            cx.notify();
        });
        let at = open.at + gpui::point(px(0.0), px(18.0));
        let body: AnyElement = match &open.kind {
            Kind::Select(rows, selected) => {
                let mut list = menu_surface(cx)
                    .id("editor-select")
                    .max_h(px(280.0))
                    .overflow_y_scroll();
                for (index, (label, gesture)) in rows.iter().enumerate() {
                    let gesture = gesture.clone();
                    let current = *selected == Some(index);
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("editor-select-{index}")))
                            .flex()
                            .items_center()
                            .flex_none()
                            .h(px(34.0))
                            .px(px(8.0))
                            .rounded(px(radius::MD))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                            .when(current, |row| row.bg(p.alias_interactive_bg_hover))
                            .child(label.clone())
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.popover = None;
                                page.apply_gesture(gesture.clone(), cx);
                            })),
                    );
                }
                list.into_any_element()
            }
            Kind::Date(view) => {
                let view = *view;
                let value = draft.timing.start.get(..10).unwrap_or("").to_owned();
                let entity = cx.entity();
                let dispatch: dsh_client_ui_schedule::units::u149a::date_picker::DatePickerDispatch =
                    Rc::new(move |gesture, _, cx| {
                        let _ = entity.update(cx, |page, cx| page.date_gesture(gesture, cx));
                    });
                let locale = t.t_key("time.locale", None);
                opaque_base(
                    render_date_panel(
                        "editor-date",
                        &value,
                        view,
                        today(),
                        &locale,
                        &dispatch,
                        &t,
                        cx,
                    ),
                    cx,
                )
            }
            Kind::Clock(cursor) => {
                let cursor = *cursor;
                let value = clock_of(&draft);
                let entity = cx.entity();
                let dispatch: dsh_client_ui_schedule::units::u149a::clock_picker::ClockPickerDispatch =
                    Rc::new(move |gesture, _, cx| {
                        let _ = entity.update(cx, |page, cx| page.clock_gesture(gesture, cx));
                    });
                opaque_base(
                    render_clock_panel("editor-clock", &value, cursor, true, &dispatch, &t, cx),
                    cx,
                )
            }
        };
        Some(
            gpui::deferred(
                gpui::anchored()
                    .position(at)
                    .anchor(gpui::Corner::TopRight)
                    .snap_to_window_with_margin(px(8.0))
                    .child(div().on_mouse_down_out(close).child(body)),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }

    fn date_gesture(&mut self, gesture: DatePickerGesture, cx: &mut Context<Self>) {
        let Some(Open {
            kind: Kind::Date(view),
            ..
        }) = &self.popover
        else {
            return;
        };
        let view = *view;
        let set_view = |page: &mut Self, view: MonthView| {
            if let Some(open) = &mut page.popover {
                open.kind = Kind::Date(view);
            }
        };
        match gesture {
            DatePickerGesture::PreviousMonth => set_view(self, shift_month(view, -1)),
            DatePickerGesture::NextMonth => set_view(self, shift_month(view, 1)),
            DatePickerGesture::Pick(day) => {
                let date = iso_of(view.year, view.month, day);
                self.popover = None;
                self.apply_gesture(TaskEditorGesture::PickDate(date), cx);
            }
            DatePickerGesture::CellKey { day, key } => match date_cell_key(&key, view, day) {
                DateKeyOutcome::Unhandled => {}
                DateKeyOutcome::Focus(next) => set_view(self, next),
                DateKeyOutcome::Pick { date, .. } => {
                    self.popover = None;
                    self.apply_gesture(TaskEditorGesture::PickDate(date), cx);
                }
            },
            DatePickerGesture::Close => self.popover = None,
        }
        cx.notify();
    }

    fn clock_gesture(&mut self, gesture: ClockPickerGesture, cx: &mut Context<Self>) {
        let Some(draft) = self.editor_draft(cx) else {
            return;
        };
        let clock = clock_of(&draft);
        let mut next_cursor = None;
        let mut pick = None;
        match gesture {
            ClockPickerGesture::Pick { column, index } => {
                next_cursor = Some(ClockCursor { column, index });
                pick = Some(picked_clock(&clock, column, &format!("{index:02}")));
            }
            ClockPickerGesture::Key { column, index, key } => {
                let cursor = ClockCursor { column, index };
                match clock_option_key(&key, &clock, cursor, column, index, true) {
                    ClockKeyOutcome::Unhandled => {}
                    ClockKeyOutcome::Cursor(cursor) => next_cursor = Some(cursor),
                    ClockKeyOutcome::Pick { cursor, time } => {
                        next_cursor = Some(cursor);
                        pick = Some(time);
                    }
                }
            }
            ClockPickerGesture::Close => self.popover = None,
        }
        if let (Some(cursor), Some(open)) = (next_cursor, &mut self.popover) {
            open.kind = Kind::Clock(cursor);
        }
        if let Some(time) = pick {
            self.apply_gesture(TaskEditorGesture::PickClock(time), cx);
        }
        cx.notify();
    }
}

/// Seat a translucent picker surface on the page base so covered text does not
/// show through (GPUI has no backdrop blur).
fn opaque_base(panel: gpui::Div, cx: &App) -> AnyElement {
    div()
        .rounded(px(radius::LG))
        .bg(cx.theme().palette.alias_bg_base)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(panel)
        .into_any_element()
}

/// Clock text the Time row shows, as the shared renderer computes it.
fn clock_of(draft: &TaskEditorDraft) -> String {
    use dsh_client_ui_schedule::units::u148a::editor_timing::FrequencyPreset;
    if draft.timing.frequency == FrequencyPreset::Daily {
        format!("{}:00", draft.timing.daily_time)
    } else {
        draft
            .timing
            .start
            .get(11..)
            .unwrap_or("00:00:00")
            .to_owned()
    }
}
