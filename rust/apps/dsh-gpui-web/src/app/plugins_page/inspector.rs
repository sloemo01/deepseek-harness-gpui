//! Inspector's plugins.row.config contribution. The namespace belongs to the
//! Host; neither mounting this form nor changing a draft starts a profiler.
mod locales;

use super::*;
use dsh_client_ui_primitives::units::{
    u129a::switch,
    u146c::atoms::{ButtonSize, ButtonVariant, button},
};
use gpui::{FontWeight, div};

pub(super) const NS: &str = "experimental-inspector";
const BUNDLE: &str = "@deepseek-ai/dsh-experimental-inspector-profile";
const MAX_PROFILES: u64 = 20;
const MAX_SAFE: u64 = 9_007_199_254_740_991;
const FIELDS: [(&str, &str); 8] = [
    ("captureFetch", "captureFetch"),
    ("profileStalls", "profileStalls"),
    ("stallThresholdMs", "stallThreshold"),
    ("stallHeartbeatIntervalMs", "stallHeartbeat"),
    ("stallMaxCaptureMs", "stallMaxCapture"),
    ("stallWindowMs", "stallWindow"),
    ("maxStallProfiles", "maxStallProfiles"),
    ("traceSkill", "traceSkill"),
];
fn numeric(field: &str) -> bool {
    field.ends_with("Ms") || field == "maxStallProfiles"
}
fn whole(text: &str, field: &str) -> Option<u64> {
    let value = text.trim().parse::<f64>().ok()?;
    let max = if field == "maxStallProfiles" {
        MAX_PROFILES
    } else {
        MAX_SAFE
    };
    (value >= 1. && value <= max as f64 && value.fract() == 0.).then_some(value as u64)
}
#[derive(Default)]
pub(super) struct Settings {
    accepted: Option<Value>,
    edits: HashMap<&'static str, String>,
    resets: BTreeSet<&'static str>,
    revision: Option<u64>,
    saving: bool,
    failed: bool,
    mount: u64,
    inputs: SettingsInputSeat,
    subscriptions: Vec<Subscription>,
}
impl Settings {
    pub(super) fn publish(&mut self, view: Option<&Value>) {
        if let (Some(old), Some(next)) = (&self.accepted, view)
            && namespace_parts(old).3 > namespace_parts(next).3
        {
            return;
        }
        self.accepted = view.cloned();
        if view.is_none() {
            self.unmount();
        }
    }
    pub(super) fn unmount(&mut self) {
        self.mount += 1;
        self.inputs.inputs.clear();
        self.subscriptions.clear();
        self.edits.clear();
        self.resets.clear();
        self.revision = None;
        self.saving = false;
        self.failed = false;
    }
    fn available(&self) -> bool {
        self.accepted
            .as_ref()
            .is_some_and(|v| v["value"].is_object())
    }
    fn saved(&self, field: &str) -> String {
        let v = self.accepted.as_ref().map(|v| &v["value"][field]);
        if numeric(field) {
            v.and_then(Value::as_u64)
                .map(|n| n.to_string())
                .unwrap_or_default()
        } else {
            (v.and_then(Value::as_bool) == Some(true)).to_string()
        }
    }
    fn text(&self, field: &str) -> String {
        self.edits
            .get(field)
            .cloned()
            .unwrap_or_else(|| self.saved(field))
    }
    fn stored(&self, field: &str) -> bool {
        self.accepted
            .as_ref()
            .is_some_and(|v| v["user"].get(field).is_some())
    }
    fn overridden(&self, field: &str) -> bool {
        self.edits.get(field).map_or_else(
            || self.stored(field),
            |text| !self.resets.contains(field) && whole(text, field).is_some(),
        )
    }
    fn reset(&mut self, field: &'static str) {
        if self.saving || !self.available() {
            return;
        }
        if !self.stored(field) {
            self.edits.remove(field);
            self.failed = false;
            return;
        }
        let inherited = self
            .accepted
            .as_ref()
            .and_then(|v| v["base"][field].as_u64())
            .map(|v| v.to_string())
            .unwrap_or_default();
        if self.edits.is_empty() {
            self.revision = self.accepted.as_ref().and_then(|v| namespace_parts(v).3);
        }
        self.edits.insert(field, inherited);
        self.resets.insert(field);
        self.failed = false;
    }
    fn edit(&mut self, field: &'static str, text: String) {
        if self.saving || !self.available() {
            return;
        }
        if self.edits.is_empty() {
            self.revision = self.accepted.as_ref().and_then(|v| namespace_parts(v).3);
        }
        self.resets.remove(field);
        if self.saved(field) == text {
            self.edits.remove(field);
        } else {
            self.edits.insert(field, text);
        }
        self.failed = false;
    }
    fn effective(&self, field: &str) -> Option<u64> {
        let text = self.text(field);
        if text.trim().is_empty() {
            self.accepted.as_ref()?["base"][field].as_u64()
        } else {
            whole(&text, field)
        }
    }
    fn problem(&self, field: &str) -> Option<&'static str> {
        if !numeric(field) {
            return None;
        }
        if matches!(field, "stallThresholdMs" | "stallHeartbeatIntervalMs")
            && let (Some(h), Some(t)) = (
                self.effective("stallHeartbeatIntervalMs"),
                self.effective("stallThresholdMs"),
            )
            && h >= t
        {
            return Some(if field == "stallThresholdMs" {
                "invalidThresholdOrder"
            } else {
                "invalidHeartbeatOrder"
            });
        }
        let text = self.text(field);
        (!text.trim().is_empty() && whole(&text, field).is_none()).then_some(
            if field == "maxStallProfiles" {
                "invalidMaxProfiles"
            } else {
                "invalidDuration"
            },
        )
    }
    fn can_save(&self, writable: bool) -> bool {
        writable
            && self.available()
            && !self.saving
            && !self.edits.is_empty()
            && FIELDS.iter().all(|(f, _)| self.problem(f).is_none())
    }
    fn begin(&mut self, writable: bool) -> Option<Value> {
        if !self.can_save(writable) {
            return None;
        }
        let mut ops = vec![];
        for (field, _) in FIELDS {
            let Some(text) = self.edits.get(field) else {
                continue;
            };
            if self.resets.contains(field) || text.trim().is_empty() {
                ops.push(json!({"op":"unset","path":[field]}));
            } else {
                let value = if numeric(field) {
                    json!(whole(text, field)?)
                } else {
                    json!(text == "true")
                };
                ops.push(json!({"op":"set","path":[field],"value":value}));
            }
        }
        self.saving = true;
        self.failed = false;
        Some(settings_mutate_args(NS, Value::Array(ops), self.revision))
    }
    fn finish(&mut self, mount: u64, ok: bool) {
        if mount != self.mount {
            return;
        }
        self.saving = false;
        self.failed = !ok;
        if ok {
            self.edits.clear();
            self.resets.clear();
        }
        self.revision = self.accepted.as_ref().and_then(|v| namespace_parts(v).3);
    }
}
impl PluginManagerSurface {
    fn save_inspector(&mut self, cx: &mut Context<Self>) {
        let Some(args) = self.inspector.begin(self.settings_writable) else {
            return;
        };
        let mount = self.inspector.mount;
        cx.spawn(async move |owner, cx| {
            let result = rpc("settings/mutate", args).await;
            let ok = settle_settings_write(&owner, cx, result).await;
            let _ = owner.update(cx, |this, cx| {
                this.inspector.finish(mount, ok);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn inspector_slots(
        &mut self,
        slots: &mut SlotContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = format!("{BUNDLE}#{NS}");
        if !self.settings_served.contains(NS) {
            self.ledger.rows.remove(&id);
            return;
        }
        self.ledger.rows.insert(id.clone());
        slots.row_summaries.insert(
            id.clone(),
            vec![
                div()
                    .child(locales::text(self.locale, "summary"))
                    .into_any_element(),
            ],
        );
        let mounted = self.navigation.tab == "installed"
            && matches!(&self.navigation.view,View::Row{name,row_id,..} if name==BUNDLE && row_id==NS);
        if !mounted {
            if !self.inspector.subscriptions.is_empty() {
                self.inspector.unmount();
            }
            return;
        }
        if self.inspector.subscriptions.is_empty() {
            for (field, _) in FIELDS.into_iter().filter(|(f, _)| numeric(f)) {
                let initial = self.inspector.text(field);
                let editor = cx.new(|cx| {
                    let mut e = ComposerInput::new(Draft::new(&initial), "", cx);
                    e.inherit_text_size();
                    e
                });
                let sub = cx.subscribe(&editor, move |this, editor, event, cx| match event {
                    ComposerInputEvent::DraftChanged => {
                        let text = editor.read(cx).draft().text().to_owned();
                        if this.settings_writable && this.inspector.text(field) != text {
                            this.inspector.edit(field, text);
                            cx.notify();
                        }
                    }
                    ComposerInputEvent::Submit { .. } => this.save_inspector(cx),
                });
                self.inspector.inputs.inputs.insert(field, editor);
                self.inspector.subscriptions.push(sub);
            }
        }
        slots
            .row_pages
            .insert(id, vec![self.inspector_form(window, cx)]);
    }
    fn inspector_form(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let t = |field: &str| {
            SharedString::from(
                locales::text(self.locale, field).replace("{max}", &MAX_PROFILES.to_string()),
            )
        };
        let form = &self.inspector;
        let writable = self.settings_writable && !form.saving;
        let mut body = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(p.alias_label_tertiary);
        if !form.available() {
            return body.child(t("unavailable")).into_any_element();
        }
        if !self.settings_writable {
            body = body.child(t("readOnly"));
        }
        let label = |text: SharedString| {
            div()
                .text_size(px(13.))
                .line_height(px(19.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(text)
        };
        for (field, name) in FIELDS {
            let heading = match field {
                "captureFetch" => Some("networkSection"),
                "profileStalls" => Some("stallSection"),
                _ => None,
            };
            if let Some(section) = heading {
                body = body.child(label(t(section)).mt(px(16.)));
            }
            let mut row = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .py(px(12.))
                .when(heading.is_none(), |el| {
                    el.border_t(px(0.5)).border_color(p.alias_border_l2)
                });
            let mut head = div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(label(t(name)).flex_1().min_w_0());
            let owner = cx.weak_entity();
            let text = form.text(field);
            if numeric(field) {
                if form.overridden(field) {
                    head = head.child(t("overridden")).child(button(
                        SharedString::from(format!("reset-{field}")),
                        t("reset"),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        None,
                        !writable || text.is_empty(),
                        Some(Rc::new(move |_, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                if this.settings_writable {
                                    this.inspector.reset(field);
                                    cx.notify();
                                }
                            });
                        })),
                        cx,
                    ));
                }
                let error = form.problem(field);
                let input = form.inputs.render_native(
                    field,
                    &text,
                    writable,
                    error.is_some(),
                    36.,
                    12.,
                    radius::MD,
                    13.,
                    19.5,
                    0.5,
                    if error.is_some() {
                        p.alias_state_error_primary
                    } else {
                        p.alias_border_l4
                    },
                    p.alias_bg_layer_3,
                    p.alias_label_primary,
                    window,
                    cx,
                );
                row = row.child(head).child(input);
                if let Some(message) = error {
                    row = row.child(
                        div()
                            .text_color(p.alias_state_error_primary)
                            .child(t(message)),
                    );
                }
            } else {
                let action = move |next: bool, _: &mut Window, cx: &mut App| {
                    let _ = owner.update(cx, |this, cx| {
                        if this.settings_writable {
                            this.inspector.edit(field, next.to_string());
                            cx.notify();
                        }
                    });
                };
                row = row.child(head.child(switch(
                    field,
                    text == "true",
                    writable.then_some(action),
                    cx,
                )));
            }
            body = body.child(row.child(t(&format!("{name}Hint"))));
        }
        if form.failed {
            body = body.child(
                div()
                    .text_color(p.alias_state_error_primary)
                    .child(t("saveFailed")),
            );
        }
        let owner = cx.weak_entity();
        body.child(div().flex().pt(px(16.)).child(button(
            "inspector-save",
            t(if form.saving { "saving" } else { "save" }),
            ButtonVariant::Primary,
            ButtonSize::Md,
            None,
            !form.can_save(self.settings_writable),
            Some(Rc::new(move |_, cx| {
                let _ = owner.update(cx, |this, cx| this.save_inspector(cx));
            })),
            cx,
        )))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn form() -> Settings {
        let mut settings = Settings::default();
        settings.publish(Some(&json!({"ns":NS,"revision":4,"value":{"profileStalls":true,"stallThresholdMs":500,"stallHeartbeatIntervalMs":100,"maxStallProfiles":8},"base":{"stallThresholdMs":75,"maxStallProfiles":20},"user":{"stallThresholdMs":500,"maxStallProfiles":8}})));
        settings
    }
    #[test]
    fn reset_and_blank_use_the_inherited_limit_for_ordering() {
        for reset in [false, true] {
            let mut s = form();
            if reset {
                s.reset("stallThresholdMs");
                assert_eq!(s.text("stallThresholdMs"), "75");
            } else {
                s.edit("stallThresholdMs", " ".into());
            }
            assert!(!s.overridden("stallThresholdMs"));
            assert_eq!(s.problem("stallThresholdMs"), Some("invalidThresholdOrder"));
            assert_eq!(
                s.problem("stallHeartbeatIntervalMs"),
                Some("invalidHeartbeatOrder")
            );
            assert!(s.begin(true).is_none());
            s.edit("stallHeartbeatIntervalMs", "75".into());
            assert!(s.begin(true).is_none());
            s.edit("stallHeartbeatIntervalMs", "74".into());
            assert_eq!(
                s.begin(true).unwrap(),
                json!({"ns":NS,"expectedRevision":4,"ops":[{"op":"unset","path":["stallThresholdMs"]},{"op":"set","path":["stallHeartbeatIntervalMs"],"value":74}]})
            );
        }
    }
    #[test]
    fn limits_reject_invalid_numbers_and_retention_above_twenty() {
        let mut s = form();
        for raw in ["0", "-4", "1.5", "bad", "NaN", "9007199254740992", "21"] {
            s.edit("maxStallProfiles", raw.into());
            assert!(s.begin(true).is_none());
        }
        s.edit("maxStallProfiles", " 20 ".into());
        assert!(s.can_save(true));
        s.edit("stallWindowMs", "9007199254740992".into());
        assert!(!s.can_save(true));
        s.reset("stallWindowMs");
        assert!(s.can_save(true));
    }
    #[test]
    fn saves_are_atomic_revision_checked_and_refused_edits_survive() {
        let mut s = form();
        s.edit("captureFetch", "true".into());
        s.edit("profileStalls", "false".into());
        s.reset("maxStallProfiles");
        assert!(s.begin(false).is_none());
        let first = s.begin(true).unwrap();
        assert_eq!(
            first["ops"],
            json!([{"op":"set","path":["captureFetch"],"value":true},{"op":"set","path":["profileStalls"],"value":false},{"op":"unset","path":["maxStallProfiles"]}])
        );
        assert!(s.begin(true).is_none());
        let mut next = s.accepted.clone().unwrap();
        next["revision"] = json!(5);
        s.publish(Some(&next));
        s.finish(0, false);
        assert!(s.failed);
        assert_eq!(s.text("profileStalls"), "false");
        assert_eq!(s.begin(true).unwrap()["expectedRevision"], 5);
        s.publish(None);
        s.finish(0, true);
        assert!(!s.available());
        assert!(s.edits.is_empty());
        assert!(!s.saving);
    }
    #[test]
    fn copy_covers_every_control_in_all_languages() {
        for locale in Locale::ALL {
            for (_, name) in FIELDS {
                assert!(!locales::text(locale, name).is_empty());
                assert!(!locales::text(locale, &format!("{name}Hint")).is_empty());
            }
            for name in [
                "summary",
                "networkSection",
                "stallSection",
                "readOnly",
                "unavailable",
                "invalidDuration",
                "invalidMaxProfiles",
                "invalidThresholdOrder",
                "invalidHeartbeatOrder",
                "overridden",
                "reset",
                "save",
                "saving",
                "saveFailed",
            ] {
                assert!(!locales::text(locale, name).is_empty());
            }
        }
    }
}
