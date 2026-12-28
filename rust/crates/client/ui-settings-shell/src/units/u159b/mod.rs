//! Shell executor settings page (`packages/client/ui-settings-shell`).
//!
//! Edits `timeoutMs` and `maxOutputBytes` over whichever shell executor entry
//! (`bash-sandbox` or `pwsh-sandbox`) the Host serves, registering into the
//! Plugins page's `plugins.item` slot at order 40.

pub mod locales;

use std::collections::BTreeSet;
use std::rc::Rc;

use dsh_ui_prelude::gpui::{AnyElement, App, Div, FontWeight, Rgba, Window, prelude::*};
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, metrics::radius, px};

pub const BASH_NS: &str = "bash-sandbox";
pub const PWSH_NS: &str = "pwsh-sandbox";
pub const LOCALE_NAMESPACE: &str = "settings.shell";
pub const SLOT: &str = "plugins.item";
pub const ENTRY_ID: &str = "shell";
pub const ORDER: i32 = 40;
pub const TIMEOUT_INPUT_ID: &str = "plugin-config-shell-timeout";
pub const OUTPUT_INPUT_ID: &str = "plugin-config-shell-output";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShellField {
    TimeoutMs,
    MaxOutputBytes,
}

impl ShellField {
    pub const fn key(self) -> &'static str {
        match self {
            Self::TimeoutMs => "timeoutMs",
            Self::MaxOutputBytes => "maxOutputBytes",
        }
    }

    pub const fn input_id(self) -> &'static str {
        match self {
            Self::TimeoutMs => TIMEOUT_INPUT_ID,
            Self::MaxOutputBytes => OUTPUT_INPUT_ID,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    #[default]
    Loading,
    Ready,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldSnapshot {
    pub value: Option<f64>,
    pub base: Option<f64>,
    pub user_has_field: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShellSnapshot {
    pub availability: Availability,
    pub writable: bool,
    pub revision: Option<u64>,
    pub timeout_ms: FieldSnapshot,
    pub max_output_bytes: FieldSnapshot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operation {
    Set(f64),
    Unset,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mutation {
    pub path: [&'static str; 1],
    pub op: Operation,
    pub expected_revision: Option<u64>,
}

#[derive(Clone, Debug)]
struct Draft {
    text: String,
    clear: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldState {
    pub text: String,
    pub overridden: bool,
    pub invalid: bool,
    pub dirty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellCardState {
    pub available: bool,
    pub writable: bool,
    pub dirty: bool,
    pub invalid: bool,
    pub saving: bool,
    pub failed: bool,
    pub timeout_ms: FieldState,
    pub max_output_bytes: FieldState,
}

fn format_number(value: Option<f64>) -> String {
    value.map_or_else(String::new, |value| {
        ryu_js::Buffer::new().format(value).to_owned()
    })
}

fn ecmascript_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000d}'
            | '\u{0020}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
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

fn parse_number(text: &str) -> Option<Operation> {
    let trimmed = text.trim_matches(ecmascript_whitespace);
    if trimmed.is_empty() {
        return Some(Operation::Unset);
    }
    let radix = match trimmed.as_bytes().get(..2) {
        Some(b"0x" | b"0X") => Some(16),
        Some(b"0b" | b"0B") => Some(2),
        Some(b"0o" | b"0O") => Some(8),
        _ => None,
    };
    let value = if let Some(radix) = radix {
        let digits = &trimmed[2..];
        if digits.is_empty() {
            return None;
        }
        parse_power_of_two_radix(digits, radix)?
    } else {
        trimmed.parse::<f64>().ok()?
    };
    value.is_finite().then_some(Operation::Set(value))
}

#[derive(Default)]
pub struct ShellCardController {
    accepted: ShellSnapshot,
    timeout_draft: Option<Draft>,
    output_draft: Option<Draft>,
    staged_order: Vec<ShellField>,
    baseline: Option<u64>,
    saving: bool,
    failed: bool,
}

impl ShellCardController {
    pub fn new(accepted: ShellSnapshot) -> Self {
        Self {
            accepted,
            ..Self::default()
        }
    }

    pub fn publish_accepted(&mut self, snapshot: ShellSnapshot) {
        self.accepted = snapshot;
    }

    fn has_any_draft(&self) -> bool {
        self.timeout_draft.is_some() || self.output_draft.is_some()
    }

    fn stage(&mut self, field: ShellField, draft: Draft) {
        if !self.has_any_draft() {
            self.baseline = self.accepted.revision;
        }
        if !self.staged_order.contains(&field) {
            self.staged_order.push(field);
        }
        match field {
            ShellField::TimeoutMs => self.timeout_draft = Some(draft),
            ShellField::MaxOutputBytes => self.output_draft = Some(draft),
        }
        self.failed = false;
    }

    pub fn edit(&mut self, field: ShellField, text: String) {
        self.stage(field, Draft { text, clear: false });
    }

    pub fn reset_field(&mut self, field: ShellField) {
        let base = match field {
            ShellField::TimeoutMs => self.accepted.timeout_ms.base,
            ShellField::MaxOutputBytes => self.accepted.max_output_bytes.base,
        };
        self.stage(
            field,
            Draft {
                text: format_number(base),
                clear: true,
            },
        );
    }

    pub fn discard(&mut self) {
        self.timeout_draft = None;
        self.output_draft = None;
        self.staged_order.clear();
        self.baseline = None;
        self.failed = false;
    }

    fn plan_field(snap: FieldSnapshot, draft: Option<&Draft>) -> Option<Option<Operation>> {
        let draft = draft?;
        if draft.clear {
            return snap.user_has_field.then_some(Some(Operation::Unset));
        }
        (draft.text != format_number(snap.value)).then(|| parse_number(&draft.text))
    }

    fn field_state(snap: FieldSnapshot, draft: Option<&Draft>) -> FieldState {
        let plan = Self::plan_field(snap, draft);
        let (text, overridden) = match draft {
            None => (format_number(snap.value), snap.user_has_field),
            Some(d) => (
                d.text.clone(),
                !d.clear && matches!(parse_number(&d.text), Some(Operation::Set(_))),
            ),
        };
        FieldState {
            text,
            overridden,
            invalid: plan == Some(None),
            dirty: plan.is_some(),
        }
    }

    pub fn state(&self) -> ShellCardState {
        let timeout_ms = Self::field_state(self.accepted.timeout_ms, self.timeout_draft.as_ref());
        let max_output_bytes =
            Self::field_state(self.accepted.max_output_bytes, self.output_draft.as_ref());
        ShellCardState {
            available: self.accepted.availability == Availability::Ready,
            writable: self.accepted.writable,
            dirty: timeout_ms.dirty || max_output_bytes.dirty,
            invalid: timeout_ms.invalid || max_output_bytes.invalid,
            saving: self.saving,
            failed: self.failed,
            timeout_ms,
            max_output_bytes,
        }
    }

    pub fn begin_save(&mut self) -> Option<Vec<Mutation>> {
        if self.saving || !self.accepted.writable {
            return None;
        }
        let mut mutations = Vec::new();
        for field in self.staged_order.iter().copied() {
            let (snap, draft) = match field {
                ShellField::TimeoutMs => (self.accepted.timeout_ms, self.timeout_draft.as_ref()),
                ShellField::MaxOutputBytes => {
                    (self.accepted.max_output_bytes, self.output_draft.as_ref())
                }
            };
            match Self::plan_field(snap, draft) {
                Some(Some(op)) => mutations.push(Mutation {
                    path: [field.key()],
                    op,
                    expected_revision: self.baseline,
                }),
                Some(None) => return None,
                None => {}
            }
        }
        if mutations.is_empty() {
            return None;
        }
        self.saving = true;
        self.failed = false;
        Some(mutations)
    }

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

/// Select whichever shell namespace (`pwsh-sandbox` or `bash-sandbox`) is served.
pub fn active_namespace(served: &BTreeSet<&str>) -> Option<&'static str> {
    if served.contains(PWSH_NS) {
        Some(PWSH_NS)
    } else if served.contains(BASH_NS) {
        Some(BASH_NS)
    } else {
        None
    }
}

pub trait Registry {
    type Registration;
    fn register_locale(
        &mut self,
        namespace: &'static str,
        lookup: fn(Locale, &str) -> Option<&'static str>,
    ) -> Self::Registration;
    fn bind_scope(&mut self, namespace: &'static str) -> Self::Registration;
    fn while_served_any(
        &mut self,
        namespaces: &'static [&'static str],
        entry: Entry,
    ) -> Self::Registration;
}

pub struct Entry {
    pub slot: &'static str,
    pub id: &'static str,
    pub order: i32,
    pub locale: &'static str,
    pub label: fn(Locale) -> &'static str,
}

pub fn mount<R: Registry>(registry: &mut R) -> [R::Registration; 4] {
    static SERVED: [&str; 2] = [BASH_NS, PWSH_NS];
    [
        registry.register_locale(LOCALE_NAMESPACE, locales::lookup),
        registry.bind_scope(BASH_NS),
        registry.bind_scope(PWSH_NS),
        registry.while_served_any(
            &SERVED,
            Entry {
                slot: SLOT,
                id: ENTRY_ID,
                order: ORDER,
                locale: LOCALE_NAMESPACE,
                label: |locale| copy(locale, "title"),
            },
        ),
    ]
}

fn copy(locale: Locale, key: &str) -> &'static str {
    locales::lookup(locale, key).expect("owned shell settings copy")
}

pub fn render_summary(locale: Locale) -> &'static str {
    copy(locale, "description")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
    Edit { field: ShellField, text: String },
    Reset(ShellField),
    Save,
    Discard,
}

pub type Dispatch = Rc<dyn Fn(Gesture, &mut Window, &mut App)>;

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
    pub field: ShellField,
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

fn action_button(
    id: &'static str,
    body: Div,
    gesture: Gesture,
    dispatch: &Dispatch,
    cx: &App,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let click = dispatch.clone();
    let key_down = dispatch.clone();
    let key_down_gesture = gesture.clone();
    let key_up = dispatch.clone();
    let key_up_gesture = gesture.clone();
    body.id(id)
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .cursor_pointer()
        .on_click(move |_, window, cx| click(gesture.clone(), window, cx))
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
                key_up(key_up_gesture.clone(), window, cx);
            }
        })
}

fn render_field(
    field: ShellField,
    field_state: &FieldState,
    writable: bool,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    let (label_key, hint_key, reset_id) = match field {
        ShellField::TimeoutMs => ("timeoutMs", "timeoutMsHint", "shell-timeout-reset"),
        ShellField::MaxOutputBytes => {
            ("maxOutputBytes", "maxOutputBytesHint", "shell-output-reset")
        }
    };
    let label = copy(locale, label_key);
    let hint = copy(locale, hint_key);

    let label_group = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(19.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(label),
        );
    let mut header = div().flex().items_center().gap(px(8.0)).child(label_group);

    if field_state.overridden {
        let reset_body = div()
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .child(copy(locale, "reset"));
        let reset_el: AnyElement = if writable {
            action_button(
                reset_id,
                reset_body.hover(move |s| s.text_color(p.alias_label_primary)),
                Gesture::Reset(field),
                dispatch,
                cx,
            )
            .into_any_element()
        } else {
            reset_body.cursor_default().into_any_element()
        };
        header = header.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(1.0))
                        .rounded(px(999.0))
                        .bg(p.alias_bg_module_platform)
                        .text_size(px(11.0))
                        .line_height(px(17.0))
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .text_color(p.alias_label_secondary)
                        .child(copy(locale, "overridden")),
                )
                .child(reset_el),
        );
    }

    let input_el = input.render(
        InputSpec {
            field,
            id: field.input_id(),
            label,
            description: hint,
            text: &field_state.text,
            writable,
            invalid: field_state.invalid,
            height: 34.0,
            padding_x: 12.0,
            radius: radius::MD,
            font_size: 13.0,
            line_height: 19.5,
            border_width: 0.5,
            border: if field_state.invalid {
                p.alias_state_error_primary
            } else {
                p.alias_border_l4
            },
            focused_border: p.alias_state_business_primary,
            fill: p.alias_bg_layer_3,
            ink: if writable {
                p.alias_label_primary
            } else {
                p.alias_label_tertiary
            },
        },
        dispatch,
        window,
        cx,
    );

    let (message, message_color) = if field_state.invalid {
        (copy(locale, "invalidNumber"), p.alias_state_error_primary)
    } else {
        (hint, p.alias_label_tertiary)
    };

    let mut column = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .py(px(12.0))
        .child(header)
        .child(input_el)
        .child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(message_color)
                .child(message),
        );

    if field == ShellField::MaxOutputBytes {
        column = column.border_t(px(0.5)).border_color(p.alias_border_l2);
    }

    column
}

pub fn render_page(
    state: &ShellCardState,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    let labels = locales::form_labels(locale);

    if !state.available {
        return div()
            .mb(px(12.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary)
            .child(labels.unavailable);
    }

    let mut root = div().flex().flex_col().w_full();

    if !state.writable {
        root = root.child(
            div()
                .mb(px(12.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_tertiary)
                .child(labels.read_only),
        );
    }

    root = root
        .child(render_field(
            ShellField::TimeoutMs,
            &state.timeout_ms,
            state.writable,
            locale,
            input,
            dispatch,
            window,
            cx,
        ))
        .child(render_field(
            ShellField::MaxOutputBytes,
            &state.max_output_bytes,
            state.writable,
            locale,
            input,
            dispatch,
            window,
            cx,
        ));

    let can_save = state.dirty && !state.invalid && !state.saving;
    let save_label = if state.saving {
        labels.saving
    } else {
        labels.save
    };
    let transparent = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    let save_btn = div()
        .px(px(14.0))
        .py(px(5.0))
        .rounded(px(radius::MD))
        .border(px(1.0))
        .border_color(transparent)
        .text_size(px(13.0))
        .line_height(px(19.5))
        .bg(p.alias_label_primary)
        .text_color(p.alias_bg_layer_3)
        // A disabled button fades as a whole, so its label keeps its color
        // against the page.
        .when(!can_save, |element| {
            element
                .bg(dsh_ui_prelude::gpui::Hsla::from(p.alias_label_primary).opacity(0.4))
                .cursor_default()
        })
        .child(save_label);

    let save_el: AnyElement = if can_save {
        action_button("shell-settings-save", save_btn, Gesture::Save, dispatch, cx)
            .into_any_element()
    } else {
        save_btn.into_any_element()
    };

    let mut footer = div().flex().items_center().gap(px(8.0)).pt(px(16.0));
    if state.failed {
        footer = footer.child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .child(labels.save_failed),
        );
    }

    root.child(footer.child(save_el))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eight_locales_cover_all_keys() {
        let all = [
            Locale::En,
            Locale::Zh,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ];
        for locale in all {
            for key in locales::KEYS {
                assert!(
                    locales::lookup(locale, key).is_some(),
                    "missing {key} for {locale:?}"
                );
            }
            let labels = locales::form_labels(locale);
            assert!(!labels.save.is_empty());
        }
    }

    #[test]
    fn controller_stages_validates_and_saves_both_fields() {
        let mut ctrl = ShellCardController::new(ShellSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(7),
            timeout_ms: FieldSnapshot {
                value: Some(30_000.0),
                base: Some(30_000.0),
                user_has_field: false,
            },
            max_output_bytes: FieldSnapshot {
                value: Some(65_536.0),
                base: Some(65_536.0),
                user_has_field: true,
            },
        });

        let initial = ctrl.state();
        assert!(initial.available && initial.writable && !initial.dirty && !initial.invalid);
        assert_eq!(initial.timeout_ms.text, "30000");
        assert!(!initial.timeout_ms.overridden);
        assert!(initial.max_output_bytes.overridden);

        ctrl.edit(ShellField::TimeoutMs, "not-a-num".into());
        assert!(ctrl.state().invalid);
        assert!(ctrl.begin_save().is_none());

        ctrl.edit(ShellField::TimeoutMs, "60000".into());
        ctrl.reset_field(ShellField::MaxOutputBytes);
        let st = ctrl.state();
        assert!(st.dirty && !st.invalid);
        assert!(st.timeout_ms.overridden);
        assert!(!st.max_output_bytes.overridden);

        let mutations = ctrl.begin_save().expect("valid mutations");
        assert_eq!(mutations.len(), 2);
        assert_eq!(mutations[0].path, ["timeoutMs"]);
        assert_eq!(mutations[0].op, Operation::Set(60_000.0));
        assert_eq!(mutations[0].expected_revision, Some(7));
        assert_eq!(mutations[1].path, ["maxOutputBytes"]);
        assert_eq!(mutations[1].op, Operation::Unset);

        ctrl.finish_save(false);
        assert!(ctrl.state().failed && !ctrl.state().saving);
        assert!(ctrl.state().dirty);

        assert!(ctrl.begin_save().is_some());
        ctrl.finish_save(true);
        assert!(!ctrl.state().failed && !ctrl.state().dirty);
    }

    #[test]
    fn mutations_follow_first_staging_order_and_blank_drafts_clear() {
        let mut ctrl = ShellCardController::new(ShellSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(3),
            timeout_ms: FieldSnapshot {
                value: Some(30_000.0),
                base: Some(30_000.0),
                user_has_field: true,
            },
            max_output_bytes: FieldSnapshot {
                value: Some(64_000.0),
                base: Some(64_000.0),
                user_has_field: true,
            },
        });

        ctrl.edit(ShellField::MaxOutputBytes, "  ".into());
        ctrl.edit(ShellField::TimeoutMs, "0x10".into());
        ctrl.edit(ShellField::MaxOutputBytes, "1024".into());

        let mutations = ctrl.begin_save().expect("valid ordered mutations");
        assert_eq!(mutations.len(), 2);
        assert_eq!(mutations[0].path, ["maxOutputBytes"]);
        assert_eq!(mutations[0].op, Operation::Set(1024.0));
        assert_eq!(mutations[1].path, ["timeoutMs"]);
        assert_eq!(mutations[1].op, Operation::Set(16.0));
        assert!(ctrl.staged_order.len() <= 2);
    }

    #[test]
    fn blank_draft_is_a_clear_and_unparseable_draft_blocks_without_losing_dirty_state() {
        let mut ctrl = ShellCardController::new(ShellSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(9),
            timeout_ms: FieldSnapshot {
                value: Some(30_000.0),
                base: Some(30_000.0),
                user_has_field: true,
            },
            max_output_bytes: FieldSnapshot::default(),
        });

        ctrl.edit(ShellField::TimeoutMs, "\u{feff} \u{00a0}".into());
        let state = ctrl.state();
        assert!(state.dirty);
        assert!(!state.invalid);
        assert!(!state.timeout_ms.overridden);
        let mutations = ctrl.begin_save().expect("blank draft clears");
        assert_eq!(mutations.len(), 1);
        assert_eq!(mutations[0].op, Operation::Unset);
        ctrl.finish_save(false);

        ctrl.edit(ShellField::TimeoutMs, "0x".into());
        let state = ctrl.state();
        assert!(state.dirty);
        assert!(state.invalid);
        assert!(ctrl.begin_save().is_none());
        assert!(!state.saving);
    }

    #[test]
    fn ecmascript_number_edges_match_the_oracle_field_spec() {
        assert_eq!(parse_number("0b101"), Some(Operation::Set(5.0)));
        assert_eq!(parse_number("0o17"), Some(Operation::Set(15.0)));
        assert_eq!(parse_number("0XfF"), Some(Operation::Set(255.0)));
        assert_eq!(parse_number("1e3"), Some(Operation::Set(1000.0)));
        assert_eq!(parse_number("Infinity"), None);
        assert_eq!(parse_number("+0x10"), None);
        assert_eq!(parse_number("0b102"), None);

        assert_eq!(format_number(Some(-0.0)), "0");
        assert_eq!(format_number(Some(0.000001)), "0.000001");
        assert_eq!(format_number(Some(0.0000001)), "1e-7");
        assert_eq!(format_number(Some(1e21)), "1e+21");
        assert_eq!(format_number(Some(-1e21)), "-1e+21");
        assert_eq!(
            format_number(Some(f64::from_bits(0xc2322400ce518400))),
            "-77913443921.51562"
        );
        assert_eq!(format_number(Some(5e-324)), "5e-324");
        assert_eq!(
            format_number(Some(1.7976931348623157e308)),
            "1.7976931348623157e+308"
        );

        let Some(Operation::Set(tie_down)) = parse_number("0x20000000000001") else {
            panic!("hex integer parses")
        };
        assert_eq!(tie_down.to_bits(), 0x4340000000000000);
        let Some(Operation::Set(tie_up)) = parse_number("0x20000000000003") else {
            panic!("hex integer parses")
        };
        assert_eq!(tie_up.to_bits(), 0x4340000000000002);
    }

    #[test]
    fn selects_pwsh_over_bash_when_served() {
        let mut served = BTreeSet::new();
        assert_eq!(active_namespace(&served), None);
        served.insert(BASH_NS);
        assert_eq!(active_namespace(&served), Some(BASH_NS));
        served.insert(PWSH_NS);
        assert_eq!(active_namespace(&served), Some(PWSH_NS));
    }
}
