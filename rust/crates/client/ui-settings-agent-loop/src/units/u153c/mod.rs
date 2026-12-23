//! Agent loop settings: the parallel tool-call limit.

pub mod locales;

use std::rc::Rc;

use dsh_ui_prelude::gpui::{AnyElement, App, Div, FontWeight, Rgba, Window, prelude::*};
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, px};

pub const NAMESPACE: &str = "agent-loop";
pub const LOCALE_NAMESPACE: &str = "settings.agentLoop";
pub const SLOT: &str = "plugins.item";
pub const ORDER: i32 = 30;
pub const FIELD: &str = "maxParallelToolCalls";
pub const INPUT_ID: &str = "plugin-config-agent-loop-parallel";

/// Whether the Host supplies this namespace and its snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    #[default]
    Loading,
    Ready,
    Unavailable,
}

/// The accepted value and its two layers. Override marking is presence in
/// the raw user layer, not equality or inequality to the composed value.
#[derive(Clone, Copy, Debug, Default)]
pub struct Snapshot {
    pub availability: Availability,
    pub writable: bool,
    pub revision: Option<u64>,
    pub value: Option<f64>,
    pub base: Option<f64>,
    pub user_has_field: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operation {
    Set(f64),
    Unset,
}

/// A single atomic Host mutation against the revision at the first draft edit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mutation {
    pub path: [&'static str; 1],
    pub op: Operation,
    pub expected_revision: Option<u64>,
}

struct Draft {
    text: String,
    clear: bool,
}

/// One controller per plugin effect; the page discards drafts on unmount.
#[derive(Default)]
pub struct Controller {
    accepted: Snapshot,
    staged: Option<Draft>,
    baseline: Option<u64>,
    saving: bool,
    failed: bool,
}

/// The card's combined accepted and staged view.
pub struct State {
    pub available: bool,
    pub writable: bool,
    pub dirty: bool,
    pub invalid: bool,
    pub saving: bool,
    pub failed: bool,
    pub text: String,
    pub overridden: bool,
}

fn format(value: Option<f64>) -> String {
    value.map_or_else(String::new, |value| {
        ryu_js::Buffer::new().format(value).to_owned()
    })
}

fn ecmascript_whitespace(ch: char) -> bool {
    matches!(ch, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

fn parse_power_of_two_radix(digits: &str, radix: u32) -> Option<f64> {
    let digit_bits = radix.trailing_zeros();
    let mut significand = 0u64;
    let mut significand_bits = 0u32;
    let mut extra_bits = 0u64;
    let mut round = false;
    let mut sticky = false;
    for digit in digits.chars() {
        let digit = u64::from(digit.to_digit(radix)?);
        for bit_index in (0..digit_bits).rev() {
            let bit = (digit >> bit_index) & 1;
            if significand_bits == 0 {
                if bit == 0 {
                    continue;
                }
                significand = 1;
                significand_bits = 1;
                continue;
            }
            if significand_bits < 53 {
                significand = (significand << 1) | bit;
                significand_bits += 1;
            } else {
                if extra_bits == 0 {
                    round = bit != 0;
                } else {
                    sticky |= bit != 0;
                }
                extra_bits += 1;
            }
        }
    }
    if significand_bits == 0 {
        return Some(0.);
    }
    if round && (sticky || significand & 1 != 0) {
        significand += 1;
        if significand == 1u64 << 53 {
            significand >>= 1;
            extra_bits += 1;
        }
    }
    let width = 64 - significand.leading_zeros();
    let exponent = extra_bits.checked_add(u64::from(width - 1))?;
    if exponent > 1023 {
        return Some(f64::INFINITY);
    }
    let fraction = (significand << (53 - width)) & ((1u64 << 52) - 1);
    Some(f64::from_bits(((exponent + 1023) << 52) | fraction))
}

fn parse(text: &str) -> Option<Operation> {
    let text = text.trim_matches(ecmascript_whitespace);
    if text.is_empty() {
        return Some(Operation::Unset);
    }
    let radix = match text.as_bytes().get(..2) {
        Some(b"0x" | b"0X") => Some(16),
        Some(b"0b" | b"0B") => Some(2),
        Some(b"0o" | b"0O") => Some(8),
        _ => None,
    };
    let value = if let Some(radix) = radix {
        let digits = &text[2..];
        if digits.is_empty() {
            return None;
        }
        parse_power_of_two_radix(digits, radix)?
    } else {
        text.parse::<f64>().ok()?
    };
    value.is_finite().then_some(Operation::Set(value))
}

impl Controller {
    pub fn new(accepted: Snapshot) -> Self {
        Self {
            accepted,
            ..Self::default()
        }
    }

    /// Replace the accepted snapshot, without changing the revision of an in-flight draft.
    pub fn publish_accepted(&mut self, snapshot: Snapshot) {
        self.accepted = snapshot;
    }

    fn stage(&mut self, draft: Draft) {
        if self.staged.is_none() {
            self.baseline = self.accepted.revision;
        }
        self.staged = Some(draft);
        self.failed = false;
    }

    pub fn edit(&mut self, text: String) {
        self.stage(Draft { text, clear: false });
    }

    pub fn reset(&mut self) {
        self.stage(Draft {
            text: format(self.accepted.base),
            clear: true,
        });
    }

    pub fn discard(&mut self) {
        self.staged = None;
        self.baseline = None;
        self.failed = false;
    }

    fn plan(&self) -> Option<Option<Operation>> {
        let draft = self.staged.as_ref()?;
        if draft.clear {
            return self
                .accepted
                .user_has_field
                .then_some(Some(Operation::Unset));
        }
        (draft.text != format(self.accepted.value)).then(|| parse(&draft.text))
    }

    pub fn state(&self) -> State {
        let plan = self.plan();
        let (text, overridden) = match &self.staged {
            None => (format(self.accepted.value), self.accepted.user_has_field),
            Some(draft) => (
                draft.text.clone(),
                !draft.clear && matches!(parse(&draft.text), Some(Operation::Set(_))),
            ),
        };
        State {
            available: self.accepted.availability == Availability::Ready,
            writable: self.accepted.writable,
            dirty: plan.is_some(),
            invalid: plan == Some(None),
            saving: self.saving,
            failed: self.failed,
            text,
            overridden,
        }
    }

    /// Begin saving only when there is a valid write and the Host is writable.
    pub fn begin_save(&mut self) -> Option<Mutation> {
        let op = self.plan().flatten()?;
        if self.saving || !self.accepted.writable {
            return None;
        }
        self.saving = true;
        self.failed = false;
        Some(Mutation {
            path: [FIELD],
            op,
            expected_revision: self.baseline,
        })
    }

    /// Settle after the Host's acceptance or recovery read, not speculatively.
    pub fn finish_save(&mut self, accepted: bool) {
        if !self.saving {
            return;
        }
        if accepted {
            self.discard();
        }
        self.saving = false;
        self.failed = !accepted;
    }
}

/// Lifetime owner of the locale, form subscription and served-only slot registration.
pub trait Registry {
    type Registration;
    fn register_locale(
        &mut self,
        namespace: &'static str,
        lookup: fn(Locale, &str) -> Option<&'static str>,
    ) -> Self::Registration;
    fn bind_scope(&mut self, namespace: &'static str) -> Self::Registration;
    fn while_served(&mut self, namespace: &'static str, entry: Entry) -> Self::Registration;
}

/// Ordered contribution rendered either as a summary or a page by Plugins.
pub struct Entry {
    pub slot: &'static str,
    pub id: &'static str,
    pub order: i32,
    pub locale: &'static str,
    pub label: fn(Locale) -> &'static str,
}

pub fn mount<R: Registry>(registry: &mut R) -> [R::Registration; 3] {
    [
        registry.register_locale(LOCALE_NAMESPACE, locales::lookup),
        registry.bind_scope(NAMESPACE),
        registry.while_served(
            NAMESPACE,
            Entry {
                slot: SLOT,
                id: NAMESPACE,
                order: ORDER,
                locale: LOCALE_NAMESPACE,
                label: |locale| copy(locale, "title"),
            },
        ),
    ]
}

fn copy(locale: Locale, key: &str) -> &'static str {
    locales::lookup(locale, key).expect("owned agent loop copy")
}

pub fn render_summary(locale: Locale) -> &'static str {
    copy(locale, "description")
}

#[derive(Clone)]
pub enum Gesture {
    Edit(String),
    Reset,
    Save,
}

pub type Dispatch = Rc<dyn Fn(Gesture, &mut Window, &mut App)>;

/// The cross-unit single-line input seat. It owns text editing, selection, IME
/// and focus; the field view supplies the accepted/staged value and appearance.
pub trait Input {
    fn render(
        &self,
        spec: InputSpec<'_>,
        dispatch: &Dispatch,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement;
}

pub struct InputSpec<'a> {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub text: &'a str,
    pub writable: bool,
    pub invalid: bool,
    pub height: f32,
    pub padding_x: f32,
    pub radius: f32,
    pub font_size: f32,
    pub line_height: f32,
    pub border_width: f32,
    pub border: Rgba,
    pub focused_border: Rgba,
    pub fill: Rgba,
    pub ink: Rgba,
}

fn action(
    id: &'static str,
    body: Div,
    gesture: Gesture,
    dispatch: &Dispatch,
    cx: &App,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let click = dispatch.clone();
    let key_down = dispatch.clone();
    let key_up = dispatch.clone();
    let click_gesture = gesture.clone();
    let key_down_gesture = gesture.clone();
    body.id(id)
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .cursor_pointer()
        .on_click(move |_, window, cx| click(click_gesture.clone(), window, cx))
        .on_key_down(
            move |event, window, cx| match event.keystroke.key.as_str() {
                "enter" => {
                    cx.stop_propagation();
                    key_down(key_down_gesture.clone(), window, cx);
                }
                "space" => cx.stop_propagation(),
                _ => {}
            },
        )
        .on_key_up(move |event, window, cx| {
            if event.keystroke.key.as_str() == "space" {
                cx.stop_propagation();
                key_up(gesture.clone(), window, cx);
            }
        })
}

/// Render the Plugins detail's native form. The enclosing page owns scroll and title chrome.
pub fn render_page(
    state: &State,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    let t = |key| copy(locale, key);
    let secondary = |text| {
        div()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(p.alias_label_tertiary)
            .child(text)
    };
    if !state.available {
        return secondary(t("unavailable")).mb(px(12.));
    }
    let message = if state.invalid {
        t("invalidNumber")
    } else {
        t("maxParallelHint")
    };
    let input = input.render(
        InputSpec {
            id: INPUT_ID,
            label: t("maxParallel"),
            description: message,
            text: &state.text,
            writable: state.writable,
            invalid: state.invalid,
            height: 34.,
            padding_x: 12.,
            radius: 12.,
            font_size: 13.,
            line_height: 19.5,
            border_width: 0.5,
            border: if state.invalid {
                p.alias_state_error_primary
            } else {
                p.alias_border_l4
            },
            focused_border: if state.invalid {
                p.alias_state_error_primary
            } else {
                p.alias_state_business_primary
            },
            fill: p.alias_bg_layer_3,
            ink: if state.writable {
                p.alias_label_primary
            } else {
                p.alias_label_tertiary
            },
        },
        dispatch,
        window,
        cx,
    );
    let mut head = div().flex().items_center().gap(px(8.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(13.))
                    .line_height(px(19.5))
                    .text_color(p.alias_label_primary)
                    .child(t("maxParallel")),
            ),
    );
    if state.overridden {
        let reset = div()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(p.alias_label_secondary)
            .child(t("reset"));
        head = head.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px(px(8.))
                        .py(px(1.))
                        .rounded_full()
                        .bg(p.alias_bg_module_platform)
                        .text_size(px(11.))
                        .line_height(px(17.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_secondary)
                        .whitespace_nowrap()
                        .child(t("overridden")),
                )
                .child(if state.writable {
                    action("agent-loop-reset", reset, Gesture::Reset, dispatch, cx)
                        .hover(move |s| s.text_color(p.alias_label_primary))
                        .into_any_element()
                } else {
                    reset.cursor_default().into_any_element()
                }),
        );
    }
    let save = div()
        .flex()
        .items_center()
        .justify_center()
        .px(px(15.))
        .h(px(31.5))
        .rounded(px(12.))
        .text_size(px(13.))
        .line_height(px(19.5))
        .bg(p.alias_label_primary)
        .text_color(p.alias_bg_layer_3)
        .child(t(if state.saving { "saving" } else { "save" }));
    let save = if !state.dirty || state.invalid || state.saving {
        // A disabled button fades as a whole, so its label keeps its color
        // against the page.
        save.bg(dsh_ui_prelude::gpui::Hsla::from(p.alias_label_primary).opacity(0.4))
            .cursor_default()
            .into_any_element()
    } else {
        action("agent-loop-save", save, Gesture::Save, dispatch, cx).into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .when(!state.writable, |d| {
            d.child(secondary(t("readOnly")).mb(px(12.)))
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .py(px(12.))
                .child(head)
                .child(input)
                .child(
                    secondary(message)
                        .when(state.invalid, |d| d.text_color(p.alias_state_error_primary)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .pt(px(16.))
                .when(state.failed, |d| {
                    d.child(
                        secondary(t("saveFailed"))
                            .flex_1()
                            .min_w_0()
                            .text_color(p.alias_state_error_primary),
                    )
                })
                .child(save),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(value: Option<f64>, base: Option<f64>, user_has_field: bool) -> Snapshot {
        Snapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(1),
            value,
            base,
            user_has_field,
        }
    }

    #[test]
    fn every_locale_covers_every_owned_key_and_the_summary_is_the_description() {
        const KEYS: [&str; 12] = [
            "title",
            "description",
            "maxParallel",
            "maxParallelHint",
            "overridden",
            "reset",
            "readOnly",
            "unavailable",
            "save",
            "saving",
            "saveFailed",
            "invalidNumber",
        ];
        for locale in [
            Locale::En,
            Locale::Zh,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            for key in KEYS {
                assert!(locales::lookup(locale, key).is_some(), "{locale:?} {key}");
            }
        }
        assert_eq!(
            render_summary(Locale::En),
            "Control how the Agent dispatches tool calls."
        );
        assert_eq!(
            render_summary(Locale::Zh),
            "控制 Agent 派发工具调用的方式。"
        );
    }

    #[test]
    fn mount_registers_the_plugins_item_contract_while_served() {
        #[derive(Default)]
        struct Harness {
            locales: Vec<&'static str>,
            scopes: Vec<&'static str>,
            served: Vec<(&'static str, &'static str, i32, &'static str)>,
        }
        impl Registry for Harness {
            type Registration = ();
            fn register_locale(
                &mut self,
                namespace: &'static str,
                _lookup: fn(Locale, &str) -> Option<&'static str>,
            ) {
                self.locales.push(namespace);
            }
            fn bind_scope(&mut self, namespace: &'static str) {
                self.scopes.push(namespace);
            }
            fn while_served(&mut self, namespace: &'static str, entry: Entry) {
                self.served
                    .push((namespace, entry.id, entry.order, entry.locale));
            }
        }
        let mut harness = Harness::default();
        mount(&mut harness);
        assert_eq!(harness.locales, [LOCALE_NAMESPACE]);
        assert_eq!(harness.scopes, [NAMESPACE]);
        assert_eq!(
            harness.served,
            [(NAMESPACE, NAMESPACE, ORDER, LOCALE_NAMESPACE)]
        );
    }

    #[test]
    fn number_formatting_is_ecmascript_string_conversion() {
        assert_eq!(format(None), "");
        assert_eq!(format(Some(0.)), "0");
        assert_eq!(format(Some(-0.)), "0");
        assert_eq!(format(Some(1e20)), "100000000000000000000");
        assert_eq!(format(Some(1e21)), "1e+21");
        assert_eq!(format(Some(1.234e21)), "1.234e+21");
        assert_eq!(format(Some(1e-6)), "0.000001");
        assert_eq!(format(Some(1e-7)), "1e-7");
        assert_eq!(format(Some(5e-324)), "5e-324");
        assert_eq!(
            format(Some(1.7976931348623157e308)),
            "1.7976931348623157e+308"
        );
        assert_eq!(
            format(Some(f64::from_bits(0xc2322400ce518400))),
            "-77913443921.51562"
        );
    }

    #[test]
    fn number_parsing_is_ecmascript_number_conversion_before_the_finite_check() {
        assert_eq!(parse(""), Some(Operation::Unset));
        assert_eq!(parse("\u{feff} \t\r\n\u{3000}"), Some(Operation::Unset));
        assert_eq!(parse(" +12.5e2 "), Some(Operation::Set(1250.)));
        assert_eq!(parse("0x10"), Some(Operation::Set(16.)));
        assert_eq!(parse("0Xf"), Some(Operation::Set(15.)));
        assert_eq!(parse("0b11"), Some(Operation::Set(3.)));
        assert_eq!(parse("0o10"), Some(Operation::Set(8.)));
        assert_eq!(parse("+0x10"), None);
        assert_eq!(parse("0x"), None);
        assert_eq!(parse("0b102"), None);
        assert_eq!(parse("Infinity"), None);
        assert_eq!(parse("1e309"), None);
    }

    #[test]
    fn power_of_two_radix_rounds_once_to_nearest_even() {
        let Some(Operation::Set(tie_down)) = parse("0x20000000000001") else {
            panic!("hex integer parses")
        };
        assert_eq!(tie_down.to_bits(), 0x4340000000000000);
        let Some(Operation::Set(tie_up)) = parse("0x20000000000003") else {
            panic!("hex integer parses")
        };
        assert_eq!(tie_up.to_bits(), 0x4340000000000002);
        let Some(Operation::Set(long)) = parse("0x369c4596c8da1964b2d2bc815a47c5f0dfb4a5d8a064df")
        else {
            panic!("long hex integer parses")
        };
        assert_eq!(long.to_bits(), 0x4b4b4e22cb646d0d);
    }

    #[test]
    fn effective_value_is_shown_clean_and_user_presence_marks_the_override() {
        let form = Controller::new(ready(Some(10.), Some(10.), true));
        let state = form.state();
        assert!(state.available);
        assert!(!state.dirty);
        assert!(!state.invalid);
        assert_eq!(state.text, "10");
        assert!(state.overridden);
    }

    #[test]
    fn settling_back_to_the_shown_value_leaves_no_write() {
        let mut form = Controller::new(ready(Some(10.), Some(10.), false));
        form.edit("4".into());
        assert!(form.state().dirty);
        form.edit("10".into());
        assert!(!form.state().dirty);
        assert!(form.begin_save().is_none());
    }

    #[test]
    fn an_invalid_draft_blocks_the_write_without_being_dropped() {
        let mut form = Controller::new(ready(Some(10.), Some(10.), false));
        form.edit("soon".into());
        assert!(form.state().dirty);
        assert!(form.state().invalid);
        assert!(!form.state().overridden);
        assert!(form.begin_save().is_none());
        assert_eq!(form.state().text, "soon");
    }

    #[test]
    fn emptying_the_control_stages_an_unset_even_without_an_existing_override() {
        let mut form = Controller::new(ready(Some(10.), Some(10.), false));
        form.edit("   ".into());
        assert!(!form.state().overridden);
        assert!(!form.state().invalid);
        assert_eq!(form.begin_save().unwrap().op, Operation::Unset);
    }

    #[test]
    fn resetting_an_inherited_field_is_no_change() {
        let mut form = Controller::new(ready(Some(10.), Some(10.), false));
        form.reset();
        assert!(!form.state().dirty);
        assert!(form.begin_save().is_none());
    }

    #[test]
    fn discard_restores_the_accepted_value_and_a_second_save_is_not_started() {
        let mut form = Controller::new(ready(Some(10.), Some(10.), false));
        form.edit("4".into());
        assert!(form.begin_save().is_some());
        assert!(form.begin_save().is_none());
        form.finish_save(false);
        assert!(form.state().failed);
        form.discard();
        assert_eq!(form.state().text, "10");
        assert!(!form.state().dirty);
        assert!(!form.state().failed);
    }

    #[test]
    fn read_only_and_unavailable_snapshots_do_not_write() {
        let mut form = Controller::new(Snapshot {
            writable: false,
            ..ready(Some(10.), Some(10.), false)
        });
        form.edit("4".into());
        assert!(form.begin_save().is_none());

        let unavailable = Controller::new(Snapshot::default()).state();
        assert!(!unavailable.available);
        assert!(!unavailable.writable);
    }

    #[test]
    fn revision_is_captured_at_edit_and_a_refusal_preserves_the_draft() {
        let settings = Snapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(4),
            value: Some(8.),
            base: Some(8.),
            user_has_field: false,
        };
        let mut form = Controller::new(settings);
        form.edit("12".into());
        form.publish_accepted(Snapshot {
            revision: Some(5),
            ..settings
        });
        let write = form.begin_save().unwrap();
        assert_eq!(write.expected_revision, Some(4));
        assert_eq!(write.op, Operation::Set(12.));
        form.finish_save(false);
        assert!(form.state().failed);
        assert_eq!(form.state().text, "12");
        form.discard();
        assert_eq!(form.state().text, "8");
    }

    #[test]
    fn reset_previews_composition_and_clears_the_user_layer_on_save() {
        let mut form = Controller::new(Snapshot {
            writable: true,
            value: Some(3.),
            base: Some(8.),
            user_has_field: true,
            ..Snapshot::default()
        });
        assert!(form.state().overridden);
        form.reset();
        assert_eq!(form.state().text, "8");
        assert!(!form.state().overridden);
        assert_eq!(form.begin_save().unwrap().op, Operation::Unset);
    }
}
