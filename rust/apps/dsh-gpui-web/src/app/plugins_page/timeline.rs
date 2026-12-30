//! Timeline's `plugins.bundle.config` contribution. The first edit captures a
//! complete form and its source revision. A refresh never rebases that draft.
use super::*;
use dsh_client_ui_primitives::units::{
    u129a::switch,
    u133a::menu::{Menu, MenuEntry, MenuItem},
    u146c::atoms::{ButtonSize, ButtonVariant, button},
};
pub(super) use dsh_experimental_timeline::units::u057a::policy::TIMELINE_CONFIG_ID as NS;
use dsh_experimental_timeline::units::{
    u053b::periods::{format_period, valid_report_periods},
    u057a::{
        config::{Config, default_summary_prompt, default_task_prompt},
        policy::{HISTORY_MS, Language, MINUTE_MS, PROMPT_LIMIT},
    },
    u057c::{
        copy,
        registration::{TIMELINE_PLUGIN_ID as BUNDLE, settings_save_patch},
    },
};
use gpui::{Div, FontWeight, ScrollHandle, div};

const HOUR: f64 = 60. * MINUTE_MS;
const LANGUAGES: [Language; 10] = [
    Language::Ui,
    Language::Chat,
    Language::En,
    Language::ZhCn,
    Language::Ja,
    Language::Es,
    Language::Fr,
    Language::De,
    Language::Ru,
    Language::Pt,
];
const FIELDS: [&str; 12] = [
    "reportsEnabled",
    "intervalMs",
    "rollupFactors",
    "language",
    "progressDecimals",
    "segmentedProgress",
    "allowTodo",
    "autoOpenSidebar",
    "reminderIterations",
    "taskPrompt",
    "summaryPrompt",
    "levelPrompts",
];

fn t(locale: Locale, id: &str) -> &'static str {
    copy::lookup(locale.code(), id).unwrap_or("")
}

// The prompt limit is five digits. Match the UI locale's grouping even
// when the language selected for generated reports is different.
fn prompt_count(locale: Locale, count: usize) -> String {
    if count < 1000 || (locale == Locale::Es && count < 10000) {
        return count.to_string();
    }
    let separator = match locale {
        Locale::Fr => '\u{202f}',
        Locale::Ru => '\u{a0}',
        Locale::De | Locale::Pt | Locale::Es => '.',
        _ => ',',
    };
    format!("{}{separator}{:03}", count / 1000, count % 1000)
}

#[derive(Clone)]
struct Level {
    text: String,
    hours: bool,
    prompt: String,
}
impl Level {
    fn new(ms: f64, prompt: String) -> Self {
        let hours = ms >= HOUR && ms % HOUR == 0.;
        Self {
            text: (ms / if hours { HOUR } else { MINUTE_MS }).to_string(),
            hours,
            prompt,
        }
    }
    fn ms(&self) -> f64 {
        (self.text.trim().parse::<f64>().unwrap_or_default()
            * if self.hours { HOUR } else { MINUTE_MS })
        .round()
    }
    fn change_unit(&mut self, hours: bool) {
        let ms = self.ms();
        self.hours = hours;
        self.text = (ms / if hours { HOUR } else { MINUTE_MS }).to_string();
    }
}
#[derive(Clone)]
struct Form {
    revision: u64,
    config: Config,
    reminder: String,
    levels: Vec<Level>,
}
impl Form {
    fn read(view: &Value) -> Option<Self> {
        if view["ns"] != NS {
            return None;
        }
        let revision = view["revision"].as_u64()?;
        let value = view["value"].as_object()?;
        // Only project settings this form owns, never unrelated profile options.
        let mut resolved = serde_json::to_value(Config::default()).ok()?;
        for field in FIELDS {
            if let Some(v) = value.get(field).filter(|v| !v.is_null()) {
                resolved[field] = v.clone();
            }
        }
        let mut config: Config = serde_json::from_value(resolved).ok()?;
        if config.rollup_factors.len() > 4 {
            return None;
        }
        let levels = config
            .cadence()
            .into_iter()
            .enumerate()
            .map(|(i, ms)| Level::new(ms, config.level_prompts.get(i).cloned().unwrap_or_default()))
            .collect();
        config.level_prompts.clear();
        Some(Self {
            revision,
            reminder: config.reminder_iterations.to_string(),
            config,
            levels,
        })
    }
    fn periods(&self) -> Vec<f64> {
        self.levels.iter().map(Level::ms).collect()
    }
    fn iterations(&self) -> Option<u64> {
        let n = self.reminder.trim().parse::<f64>().ok()?;
        ((1.0..=9_007_199_254_740_991.).contains(&n) && n.fract() == 0.).then_some(n as u64)
    }
    fn problem(&self) -> Option<&'static str> {
        if self.iterations().is_none() {
            return Some("invalidReminder");
        }
        let too_long = |s: &str| s.encode_utf16().count() > PROMPT_LIMIT;
        (self.config.progress_decimals > 3
            || !valid_report_periods(&self.periods())
            || self.config.summary_prompt.trim().is_empty()
            || too_long(&self.config.summary_prompt)
            || too_long(&self.config.task_prompt)
            || self.levels.iter().any(|l| too_long(&l.prompt)))
        .then_some("invalidSettings")
    }
    fn can_add(&self) -> bool {
        self.levels.len() < 5
            && self.levels.last().is_some_and(|l| l.ms() < HISTORY_MS)
            && self.problem().is_none()
    }
    fn request(&self) -> Option<Value> {
        if self.problem().is_some() {
            return None;
        }
        let mut value = serde_json::to_value(&self.config).ok()?;
        value["periods"] = json!(self.periods());
        value["reminderIterations"] = json!(self.iterations()?);
        value["levelPrompts"] = json!(self.levels.iter().map(|l| &l.prompt).collect::<Vec<_>>());
        let patch = settings_save_patch(&value)?
            .into_iter()
            .collect::<HashMap<_, _>>();
        let ops = FIELDS
            .iter()
            .map(|&field| Some(json!({"op":"set","path":[field],"value":patch.get(field)?})))
            .collect::<Option<Vec<_>>>()?;
        Some(settings_mutate_args(
            NS,
            Value::Array(ops),
            Some(self.revision),
        ))
    }
    fn text(&self, field: Field) -> Option<&str> {
        Some(match field {
            Field::Reminder => &self.reminder,
            Field::Period(i) => &self.levels.get(i)?.text,
            Field::Task => &self.config.task_prompt,
            Field::Summary => &self.config.summary_prompt,
            Field::Prompt(i) => &self.levels.get(i)?.prompt,
        })
    }
    fn write(&mut self, field: Field, text: String) {
        match field {
            Field::Reminder => self.reminder = text,
            Field::Period(i) => {
                if let Some(level) = self.levels.get_mut(i) {
                    level.text = text
                }
            }
            Field::Task => self.config.task_prompt = text,
            Field::Summary => self.config.summary_prompt = text,
            Field::Prompt(i) => {
                if let Some(level) = self.levels.get_mut(i) {
                    level.prompt = text
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Reminder,
    Period(usize),
    Summary,
    Prompt(usize),
    Task,
}
impl Field {
    fn multiline(self) -> bool {
        matches!(self, Self::Summary | Self::Prompt(_) | Self::Task)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Language,
    Decimals,
    Unit(usize),
}
struct Input {
    editor: Entity<ComposerInput>,
    _subscription: Subscription,
    scroll: ScrollHandle,
}
#[derive(Default)]
pub(super) struct Settings {
    accepted: Option<Form>,
    draft: Option<Form>,
    message: Option<&'static str>,
    saving: bool,
    mounted: bool,
    loading: bool,
    mount: u64,
    selected: Option<usize>,
    menu: Option<Choice>,
    inputs: HashMap<Field, Input>,
}
impl Settings {
    pub(super) fn unmount(&mut self) {
        if self.mounted {
            let mount = self.mount + 1;
            *self = Self {
                mount,
                ..Self::default()
            };
        }
    }
    pub(super) fn publish(&mut self, view: Option<&Value>) {
        let next = view.and_then(Form::read);
        if let (Some(old), Some(next)) = (&self.accepted, &next)
            && old.revision > next.revision
        {
            return;
        }
        self.accepted = next;
        if self.accepted.is_none() {
            self.menu = None;
        }
        if let Some(index) = self.selected
            && self.current().is_none_or(|f| index >= f.levels.len())
        {
            self.selected = None;
        }
    }
    fn current(&self) -> Option<&Form> {
        self.draft.as_ref().or(self.accepted.as_ref())
    }
    fn writable(&self, writable: bool) -> bool {
        self.mounted && !self.loading && writable && !self.saving && self.accepted.is_some()
    }
    fn edit(&mut self, writable: bool) -> Option<&mut Form> {
        if !self.writable(writable) {
            return None;
        }
        self.message = None;
        if self.draft.is_none() {
            self.draft = self.accepted.clone();
        }
        self.draft.as_mut()
    }
    fn discard(&mut self) {
        if !self.saving {
            self.draft = None;
            self.message = None;
            self.menu = None;
            self.selected = None;
            self.inputs.clear();
        }
    }
    fn begin(&mut self, writable: bool) -> Option<Value> {
        if !self.writable(writable) {
            return None;
        }
        let request = self.draft.as_ref()?.request()?;
        self.saving = true;
        self.message = None;
        self.menu = None;
        Some(request)
    }
    fn finish(&mut self, mount: u64, accepted: bool) {
        if self.mount != mount || !self.saving {
            return;
        }
        self.saving = false;
        if accepted {
            self.draft = None;
            self.inputs.clear();
        }
        self.message = Some(if accepted { "saved" } else { "saveFailed" });
    }
    fn add(&mut self, writable: bool) {
        if !self.current().is_some_and(Form::can_add) {
            return;
        }
        if let Some(f) = self.edit(writable) {
            let i = f.levels.len();
            let next = (f.levels[i - 1].ms() * 2.).min(HISTORY_MS);
            f.levels.push(Level::new(next, String::new()));
            self.selected = Some(i);
        }
    }
    fn remove(&mut self, writable: bool, index: usize) {
        if self
            .current()
            .is_none_or(|f| f.levels.len() <= 1 || index >= f.levels.len())
        {
            return;
        }
        if let Some(f) = self.edit(writable) {
            f.levels.remove(index);
            self.selected = self.selected.and_then(|i| {
                if i == index {
                    None
                } else {
                    Some(i - usize::from(i > index))
                }
            });
            self.inputs.clear();
            self.menu = None;
        }
    }
    fn choose(&mut self, writable: bool, choice: Choice, id: &str) {
        self.menu = None;
        if !self.writable(writable) {
            return;
        }
        match choice {
            Choice::Unit(i) => {
                // A unit change is display state only. Keep the duration and dirty bit.
                if let Some(level) = self
                    .draft
                    .as_mut()
                    .or(self.accepted.as_mut())
                    .and_then(|f| f.levels.get_mut(i))
                {
                    level.change_unit(id == "hour");
                    self.inputs.remove(&Field::Period(i));
                }
            }
            Choice::Language => {
                if let Ok(lang) = serde_json::from_value::<Language>(json!(id))
                    && let Some(f) = self.edit(writable)
                {
                    f.config.language = lang;
                }
            }
            Choice::Decimals => {
                if let Ok(n @ 0..=3) = id.parse::<u8>()
                    && let Some(f) = self.edit(writable)
                {
                    f.config.progress_decimals = n;
                }
            }
        }
    }
}

fn section(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .min_w_0()
        .py(px(20.))
        .border_t(dsh_ui_prelude::components::hairline())
        .border_color(cx.theme().palette.alias_border_l1)
        .children(Some(label.into()).filter(|label: &SharedString| !label.is_empty()).map(
            |label| {
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(16.))
                    .child(label)
            },
        ))
}
/// Settings side by side, each with its control under its name. Where the next
/// one has no room, a new line starts.
fn columns() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap_x(px(40.))
        .gap_y(px(24.))
}
fn column(id: &'static str) -> Div {
    div()
        .debug_selector(move || id.to_owned())
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.))
        .text_size(px(13.))
}
fn row() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .min_w_0()
        .justify_between()
}
fn label(locale: Locale, title: &'static str, help: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(t(locale, title))
        .child(
            div()
                .relative()
                .child(
                    icon("question-outline")
                        .size(14.)
                        .color(cx.theme().palette.alias_label_secondary),
                )
                .child(
                    dsh_ui_prelude::hint::hint(
                        help,
                        t(locale, help),
                        dsh_ui_prelude::hint::Side::Top,
                    )
                    .max_width(280.)
                    .live(),
                ),
        )
}
fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(Into::<SharedString>::into(text))
}
fn action(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    enabled: bool,
    primary: bool,
    cx: &mut Context<PluginManagerSurface>,
    run: impl Fn(&mut PluginManagerSurface, &mut Context<PluginManagerSurface>) + 'static,
) -> AnyElement {
    let owner = cx.weak_entity();
    button(
        Into::<SharedString>::into(id),
        Into::<SharedString>::into(label),
        if primary {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Outline
        },
        ButtonSize::Sm,
        None,
        !enabled,
        Some(Rc::new(move |_, cx| {
            let _ = owner.update(cx, |page, cx| {
                run(page, cx);
                cx.notify();
            });
        })),
        cx,
    )
    .into_any_element()
}

impl PluginManagerSurface {
    pub(super) fn timeline_slot(&mut self, slots: &mut SlotContent, cx: &mut Context<Self>) {
        let enabled = self
            .manager
            .snapshot()
            .packages
            .iter()
            .any(|pkg| pkg.name == BUNDLE && pkg.enabled);
        if enabled {
            self.ledger.bundles.insert(BUNDLE.into());
        } else {
            self.ledger.bundles.remove(BUNDLE);
        }
        if !enabled || !matches!(&self.navigation.view,View::Package{name,..} if name==BUNDLE) {
            self.timeline.unmount();
            return;
        }
        if !self.timeline.mounted {
            self.timeline.mounted = true;
            self.timeline.loading = true;
            self.timeline_read(cx);
        }
        self.timeline_inputs(cx);
        slots
            .bundle_configs
            .insert(BUNDLE.into(), vec![self.timeline_card(cx)]);
    }
    fn timeline_read(&mut self, cx: &mut Context<Self>) {
        let mount = self.timeline.mount;
        cx.spawn(async move |owner, cx| {
            let result = rpc("settings/describe", json!({})).await;
            let _ = owner.update(cx, |page, cx| {
                if page.timeline.mount != mount {
                    return;
                }
                page.timeline.loading = false;
                if let Ok(describe) = result {
                    page.apply_settings_describe(&describe, cx);
                } else {
                    page.timeline.publish(None);
                }
                cx.notify();
            });
        })
        .detach();
    }
    /// A plugin that was just switched on tells of its settings only once it
    /// has started, which may be after the page has read them.
    pub(in crate::app) fn timeline_settings_updated(&mut self, ns: Option<&str>, cx: &mut Context<Self>) {
        if self.timeline.mounted && ns == Some(NS) {
            self.timeline_read(cx);
        }
    }
    fn timeline_save(&mut self, cx: &mut Context<Self>) {
        let Some(args) = self.timeline.begin(self.settings_writable) else {
            return;
        };
        let mount = self.timeline.mount;
        let revision = args["expectedRevision"].as_u64();
        cx.spawn(async move |owner, cx| {
            let result = rpc("settings/mutate", args).await;
            // Never log rejected settings (including free-form prompts). A refusal
            // refreshes the mirror, but the staged form retains its original revision.
            let accepted = result
                .ok()
                .filter(|v| Form::read(v).is_some_and(|f| Some(f.revision) >= revision));
            let refresh = if accepted.is_none() {
                rpc("settings/describe", json!({})).await.ok()
            } else {
                None
            };
            let _ = owner.update(cx, |page, cx| {
                if page.timeline.mount != mount || !page.timeline.saving {
                    return;
                }
                if let Some(view) = &accepted {
                    page.accept_settings_namespace(view, cx);
                } else if let Some(describe) = refresh {
                    page.apply_settings_describe(&describe, cx);
                } else {
                    page.timeline.publish(None);
                }
                page.timeline.finish(mount, accepted.is_some());
                cx.notify();
            });
        })
        .detach();
    }
    fn timeline_inputs(&mut self, cx: &mut Context<Self>) {
        if !self.timeline.writable(self.settings_writable) {
            self.timeline.inputs.clear();
            return;
        }
        let selected = self.timeline.selected.map_or(Field::Summary, Field::Prompt);
        let count = self.timeline.current().map_or(0, |f| f.levels.len());
        for field in [Field::Reminder, Field::Task, selected]
            .into_iter()
            .chain((0..count).map(Field::Period))
        {
            let Some(text) = self.timeline.current().and_then(|f| f.text(field)) else {
                continue;
            };
            if self
                .timeline
                .inputs
                .get(&field)
                .is_some_and(|input| input.editor.read(cx).draft().text() == text)
            {
                continue;
            }
            let scroll = ScrollHandle::new();
            let placeholder = if matches!(field, Field::Prompt(_)) {
                t(self.locale, "levelPromptPlaceholder")
            } else {
                ""
            };
            let editor = cx.new(|cx| {
                let mut input = ComposerInput::new(Draft::new(text), placeholder, cx);
                input.inherit_text_size();
                input.follow_caret(scroll.clone());
                input.set_can_submit(|_| true);
                input
            });
            let subscription = cx.subscribe(&editor, move |page, editor, event, cx| {
                if !page.timeline.writable(page.settings_writable)
                    || page
                        .timeline
                        .inputs
                        .get(&field)
                        .is_none_or(|i| i.editor.entity_id() != editor.entity_id())
                {
                    return;
                }
                match event {
                    ComposerInputEvent::Submit { .. } => {
                        if field.multiline() {
                            editor.update(cx, |input, cx| input.insert_text("\n", cx));
                        }
                    }
                    ComposerInputEvent::DraftChanged => {
                        let mut text = editor.read(cx).draft().text().to_owned();
                        if field.multiline() && text.encode_utf16().count() > PROMPT_LIMIT {
                            let mut units = 0;
                            let end = text
                                .char_indices()
                                .find_map(|(i, ch)| {
                                    units += ch.len_utf16();
                                    (units > PROMPT_LIMIT).then_some(i)
                                })
                                .unwrap_or(text.len());
                            text.truncate(end);
                            editor.update(cx, |input, cx| input.set_draft(Draft::new(&text), cx));
                        }
                        if page.timeline.current().and_then(|f| f.text(field))
                            != Some(text.as_str())
                            && let Some(form) = page.timeline.edit(page.settings_writable)
                        {
                            form.write(field, text);
                            cx.notify();
                        }
                    }
                }
            });
            self.timeline.inputs.insert(
                field,
                Input {
                    editor,
                    _subscription: subscription,
                    scroll,
                },
            );
        }
    }
    fn timeline_input(&self, field: Field, cx: &App) -> Div {
        let p = cx.theme().palette;
        let text = self
            .timeline
            .current()
            .and_then(|f| f.text(field))
            .unwrap_or_default();
        let mut body = div()
            .id(SharedString::from(format!("timeline-{field:?}")))
            .w_full()
            .min_w_0()
            .h(px(match field {
                Field::Task => 120.,
                _ if field.multiline() => 260.,
                _ => 34.,
            }))
            .px(px(if field.multiline() { 16. } else { 8. }))
            .py(px(if field.multiline() { 14. } else { 6. }))
            .border(px(0.5))
            .border_color(p.alias_border_l4)
            .bg(p.alias_bg_base)
            .rounded(px(radius::MD))
            .overflow_y_scroll();
        if let Some(input) = self.timeline.inputs.get(&field) {
            body = body.track_scroll(&input.scroll).child(input.editor.clone());
        } else {
            body = body.opacity(0.7).child(text.to_owned());
        }
        let mut field_box = div().min_w_0().flex().flex_col().gap(px(4.)).child(body);
        if field.multiline() {
            field_box = field_box.child(
                note(
                    format!(
                        "{} / {}",
                        prompt_count(self.locale, text.encode_utf16().count()),
                        prompt_count(self.locale, PROMPT_LIMIT)
                    ),
                    cx,
                )
                .flex()
                .justify_end(),
            );
        }
        field_box
    }
    fn timeline_choice(
        &self,
        choice: Choice,
        selected: &str,
        items: Vec<(&'static str, &'static str)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let enabled = self.timeline.writable(self.settings_writable);
        let label = items
            .iter()
            .find(|(id, _)| *id == selected)
            .map(|(_, text)| *text)
            .unwrap_or("");
        let anchor = div()
            .id(SharedString::from(format!("timeline-{choice:?}")))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .px(px(10.))
            .h(px(32.))
            .rounded(px(radius::MD))
            .border(px(0.5))
            .border_color(cx.theme().palette.alias_border_l4)
            .flex_grow()
            .child(label)
            .child(icon("chevron-down-outline").size(12.))
            .when(!enabled, |el| el.opacity(0.5))
            .when(enabled, |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.timeline.menu = (page.timeline.menu != Some(choice)).then_some(choice);
                        cx.notify();
                    }))
            });
        let close = cx.weak_entity();
        let select = cx.weak_entity();
        Menu::new(
            enabled && self.timeline.menu == Some(choice),
            anchor.into_any_element(),
            move |_, cx| {
                let _ = close.update(cx, |page, cx| {
                    page.timeline.menu = None;
                    cx.notify();
                });
            },
        )
        .compact(true)
        .portal(true)
        .items(
            items
                .into_iter()
                .map(|(id, label)| MenuEntry::from(MenuItem::new(id, label)))
                .collect::<Vec<_>>(),
        )
        .selected_id(Some(selected))
        .on_select(move |id, _, cx| {
            let _ = select.update(cx, |page, cx| {
                page.timeline.choose(page.settings_writable, choice, id);
                cx.notify();
            });
        })
        .into_any_element()
    }
    fn timeline_switch(
        &self,
        title: &'static str,
        hint: &'static str,
        checked: bool,
        set: fn(&mut Config, bool),
        cx: &mut Context<Self>,
    ) -> Div {
        let owner = cx.weak_entity();
        let change = move |next: bool, _: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |page, cx| {
                if let Some(f) = page.timeline.edit(page.settings_writable) {
                    set(&mut f.config, next);
                    cx.notify();
                }
            });
        };
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(label(self.locale, title, hint, cx))
            .child(div().h(px(34.)).flex().items_center().child(switch(
                title,
                checked,
                self.timeline
                    .writable(self.settings_writable)
                    .then_some(change),
                cx,
            )))
    }
    fn timeline_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.timeline;
        let locale = self.locale;
        let tr = |id: &str| t(locale, id);
        let p = cx.theme().palette;
        let writable = state.writable(self.settings_writable);
        let form = state.current();
        let problem = form.and_then(Form::problem);
        let status = state.message.unwrap_or(if state.draft.is_some() {
            "unsaved"
        } else {
            "upToDate"
        });
        let header = row().flex_wrap().pb(px(20.)).child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(16.))
                .child(tr("settings")),
        );
        let mut saving = div().flex().items_center().gap(px(10.));
        if form.is_some() {
            saving = saving.child(note(tr(status), cx).when(status == "saveFailed", |el| {
                el.text_color(p.alias_state_error_primary)
            }));
        }
        if state.draft.is_some() {
            saving = saving.child(action(
                "timeline-discard",
                tr("discard"),
                !state.saving,
                false,
                cx,
                |page, _| page.timeline.discard(),
            ));
        }
        saving = saving.child(action(
            "timeline-save",
            tr(if state.saving { "saving" } else { "save" }),
            writable && state.draft.is_some() && problem.is_none(),
            true,
            cx,
            |page, cx| page.timeline_save(cx),
        ));
        let mut body = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(14.))
            .line_height(px(20.))
            .child(header.child(saving));
        if state.loading || state.accepted.is_none() {
            body = body.child(note(
                tr(if state.loading {
                    "loading"
                } else {
                    "settingsUnavailable"
                }),
                cx,
            ));
        }
        let Some(form) = form else {
            return body.into_any_element();
        };
        let config = &form.config;
        let languages = LANGUAGES
            .into_iter()
            .map(|lang| match lang.fixed() {
                Some(fixed) => (fixed.as_str(), fixed.label()),
                None if lang == Language::Ui => ("ui", tr("followAppLanguage")),
                None => ("chat", tr("followChatLanguage")),
            })
            .collect();
        let language = serde_json::to_value(config.language).unwrap_or_default();
        let general = section(tr("general"), cx).child(
            columns()
                .child(
                    column("timeline-language")
                        .child(label(locale, "language", "languageHint", cx))
                        .child(self.timeline_choice(
                            Choice::Language,
                            language.as_str().unwrap_or_default(),
                            languages,
                            cx,
                        )),
                )
                .child(
                    column("timeline-decimals")
                        .child(label(locale, "progressDecimals", "progressDecimalsHint", cx))
                        .child(self.timeline_choice(
                            Choice::Decimals,
                            &config.progress_decimals.to_string(),
                            vec![("0", "0"), ("1", "1"), ("2", "2"), ("3", "3")],
                            cx,
                        )),
                )
                .child(column("timeline-segmented").child(self.timeline_switch(
                    "segmentedProgress",
                    "segmentedProgressHint",
                    config.segmented_progress,
                    |c, on| c.segmented_progress = on,
                    cx,
                ))),
        );
        let tracking = section(tr("taskTracking"), cx).child(
            columns()
                .child(column("timeline-todo").child(self.timeline_switch(
                    "replaceTodo",
                    "replaceTodoHint",
                    !config.allow_todo,
                    |c, on| c.allow_todo = !on,
                    cx,
                )))
                .child(column("timeline-sidebar").child(self.timeline_switch(
                    "autoOpenSidebar",
                    "autoOpenSidebarHint",
                    config.auto_open_sidebar,
                    |c, on| c.auto_open_sidebar = on,
                    cx,
                )))
                .child(
                    column("timeline-reminder")
                        .child(label(locale, "reminderIterations", "reminderHint", cx))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(self.timeline_input(Field::Reminder, cx).w(px(110.)))
                                .child(tr("iterations")),
                        ),
                ),
        );
        body = body.child(general).child(tracking);
        if let Some(error) = problem {
            body = body.child(note(tr(error), cx).text_color(p.alias_state_error_primary));
        }
        if !self.settings_writable && state.accepted.is_some() {
            body = body.child(note(tr("settingsReadOnly"), cx));
        }
        let selected = state.selected.filter(|i| *i < form.levels.len());
        let global = div()
            .id("timeline-global")
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(16.))
            .py(px(14.))
            .rounded(px(radius::MD))
            .border(px(1.))
            .border_color(p.alias_border_l3)
            .when(selected.is_none(), |el| {
                el.bg(p.alias_bg_layer_2)
                    .border_color(p.alias_state_business_primary)
            })
            .on_click(cx.listener(|page, _, _, cx| {
                page.timeline.selected = None;
                cx.notify();
            }))
            .child(div().font_weight(FontWeight::MEDIUM).child(tr("globalPrompt")))
            .child(note(tr("globalPromptHint"), cx));
        let colors = [
            p.alias_chart_messages,
            p.alias_state_success_primary,
            p.alias_state_business_primary,
            p.alias_state_warn_primary,
            p.alias_state_error_primary,
        ];
        let mut cards: Vec<Div> = Vec::new();
        for (i, level) in form.levels.iter().enumerate() {
            let color = colors[i % colors.len()];
            let removable = writable && form.levels.len() > 1;
            let choice = div()
                .id(SharedString::from(format!("timeline-level-{i}")))
                .tab_index(0)
                .cursor_pointer()
                .flex_1()
                .min_w(px(72.))
                .flex()
                .items_center()
                .gap(px(8.))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.timeline.selected = Some(i);
                    cx.notify();
                }))
                .child(
                    div()
                        .size(px(28.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border(px(0.5))
                        .border_color(gpui::Hsla::from(color).opacity(0.55))
                        .bg(gpui::Hsla::from(color).opacity(0.1))
                        .text_size(px(11.))
                        .child((i + 1).to_string()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child(format_period(level.ms())),
                        )
                        .child(note(format!("{} {}", tr("level"), i + 1), cx)),
                );
            let remove = div()
                .id(SharedString::from(format!("timeline-remove-{i}")))
                .size(px(30.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::SM))
                .child(icon("trash-outline").size(16.).color(p.alias_state_error_primary))
                .when(!removable, |el| el.opacity(0.4))
                .when(removable, |el| {
                    el.tab_index(0)
                        .cursor_pointer()
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.timeline.remove(page.settings_writable, i);
                            cx.notify();
                        }))
                });
            cards.push(
                div()
                    .debug_selector(move || format!("timeline-level-card-{i}"))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_h(px(72.))
                    .p(px(12.))
                    .rounded(px(radius::MD))
                    .border(px(1.))
                    .border_color(p.alias_border_l3)
                    .when(selected == Some(i), |el| {
                        el.bg(p.alias_bg_layer_1).border_color(color)
                    })
                    .child(choice)
                    .child(self.timeline_input(Field::Period(i), cx).w(px(70.)).flex_none())
                    .child(div().w(px(90.)).flex_none().child(self.timeline_choice(
                        Choice::Unit(i),
                        if level.hours { "hour" } else { "minute" },
                        vec![("minute", tr("minutes")), ("hour", tr("hours"))],
                        cx,
                    )))
                    .child(remove),
            );
        }
        let addable = writable && form.can_add();
        cards.push(
            div().child(
                div()
                    .id("timeline-add")
                    .h(px(72.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::MD))
                    .border(px(1.5))
                    .border_dashed()
                    .border_color(p.alias_border_l3)
                    .child(icon("plus-outline").size(20.).color(p.alias_label_secondary))
                    .when(!addable, |el| el.opacity(0.4))
                    .when(addable, |el| {
                        el.tab_index(0)
                            .cursor_pointer()
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.timeline.add(page.settings_writable);
                                cx.notify();
                            }))
                    }),
            ),
        );
        // Two cards a row, as long as both have room.
        let mut levels = div().flex().flex_col().gap(px(4.));
        // The basis counts a card's padding, so that all are as wide as each other.
        let share = |card: Div| card.flex_1().flex_basis(px(310.)).min_w(px(310.));
        let mut cards = cards.into_iter();
        while let Some(first) = cards.next() {
            let second = cards.next().unwrap_or_else(div);
            levels = levels.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .child(share(first))
                    .child(share(second)),
            );
        }
        let prompt = selected.map_or(Field::Summary, Field::Prompt);
        let title = selected.map_or_else(
            || tr("globalPrompt").to_owned(),
            |i| {
                format!(
                    "{} {}",
                    copy::translate(
                        locale.code(),
                        "levelSummary",
                        &[
                            ("level", &(i + 1).to_string()),
                            ("period", &format_period(form.levels[i].ms()))
                        ]
                    ),
                    tr("levelPrompt")
                )
            },
        );
        let reset = div()
            .relative()
            .child(action(
                "timeline-reset-summary",
                tr("resetPrompt"),
                writable,
                false,
                cx,
                move |page, _| {
                    if let Some(form) = page.timeline.edit(page.settings_writable) {
                        form.write(
                            prompt,
                            if selected.is_some() {
                                String::new()
                            } else {
                                default_summary_prompt()
                            },
                        );
                    }
                },
            ))
            .when(selected.is_some(), |el| {
                el.child(dsh_ui_prelude::hint::hint(
                    "timeline-reset-level",
                    tr("resetLevelHint"),
                    dsh_ui_prelude::hint::Side::Top,
                ))
            });
        let reports = section(tr("progressReports"), cx)
            .child(self.timeline_switch(
                "reportsEnabled",
                "reportsEnabledHint",
                config.reports_enabled,
                |c, on| c.reports_enabled = on,
                cx,
            ))
            .child(label(locale, "hierarchy", "hierarchyHint", cx))
            .child(global)
            .child(levels)
            .child(
                row()
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .child(reset),
            )
            .child(note(
                tr(if selected.is_some() {
                    "rollupPromptHint"
                } else {
                    "basePromptHint"
                }),
                cx,
            ))
            .child(self.timeline_input(prompt, cx));
        let task = section("", cx)
            .child(row().child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(16.))
                    .child(tr("taskPrompt")),
            ).child(action(
                "timeline-reset-task",
                tr("resetPrompt"),
                writable,
                false,
                cx,
                |page, _| {
                    if let Some(form) = page.timeline.edit(page.settings_writable) {
                        form.config.task_prompt = default_task_prompt();
                    }
                },
            )))
            .child(note(tr("taskPromptHint"), cx))
            .child(self.timeline_input(Field::Task, cx));
        body.child(reports).child(task).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot(revision: u64, value: Value) -> Value {
        json!({"ns":NS,"revision":revision,"value":value})
    }
    #[test]
    fn prompt_counts_use_ui_locale_not_generation_language() {
        assert_eq!(prompt_count(Locale::Fr, PROMPT_LIMIT), "32\u{202f}768");
        assert_eq!(prompt_count(Locale::En, PROMPT_LIMIT), "32,768");
        assert_eq!(prompt_count(Locale::De, 1003), "1.003");
        assert_eq!(prompt_count(Locale::Es, 1003), "1003");
        for locale in Locale::ALL {
            for label in [
                "period",
                "resetLevelHint",
                "reminderHint",
                "levelPromptPlaceholder",
                "settingsReadOnly",
                "saveFailed",
            ] {
                assert!(!t(locale, label).is_empty());
            }
        }
    }
    fn ready() -> Settings {
        let mut state = Settings {
            mounted: true,
            ..Default::default()
        };
        state.publish(Some(&snapshot(7,json!({"intervalMs":60000,"rollupFactors":[1.5,2.5],"levelPrompts":["base","second"],"maxTasks":50}))));
        state
    }
    #[test]
    fn settings_payload_projects_twelve_fields_and_preserves_fractional_ratios() {
        let mut state = ready();
        let f = state.edit(true).unwrap();
        assert_eq!(f.periods(), [60000., 90000., 225000.]);
        f.config.allow_todo = true;
        f.config.reminder_iterations = 2;
        f.reminder = "19".into();
        f.config.task_prompt = "a\nb".into();
        f.config.summary_prompt = "global".into();
        state.choose(true, Choice::Language, "zh-CN");
        state.choose(true, Choice::Decimals, "0");
        let args = state.begin(true).unwrap();
        assert_eq!(args["ns"], "timeline-experimental");
        assert_eq!(args["expectedRevision"], 7);
        let ops = args["ops"].as_array().unwrap();
        assert_eq!(ops.len(), 12);
        for (op, name) in ops.iter().zip(FIELDS) {
            assert_eq!(op["op"], "set");
            assert_eq!(op["path"], json!([name]));
        }
        assert_eq!(ops[1]["value"].as_f64(), Some(60000.));
        assert_eq!(ops[2]["value"], json!([1.5, 2.5]));
        assert_eq!(ops[3]["value"], "zh-CN");
        assert_eq!(ops[4]["value"], 0);
        assert_eq!(ops[6]["value"], true);
        assert_eq!(ops[8]["value"], 19);
        assert_eq!(ops[9]["value"], "a\nb");
        assert_eq!(ops[10]["value"], "global");
        assert_eq!(ops[11]["value"], json!(["base", "second", ""]));
    }
    #[test]
    fn refusal_and_recovery_keep_draft_and_first_edit_revision_until_discard() {
        let mut state = ready();
        state.edit(true).unwrap().config.task_prompt = "local".into();
        state.publish(Some(&snapshot(8, json!({"taskPrompt":"external"}))));
        assert_eq!(state.begin(true).unwrap()["expectedRevision"], 7);
        assert!(state.begin(true).is_none());
        assert!(state.edit(true).is_none());
        state.discard();
        assert!(state.draft.is_some());
        state.finish(state.mount, false);
        assert_eq!(state.message, Some("saveFailed"));
        assert_eq!(state.current().unwrap().config.task_prompt, "local");
        state.edit(true).unwrap().config.reports_enabled = false;
        assert_eq!(state.begin(true).unwrap()["expectedRevision"], 7);
        state.finish(state.mount, false);
        state.discard();
        assert_eq!(state.current().unwrap().config.task_prompt, "external");
        assert!(state.draft.is_none() && state.message.is_none());
    }
    #[test]
    fn readiness_writability_and_late_responses_cannot_authorize_new_edits() {
        let mut state = ready();
        assert!(state.begin(true).is_none());
        assert!(state.edit(false).is_none());
        state.loading = true;
        assert!(state.edit(true).is_none());
        state.loading = false;
        state.edit(true).unwrap().config.auto_open_sidebar = false;
        state.publish(None);
        assert!(state.begin(true).is_none() && state.draft.is_some());
        state.publish(Some(&json!({"ns":NS,"value":{}})));
        assert!(!state.writable(true));
        state.publish(Some(&snapshot(8, json!({}))));
        state.publish(Some(&snapshot(5, json!({}))));
        assert_eq!(state.accepted.as_ref().unwrap().revision, 8);
        assert!(state.begin(false).is_none());
        let mount = state.mount;
        state.begin(true).unwrap();
        state.unmount();
        state.mounted = true;
        state.publish(Some(&snapshot(9, json!({}))));
        state.edit(true).unwrap().config.allow_todo = true;
        state.begin(true).unwrap();
        state.finish(mount, true);
        assert!(state.saving && state.draft.is_some());
        state.finish(state.mount, true);
        assert!(!state.saving && state.draft.is_none());
        assert_eq!(state.message, Some("saved"));
    }
    #[test]
    fn cadence_units_add_remove_and_per_level_prompts_stay_aligned() {
        let mut state = ready();
        state.choose(true, Choice::Unit(1), "hour");
        assert!(state.draft.is_none());
        assert_eq!(state.current().unwrap().levels[1].ms(), 90000.);
        state.selected = Some(1);
        state.remove(true, 0);
        assert_eq!(state.selected, Some(0));
        assert_eq!(state.current().unwrap().levels[0].prompt, "second");
        state.remove(true, 0);
        state.remove(true, 0);
        assert_eq!(state.selected, None);
        assert_eq!(state.current().unwrap().levels.len(), 1);
        for _ in 0..6 {
            state.add(true);
        }
        assert_eq!(state.current().unwrap().levels.len(), 5);
        assert_eq!(state.selected, Some(4));
        assert_eq!(state.current().unwrap().levels[4].ms(), 3600000.);
        state.discard();
        state.edit(true).unwrap().levels[1].text = "0.001".into();
        assert!(state.begin(true).is_none());
    }
    #[test]
    fn malformed_reminders_duplicate_levels_and_blank_or_oversize_prompts_block_save() {
        let mut state = ready();
        let form = state.edit(true).unwrap();
        for invalid in ["", "0", "-1", "0.1", "9007199254740992", "NaN"] {
            form.reminder = invalid.into();
            assert_eq!(form.problem(), Some("invalidReminder"));
        }
        form.reminder = "9007199254740991".into();
        assert!(form.problem().is_none());
        form.levels[1].text = "1".into();
        assert!(form.request().is_none());
        form.levels[1].text = "1.5".into();
        form.config.summary_prompt = "  \n".into();
        assert!(form.request().is_none());
        form.config.summary_prompt = "ok".into();
        form.levels[0].prompt = "🙂".repeat(PROMPT_LIMIT / 2);
        assert!(form.request().is_some());
        form.levels[0].prompt.push('x');
        assert!(form.request().is_none());
        form.levels[0].prompt.clear();
        form.levels[2] = Level::new(HISTORY_MS, String::new());
        assert!(!form.can_add());
        form.levels[2] = Level::new(HISTORY_MS + 1., String::new());
        assert!(form.request().is_none());
    }
}
