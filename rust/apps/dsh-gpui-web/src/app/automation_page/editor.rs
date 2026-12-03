//! Live text inputs and picker popovers for the task editor fields.
//!
//! The shared schedule renderer draws static shells and reports trigger clicks
//! as gestures. This module fills the shells with `ComposerInput` entities
//! and opens the select, date and clock popovers at the clicked trigger.

use std::cell::RefCell;

use dsh_client_ui_schedule::units::u148a::schedule_format::{
    ZoneNames, zone_choices, zone_label_with,
};
use dsh_client_ui_schedule::units::u149a::EditorInputs;
use dsh_client_ui_schedule::units::u149a::clock_picker::{
    ClockCursor, ClockKeyOutcome, ClockPickerGesture, clock_option_key, column_index, picked_clock,
    render_clock_panel,
};
use dsh_client_ui_schedule::units::u149a::date_picker::{
    DateKeyOutcome, DatePickerGesture, MonthView, date_cell_key, iso_of, render_date_panel,
    shift_month, view_of,
};
use dsh_client_ui_schedule::units::u149a::task_editor::trigger_bounds;
use dsh_util_text_search::units::u078a::{SearchKeys, TextSearchIndex};
use wasm_bindgen::JsCast;

use super::*;

/// Which editor owns a popover or the live inputs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Detail,
    Manual,
}

/// One menu row: its label, the line below it and the gesture it applies.
pub(super) struct Choice {
    label: String,
    detail: Option<Detail>,
    gesture: TaskEditorGesture,
}

pub(super) enum Detail {
    Text(String),
    /// A directory whose end stays visible.
    Path(String),
}

impl Choice {
    fn plain(label: String, gesture: TaskEditorGesture) -> Self {
        Self {
            label,
            detail: None,
            gesture,
        }
    }
}

pub(super) enum Kind {
    /// Rows and the current one.
    Select(Vec<Choice>, Option<usize>),
    Zone(ZoneMenu),
    Date(MonthView),
    Clock(ClockCursor, [gpui::ScrollHandle; 3]),
}

/// Zones that share one label, and the id a press saves.
#[derive(Clone)]
struct ZoneRow {
    id: String,
    label: String,
    zones: Vec<String>,
}

pub(super) struct ZoneMenu {
    current: String,
    catalog: Vec<ZoneRow>,
    recent: Vec<String>,
    search: Entity<ComposerInput>,
    _search: Subscription,
}

impl ZoneMenu {
    /// Recent rows and the remaining rows that `query` matches. A row saves the
    /// zone the query names, else its own id.
    fn rows(&self, query: &str) -> (Vec<ZoneRow>, Vec<ZoneRow>) {
        if query.trim().is_empty() {
            let mut recent: Vec<ZoneRow> = Vec::new();
            for zone in &self.recent {
                if let Some(row) = self.catalog.iter().find(|row| row.zones.contains(zone))
                    && !recent.iter().any(|other| other.label == row.label)
                {
                    recent.push(ZoneRow {
                        id: zone.clone(),
                        ..row.clone()
                    });
                }
            }
            let rest = self
                .catalog
                .iter()
                .filter(|row| !recent.iter().any(|other| other.label == row.label))
                .cloned()
                .collect();
            return (recent, rest);
        }
        let index = TextSearchIndex::new(self.catalog.clone(), |row| SearchKeys {
            fuzzy: row
                .zones
                .iter()
                .chain([&row.label])
                .map(|key| Some(key.clone()))
                .collect(),
            substring: Vec::new(),
        });
        let rows = index
            .search(query)
            .into_iter()
            .map(|row| {
                let zones = TextSearchIndex::new(row.zones.clone(), |zone| SearchKeys {
                    fuzzy: vec![Some(zone.clone()), Some(row.label.clone())],
                    substring: Vec::new(),
                });
                let named = zones.search(query);
                let id = if named.contains(&&row.id) {
                    row.id.clone()
                } else {
                    named.first().map_or(&row.id, |zone| *zone).clone()
                };
                ZoneRow { id, ..row.clone() }
            })
            .collect();
        (Vec::new(), rows)
    }
}

/// The one open popover. `at` is where its trigger was pressed.
pub(super) struct Open {
    scope: Scope,
    at: gpui::Point<gpui::Pixels>,
    field: &'static str,
    kind: Kind,
}

impl Open {
    /// Where the popover's trigger is painted.
    fn trigger(&self) -> gpui::Bounds<gpui::Pixels> {
        let prefix = match self.scope {
            Scope::Detail => "detail",
            Scope::Manual => "manual",
        };
        trigger_bounds(&format!("{prefix}-{}", self.field))
            .unwrap_or_else(|| gpui::Bounds::new(self.at, gpui::Size::default()))
    }
}

/// The trigger a popover gesture came from.
fn field_of(gesture: &TaskEditorGesture) -> &'static str {
    match gesture {
        TaskEditorGesture::Target(_) => "target",
        TaskEditorGesture::Project(_) => "project",
        TaskEditorGesture::Frequency(_) => "frequency",
        TaskEditorGesture::Zone(_) => "zone",
        TaskEditorGesture::OpenDate => "date",
        TaskEditorGesture::OpenClock => "time",
        _ => "",
    }
}

/// The live inputs of one editor session.
pub(super) struct Fields {
    key: String,
    title: Entity<ComposerInput>,
    prompt: Entity<ComposerInput>,
    rrule: Entity<ComposerInput>,
    interval: Entity<ComposerInput>,
    month_day: Entity<ComposerInput>,
    /// Text last reported by each input, so external draft changes can be told apart.
    emitted: Rc<RefCell<[String; 5]>>,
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

/// IANA zone names the browser knows.
fn zone_inventory() -> Option<Vec<String>> {
    let intl = js_sys::Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
    let function = js_sys::Reflect::get(&intl, &"supportedValuesOf".into()).ok()?;
    let list = function
        .dyn_into::<js_sys::Function>()
        .ok()?
        .call1(&intl, &"timeZone".into())
        .ok()?;
    Some(
        js_sys::Array::from(&list)
            .iter()
            .filter_map(|value| value.as_string())
            .collect(),
    )
}

thread_local! {
    static ZONE_NAMES: RefCell<std::collections::HashMap<(String, String), Option<String>>> =
        RefCell::default();
}

/// Zone names from the browser's locale data.
struct BrowserZones;

impl ZoneNames for BrowserZones {
    fn long_generic(&self, zone: &str, locale: &str, at: i64) -> Option<String> {
        let key = (zone.to_owned(), locale.to_owned());
        if let Some(name) = ZONE_NAMES.with_borrow(|names| names.get(&key).cloned()) {
            return name;
        }
        let name = intl_zone_name(zone, locale, at);
        ZONE_NAMES.with_borrow_mut(|names| names.insert(key, name.clone()));
        name
    }
}

/// The zone's name, or `None` where the browser refuses the zone.
fn intl_zone_name(zone: &str, locale: &str, at: i64) -> Option<String> {
    let intl = js_sys::Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
    let constructor: js_sys::Function = js_sys::Reflect::get(&intl, &"DateTimeFormat".into())
        .ok()?
        .dyn_into()
        .ok()?;
    let options = js_sys::Object::new();
    js_sys::Reflect::set(&options, &"timeZone".into(), &zone.into()).ok()?;
    js_sys::Reflect::set(&options, &"timeZoneName".into(), &"longGeneric".into()).ok()?;
    let format: js_sys::Intl::DateTimeFormat =
        js_sys::Reflect::construct(&constructor, &js_sys::Array::of2(&locale.into(), &options))
            .ok()?
            .unchecked_into();
    let date = js_sys::Date::new(&(at as f64).into());
    format.format_to_parts(&date).iter().find_map(|part| {
        let field = |name: &str| {
            js_sys::Reflect::get(&part, &name.into())
                .ok()
                .and_then(|value| value.as_string())
        };
        (field("type")? == "timeZoneName").then(|| field("value"))?
    })
}

/// The zone's offset and name, marked when it is this computer's own.
fn zone_text(zone: &str, system: &str, t: &TaskManagerCopy) -> String {
    let name = zone_label_with(zone, t, js_sys::Date::now() as i64, &BrowserZones);
    if zone == system {
        format!("{name}{}", t.t_key("rule.zone.system", None))
    } else {
        name
    }
}

const RECENT_ZONES_KEY: &str = "dsh.schedule.recent-time-zones.v1";
const RECENT_ZONES: usize = 5;

/// Recently chosen zones, or this computer's zone and UTC on first use.
fn recent_zones(system: &str) -> Vec<String> {
    let stored = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(RECENT_ZONES_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str::<Vec<Value>>(&raw).ok())
        .unwrap_or_default();
    let mut zones: Vec<String> = Vec::new();
    for zone in stored.iter().filter_map(Value::as_str) {
        if !zone.is_empty() && !zones.iter().any(|other| other == zone) {
            zones.push(zone.to_owned());
        }
    }
    if zones.is_empty() {
        zones.push(system.to_owned());
        if system != "UTC" {
            zones.push("UTC".to_owned());
        }
    }
    zones.truncate(RECENT_ZONES);
    zones
}

fn remember_zone(recent: &[String], zone: &str) {
    let mut next = vec![zone.to_owned()];
    next.extend(recent.iter().filter(|other| *other != zone).cloned());
    next.truncate(RECENT_ZONES);
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        // A full or private browser store must not block editing the task.
        let _ = storage.set_item(RECENT_ZONES_KEY, &json!(next).to_string());
    }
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
        window: &mut Window,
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
                    rows.push(Choice::plain(
                        t.t_key("host.currentConversation", None),
                        TaskEditorGesture::Target(DraftTargetKind::Session),
                    ));
                }
                for (kind, label, help) in [
                    (
                        DraftTargetKind::NewOnce,
                        "host.targetNewOnce",
                        "host.targetNewOnceHelp",
                    ),
                    (DraftTargetKind::New, "host.targetNew", "host.targetNewHelp"),
                ] {
                    rows.push(Choice {
                        label: t.t_key(label, None),
                        detail: Some(Detail::Text(t.t_key(help, None))),
                        gesture: TaskEditorGesture::Target(kind),
                    });
                }
                let selected = rows.iter().position(|row| row.gesture == gesture);
                Some(Kind::Select(rows, selected))
            }
            TaskEditorGesture::Project(current) => {
                let rows: Vec<_> = self
                    .projects(cx)
                    .items
                    .iter()
                    .map(|choice| Choice {
                        label: choice.label.clone(),
                        detail: Some(Detail::Path(choice.value.clone())),
                        gesture: TaskEditorGesture::Project(choice.value.clone()),
                    })
                    .collect();
                let selected = rows
                    .iter()
                    .position(|row| row.gesture == TaskEditorGesture::Project(current.clone()));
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
                    Choice::plain(
                        t.t_key(key, None),
                        TaskEditorGesture::Frequency(value.to_owned()),
                    )
                })
                .collect();
                let selected = rows
                    .iter()
                    .position(|row| row.gesture == TaskEditorGesture::Frequency(current.clone()));
                Some(Kind::Select(rows, selected))
            }
            TaskEditorGesture::Zone(current) => {
                Some(Kind::Zone(self.zone_menu(current, &t, window, cx)))
            }
            TaskEditorGesture::OpenDate => Some(Kind::Date(view_of(
                draft.timing.start.get(..10).unwrap_or(""),
                today(),
            ))),
            TaskEditorGesture::OpenClock => {
                let clock = clock_of(&draft);
                let scrolls: [gpui::ScrollHandle; 3] = Default::default();
                for (column, scroll) in scrolls.iter().enumerate() {
                    reveal_option(scroll, column_index(&clock, column));
                }
                Some(Kind::Clock(ClockCursor::for_clock(&clock), scrolls))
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

    fn zone_menu(
        &mut self,
        current: &str,
        t: &TaskManagerCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ZoneMenu {
        let system = system_zone();
        let now = js_sys::Date::now() as i64;
        let mut catalog: Vec<ZoneRow> = Vec::new();
        let mut rows = std::collections::HashMap::new();
        for zone in zone_choices(current, &system, now, zone_inventory().as_deref()) {
            let label = zone_text(&zone, &system, t);
            let row = *rows.entry(label.clone()).or_insert_with(|| {
                catalog.push(ZoneRow {
                    id: zone.clone(),
                    label,
                    zones: Vec::new(),
                });
                catalog.len() - 1
            });
            if zone == current {
                catalog[row].id = zone.clone();
            }
            catalog[row].zones.push(zone);
        }
        let placeholder = t.t_key("timing.zoneSearch", None);
        let search = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(""), placeholder, cx);
            input.placeholder_color(|palette| palette.alias_label_secondary);
            input.inherit_text_size();
            input.set_can_submit(|_| false);
            input
        });
        window.focus(&search.focus_handle(cx));
        let subscription = cx.subscribe(&search, |_, _, _, cx| cx.notify());
        ZoneMenu {
            current: current.to_owned(),
            catalog,
            recent: recent_zones(&system),
            search,
            _search: subscription,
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
                draft.timing.interval.clone(),
                draft.timing.month_day.to_string(),
            ]));
            let make = |initial: &str, placeholder: String, cx: &mut Context<Self>| {
                cx.new(|cx| {
                    let mut input = ComposerInput::new(Draft::new(initial), placeholder, cx);
                    input.placeholder_color(|palette| palette.alias_label_secondary);
                    input
                })
            };
            let title = make(&draft.title, t.t_key("detail.namePlaceholder", None), cx);
            let prompt = make(
                &draft.prompt,
                t.t_key("detail.instructionPlaceholder", None),
                cx,
            );
            let rrule = make(&draft.timing.rrule, String::new(), cx);
            title.update(cx, |input, _| input.set_can_submit(|_| false));
            let interval = make(&draft.timing.interval, String::new(), cx);
            let month_day = make(&draft.timing.month_day.to_string(), String::new(), cx);
            for input in [&rrule, &interval, &month_day] {
                input.update(cx, |input, _| input.set_can_submit(|_| false));
            }
            prompt.update(cx, |input, _| input.set_can_submit(|_| true));
            let mut subscriptions = Vec::new();
            for (index, input) in [&title, &prompt, &rrule, &interval, &month_day]
                .into_iter()
                .enumerate()
            {
                let emitted = emitted.clone();
                subscriptions.push(cx.subscribe(
                    input,
                    move |page, input, event, cx| match event {
                        ComposerInputEvent::DraftChanged => {
                            let text = input.read(cx).draft().text().to_owned();
                            emitted.borrow_mut()[index] = text.clone();
                            let number =
                                |max: u64| text.parse::<u64>().ok().map(|n| n.clamp(1, max) as u32);
                            let gesture = match index {
                                0 => Some(TaskEditorGesture::Title(text)),
                                1 => Some(TaskEditorGesture::Prompt(text)),
                                2 => Some(TaskEditorGesture::CustomRule(text)),
                                3 => number(u32::MAX.into()).map(TaskEditorGesture::Interval),
                                _ => number(31).map(TaskEditorGesture::MonthDay),
                            };
                            match gesture {
                                Some(gesture) => page.apply_gesture(gesture, cx),
                                None => cx.notify(),
                            }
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
                interval,
                month_day,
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
            draft.timing.interval.clone(),
            draft.timing.month_day.to_string(),
        ];
        for (index, input) in [
            &fields.title,
            &fields.prompt,
            &fields.rrule,
            &fields.interval,
            &fields.month_day,
        ]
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
    pub(super) fn editor_inputs(&self, cx: &App) -> EditorInputs {
        let zone = self
            .editor_draft(cx)
            .map(|draft| zone_text(&draft.timing.time_zone, &system_zone(), &copy(cx)));
        match &self.fields {
            Some(fields) => EditorInputs {
                title: Some(fields.title.clone().into_any_element()),
                prompt: Some(fields.prompt.clone().into_any_element()),
                rrule: Some(fields.rrule.clone().into_any_element()),
                interval: Some(number_field(&fields.interval, cx)),
                month_day: Some(number_field(&fields.month_day, cx)),
                zone,
            },
            None => EditorInputs::default(),
        }
    }

    /// Render the open popover above the page: below its trigger, or above it
    /// where the window has no room below.
    pub(super) fn render_popover(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.popover.as_ref()?;
        let draft = self.editor_draft(cx)?;
        let t = copy(cx);
        let close = cx.listener(|page, event: &gpui::MouseDownEvent, _, cx| {
            if let Some(open) = page.popover.take() {
                crate::app::press::dismissed(open.field, event.position);
            }
            cx.notify();
        });
        let (body, height): (AnyElement, f32) = match &open.kind {
            Kind::Select(rows, selected) => {
                let mut list = menu_surface(cx);
                let mut height = 8.0;
                for (index, row) in rows.iter().enumerate() {
                    let gesture = row.gesture.clone();
                    let tall = matches!(gesture, TaskEditorGesture::Target(_));
                    let line = choice_row(
                        index,
                        &row.label,
                        row.detail.as_ref(),
                        *selected == Some(index),
                        cx,
                    )
                    .when(tall, |line| line.h(px(72.0)));
                    height += match (&row.detail, tall) {
                        (_, true) => 72.0,
                        (Some(_), _) => 52.0,
                        _ => 34.0,
                    };
                    list = list.child(line.on_click(cx.listener(move |page, _, _, cx| {
                        page.popover = None;
                        page.apply_gesture(gesture.clone(), cx);
                    })));
                }
                (list.into_any_element(), height)
            }
            Kind::Zone(menu) => (self.zone_panel(menu, window, cx), ZONE_MENU_HEIGHT),
            Kind::Date(view) => {
                let view = *view;
                let value = draft.timing.start.get(..10).unwrap_or("").to_owned();
                let entity = cx.entity();
                let dispatch: dsh_client_ui_schedule::units::u149a::date_picker::DatePickerDispatch =
                    Rc::new(move |gesture, _, cx| {
                        let _ = entity.update(cx, |page, cx| page.date_gesture(gesture, cx));
                    });
                let locale = t.t_key("time.locale", None);
                let panel = render_date_panel(
                    "editor-date",
                    &value,
                    view,
                    today(),
                    &locale,
                    &dispatch,
                    &t,
                    cx,
                );
                (panel.occlude().into_any_element(), DATE_PANEL_HEIGHT)
            }
            Kind::Clock(cursor, scrolls) => {
                let cursor = *cursor;
                let value = clock_of(&draft);
                let entity = cx.entity();
                let dispatch: dsh_client_ui_schedule::units::u149a::clock_picker::ClockPickerDispatch =
                    Rc::new(move |gesture, _, cx| {
                        let _ = entity.update(cx, |page, cx| page.clock_gesture(gesture, cx));
                    });
                let panel = render_clock_panel(
                    "editor-clock",
                    &value,
                    cursor,
                    true,
                    scrolls,
                    &dispatch,
                    &t,
                    cx,
                );
                (panel.occlude().into_any_element(), CLOCK_PANEL_HEIGHT)
            }
        };
        let trigger = open.trigger();
        let viewport = f32::from(window.viewport_size().height);
        let below = f32::from(trigger.bottom()) + TRIGGER_GAP + height + WINDOW_INSET <= viewport;
        let above = f32::from(trigger.top()) - TRIGGER_GAP - height >= WINDOW_INSET;
        let (anchor, y) = if below || !above {
            (gpui::Corner::TopRight, trigger.bottom() + px(TRIGGER_GAP))
        } else {
            (gpui::Corner::BottomRight, trigger.top() - px(TRIGGER_GAP))
        };
        Some(
            gpui::deferred(
                gpui::anchored()
                    .position(gpui::point(trigger.right(), y))
                    .anchor(anchor)
                    .snap_to_window_with_margin(px(WINDOW_INSET))
                    .child(div().on_mouse_down_out(close).child(body)),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }

    fn zone_panel(&self, menu: &ZoneMenu, window: &Window, cx: &Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let query = menu.search.read(cx).draft().text().to_owned();
        let (recent, rest) = menu.rows(&query);
        let divided = !recent.is_empty() && !rest.is_empty();
        let empty = recent.is_empty() && rest.is_empty();
        let focused = menu.search.focus_handle(cx).is_focused(window);
        let recent_count = recent.len();
        let remembered = menu.recent.clone();
        let mut list = div()
            .id("editor-zones")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        for (index, row) in recent.into_iter().chain(rest).enumerate() {
            if divided && index == recent_count {
                list = list.child(
                    div()
                        .flex_none()
                        .my(px(6.0))
                        .mx(px(4.0))
                        .h(dsh_ui_prelude::components::hairline())
                        .bg(p.alias_border_l3),
                );
            }
            let zone = row.id;
            let remembered = remembered.clone();
            list = list.child(
                choice_row(index, &row.label, None, zone == menu.current, cx).on_click(
                    cx.listener(move |page, _, _, cx| {
                        remember_zone(&remembered, &zone);
                        page.popover = None;
                        page.apply_gesture(TaskEditorGesture::Zone(zone.clone()), cx);
                    }),
                ),
            );
        }
        if empty {
            list = list.child(
                div()
                    .px(px(8.0))
                    .py(px(7.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .opacity(0.4)
                    .child(copy(cx).t_key("timing.zoneNoResults", None)),
            );
        }
        menu_surface(cx)
            .w(px(360.0))
            .h(px(ZONE_MENU_HEIGHT))
            .child(
                div()
                    .flex_none()
                    .p(px(5.0))
                    .border_b(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l2)
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(radius::MD))
                            .border(dsh_ui_prelude::components::hairline())
                            .border_color(if focused {
                                p.alias_state_business_primary
                            } else {
                                p.alias_border_l2
                            })
                            .bg(p.alias_bg_base)
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .child(menu.search.clone()),
                    ),
            )
            .child(list)
            .into_any_element()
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
        if let (
            Some(next),
            Some(Open {
                kind: Kind::Clock(cursor, scrolls),
                ..
            }),
        ) = (next_cursor, &mut self.popover)
        {
            reveal_option(&scrolls[next.column], next.index);
            *cursor = next;
        }
        if let Some(time) = pick {
            self.apply_gesture(TaskEditorGesture::PickClock(time), cx);
        }
        cx.notify();
    }
}

const TRIGGER_GAP: f32 = 4.0;
const WINDOW_INSET: f32 = 12.0;
const ZONE_MENU_HEIGHT: f32 = 420.0;
const DATE_PANEL_HEIGHT: f32 = 248.0;
const CLOCK_PANEL_HEIGHT: f32 = 222.0;

/// A centered number whose whole surface takes the focus.
fn number_field(input: &Entity<ComposerInput>, cx: &App) -> AnyElement {
    const DIGIT: f32 = 9.0;
    let digits = input.read(cx).draft().text().len().max(1) as f32;
    let focus = input.focus_handle(cx);
    div()
        .flex()
        .items_center()
        .justify_center()
        .size_full()
        .cursor_text()
        .on_mouse_down(MouseButton::Left, move |_, window, _| window.focus(&focus))
        .child(div().w(px(digits * DIGIT + 2.0)).child(input.clone()))
        .into_any_element()
}

/// Scroll a clock column by as little as shows option `index` whole.
fn reveal_option(scroll: &gpui::ScrollHandle, index: usize) {
    const OPTION: f32 = 32.0;
    const COLUMN: f32 = 216.0;
    let top = index as f32 * OPTION;
    let shown = -f32::from(scroll.offset().y);
    let next = shown.clamp((top + OPTION - COLUMN).max(0.0), top);
    scroll.set_offset(gpui::point(px(0.0), px(-next)));
}

/// One menu row with a check mark on the current choice.
fn choice_row(
    index: usize,
    label: &str,
    detail: Option<&Detail>,
    current: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let described = detail.is_some();
    div()
        .id(SharedString::from(format!("editor-choice-{index}")))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(if described { 10.0 } else { 6.0 }))
        .min_h(px(34.0))
        .px(px(if described { 12.0 } else { 8.0 }))
        .py(px(6.0))
        .rounded(px(radius::MD))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .cursor_pointer()
        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(div().whitespace_nowrap().child(label.to_owned()))
                .when_some(detail, |text, detail| {
                    let line = div()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_secondary);
                    text.child(match detail {
                        Detail::Text(detail) => line.whitespace_nowrap().child(detail.clone()),
                        Detail::Path(path) => {
                            let name = path.rfind('/').map_or(0, |slash| slash + 1);
                            line.child(crate::app::file_view::path_label(
                                path[..name].to_owned(),
                                path[name..].to_owned(),
                                cx,
                            ))
                        }
                    })
                }),
        )
        .when(current, |row| {
            row.child(
                icon("check-outline")
                    .size(14.0)
                    .color(p.alias_label_primary),
            )
        })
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
