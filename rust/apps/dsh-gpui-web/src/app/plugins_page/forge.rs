//! Native `plugins.row.config` seats for the forge providers and worktrees.
//! Keep accepted values in the page mirror; only the mounted row owns edits,
//! input, a provider stream and readiness reads.
use super::super::forge_panel::{BUNDLE, ForgeCopy};
use super::*;
use dsh_client_ui_primitives::units::{
    u129a::switch,
    u131b::{StateDotAppearance, StateDotState, state_dot},
    u146c::atoms::{ButtonSize, ButtonVariant, button},
};
use dsh_experimental_client_ui_forge::units::u044::types::{
    ForgeReadiness, ForgeReadinessState as Status,
};
use dsh_ui_prelude::hint::{Side, hint};
use gpui::{FontWeight, div};

pub(super) const GITHUB: &str = "forge-github";
pub(super) const GITLAB: &str = "forge-gitlab";
pub(super) const WORKTREE: &str = "worktree";
const ROWS: [&str; 3] = [GITHUB, GITLAB, WORKTREE];
const INPUT: &str = "forge-host-add-input";

#[derive(Clone, Copy)]
struct Provider {
    family: &'static str,
    cli: &'static str,
    tool: &'static str,
    example: &'static str,
    noun: &'static str,
    other: &'static str,
    taken: &'static str,
}
fn provider(ns: &str) -> Option<Provider> {
    match ns {
        GITHUB => Some(Provider {
            family: "github",
            cli: "gh",
            tool: "GitHub CLI",
            example: "github.example.com",
            noun: "noun.pullRequest",
            other: GITLAB,
            taken: "hosts.taken.gitlab",
        }),
        GITLAB => Some(Provider {
            family: "gitlab",
            cli: "glab",
            tool: "GitLab CLI",
            example: "gitlab.example.com",
            noun: "noun.mergeRequest",
            other: GITHUB,
            taken: "hosts.taken.github",
        }),
        _ => None,
    }
}

fn typed_host(text: &str) -> String {
    let text = text.trim();
    if let Some((scheme, _)) = text.split_once("://")
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        && let Ok(url) = url::Url::parse(text)
    {
        return url[url::Position::BeforeHost..url::Position::AfterPort].to_lowercase();
    }
    text.to_lowercase()
}
fn valid_host(host: &str) -> bool {
    let name = if let Some((name, port)) = host.rsplit_once(':') {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        name
    } else {
        host
    };
    name.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

#[derive(Clone, Debug, PartialEq)]
enum Field {
    Hosts(Vec<String>),
    Retain(bool),
}
impl Field {
    fn hosts(&self) -> &[String] {
        match self {
            Self::Hosts(v) => v,
            _ => &[],
        }
    }
    fn operation(&self) -> Value {
        match self {
            Self::Hosts(hosts) => json!({"op":"set","path":["hosts"],"value":hosts}),
            Self::Retain(value) => json!({"op":"set","path":["retainOnArchive"],"value":value}),
        }
    }
}
#[derive(Default)]
struct Form {
    ns: &'static str,
    draft: Option<(Field, Option<u64>)>,
    saving: bool,
    failed: bool,
    problem: Option<SharedString>,
    explanation: Option<SharedString>,
    editor: Option<(Entity<ComposerInput>, Subscription)>,
    served: Vec<String>,
    listed: Vec<String>,
    readiness: HashMap<String, ForgeReadiness>,
    stream: Option<transport::Mux>,
    reads: Vec<gpui::Task<()>>,
}
#[derive(Default)]
pub(super) struct Settings {
    accepted: HashMap<String, (Field, Option<u64>)>,
    form: Form,
    mount: u64,
    stream: u64,
    check: u64,
}
impl Settings {
    pub(super) fn unmount(&mut self) {
        self.mount += 1;
        self.stream += 1;
        self.check += 1;
        self.form = Form::default();
    }
    pub(super) fn publish(&mut self, ns: &str, view: Option<&Value>) {
        let accepted = view.and_then(|view| {
            let (value, _, _, revision) = namespace_parts(view);
            let obj = value?.as_object()?;
            let field = if ns == WORKTREE {
                Field::Retain(
                    obj.get("retainOnArchive")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                )
            } else {
                Field::Hosts(serde_json::from_value(obj.get("hosts")?.clone()).ok()?)
            };
            Some((field, revision))
        });
        if let Some(pair) = accepted {
            if self
                .accepted
                .get(ns)
                .is_some_and(|current| current.1 > pair.1)
            {
                return;
            }
            self.accepted.insert(ns.into(), pair);
        } else {
            self.accepted.remove(ns);
        }
    }
    fn saved(&self) -> Option<&Field> {
        self.accepted.get(self.form.ns).map(|p| &p.0)
    }
    fn current(&self) -> Option<&Field> {
        self.saved()
            .map(|saved| self.form.draft.as_ref().map_or(saved, |p| &p.0))
    }
    fn dirty(&self) -> bool {
        self.current() != self.saved()
    }
    fn stage(&mut self, value: Field) {
        if self.form.saving {
            return;
        }
        let Some((saved, revision)) = self.accepted.get(self.form.ns) else {
            return;
        };
        let first = self.form.draft.as_ref().map_or(*revision, |p| p.1);
        self.form.draft = (&value != saved).then_some((value, first));
        self.form.failed = false;
        self.form.explanation = None;
    }
    fn begin(&mut self, writable: bool) -> Option<Value> {
        if !writable || self.form.saving || !self.dirty() {
            return None;
        }
        let (field, revision) = self.form.draft.as_ref()?;
        self.form.saving = true;
        self.form.failed = false;
        Some(settings_mutate_args(
            self.form.ns,
            json!([field.operation()]),
            *revision,
        ))
    }
    fn finish(&mut self, mount: u64, accepted: bool) {
        if self.mount != mount {
            return;
        }
        self.form.saving = false;
        self.form.failed = !accepted;
        if accepted {
            self.form.draft = None;
        }
    }
    fn automatic(&self) -> Vec<String> {
        let (Some(saved), Some(draft)) = (self.saved(), self.current()) else {
            return vec![];
        };
        self.form
            .served
            .iter()
            .filter(|host| {
                !saved
                    .hosts()
                    .iter()
                    .chain(draft.hosts())
                    .any(|h| h.eq_ignore_ascii_case(host))
            })
            .cloned()
            .collect()
    }
    fn listed(&self) -> Vec<String> {
        let Some(Field::Hosts(hosts)) = self.saved() else {
            return vec![];
        };
        hosts.iter().cloned().chain(self.automatic()).collect()
    }
    fn add(&mut self, text: &str, copy: ForgeCopy) -> bool {
        let Some(p) = provider(self.form.ns) else {
            return false;
        };
        let Some(Field::Hosts(hosts)) = self.current() else {
            return false;
        };
        if self.form.saving {
            return false;
        }
        let host = typed_host(text);
        let matches = |other: &String| other.eq_ignore_ascii_case(&host);
        let problem = if host.is_empty() {
            None
        } else if !valid_host(&host) {
            Some(copy.t_with("hosts.invalid", &[("example", p.example)]))
        } else if hosts.iter().any(matches) {
            Some(copy.t_with("hosts.duplicate", &[("host", &host)]))
        } else if self
            .accepted
            .get(p.other)
            .is_some_and(|(v, _)| v.hosts().iter().any(matches))
        {
            Some(copy.t_with(p.taken, &[("host", &host)]))
        } else {
            let mut next = hosts.clone();
            next.push(host);
            self.stage(Field::Hosts(next));
            None
        };
        self.form.problem = problem;
        self.form.problem.is_none()
    }
    fn remove(&mut self, host: &str) {
        if let Some(Field::Hosts(hosts)) = self.current()
            && hosts.len() > 1
            && hosts.iter().any(|h| h == host)
        {
            self.stage(Field::Hosts(
                hosts
                    .iter()
                    .filter(|h| h.as_str() != host)
                    .cloned()
                    .collect(),
            ));
        }
    }
}

fn bundle_navigation() -> Navigation {
    Navigation {
        view: View::Package {
            name: BUNDLE.into(),
            origin: Origin::default(),
        },
        ..Default::default()
    }
}
fn row_for(nav: &Navigation) -> Option<&'static str> {
    if nav.tab == "installed"
        && let View::Row { name, row_id, .. } = &nav.view
        && name == BUNDLE
    {
        ROWS.into_iter().find(|ns| *ns == row_id)
    } else {
        None
    }
}
fn served_hosts(frame: &Value, family: &str) -> Vec<String> {
    frame["providers"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["forge"] == family))
        .and_then(|row| serde_json::from_value(row["hosts"].clone()).ok())
        .unwrap_or_default()
}
impl PluginManagerSurface {
    pub(crate) fn show_forge_bundle(&mut self, cx: &mut Context<Self>) {
        self.navigation = bundle_navigation();
        cx.notify();
    }
    // Refresh only mounted pages. Either provider can invalidate a host conflict.
    pub(crate) fn refresh_forge_directory(&mut self, ns: Option<&str>, cx: &mut Context<Self>) {
        if !self.forge.form.ns.is_empty() && ns.is_none_or(|id| ROWS.contains(&id)) {
            self.load_settings_directory(cx);
        }
    }
    pub(super) fn restart_forge_hosts(&mut self, cx: &mut Context<Self>) {
        let Some(p) = provider(self.forge.form.ns) else {
            return;
        };
        self.forge.stream += 1;
        let generation = self.forge.stream;
        let owner = cx.weak_entity();
        let app = cx.to_async();
        self.forge.form.stream = transport::Mux::open(
            &[("forgePanel/providerHosts", json!({}))],
            move |_, frame| {
                let _ = owner.update(&mut app.clone(), |this, cx| {
                    if this.forge.stream != generation {
                        return;
                    }
                    this.forge.form.served = served_hosts(&frame, p.family);
                    cx.notify();
                });
            },
            |_| {},
        )
        .ok();
        self.check_forge_hosts(false, cx);
    }
    pub(crate) fn check_forge_hosts(&mut self, visibly: bool, cx: &mut Context<Self>) {
        let Some(p) = provider(self.forge.form.ns) else {
            return;
        };
        let listed = self.forge.listed();
        self.forge.check += 1;
        let generation = self.forge.check;
        let form = &mut self.forge.form;
        form.reads.clear();
        form.listed = listed.clone();
        form.readiness
            .retain(|name, _| !visibly && listed.contains(name));
        for host in listed {
            form.reads.push(cx.spawn(async move |owner, cx| {
                let answer = transport::unary::<ForgeReadiness>(
                    "forgePanel/hostReadiness",
                    json!({"forge":p.family,"host":host}),
                )
                .await
                .unwrap_or_else(|message| ForgeReadiness {
                    state: Status::Unavailable,
                    message: Some(message),
                    sign_in: None,
                });
                let _ = owner.update(cx, |this, cx| {
                    if this.forge.check == generation {
                        this.forge.form.readiness.insert(host, answer);
                        cx.notify();
                    }
                });
            }));
        }
        if visibly {
            cx.notify();
        }
    }
    fn save_forge(&mut self, cx: &mut Context<Self>) {
        let Some(args) = self.forge.begin(self.settings_writable) else {
            return;
        };
        let mount = self.forge.mount;
        cx.spawn(async move |owner, cx| {
            let result = rpc("settings/mutate", args).await;
            let accepted = settle_settings_write(&owner, cx, result).await;
            let _ = owner.update(cx, |this, cx| {
                this.forge.finish(mount, accepted);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn add_host(&mut self, cx: &mut Context<Self>) {
        if !self.settings_writable {
            return;
        }
        let Some((editor, _)) = &self.forge.form.editor else {
            return;
        };
        let editor = editor.clone();
        let text = editor.read(cx).draft().text().to_owned();
        if self.forge.add(&text, ForgeCopy::new(self.locale)) {
            editor.update(cx, |editor, cx| editor.set_draft(Draft::new(""), cx));
        }
        cx.notify();
    }
    pub(super) fn forge_slots(
        &mut self,
        slots: &mut SlotContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for ns in ROWS {
            self.ledger.rows.insert(format!("{BUNDLE}#{ns}"));
        }
        let active = row_for(&self.navigation).filter(|ns| {
            self.manager.snapshot().packages.iter().any(|pkg| {
                pkg.name == BUNDLE && pkg.rows.iter().any(|row| row.declared.row_id == *ns)
            })
        });
        if active.unwrap_or_default() != self.forge.form.ns {
            self.forge.unmount();
            if let Some(ns) = active {
                self.forge.form.ns = ns;
                self.refresh_forge_directory(None, cx);
                if let Some(p) = provider(ns) {
                    let editor = cx.new(|cx| {
                        let mut e = ComposerInput::new(Draft::new(""), p.example, cx);
                        e.inherit_text_size();
                        e.placeholder_color(|p| p.alias_label_tertiary);
                        e
                    });
                    let sub = cx.subscribe(&editor, |this, _, event, cx| match event {
                        ComposerInputEvent::DraftChanged => {
                            this.forge.form.problem = None;
                            cx.notify();
                        }
                        ComposerInputEvent::Submit { .. } => this.add_host(cx),
                    });
                    self.forge.form.editor = Some((editor, sub));
                    self.restart_forge_hosts(cx);
                }
            }
        }
        let Some(ns) = active else {
            return;
        };
        if self.forge.form.listed != self.forge.listed() {
            self.check_forge_hosts(false, cx);
        }
        let id = format!("{BUNDLE}#{ns}");
        let copy = ForgeCopy::new(self.locale);
        let title = copy.t(if ns == WORKTREE {
            "settings.retainOnArchive.title"
        } else {
            "hosts.title"
        });
        slots.row_summaries.insert(
            id.clone(),
            vec![div().child(title.clone()).into_any_element()],
        );
        slots
            .row_pages
            .insert(id, vec![self.forge_form(title, copy, window, cx)]);
    }
    fn forge_form(
        &self,
        title: SharedString,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let form = &self.forge.form;
        let mut body = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(p.alias_label_tertiary);
        let Some(field) = self.forge.current() else {
            return body
                .child(copy.t(if form.ns == WORKTREE {
                    "settings.unavailable"
                } else {
                    "hosts.unavailable"
                }))
                .into_any_element();
        };
        if !self.settings_writable {
            body = body.child(div().mb(px(12.)).child(copy.t("settings.readOnly")));
        }
        let writable = self.settings_writable && !form.saving;
        let owner = cx.weak_entity();
        match field {
            Field::Retain(value) => {
                let action = move |next: bool, _: &mut Window, cx: &mut App| {
                    let _ = owner.update(cx, |this, cx| {
                        if this.settings_writable && this.forge.form.ns == WORKTREE {
                            this.forge.stage(Field::Retain(next));
                            cx.notify();
                        }
                    });
                };
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .py(px(12.))
                        .gap(px(24.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .flex_1()
                                .gap(px(4.))
                                .child(label(title, cx))
                                .child(
                                    div()
                                        .text_color(p.alias_label_secondary)
                                        .child(copy.t("settings.retainOnArchive.description")),
                                ),
                        )
                        .child(switch(
                            "forge-retain",
                            *value,
                            writable.then_some(action),
                            cx,
                        )),
                );
            }
            Field::Hosts(hosts) => {
                body = body.child(self.host_field(hosts, title, copy, writable, window, cx))
            }
        }
        let owner = cx.weak_entity();
        let save = button(
            "forge-settings-save",
            copy.t(if form.saving {
                "settings.saving"
            } else {
                "settings.save"
            }),
            ButtonVariant::Primary,
            ButtonSize::Md,
            None,
            !writable || !self.forge.dirty(),
            Some(Rc::new(move |_, cx| {
                let _ = owner.update(cx, |this, cx| this.save_forge(cx));
            })),
            cx,
        )
        .h(px(32.))
        .text_size(px(13.))
        .bg(p.alias_label_primary)
        .text_color(p.alias_bg_layer_3);
        body.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .pt(px(16.))
                .when(form.failed, |el| {
                    el.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(p.alias_state_error_primary)
                            .child(copy.t("settings.saveFailed")),
                    )
                })
                .child(save),
        )
        .into_any_element()
    }
    fn host_field(
        &self,
        hosts: &[String],
        title: SharedString,
        copy: ForgeCopy,
        writable: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let form = &self.forge.form;
        let provider = provider(form.ns).expect("host field belongs to a forge provider");
        let refresh = icon_control(
            "forge-refresh-hosts".into(),
            "refresh-outline",
            copy.t("hosts.recheck"),
            true,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| this.check_forge_hosts(true, cx)));
        let mut list = div()
            .flex()
            .flex_col()
            .border(px(0.5))
            .border_color(p.alias_border_l4)
            .rounded(px(radius::MD));
        let automatic = self.forge.automatic();
        for (index, host) in hosts.iter().chain(&automatic).enumerate() {
            let auto = index >= hosts.len();
            let saved = auto || form.listed.contains(host);
            let removable = !auto && hosts.len() > 1;
            let tip = if auto {
                copy.t_with("hosts.signedIn", &[("cli", provider.cli)])
            } else if !removable {
                copy.t("hosts.keepOne")
            } else {
                copy.t_with("hosts.remove", &[("host", host)])
            };
            let mut remove = icon_control(
                format!("forge-remove-{index}").into(),
                "trash-outline",
                tip.clone(),
                writable && removable,
                cx,
            );
            if writable {
                let target = host.clone();
                remove = remove.on_click(cx.listener(move |this, _, _, cx| {
                    if this.settings_writable && !this.forge.form.saving {
                        if removable {
                            this.forge.remove(&target);
                        } else {
                            this.forge.form.explanation = Some(tip.clone());
                        }
                        cx.notify();
                    }
                }));
            }
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .min_h(px(24.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .text_color(p.alias_label_primary)
                        .child(host.clone()),
                );
            let mut item = div()
                .flex()
                .flex_col()
                .p(px(8.))
                .pl(px(12.))
                .when(index > 0, |row| {
                    row.border_t(px(0.5)).border_color(p.alias_border_l2)
                });
            let mut status = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.5));
            let info = form.readiness.get(host);
            if saved {
                let (dot, state) = state_label(info.map(|i| i.state));
                status = status
                    .text_color(p.alias_label_secondary)
                    .child(state_dot(
                        dot,
                        None,
                        StateDotAppearance::Dot,
                        super::super::motion::reduced(),
                        SharedString::from(format!("forge-host-dot-{index}")),
                        cx,
                    ))
                    .child(copy.t(state));
            } else {
                status = status.child(copy.t("hosts.state.unsaved"));
            }
            row = row.child(status).child(remove);
            item = item.child(row);
            if saved && let Some(info) = info {
                if let Some(command) = command(info) {
                    let owner = cx.weak_entity();
                    let text = command.to_owned();
                    let action = button(
                        SharedString::from(format!("forge-copy-{index}")),
                        copy.t("signin.copyShort"),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        None,
                        false,
                        Some(Rc::new(move |_, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                            let _ =
                                owner.update(cx, |_, cx| cx.emit(SurfaceEvent::ForgeCommandCopied));
                        })),
                        cx,
                    )
                    .relative()
                    .child(
                        hint(
                            format!("forge-copy-tip-{index}"),
                            copy.t("signin.copy"),
                            Side::Bottom,
                        )
                        .delay(500),
                    );
                    item = item.child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.))
                            .mt(px(6.))
                            .mr(px(34.))
                            .mb(px(2.))
                            .p(px(4.))
                            .pl(px(10.))
                            .rounded(px(radius::SM))
                            .bg(p.alias_bg_layer_3)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .py(px(5.))
                                    .font_family(cx.theme().typography.code_family.clone())
                                    .text_color(p.alias_label_primary)
                                    .child(command.to_owned()),
                            )
                            .child(action),
                    );
                } else if let Some(reason) = reason(info, provider, copy) {
                    item = item.child(div().mt(px(4.)).mr(px(34.)).mb(px(2.)).child(reason));
                }
            }
            list = list.child(item);
        }
        let (editor, _) = form.editor.as_ref().expect("mounted host editor");
        let text = editor.read(cx).draft().text().to_owned();
        let seat = SettingsInputSeat {
            inputs: HashMap::from([(INPUT, editor.clone())]),
        };
        let invalid = form.problem.is_some();
        let input = seat.render_native(
            INPUT,
            &text,
            writable,
            invalid,
            34.,
            12.,
            radius::MD,
            13.,
            19.5,
            0.5,
            if invalid {
                p.alias_state_error_primary
            } else {
                p.alias_border_l4
            },
            p.alias_bg_layer_3,
            p.alias_label_primary,
            window,
            cx,
        );
        let owner = cx.weak_entity();
        let add = button(
            "forge-host-add",
            copy.t("hosts.add"),
            ButtonVariant::Outline,
            ButtonSize::Md,
            None,
            !writable || text.trim().is_empty(),
            Some(Rc::new(move |_, cx| {
                let _ = owner.update(cx, |this, cx| this.add_host(cx));
            })),
            cx,
        )
        .h(px(34.))
        .text_size(px(13.));
        let help = form.problem.clone().unwrap_or_else(|| {
            copy.t_with(
                "hosts.hint",
                &[
                    ("noun", copy.t(provider.noun).as_ref()),
                    ("cli", provider.cli),
                ],
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .py(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pr(px(8.))
                    .child(label(title, cx).flex_1())
                    .child(refresh),
            )
            .child(list)
            .children(form.explanation.clone())
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .mt(px(2.))
                    .child(
                        div().flex_1().min_w_0().relative().child(input).child(
                            hint(
                                "forge-host-add-label",
                                copy.t("hosts.addLabel"),
                                Side::Bottom,
                            )
                            .delay(500),
                        ),
                    )
                    .child(add),
            )
            .child(
                div()
                    .when(invalid, |el| el.text_color(p.alias_state_error_primary))
                    .child(help),
            )
            .into_any_element()
    }
}
fn label(title: SharedString, cx: &App) -> gpui::Div {
    div()
        .min_w_0()
        .text_size(px(13.))
        .line_height(px(19.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().palette.alias_label_primary)
        .child(title)
}
fn icon_control(
    id: SharedString,
    glyph: &'static str,
    tip: SharedString,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), px(dsh_ui_prelude::touch::pick(0.0, 6.0)))
        .rounded(px(radius::SM))
        .when(enabled, |b| {
            b.cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        })
        .when(!enabled, |b| b.opacity(0.4))
        .child(icon(glyph).size(14.).color(p.alias_label_tertiary))
        .child(hint(format!("{id}-hint"), tip, Side::Bottom).delay(500))
}
fn state_label(state: Option<Status>) -> (StateDotState, &'static str) {
    match state {
        None => (StateDotState::Ongoing, "hosts.state.checking"),
        Some(Status::Ready) => (StateDotState::Done, "hosts.state.ready"),
        Some(Status::Unauthenticated) => (StateDotState::Warning, "hosts.state.unauthenticated"),
        Some(Status::Unavailable | Status::ToolMissing) => {
            (StateDotState::Error, "hosts.state.unavailable")
        }
    }
}
fn command(info: &ForgeReadiness) -> Option<&str> {
    if info.state == Status::Unauthenticated {
        info.sign_in.as_ref().map(|s| s.command.as_str())
    } else {
        None
    }
}
fn reason(info: &ForgeReadiness, p: Provider, copy: ForgeCopy) -> Option<SharedString> {
    match info.state {
        Status::Ready => None,
        Status::ToolMissing => Some(copy.t_with(
            "signin.toolMissing",
            &[("command", p.cli), ("tool", p.tool)],
        )),
        _ => info
            .message
            .clone()
            .filter(|m| !m.is_empty())
            .map(Into::into),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EN: ForgeCopy = ForgeCopy::new(Locale::En);
    fn hosts() -> Settings {
        let mut page = Settings::default();
        page.form.ns = GITHUB;
        page.publish(
            GITHUB,
            Some(&json!({"revision":7,"value":{"hosts":["github.com"]}})),
        );
        page.publish(
            GITLAB,
            Some(&json!({"revision":12,"value":{"hosts":["GitLab.com"]}})),
        );
        page
    }
    #[test]
    fn review_opens_the_bundle_on_installed_and_only_its_three_rows_mount() {
        let mut nav = bundle_navigation();
        assert_eq!(nav.tab, "installed");
        assert_eq!(
            nav.view,
            View::Package {
                name: "@deepseek-ai/dsh-experimental-forge-bundle".into(),
                origin: Origin::default()
            }
        );
        assert_eq!(row_for(&nav), None);
        for ns in ["forge-github", "forge-gitlab", "worktree"] {
            nav.view = View::Row {
                name: BUNDLE.into(),
                row_id: ns.into(),
                origin: Default::default(),
            };
            assert_eq!(row_for(&nav), Some(ns));
            nav.tab = "discover".into();
            assert_eq!(row_for(&nav), None);
            nav.tab = "installed".into();
        }
        for (name, row_id) in [("other", WORKTREE), (BUNDLE, "tool-worktree")] {
            nav.view = View::Row {
                name: name.into(),
                row_id: row_id.into(),
                origin: Default::default(),
            };
            assert_eq!(row_for(&nav), None);
        }
    }
    #[test]
    fn host_entry_normalizes_urls_and_blocks_invalid_duplicate_and_taken_hosts() {
        let mut s = hosts();
        assert!(s.add("   ", EN));
        assert!(!s.dirty());
        for invalid in [
            "-name",
            "name-",
            "a..b",
            "a.b:port",
            "name:",
            "host/path",
            "a_b",
            "host name",
        ] {
            assert!(!s.add(invalid, EN));
            assert!(
                s.form
                    .problem
                    .as_ref()
                    .unwrap()
                    .contains("github.example.com")
            );
        }
        assert!(!s.add("https://GitHub.COM:443/path", EN));
        assert!(
            s.form
                .problem
                .as_ref()
                .unwrap()
                .contains("already in the list")
        );
        assert!(!s.add("gitlab.com", EN));
        assert!(s.form.problem.as_ref().unwrap().contains("GitLab"));
        assert!(!s.dirty());
        assert!(s.add("  https://Git.Example:8443/group/project.git  ", EN));
        assert_eq!(
            s.current().unwrap().hosts(),
            ["github.com", "git.example:8443"]
        );
        assert!(s.form.problem.is_none());
        s.remove("github.com");
        s.remove("git.example:8443");
        assert_eq!(s.current().unwrap().hosts(), ["git.example:8443"]);
        assert_eq!(
            s.begin(true),
            Some(
                json!({"ns":"forge-github","ops":[{"op":"set","path":["hosts"],"value":["git.example:8443"]}],"expectedRevision":7})
            )
        );
        assert!(s.begin(true).is_none());
        assert!(!s.add("other.example", EN));
    }
    #[test]
    fn only_saved_and_automatic_hosts_are_checked() {
        let mut s = hosts();
        s.form.served = served_hosts(
            &json!({"providers":[{"forge":"gitlab","hosts":["gitlab.com"]},{"forge":"github","hosts":["github.com","detected.example"]}]}),
            "github",
        );
        assert_eq!(s.automatic(), ["detected.example"]);
        s.add("new.example", EN);
        s.remove("github.com");
        s.remove("detected.example");
        assert_eq!(s.listed(), ["github.com", "detected.example"]);
        assert_eq!(s.current().unwrap().hosts(), ["new.example"]);
        s.add("DETECTED.example", EN);
        assert_eq!(s.listed(), ["github.com"]);
        assert!(s.automatic().is_empty());
        s.unmount();
        assert!(s.listed().is_empty());
        assert!(s.form.draft.is_none());
    }
    #[test]
    fn worktree_stages_boolean_fences_first_revision_and_preserves_refused_edits() {
        let mut s = Settings::default();
        s.form.ns = WORKTREE;
        assert!(s.current().is_none());
        s.publish(WORKTREE, Some(&json!({"revision":2,"value":{}})));
        assert_eq!(s.current(), Some(&Field::Retain(false)));
        s.stage(Field::Retain(true));
        s.stage(Field::Retain(false));
        assert!(s.begin(true).is_none());
        s.stage(Field::Retain(true));
        assert!(s.begin(false).is_none());
        s.publish(
            WORKTREE,
            Some(&json!({"revision":3,"value":{"retainOnArchive":false}})),
        );
        assert_eq!(
            s.begin(true),
            Some(
                json!({"ns":"worktree","ops":[{"op":"set","path":["retainOnArchive"],"value":true}],"expectedRevision":2})
            )
        );
        s.finish(s.mount, false);
        assert!(s.form.failed && s.dirty());
        let old = s.mount;
        s.unmount();
        s.form.ns = WORKTREE;
        assert!(!s.dirty());
        s.stage(Field::Retain(true));
        s.finish(old, true);
        assert!(s.dirty());
        assert_eq!(s.begin(true).unwrap()["expectedRevision"], 3);
        s.publish(
            WORKTREE,
            Some(&json!({"revision":4,"value":{"retainOnArchive":true}})),
        );
        s.finish(s.mount, true);
        assert!(!s.dirty() && !s.form.saving && !s.form.failed);
        s.publish(WORKTREE, None);
        assert!(s.current().is_none());
    }
    #[test]
    fn readiness_exposes_commands_only_when_signed_out_and_names_missing_tools() {
        let mut info: ForgeReadiness = serde_json::from_value(
            json!({"state":"unauthenticated","message":null,"signIn":{"command":"example login"}}),
        )
        .unwrap();
        assert_eq!(command(&info), Some("example login"));
        assert_eq!(state_label(None).1, "hosts.state.checking");
        info.state = Status::ToolMissing;
        assert!(command(&info).is_none());
        for ns in [GITHUB, GITLAB] {
            let p = provider(ns).unwrap();
            let text = reason(&info, p, EN).unwrap();
            assert!(text.contains(p.tool) && text.contains(p.cli));
        }
        info.state = Status::Unavailable;
        info.message = Some("offline".into());
        assert_eq!(
            reason(&info, provider(GITHUB).unwrap(), EN).unwrap(),
            "offline"
        );
        info.state = Status::Ready;
        assert!(reason(&info, provider(GITHUB).unwrap(), EN).is_none());
    }
}
