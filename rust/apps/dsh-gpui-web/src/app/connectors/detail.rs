//! A custom MCP server's page: why it did not start, its account, form, connection
//! test and removal. A stored secret shows only as a placeholder; its editor takes
//! a replacement and lives exactly as long as the page.
use super::{
    server_page::probe_text,
    controller::{Controller, Probe, Server, Status},
    fmt,
    form::{Draft, DraftRow, from_entry, validate},
    t,
};
use dsh_client_ui_primitives::units::{
    u131a::render::{ModalProps, RiskConfirmationProps, UiAction, modal, risk_confirmation},
    u131b::controls::{SegmentedTab, segmented_control},
    u146c::{ButtonSize, ButtonVariant, TextInput, TextInputEvent, button, checkbox, input},
};
use dsh_client_ui_settings_models::units::u150a::MaskedInput;
use dsh_ui_prelude::{
    ActiveTheme,
    components::hairline,
    hint::{Side, hint},
    icon,
    metrics::radius,
};
use gpui::{
    AnyElement, App, Context, Div, Entity, EntityId, FontWeight, Pixels, Subscription, Window, div,
    prelude::*, px,
};
use std::rc::Rc;

mod add_dialog;
mod head;
#[cfg(test)]
mod saved_tests;

type Cx<'a> = Context<'a, Controller>;
struct Plain(Entity<TextInput>, #[allow(dead_code)] Subscription);
struct Private(Entity<MaskedInput>, #[allow(dead_code)] Subscription);

fn edited(owner: &mut Controller, cx: &mut Cx) {
    // What is typed after a save is kept when the saved entry is read back.
    if let Some(detail) = &mut owner.detail {
        detail.sent = None;
    }
    owner.invalidate_launch();
    cx.notify();
}
impl Plain {
    fn new(value: &str, placeholder: String, window: &mut Window, cx: &mut Cx) -> Self {
        let field = cx.new(|cx| {
            let mut field = TextInput::new(value, 14., window, cx);
            field.placeholder = placeholder;
            field
        });
        let watch = cx.subscribe(&field, |owner, _, event, cx| {
            if matches!(event, TextInputEvent::Changed) {
                edited(owner, cx);
            }
        });
        Self(field, watch)
    }
    fn text(&self, cx: &App) -> String {
        self.0.read(cx).value().to_owned()
    }
    fn view(&self, window: &mut Window, cx: &mut App) -> gpui::Stateful<Div> {
        div()
            .id(("connector-input", self.0.entity_id()))
            .flex_1()
            .min_w_0()
            .child(input(self.0.clone(), None, window, cx))
    }
}
impl Private {
    fn new(placeholder: String, window: &mut Window, cx: &mut Cx) -> Self {
        let field = cx.new(|cx| MaskedInput::new(placeholder, window, cx));
        let watch = cx.subscribe(&field, |owner, _, _, cx| edited(owner, cx));
        Self(field, watch)
    }
    // Validation asks only about presence. Never put replacement text in the
    // render pass, comparison state, modal captures, or validation messages.
    fn read(&self, write: bool, cx: &App) -> String {
        let field = self.0.read(cx);
        if write {
            field.replacement(cx).to_owned()
        } else if field.has_value(cx) {
            "•".into()
        } else {
            String::new()
        }
    }
}

enum RowValue {
    Plain(Plain),
    Masked(Private),
}
struct Pair {
    name: Plain,
    value: RowValue,
    reference: Option<String>,
}
impl Pair {
    fn new(row: &DraftRow, lang: &str, window: &mut Window, cx: &mut Cx) -> Self {
        let label = |key| t(lang, key);
        let value = if !row.secret {
            RowValue::Plain(Plain::new(&row.value, label("form.rowValue"), window, cx))
        } else if row.r#ref.is_some() {
            RowValue::Masked(Private::new(label("form.storedSecret"), window, cx))
        } else {
            RowValue::Masked(Private::new(label("form.rowValue"), window, cx))
        };
        Self {
            name: Plain::new(&row.key, label("form.rowKey"), window, cx),
            value,
            reference: row.r#ref.clone(),
        }
    }
    fn private(&self) -> bool {
        matches!(self.value, RowValue::Masked(_))
    }
    /// The value starts empty in either mode, and a stored one is let go.
    fn change_mode(&mut self, private: bool, lang: &str, window: &mut Window, cx: &mut Cx) {
        if self.private() != private {
            let row = DraftRow {
                key: self.name.text(cx),
                secret: private,
                ..DraftRow::default()
            };
            let fresh = Self::new(&row, lang, window, cx);
            self.value = fresh.value;
            self.reference = None;
        }
    }
    fn row(&self, write: bool, cx: &App) -> DraftRow {
        DraftRow {
            key: self.name.text(cx),
            value: match &self.value {
                RowValue::Plain(field) => field.text(cx),
                RowValue::Masked(field) => field.read(write, cx),
            },
            secret: self.private(),
            r#ref: self.reference.clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Risk(bool),
    Remove,
}
#[derive(Clone, Copy)]
enum Group {
    Args,
    Env,
    Headers,
}

pub(super) struct Detail {
    id: Option<String>,
    token_ref: Option<String>,
    name: Plain,
    transport: String,
    command: Plain,
    args: Vec<Plain>,
    env: Vec<Pair>,
    cwd: Plain,
    url: Plain,
    auth: String,
    bearer: Private,
    client: Plain,
    scope: Plain,
    headers: Vec<Pair>,
    submitted: bool,
    dialog: Option<Dialog>,
    /// The form as it was last sent, secrets only marked.
    sent: Option<Draft>,
    /// The save is done and the entry is not read back yet.
    awaiting: bool,
    /// A list from after the save is here.
    reread: bool,
}
impl Detail {
    fn new(server: Option<&Server>, lang: &str, window: &mut Window, cx: &mut Cx) -> Self {
        let initial = stored(server);
        let mut plain = |value: &str| Plain::new(value, String::new(), window, cx);
        let name = plain(&initial.name);
        let command = plain(&initial.command);
        let args = initial.args.iter().map(|v| plain(v)).collect();
        let cwd = plain(&initial.cwd);
        let client = plain(&initial.client_id);
        let scope = plain(&initial.scope);
        let url = Plain::new(&initial.url, t(lang, "form.urlPlaceholder"), window, cx);
        let bearer = Private::new(
            if initial.token_ref.is_some() {
                t(lang, "form.storedSecret")
            } else {
                String::new()
            },
            window,
            cx,
        );
        let mut pairs = |rows: &[DraftRow]| {
            rows.iter()
                .map(|row| Pair::new(row, lang, window, cx))
                .collect::<Vec<_>>()
        };
        Self {
            id: server.map(|s| s.id.clone()),
            name,
            command,
            args,
            cwd,
            client,
            scope,
            url,
            bearer,
            env: pairs(&initial.env),
            headers: pairs(&initial.headers),
            auth: initial.auth,
            transport: initial.transport,
            token_ref: initial.token_ref,
            submitted: false,
            dialog: None,
            sent: None,
            awaiting: false,
            reread: false,
        }
    }
    pub(super) fn dismiss(&mut self) {
        self.dialog = None;
    }
    /// The save of this form is done.
    pub(super) fn saved(&mut self) {
        self.awaiting = true;
    }
    pub(super) fn listed(&mut self) {
        if self.awaiting {
            self.awaiting = false;
            self.reread = true;
        }
    }
    fn page(&self) -> EntityId {
        self.name.0.entity_id()
    }
    /// The draft as typed. Unless it is written, a replacement secret is only marked.
    fn draft(&self, write: bool, cx: &App) -> Draft {
        let rows = |pairs: &[Pair]| pairs.iter().map(|row| row.row(write, cx)).collect();
        Draft {
            name: self.name.text(cx),
            transport: self.transport.clone(),
            command: self.command.text(cx),
            cwd: self.cwd.text(cx),
            args: self.args.iter().map(|arg| arg.text(cx)).collect(),
            env: rows(&self.env),
            url: self.url.text(cx),
            headers: rows(&self.headers),
            auth: self.auth.clone(),
            token: self.bearer.read(write, cx),
            token_ref: self.token_ref.clone(),
            client_id: self.client.text(cx),
            scope: self.scope.text(cx),
        }
    }
    fn pairs(&mut self, group: Group) -> &mut Vec<Pair> {
        match group {
            Group::Env => &mut self.env,
            Group::Headers => &mut self.headers,
            Group::Args => unreachable!(),
        }
    }
}

/// The draft a saved server opens with; an empty one for a new server.
fn stored(server: Option<&Server>) -> Draft {
    server
        .and_then(|s| s.raw.as_ref().map(|raw| from_entry(&s.name, raw)))
        .unwrap_or_default()
}

/// Watches the width of the element it is added to, and keeps `flag` at whether
/// `test` holds for it. The page draws again when the answer changes.
fn watch_width(
    cx: &Cx,
    current: bool,
    flag: fn(&mut Controller) -> &mut bool,
    test: impl Fn(Pixels, &mut Window) -> bool + 'static,
) -> impl IntoElement {
    let owner = cx.weak_entity();
    gpui::canvas(
        move |bounds, window, cx| {
            let next = test(bounds.size.width, window);
            if next != current {
                cx.defer(move |cx| {
                    let _ = owner.update(cx, |this, cx| {
                        *flag(this) = next;
                        cx.notify();
                    });
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn needs_ack(transport: &str, state: Option<&str>) -> bool {
    transport == "stdio" && state != Some("off")
}
fn can_probe(state: &str, changed: bool, running: bool) -> bool {
    state == "on" && !changed && !running
}
fn can_remove(existing: bool, inherited: bool) -> bool {
    existing && !inherited
}

fn field(label: String, child: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(label),
        )
        .child(child)
}
/// Reject callbacks retained by the previous render during navigation.
fn action(
    cx: &Cx,
    page: EntityId,
    run: impl Fn(&mut Controller, &mut Window, &mut Cx) + 'static,
) -> UiAction {
    let owner = cx.weak_entity();
    Rc::new(move |window, cx| {
        let _ = owner.update(cx, |this, cx| {
            if this.detail.as_ref().is_some_and(|d| d.page() == page) {
                run(this, window, cx);
                cx.notify();
            }
        });
    })
}
impl Detail {
    fn segments(&self, transport: bool, lang: &str, cx: &Cx) -> Div {
        let (label, current, options): (_, _, &[(&str, &str)]) = if transport {
            (
                "form.transport",
                &self.transport,
                &[("stdio", "form.stdio"), ("streamable-http", "form.remote")],
            )
        } else {
            (
                "form.auth",
                &self.auth,
                &[
                    ("none", "form.authNone"),
                    ("token", "form.authToken"),
                    ("oauth", "form.authOAuth"),
                ],
            )
        };
        let items = options
            .iter()
            .map(|(v, key)| SegmentedTab::text(*v, t(lang, key), format!("server-{v}"), label))
            .collect();
        let owner = cx.weak_entity();
        let page = self.page();
        let changed = Rc::new(move |next: String, _: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |this, cx| {
                let Some(d) = this
                    .detail
                    .as_mut()
                    .filter(|d| d.page() == page && d.dialog.is_none())
                else {
                    return;
                };
                this.attempt += 1;
                if transport {
                    d.transport = next;
                } else {
                    d.auth = next;
                }
                cx.notify();
            });
        });
        let reduced = crate::platform::reduced_motion();
        let tabs = segmented_control(label, items, current, false, reduced, changed);
        field(t(lang, label), div().flex().child(tabs), cx)
    }
    fn group(&self, group: Group, lang: &str, window: &mut Window, cx: &mut Cx) -> Div {
        let (title, add, rows): (_, _, &[Pair]) = match group {
            Group::Args => ("form.args", "form.addArg", &[]),
            Group::Env => ("form.env", "form.addEnv", &self.env),
            Group::Headers => ("form.headers", "form.addHeader", &self.headers),
        };
        let p = cx.theme().palette;
        let page = self.page();
        let mut list = div().id(title).flex().flex_col().gap(px(8.)).min_w_0();
        let count = if matches!(group, Group::Args) {
            self.args.len()
        } else {
            rows.len()
        };
        for index in 0..count {
            let mut row = div().flex().items_center().gap(px(8.)).min_w_0();
            let id;
            if matches!(group, Group::Args) {
                let arg = &self.args[index];
                id = arg.0.entity_id();
                row = row.child(arg.view(window, cx));
            } else {
                let pair = &rows[index];
                id = pair.name.0.entity_id();
                let value = match &pair.value {
                    RowValue::Plain(v) => v.view(window, cx).into_any_element(),
                    RowValue::Masked(v) => v.0.clone().into_any_element(),
                };
                let owner = cx.weak_entity();
                let toggle = checkbox(
                    ("server-private", id),
                    pair.private(),
                    t(lang, "form.rowSecret"),
                    false,
                    false,
                    Rc::new(move |checked, window, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            let Some(d) = this
                                .detail
                                .as_mut()
                                .filter(|d| d.page() == page && d.dialog.is_none())
                            else {
                                return;
                            };
                            if let Some(pair) = d
                                .pairs(group)
                                .iter_mut()
                                .find(|p| p.name.0.entity_id() == id)
                            {
                                this.attempt += 1;
                                pair.change_mode(checked, &this.language, window, cx);
                                cx.notify();
                            }
                        });
                    }),
                    cx,
                );
                let mut wide = div().flex_1().min_w_0().child(value);
                wide.style().flex_grow = Some(1.5);
                row = row
                    .child(pair.name.view(window, cx))
                    .child(wide)
                    .child(toggle);
            }
            let remove = action(cx, page, move |this, _, cx| {
                let Some(d) = this.detail.as_mut().filter(|d| d.dialog.is_none()) else {
                    return;
                };
                this.attempt += 1;
                match group {
                    Group::Args => d.args.retain(|arg| arg.0.entity_id() != id),
                    _ => d.pairs(group).retain(|pair| pair.name.0.entity_id() != id),
                }
                cx.notify();
            });
            list = list.child(row.child(button(
                ("server-delete-row", id),
                "×",
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                None,
                false,
                Some(remove),
                cx,
            )));
        }
        let insert = action(cx, page, move |this, window, cx| {
            let Some(d) = this.detail.as_mut().filter(|d| d.dialog.is_none()) else {
                return;
            };
            this.attempt += 1;
            match group {
                Group::Args => d.args.push(Plain::new("", String::new(), window, cx)),
                _ => {
                    d.pairs(group)
                        .push(Pair::new(&DraftRow::default(), &this.language, window, cx))
                }
            }
        });
        list = list.child(
            button(
                add,
                t(lang, add),
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                Some(icon("plus-outline").size(13.).into_any_element()),
                false,
                Some(insert),
                cx,
            )
            .h(px(32.))
            .rounded(px(radius::MD))
            .text_size(px(13.))
            .line_height(px(20.))
            .border(px(1.))
            .border_dashed()
            .border_color(p.alias_border_l3),
        );
        field(t(lang, title), list, cx)
    }
    fn fields(&self, lang: &str, window: &mut Window, cx: &mut Cx) -> Div {
        let name = if self.id.is_none() {
            self.name.view(window, cx).into_any_element()
        } else {
            let p = cx.theme().palette;
            div()
                .h(px(32.))
                .flex()
                .items_center()
                .px(px(8.))
                .rounded(px(radius::MD))
                .border(hairline())
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_layer_1)
                .opacity(0.6)
                .child(self.name.text(cx))
                .into_any_element()
        };
        let mut form = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(12.))
            .child(field(t(lang, "form.name"), name, cx))
            .child(self.segments(true, lang, cx));
        if self.transport == "stdio" {
            form = form
                .child(field(
                    t(lang, "form.command"),
                    self.command.view(window, cx),
                    cx,
                ))
                .child(self.group(Group::Args, lang, window, cx))
                .child(self.group(Group::Env, lang, window, cx))
                .child(field(t(lang, "form.cwd"), self.cwd.view(window, cx), cx));
        } else {
            form = form
                .child(field(t(lang, "form.url"), self.url.view(window, cx), cx))
                .child(self.segments(false, lang, cx));
            if self.auth == "token" {
                form = form.child(field(t(lang, "form.token"), self.bearer.0.clone(), cx));
            }
            if self.auth == "oauth" {
                form = form
                    .child(field(
                        t(lang, "form.clientId"),
                        self.client.view(window, cx),
                        cx,
                    ))
                    .child(field(
                        t(lang, "form.scope"),
                        self.scope.view(window, cx),
                        cx,
                    ));
            }
            form = form.child(self.group(Group::Headers, lang, window, cx));
        }
        form
    }
}
impl Controller {
    fn detail_server(&self, id: Option<&str>) -> Option<&Server> {
        self.servers
            .iter()
            .find(|s| Some(s.id.as_str()) == id && s.raw.is_some())
    }
    fn detail_problems(&self, detail: &Detail, draft: &Draft) -> Vec<String> {
        let taken = self
            .servers
            .iter()
            .filter(|s| Some(&s.id) != detail.id.as_ref())
            .map(|s| s.name.clone())
            .collect::<Vec<_>>();
        validate(
            draft,
            &taken,
            self.detail_server(detail.id.as_deref())
                .and_then(|s| s.raw.as_ref()),
        )
    }
    fn detail_submit(&mut self, confirm: bool, cx: &mut Cx) {
        let Some(detail) = self.detail.as_mut().filter(|_| !self.saving) else {
            return;
        };
        if confirm && detail.dialog != Some(Dialog::Risk(true))
            || !confirm && detail.dialog.is_some()
        {
            return;
        }
        detail.submitted = true;
        detail.dialog = None;
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let check = detail.draft(false, cx);
        if !self.detail_problems(detail, &check).is_empty() {
            return;
        }
        // A save starts a new server and one that is switched on.
        let server = self.detail_server(detail.id.as_deref());
        if !confirm && needs_ack(&check.transport, server.map(|s| s.state.as_str())) {
            self.attempt += 1;
            if let Some(d) = &mut self.detail {
                d.dialog = Some(Dialog::Risk(false));
            }
            return;
        }
        let (id, write) = (detail.id.clone(), detail.draft(true, cx));
        if let Some(detail) = &mut self.detail {
            detail.sent = Some(check);
        }
        self.save(id, write, cx);
    }
    fn detail_probe(&mut self, cx: &mut Cx) {
        let Some(d) = self.detail.as_ref().filter(|d| d.dialog.is_none()) else {
            return;
        };
        let Some(s) = self.detail_server(d.id.as_deref()) else {
            return;
        };
        if can_probe(
            &s.state,
            d.draft(false, cx) != stored(Some(s)),
            matches!(self.probes.get(&s.name), Some(Probe::Running)),
        ) {
            self.probe(s.name.clone(), cx);
        }
    }
    fn detail_remove(&mut self, confirm: bool, cx: &mut Cx) {
        let Some(d) = &self.detail else { return };
        let Some(s) = self.detail_server(d.id.as_deref()) else {
            return;
        };
        if !can_remove(true, s.inherited) {
            return;
        }
        let id = s.id.clone();
        let Some(d) = &mut self.detail else { return };
        if confirm && d.dialog == Some(Dialog::Remove) {
            d.dialog = None;
            self.remove(id, cx);
        } else if !confirm && d.dialog.is_none() {
            self.attempt += 1;
            d.dialog = Some(Dialog::Remove);
        }
    }
    /// The form's fields, with what is wrong with them after a try to save.
    fn checked_fields(&self, d: &Detail, check: &Draft, window: &mut Window, cx: &mut Cx) -> Div {
        let lang = &self.language;
        let fields = d.fields(lang, window, cx);
        let problems = if d.submitted {
            self.detail_problems(d, check)
        } else {
            Vec::new()
        };
        if problems.is_empty() {
            return fields;
        }
        fields.child(
            div()
                .flex()
                .flex_col()
                .pl(px(18.))
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(cx.theme().palette.alias_state_error_primary)
                .children(problems.iter().map(|problem| {
                    div()
                        .relative()
                        .child(div().absolute().left(px(-12.)).child("•"))
                        .child(t(lang, &format!("problem.{problem}")))
                })),
        )
    }
    pub(super) fn detail_view(
        &mut self,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let lang = &self.language;
        let account = self.account_section.take();
        let mut root = div().flex().flex_col().min_w_0().gap(px(12.));
        if self.status == Status::Error || self.failure.is_some() {
            root = root.child(self.notices(cx));
        }
        if id.is_some() && self.detail_server(id).is_none() {
            self.detail = None;
            if self.status == Status::Ready {
                root = root.child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(p.alias_label_secondary)
                        .child(t(lang, "custom.gone")),
                );
            }
            return root.into_any_element();
        }
        // A saved form is filled again from the entry, which holds references where secrets were typed.
        if self
            .detail
            .as_ref()
            .is_some_and(|d| d.reread && d.sent.as_ref() == Some(&d.draft(false, cx)))
        {
            self.detail = None;
        }
        // An open form keeps what was typed while the list changes under it.
        if self.detail.as_ref().is_none_or(|d| d.id.as_deref() != id) {
            self.detail = Some(Detail::new(self.detail_server(id), lang, window, cx));
        }
        let Some(d) = &self.detail else {
            return root.into_any_element();
        };
        let server = self.detail_server(id);
        let page = d.page();
        let check = d.draft(false, cx);
        let header = match server {
            Some(s) => self.server_head(s, cx),
            None => div()
                .text_size(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(24.))
                .child(t(lang, "form.addTitle"))
                .into_any_element(),
        };
        let mut page_view = div()
            .flex()
            .flex_col()
            .min_w_0()
            .w_full()
            .max_w(px(640.))
            .gap(px(16.))
            .text_color(p.alias_label_primary)
            .child(header);
        if let Some(s) = server.filter(|s| s.state == "failed") {
            page_view = page_view.child(
                div()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(p.alias_state_error_primary)
                    .child(fmt(lang, "custom.failed", &[("message", &s.error)])),
            );
        }
        let fields = self.checked_fields(d, &check, window, cx);
        let narrow = self.narrow;
        let mut footer = div()
            .relative()
            .child(watch_width(
                cx,
                narrow,
                |this| &mut this.narrow,
                |width, _| width < px(600.),
            ))
            .flex()
            .items_center()
            .gap(px(12.))
            .pt(px(12.))
            .border_t(hairline())
            .border_color(p.alias_border_l3);
        if can_remove(server.is_some(), server.is_some_and(|s| s.inherited)) {
            let remove = t(lang, "custom.remove");
            footer = footer.child(
                button(
                    "server-remove",
                    div().when(!narrow, |label| label.child(remove.clone())),
                    ButtonVariant::DangerOutline,
                    ButtonSize::Md,
                    Some(icon("trash-outline").size(14.).into_any_element()),
                    false,
                    Some(action(cx, page, |this, _, cx| {
                        this.detail_remove(false, cx)
                    })),
                    cx,
                )
                .relative()
                .when(narrow, |b| b.w(px(36.)).px_0().gap_0())
                .child(hint("server-remove-tip", remove, Side::Top).delay(500)),
            );
        }
        let mut end = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_end()
            .gap(px(8.));
        if let Some(s) = server.filter(|s| s.state == "on") {
            let probe = self.probes.get(&s.name);
            if let Some(probe) = probe {
                let result = match probe {
                    Probe::Running => t(lang, "custom.probing"),
                    Probe::Passed { tools } => {
                        fmt(lang, "custom.probePassed", &[("count", &tools.to_string())])
                    }
                    Probe::Failed(message) => {
                        fmt(lang, "custom.probeFailed", &[("message", message)])
                    }
                    Probe::TimedOut => probe_text(lang, "timedOut").into(),
                };
                // The result takes one line whatever the server answered.
                let line = result.split_whitespace().collect::<Vec<_>>().join(" ");
                let text = gpui::SharedString::from(line.clone());
                end = end.child(
                    div()
                        .relative()
                        .flex_shrink()
                        .min_w_0()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(p.alias_label_tertiary)
                        .child(div().truncate().child(line))
                        .child(watch_width(
                            cx,
                            self.clipped,
                            |this| &mut this.clipped,
                            move |width, window| {
                                let run = window.text_style().to_run(text.len());
                                let natural = window
                                    .text_system()
                                    .shape_line(text.clone(), px(12.), &[run], None)
                                    .width;
                                natural > width + px(0.5)
                            },
                        ))
                        .when(self.clipped, |line| {
                            line.child(
                                hint("server-probe-result", result, Side::Top)
                                    .delay(200)
                                    .max_width(320.)
                                    .live(),
                            )
                        }),
                );
            }
            let running = matches!(probe, Some(Probe::Running));
            // A running test is stopped by the same button.
            let (label, enabled, press) = if running {
                let name = s.name.clone();
                let stop = action(cx, page, move |this, _, cx| this.stop_probe(&name, cx));
                (probe_text(lang, "stop").to_owned(), true, stop)
            } else {
                let key = if narrow {
                    "custom.probeShort"
                } else {
                    "custom.probe"
                };
                let enabled = can_probe(&s.state, check != stored(Some(s)), false);
                let test = action(cx, page, |this, _, cx| this.detail_probe(cx));
                (t(lang, key), enabled, test)
            };
            end = end.child(button(
                "server-probe",
                label,
                ButtonVariant::Outline,
                ButtonSize::Md,
                None,
                !enabled,
                Some(press),
                cx,
            ));
        }
        end = end.child(button(
            "server-save",
            t(lang, "form.save"),
            ButtonVariant::Primary,
            ButtonSize::Md,
            None,
            self.saving || d.awaiting && self.status == Status::Loading,
            Some(action(cx, page, |this, _, cx| {
                this.detail_submit(false, cx)
            })),
            cx,
        ));
        root.child(
            page_view
                .children(account)
                .child(fields)
                .child(footer.child(end)),
        )
        .into_any_element()
    }
    pub(super) fn detail_modal(&mut self, window: &mut Window, cx: &mut Cx) -> Option<AnyElement> {
        let d = self.detail.as_ref()?;
        let dialog = d.dialog?;
        let page = d.page();
        let lang = &self.language;
        let attempt = self.attempt;
        let cancel = action(cx, page, move |this, _, _| {
            if this.attempt == attempt {
                this.invalidate_launch();
            }
        });
        let focus = window.use_keyed_state("server-confirmation", cx, |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window);
            focus
        });
        let escape = cancel.clone();
        let panel = match dialog {
            Dialog::Risk(acknowledged) => {
                let owner = cx.weak_entity();
                risk_confirmation(
                    &RiskConfirmationProps {
                        title: t(lang, "stdio.title"),
                        description: fmt(
                            lang,
                            "stdio.body",
                            &[("command", d.command.0.read(cx).value().trim())],
                        ),
                        acknowledge_label: t(lang, "stdio.acknowledge"),
                        cancel_label: t(lang, "form.cancel"),
                        close_label: t(lang, "close"),
                        confirm_label: t(lang, "stdio.confirm"),
                        acknowledged,
                        disabled: self.saving,
                    },
                    Rc::new(move |next, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            if this.attempt == attempt
                                && let Some(d) = &mut this.detail
                                && d.page() == page
                                && matches!(d.dialog, Some(Dialog::Risk(_)))
                            {
                                d.dialog = Some(Dialog::Risk(next));
                                cx.notify();
                            }
                        });
                    }),
                    cancel,
                    action(cx, page, move |this, _, cx| {
                        if this.attempt == attempt {
                            this.detail_submit(true, cx)
                        }
                    }),
                    cx,
                )
            }
            Dialog::Remove => {
                let s = self.detail_server(d.id.as_deref())?;
                if s.inherited {
                    return None;
                }
                let footer = div()
                    .flex()
                    .gap(px(8.))
                    .child(button(
                        "remove-cancel",
                        t(lang, "form.cancel"),
                        ButtonVariant::Ghost,
                        ButtonSize::Md,
                        None,
                        false,
                        Some(cancel.clone()),
                        cx,
                    ))
                    .child(button(
                        "remove-confirm",
                        t(lang, "custom.remove"),
                        ButtonVariant::Danger,
                        ButtonSize::Md,
                        None,
                        false,
                        Some(action(cx, page, move |this, _, cx| {
                            if this.attempt == attempt {
                                this.detail_remove(true, cx)
                            }
                        })),
                        cx,
                    ));
                modal(
                    &ModalProps {
                        title: fmt(lang, "custom.removeTitle", &[("name", &s.name)]),
                        description: Some(t(lang, "custom.removeBody")),
                        close_label: Some(t(lang, "close")),
                        ..Default::default()
                    },
                    None,
                    Some(footer.into_any_element()),
                    cancel,
                    cx,
                )
            }
        };
        Some(
            panel
                .track_focus(focus.read(cx))
                .capture_key_down(move |event, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        escape(window, cx);
                    }
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn connector_actions_only_on_eligible_servers() {
        assert!(needs_ack("stdio", None));
        for state in ["on", "failed"] {
            assert!(needs_ack("stdio", Some(state)));
        }
        assert!(!needs_ack("stdio", Some("off")));
        assert!(!needs_ack("streamable-http", None));
        assert!(can_probe("on", false, false));
        assert!(!can_probe("on", true, false));
        assert!(!can_probe("on", false, true));
        assert!(!can_probe("off", false, false));
        assert!(!can_probe("failed", false, false));
        assert!(can_remove(true, false));
        assert!(!can_remove(true, true));
        assert!(!can_remove(false, false));
    }

    // The controller has no transport, so no save is ever confirmed here.
    #[gpui::test]
    fn an_open_form_keeps_what_was_typed_while_the_list_changes(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let controller = cx.new(|_| Controller::empty("en"));
            controller.update(cx, |this, cx| {
                this.status = Status::Ready;
                this.revision = "first".into();
                this.servers.push(Server {
                    id: "local".into(),
                    name: "sample".into(),
                    state: "on".into(),
                    error: String::new(),
                    raw: Some(json!({
                        "serverName":"sample", "transport":"stdio", "command":"docker",
                        "args":["run","-e","A=b"],
                        "env":{"MODE":"plain","KEY":"${credential:SAMPLE}"}
                    })),
                    inherited: false,
                });
                let _ = this.detail_view(Some("local"), window, cx);
                let d = this.detail.as_ref().unwrap();
                let page = d.page();
                let draft = d.draft(false, cx);
                assert!(draft == stored(this.servers.first()));
                assert_eq!(draft.args, ["run", "-e", "A=b"]);
                let env = |key: &str| draft.env.iter().find(|row| row.key == key).unwrap();
                assert_eq!(env("MODE").value, "plain");
                assert!(env("KEY").secret && env("KEY").value.is_empty());
                assert_eq!(env("KEY").r#ref.as_deref(), Some("SAMPLE"));

                this.detail_submit(false, cx);
                let dialog = |this: &Controller| this.detail.as_ref().unwrap().dialog;
                assert!(matches!(dialog(this), Some(Dialog::Risk(false))));
                this.detail_submit(true, cx);
                assert!(!this.saving);

                // A failed stream or a new list leaves the page and its question.
                for status in [Status::Error, Status::Loading, Status::Ready] {
                    this.status = status;
                    let _ = this.detail_view(Some("local"), window, cx);
                }
                this.revision = "changed".into();
                let _ = this.detail_view(Some("local"), window, cx);
                assert_eq!(this.detail.as_ref().unwrap().page(), page);
                assert!(dialog(this).is_some());

                this.detail.as_mut().unwrap().dismiss();
                this.servers[0].inherited = true;
                this.detail_remove(false, cx);
                assert!(dialog(this).is_none());
                this.servers.clear();
                let _ = this.detail_view(Some("local"), window, cx);
                assert!(this.detail.is_none());
                let _ = this.detail_view(None, window, cx);
                this.detail_submit(false, cx);
                let draft = this.detail.as_ref().unwrap();
                assert!(draft.submitted && draft.dialog.is_none() && !this.saving);
            });
        });
    }
}
