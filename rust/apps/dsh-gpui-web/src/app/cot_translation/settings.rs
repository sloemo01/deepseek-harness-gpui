//! `plugins.bundle.config` for reasoning translation. The panel uses the
//! Plugins settings mirror; the only translation RPC here reads metadata.
pub(super) use super::super::cot_translation::SETTINGS_NS as NS;
use super::super::cot_translation::{
    BUNDLE, LIMITS,
    locales::dictionary::{form_labels, interpolate, lookup},
};
use super::*;
use dsh_client_ui_primitives::units::{
    u133a::menu::{Menu, MenuEntry, MenuItem},
    u146c::atoms::{ButtonSize, ButtonVariant, button},
};
use gpui::div;
#[path = "../../../../../crates/experimental/client-ui-cot-translation/src/units/u074a/validation.rs"]
mod validation;

const PROVIDER: &str = "provider";
const LANGUAGE: &str = "targetLanguage";
const INPUT: &str = "cot-language";

#[derive(Default)]
struct Staged {
    // None is an explicit reset (unset), not an empty field.
    changes: HashMap<&'static str, Option<String>>,
    revision: Option<u64>,
    saving: bool,
    failed: bool,
}

#[derive(Default)]
pub(super) struct Settings {
    accepted: Option<Value>,
    draft: Staged,
    menu: bool,
    editor: Option<(Entity<ComposerInput>, Subscription)>,
    providers: Vec<String>,
    provider_failure: bool,
    providers_ready: bool,
    read: u64,
    mount: u64,
}

impl Settings {
    pub(super) fn unmount(&mut self) {
        if self.editor.is_some() {
            self.mount += 1;
            self.read += 1;
            self.editor = None;
            self.menu = false;
            self.providers.clear();
            self.provider_failure = false;
            self.providers_ready = false;
            self.draft = Staged::default();
        }
    }
    pub(super) fn publish(&mut self, view: Option<&Value>) {
        let next = view.filter(|v| object_availability(v.get("value")));
        if let (Some(previous), Some(next)) = (&self.accepted, next) {
            if namespace_parts(previous).3 > namespace_parts(next).3 {
                return;
            }
        }
        self.accepted = next.cloned();
        if next.is_none() {
            self.menu = false;
        }
    }
    fn writable(&self, writable: bool) -> bool {
        writable && !self.draft.saving && self.accepted.is_some()
    }
    fn text(&self, field: &'static str) -> &str {
        let layer = match self.draft.changes.get(field) {
            Some(Some(text)) => return text,
            Some(None) => "base",
            None => "value",
        };
        self.accepted
            .as_ref()
            .and_then(|v| v[layer][field].as_str())
            .unwrap_or(if field == PROVIDER { "bing" } else { "auto" })
    }
    fn stored(&self, field: &str) -> bool {
        self.accepted
            .as_ref()
            .is_some_and(|v| v["user"].get(field).is_some())
    }
    fn overridden(&self, field: &'static str) -> bool {
        self.draft.changes.get(field).map_or_else(
            || self.stored(field),
            |value| value.is_some() && !self.invalid(field),
        )
    }
    fn invalid(&self, field: &'static str) -> bool {
        let Some(Some(text)) = self.draft.changes.get(field) else {
            return false;
        };
        if field == PROVIDER {
            !validation::valid_provider(text.trim())
        } else {
            !validation::valid_language_preference(text.trim())
        }
    }
    fn edit(&mut self, field: &'static str, text: Option<String>, writable: bool) {
        if !self.writable(writable) {
            return;
        }
        let Some(view) = &self.accepted else {
            return;
        };
        if self.draft.changes.is_empty() {
            self.draft.revision = namespace_parts(view).3;
        }
        if text
            .as_deref()
            .is_some_and(|s| view["value"][field].as_str() == Some(s))
            || (text.is_none() && !self.stored(field))
        {
            self.draft.changes.remove(field);
        } else {
            self.draft.changes.insert(field, text);
        }
        self.draft.failed = false;
    }
    fn can_save(&self, writable: bool) -> bool {
        self.writable(writable)
            && !self.draft.changes.is_empty()
            && !self.invalid(PROVIDER)
            && !self.invalid(LANGUAGE)
    }
    fn begin(&mut self, writable: bool) -> Option<Value> {
        if !self.can_save(writable) {
            return None;
        }
        let mut ops = vec![];
        for field in [PROVIDER, LANGUAGE] {
            match self.draft.changes.get(field) {
                Some(Some(text)) => {
                    ops.push(json!({"op":"set","path":[field],"value":text.trim()}))
                }
                Some(None) => ops.push(json!({"op":"unset","path":[field]})),
                None => {}
            }
        }
        self.menu = false;
        self.draft.saving = true;
        self.draft.failed = false;
        Some(settings_mutate_args(NS, json!(ops), self.draft.revision))
    }
    fn finish(&mut self, mount: u64, accepted: bool) {
        if self.mount != mount {
            return;
        }
        if accepted {
            self.draft = Staged::default();
        } else {
            self.draft.saving = false;
            self.draft.failed = true;
            // Recovery re-read lets the reader explicitly retry the retained edits.
            self.draft.revision = self.accepted.as_ref().and_then(|v| namespace_parts(v).3);
        }
    }
    /// Whether the model on this page is not used until `llm` is saved.
    fn model_hint(&self) -> bool {
        let saved = self.accepted.as_ref().and_then(|v| v["value"][PROVIDER].as_str());
        saved != Some("llm") && self.providers.iter().any(|provider| provider == "llm")
    }
    fn settle_providers(&mut self, read: u64, metadata: &Value) {
        if self.read != read {
            return;
        }
        self.provider_failure = !metadata["availableProviders"].is_array();
        if let Some(list) = metadata["availableProviders"].as_array() {
            self.providers_ready = true;
            self.providers = list
                .iter()
                .filter_map(Value::as_str)
                .filter(|p| validation::valid_provider(p))
                .map(str::to_owned)
                .collect();
        }
    }
}

fn label(locale: Locale, provider: &str) -> &str {
    lookup(
        locale,
        match provider {
            "deepseek-account" => "deepseekAccount",
            "deepseek-official" => "deepseekOfficial",
            "llm" => "selectedModel",
            other => other,
        },
    )
}
fn disclosure(provider: &str) -> &'static str {
    match provider {
        "llm" => "modelNotice",
        "deepseek-account" | "deepseek-official" => "paidNotice",
        _ => "anonymousNotice",
    }
}
fn unavailable(provider: &str) -> &'static str {
    if provider == "llm" { "modelDisabled" } else { "providerUnavailable" }
}

impl PluginManagerSurface {
    pub(in crate::app) fn translation_event(
        &mut self,
        name: &str,
        ns: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if self.translation.editor.is_none() {
            return;
        }
        if name == "connection/reset"
            || (name == "settings/document-updated" && ns.is_none_or(|ns| ns == NS))
        {
            self.load_settings_directory(cx);
        }
        self.translation_providers(cx);
    }
    fn translation_providers(&mut self, cx: &mut Context<Self>) {
        self.translation.read += 1;
        self.translation.provider_failure = false;
        let read = self.translation.read;
        cx.spawn(async move |this, cx| {
            let metadata = rpc(LIMITS, json!({})).await.unwrap_or(Value::Null);
            let _ = this.update(cx, |page, cx| {
                page.translation.settle_providers(read, &metadata);
                cx.notify();
            });
        })
        .detach();
    }
    fn save_translation(&mut self, cx: &mut Context<Self>) {
        let Some(args) = self.translation.begin(self.settings_writable) else {
            return;
        };
        let mount = self.translation.mount;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let response = rpc("settings/mutate", args).await;
            let accepted = settle_settings_write(&this, cx, response).await;
            let _ = this.update(cx, |page, cx| {
                page.translation.finish(mount, accepted);
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn translation_slot(
        &mut self,
        slots: &mut SlotContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
            self.translation.unmount();
            return;
        }
        if self.translation.editor.is_none() {
            let editor = cx.new(|cx| {
                let mut input =
                    ComposerInput::new(Draft::new(self.translation.text(LANGUAGE)), "", cx);
                input.inherit_text_size();
                input
            });
            let sub = cx.subscribe(&editor, |page, editor, event, cx| {
                if matches!(event, ComposerInputEvent::DraftChanged) {
                    let text = editor.read(cx).draft().text().to_owned();
                    // Programmatic synchronization (e.g. reset) must not become a new override.
                    if page.translation.text(LANGUAGE) != text {
                        page.translation
                            .edit(LANGUAGE, Some(text), page.settings_writable);
                        cx.notify();
                    }
                }
            });
            self.translation.editor = Some((editor, sub));
            self.translation_providers(cx);
            self.load_settings_directory(cx);
        }
        slots
            .bundle_configs
            .insert(BUNDLE.to_owned(), vec![self.translation_card(window, cx)]);
    }
    fn translation_heading(&self, field: &'static str, cx: &mut Context<Self>) -> gpui::Div {
        let p = cx.theme().palette;
        let locale = self.locale;
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .min_h(px(28.))
            .child(lookup(locale, field));
        if self.translation.overridden(field) {
            let owner = cx.weak_entity();
            row = row
                .child(
                    div()
                        .text_color(p.alias_label_secondary)
                        .text_size(px(12.))
                        .child(lookup(locale, "overridden")),
                )
                .child(button(
                    if field == PROVIDER {
                        "cot-reset-provider"
                    } else {
                        "cot-reset-language"
                    },
                    lookup(locale, "reset"),
                    ButtonVariant::Outline,
                    ButtonSize::Sm,
                    None,
                    !self.translation.writable(self.settings_writable),
                    Some(Rc::new(move |_, cx| {
                        let _ = owner.update(cx, |page, cx| {
                            page.translation.edit(field, None, page.settings_writable);
                            cx.notify();
                        });
                    })),
                    cx,
                ));
        }
        row
    }
    fn translation_card(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let form = &self.translation;
        let p = cx.theme().palette;
        let locale = self.locale;
        let labels = form_labels(locale);
        let writable = form.writable(self.settings_writable);
        let mut body = div()
            .flex()
            .flex_col()
            .min_w_0()
            .w_full()
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(p.alias_label_primary);
        let notice = |text: &'static str| div().text_color(p.alias_label_secondary).child(text);
        if form.accepted.is_none() {
            return body.child(notice(labels.unavailable)).into_any_element();
        }
        if !self.settings_writable {
            body = body.child(notice(labels.read_only).mb(px(12.)));
        }
        let current = form.text(PROVIDER);
        if form.provider_failure {
            let owner = cx.weak_entity();
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(notice(labels.unavailable))
                    .child(button(
                        "cot-retry-providers",
                        lookup(locale, "retry"),
                        ButtonVariant::Outline,
                        ButtonSize::Sm,
                        None,
                        false,
                        Some(Rc::new(move |_, cx| {
                            let _ = owner.update(cx, |page, cx| {
                                page.translation_providers(cx);
                                cx.notify();
                            });
                        })),
                        cx,
                    )),
            );
        }
        let missing = form.providers_ready
            && !current.is_empty()
            && !form.providers.iter().any(|v| v == current);
        let mut items = Vec::<MenuEntry>::new();
        let mut selected = label(locale, current).to_owned();
        if missing {
            selected = interpolate(
                lookup(locale, "providerUnavailableOption"),
                &[("provider", &selected)],
            );
            let mut item = MenuItem::new(current, selected.clone());
            item.disabled = true;
            items.push(item.into());
        }
        items.extend(
            form.providers
                .iter()
                .map(|v| MenuEntry::from(MenuItem::new(v.clone(), label(locale, v)))),
        );
        let selectable = writable && !form.providers.is_empty();
        let anchor = div()
            .id("cot-provider")
            .flex()
            .items_center()
            .gap(px(6.))
            .w_full()
            .min_w_0()
            .h(px(32.))
            .px(px(8.))
            .rounded(px(radius::MD))
            .border(px(0.5))
            .border_color(p.alias_border_l4)
            .bg(p.alias_bg_base)
            .child(div().flex_1().min_w_0().truncate().child(selected))
            .child(icon("chevron-down-outline").size(12.))
            .when(selectable, |control| {
                control
                    .cursor_pointer()
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.translation.menu = !page.translation.menu;
                        cx.notify();
                    }))
            })
            .when(!selectable, |control| control.opacity(0.5));
        let (close, select) = (cx.weak_entity(), cx.weak_entity());
        let menu = Menu::new(
            form.menu && selectable,
            anchor.into_any_element(),
            move |_, cx| {
                let _ = close.update(cx, |page, cx| {
                    page.translation.menu = false;
                    cx.notify();
                });
            },
        )
        .compact(true)
        .portal(true)
        .items(items)
        .selected_id(Some(current))
        .on_select(move |value, _, cx| {
            let _ = select.update(cx, |page, cx| {
                page.translation.menu = false;
                if page.translation.providers.iter().any(|p| p == value) {
                    page.translation
                        .edit(PROVIDER, Some(value.into()), page.settings_writable);
                }
                cx.notify();
            });
        });
        body = body
            .child(notice(lookup(locale, "privacy")))
            .child(notice(lookup(locale, disclosure(current))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(self.translation_heading(PROVIDER, cx))
                    .child(menu)
                    .when(form.invalid(PROVIDER), |col| {
                        col.child(
                            notice(lookup(locale, "invalidProvider"))
                                .text_color(p.alias_state_error_primary),
                        )
                    })
                    .when(form.model_hint(), |col| {
                        let selected = [("selectedModel", lookup(locale, "selectedModel"))];
                        col.child(
                            div()
                                .text_color(p.alias_label_secondary)
                                .child(interpolate(lookup(locale, "modelHint"), &selected)),
                        )
                    })
                    .when(missing && !form.invalid(PROVIDER), |col| {
                        col.child(notice(lookup(locale, unavailable(current))))
                    }),
            );
        let invalid = form.invalid(LANGUAGE);
        let (editor, _) = form.editor.as_ref().expect("mounted language editor");
        let input = SettingsInputSeat {
            inputs: HashMap::from([(INPUT, editor.clone())]),
        }
        .render_native(
            INPUT,
            form.text(LANGUAGE),
            writable,
            invalid,
            32.,
            8.,
            radius::MD,
            13.,
            19.5,
            0.5,
            if invalid {
                p.alias_state_error_primary
            } else {
                p.alias_border_l4
            },
            p.alias_bg_base,
            p.alias_label_primary,
            window,
            cx,
        );
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(self.translation_heading(LANGUAGE, cx))
                .child(input)
                .child(notice(lookup(locale, "targetLanguageHint")))
                .when(invalid, |col| {
                    col.child(
                        notice(lookup(locale, "invalidLanguage"))
                            .text_color(p.alias_state_error_primary),
                    )
                }),
        );
        let owner = cx.weak_entity();
        let save = button(
            "cot-save",
            if form.draft.saving {
                labels.saving
            } else {
                labels.save
            },
            ButtonVariant::Primary,
            ButtonSize::Md,
            None,
            !form.can_save(self.settings_writable),
            Some(Rc::new(move |_, cx| {
                let _ = owner.update(cx, |page, cx| page.save_translation(cx));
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
                .when(form.draft.failed, |row| {
                    row.child(
                        notice(labels.save_failed)
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .text_color(p.alias_state_error_primary),
                    )
                })
                .child(save),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot(revision: u64) -> Value {
        json!({"ns":"cot-translation","value":{"provider":"deepseek-account","targetLanguage":"fr"},"user":{"provider":"deepseek-account","targetLanguage":"fr"},"base":{"provider":"google","targetLanguage":"auto"},"revision":revision})
    }
    #[test]
    fn translation_stages_resets_and_rejects_invalid_or_read_only_writes() {
        let mut form = Settings::default();
        assert!(!form.writable(true));
        form.publish(Some(&snapshot(12)));
        form.edit(PROVIDER, None, false);
        assert_eq!(form.text(PROVIDER), "deepseek-account");
        form.edit(PROVIDER, None, true);
        assert_eq!(form.text(PROVIDER), "google");
        assert!(!form.overridden(PROVIDER));
        form.edit(LANGUAGE, Some("en--US".into()), true);
        assert!(form.invalid(LANGUAGE));
        assert!(form.begin(true).is_none());
        form.edit(LANGUAGE, Some(" zh-Hant ".into()), true);
        form.publish(Some(&snapshot(13)));
        assert!(form.begin(false).is_none());
        assert_eq!(
            form.begin(true),
            Some(
                json!({"ns":"cot-translation","ops":[{"op":"unset","path":["provider"]},{"op":"set","path":["targetLanguage"],"value":"zh-Hant"}],"expectedRevision":12})
            )
        );
        assert!(form.begin(true).is_none());
        form.finish(0, false);
        assert!(form.draft.failed);
        assert_eq!(form.text(LANGUAGE), " zh-Hant ");
        assert_eq!(form.begin(true).unwrap()["expectedRevision"], 13);
        form.finish(0, true);
        assert!(!form.can_save(true));
    }
    #[test]
    fn provider_list_does_not_fall_back_or_accept_old_metadata() {
        let mut form = Settings::default();
        form.publish(Some(&snapshot(1)));
        form.read = 2;
        form.settle_providers(
            2,
            &json!({"availableProviders":["bing","google","unknown"]}),
        );
        form.settle_providers(1, &json!({"availableProviders":["deepseek-account"]}));
        assert_eq!(form.providers, ["bing", "google"]);
        assert_eq!(form.text(PROVIDER), "deepseek-account");
        assert_eq!(disclosure(form.text(PROVIDER)), "paidNotice");
        form.edit(PROVIDER, Some("google".into()), true);
        assert_eq!(disclosure(form.text(PROVIDER)), "anonymousNotice");
        assert_eq!(
            form.begin(true).unwrap()["ops"],
            json!([{"op":"set","path":["provider"],"value":"google"}])
        );
    }
    #[test]
    fn unavailable_metadata_preserves_choices_and_an_old_save_cannot_clear_a_new_draft() {
        let mut form = Settings::default();
        form.publish(Some(&snapshot(12)));
        form.settle_providers(0, &json!({"availableProviders":["google"]}));
        form.settle_providers(0, &Value::Null);
        assert!(form.provider_failure);
        assert_eq!(form.providers, ["google"]);
        form.mount = 2;
        form.edit(LANGUAGE, None, true);
        form.finish(1, true);
        assert_eq!(form.text(LANGUAGE), "auto");
        assert_eq!(
            form.begin(true).unwrap()["ops"],
            json!([{"op":"unset","path":["targetLanguage"]}])
        );
    }
    #[test]
    fn the_selected_model_is_offered_named_and_saved_where_the_packages_have_it() {
        let mut form = Settings::default();
        form.publish(Some(
            &json!({"ns":"cot-translation","value":{"provider":"bing"},"user":{},"base":{"provider":"bing"},"revision":1}),
        ));
        assert!(!form.model_hint());
        form.settle_providers(0, &json!({"availableProviders":["bing","google","llm"]}));
        assert_eq!(form.providers, ["bing", "google", "llm"]);
        assert!(form.model_hint());
        assert_eq!(label(Locale::En, "llm"), "Selected model");
        form.edit(PROVIDER, Some("llm".into()), true);
        assert_eq!(disclosure(form.text(PROVIDER)), "modelNotice");
        assert!(form.model_hint(), "not saved yet");
        assert_eq!(
            form.begin(true).unwrap()["ops"],
            json!([{"op":"set","path":["provider"],"value":"llm"}])
        );
    }
    #[test]
    fn translation_card_uses_all_eight_dictionaries() {
        for locale in Locale::ALL {
            for name in [
                "privacy",
                "paidNotice",
                "anonymousNotice",
                "selectedModel",
                "modelNotice",
                "modelHint",
                "modelFailed",
                "modelDisabled",
                "targetLanguageHint",
                "providerUnavailable",
                "providerUnavailableOption",
                "invalidLanguage",
                "invalidProvider",
                "reset",
                "overridden",
                "provider",
                "targetLanguage",
            ] {
                assert_ne!(lookup(locale, name), name);
            }
            assert!(!label(locale, "deepseek-official").is_empty());
        }
    }
}
