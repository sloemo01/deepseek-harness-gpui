use std::{cell::Cell, rc::Rc};

use dsh_ui_prelude::{
    ActiveTheme, FocusRing, Locale,
    gpui::{
        AnyElement, App, Bounds, ClickEvent, Context, Div, Element, ElementId, FocusHandle,
        FontWeight, GlobalElementId, InspectorElementId, IntoElement, KeyDownEvent, MouseButton,
        MouseDownEvent, Pixels, Render, SharedString, Stateful, Window, anchored, deferred, div,
        point, prelude::*, px,
    },
    icon,
    metrics::radius,
};

use dsh_client_ui_primitives::units::u131b::user_text::reference_activation_allowed;

use super::{Kind, Mention, Presence};

pub type OpenFile = Rc<dyn Fn(&str) -> Result<(), ()>>;
pub type SelectionCollapsed = Rc<dyn Fn() -> bool>;
pub type OpenReferenceMenu = Rc<dyn Fn(f64, f64, &mut Window, &mut dsh_ui_prelude::gpui::App)>;

#[derive(Clone, Copy)]
struct Copy {
    title: &'static str,
    failure: &'static str,
    close: &'static str,
    retry: &'static str,
}

fn copy(locale: Locale) -> Copy {
    // The fileOpen copy lives in the shared reference dictionaries.
    Copy {
        title: super::dict::lookup(locale, super::dict::Key::FileOpenTitle),
        failure: super::dict::lookup(locale, super::dict::Key::FileOpenFailed),
        close: super::dict::lookup(locale, super::dict::Key::FileOpenClose),
        retry: super::dict::lookup(locale, super::dict::Key::FileOpenRetry),
    }
}

struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .rounded(px(8.))
            .max_w(px(360.))
            .px(px(8.))
            .py(px(4.))
            .text_size(px(12.))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .child(self.0.clone())
    }
}

/// Republish one element's laid-out bounds for the keyboard context-menu
/// gesture, whose oracle position is the trigger's bottom-left corner.
struct Measured {
    child: AnyElement,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl IntoElement for Measured {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Measured {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (dsh_ui_prelude::gpui::LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.bounds.set(Some(bounds));
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

fn context_menu_key(key: &str, shift: bool) -> bool {
    key.eq_ignore_ascii_case("contextmenu")
        || key.eq_ignore_ascii_case("menu")
        || (key.eq_ignore_ascii_case("f10") && shift)
}

pub struct Reference {
    raw: SharedString,
    label: SharedString,
    path: String,
    kind: Kind,
    presence: Option<Presence>,
    open_file: Option<OpenFile>,
    open_menu: Option<OpenReferenceMenu>,
    interactive: bool,
    selection_collapsed: SelectionCollapsed,
    failed: bool,
    locale: Locale,
    glyph_size: f32,
    focus: FocusHandle,
    close_x_focus: FocusHandle,
    close_focus: FocusHandle,
    retry_focus: FocusHandle,
    chip_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Reference {
    pub fn new(
        raw: &str,
        mention: &Mention<'_>,
        kind: Kind,
        locale: Locale,
        glyph_size: f32,
        interactive: bool,
        selection_collapsed: SelectionCollapsed,
        open_file: Option<OpenFile>,
        open_menu: Option<OpenReferenceMenu>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            raw: raw.to_owned().into(),
            label: mention.label.to_owned().into(),
            path: mention.path.to_owned(),
            kind,
            presence: None,
            open_file: open_file.filter(|_| kind == Kind::File),
            open_menu: open_menu.filter(|_| kind == Kind::File && interactive),
            interactive,
            selection_collapsed,
            failed: false,
            locale,
            glyph_size,
            focus: cx.focus_handle(),
            close_x_focus: cx.focus_handle(),
            close_focus: cx.focus_handle(),
            retry_focus: cx.focus_handle(),
            chip_bounds: Rc::new(Cell::new(None)),
        }
    }

    pub fn project(&mut self, presence: Option<Presence>, locale: Locale, cx: &mut Context<Self>) {
        self.presence = presence;
        self.locale = locale;
        if presence != Some(Presence::Present) {
            self.failed = false;
        }
        cx.notify();
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.presence != Some(Presence::Present) {
            return;
        }
        let Some(open_file) = &self.open_file else {
            return;
        };
        self.failed = open_file(&self.path).is_err();
        window.focus(if self.failed {
            &self.close_x_focus
        } else {
            &self.focus
        });
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.failed = false;
        window.focus(&self.focus);
        cx.notify();
    }

    fn button(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        retry: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = cx.theme().palette;
        div()
            .id(id)
            .focusable()
            .tab_index(0)
            .focus_ring_inset(cx)
            .cursor_pointer()
            .when(!retry, |button| button.track_focus(&self.close_focus))
            .when(retry, |button| button.track_focus(&self.retry_focus))
            .rounded(px(radius::MD))
            .px(px(14.))
            .h(px(36.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(14.))
            .line_height(px(22.))
            .when(retry, |button| {
                button
                    .bg(p.alias_button_primary_fill)
                    .text_color(p.alias_label_primary_foreground)
                    .hover(move |button| button.bg(p.alias_button_primary_hover))
            })
            .when(!retry, |button| {
                button
                    .border(px(0.5))
                    .border_color(p.alias_border_l3)
                    .text_color(p.alias_label_primary)
                    .hover(move |button| button.bg(p.alias_interactive_bg_hover))
            })
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| {
                if retry {
                    this.open(window, cx);
                } else {
                    this.close(window, cx);
                }
            }))
    }
}

impl Render for Reference {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.presence != Some(Presence::Present) {
            return div().child(self.raw.clone());
        }
        let theme = cx.theme();
        let p = theme.palette;
        let locale = copy(self.locale);
        let raw = self.raw.clone();
        let active = self.interactive && self.open_file.is_some();
        let chip_color = if active {
            p.alias_link
        } else {
            p.alias_state_business_primary
        };
        let chip = div()
            .id("reference-chip")
            .max_w_full()
            .min_w_0()
            .when(!active, |chip| chip.mx(px(2.)))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_color(chip_color)
            .font_weight(FontWeight::MEDIUM)
            .child(
                div().flex_none().child(
                    icon(match self.kind {
                        Kind::File => "browse-outline",
                        Kind::Folder => "folder-close",
                    })
                    .size(self.glyph_size)
                    .color(chip_color),
                ),
            )
            .child(self.label.clone())
            .tooltip(move |_, cx| cx.new(|_| Tooltip(raw.clone())).into());
        let chip = if active {
            chip.track_focus(&self.focus)
                .focusable()
                .tab_index(0)
                .focus_ring(cx)
                .focus(|style| style.underline())
                .cursor_pointer()
                .text_color(p.alias_link)
                .hover(|style| style.underline())
                .active(|style| style.opacity(0.8))
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    let detail = if event.is_keyboard() {
                        0
                    } else {
                        event.click_count() as u32
                    };
                    if reference_activation_allowed(detail, (this.selection_collapsed)()) {
                        this.open(window, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        let Some(open_menu) = &this.open_menu else {
                            return;
                        };
                        window.prevent_default();
                        cx.stop_propagation();
                        window.focus(&this.focus);
                        open_menu(
                            f32::from(event.position.x) as f64,
                            f32::from(event.position.y) as f64,
                            window,
                            cx,
                        );
                    }),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    let Some(open_menu) = &this.open_menu else {
                        return;
                    };
                    let key = event.keystroke.key.as_str();
                    let modifiers = event.keystroke.modifiers;
                    if event.is_held
                        || modifiers.control
                        || modifiers.alt
                        || modifiers.platform
                        || !context_menu_key(key, modifiers.shift)
                    {
                        return;
                    }
                    let Some(bounds) = this.chip_bounds.get() else {
                        return;
                    };
                    window.prevent_default();
                    cx.stop_propagation();
                    window.focus(&this.focus);
                    open_menu(
                        f32::from(bounds.origin.x) as f64,
                        f32::from(bounds.origin.y + bounds.size.height) as f64,
                        window,
                        cx,
                    );
                }))
        } else {
            chip
        };
        let measured = Measured {
            child: chip.into_any_element(),
            bounds: self.chip_bounds.clone(),
        };
        let mut root = div().min_w_0().max_w_full().child(measured);
        if self.failed {
            let size = window.viewport_size();
            let close_x = div()
                .id("reference-failure-close-x")
                .track_focus(&self.close_x_focus)
                .focusable()
                .tab_index(0)
                .focus_ring_inset(cx)
                .cursor_pointer()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.))
                .rounded(px(radius::SM))
                .text_color(p.alias_label_secondary)
                .hover(move |button| button.bg(p.alias_interactive_bg_hover))
                .child(icon("close-outline").size(14.))
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
            let content = div()
                .flex()
                .flex_col()
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .px(px(24.))
                        .pt(px(22.))
                        .pb(px(12.))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(16.))
                                .line_height(px(24.))
                                .child(locale.title),
                        )
                        .child(close_x),
                )
                .child(
                    div()
                        .px(px(24.))
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .child(locale.failure.replace("{path}", &self.path)),
                );
            let footer = div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .px(px(24.))
                .child(self.button("reference-close", locale.close, false, cx))
                .child(self.button("reference-retry", locale.retry, true, cx));
            let panel = div()
                .id("reference-failure-panel")
                .flex()
                .flex_col()
                .gap(px(20.))
                .w(px(380.))
                .max_w((size.width - px(48.)).max(px(0.)))
                .pb(px(24.))
                .overflow_hidden()
                .rounded(px(radius::PANEL))
                .bg(p.alias_bg_layer_2)
                .shadow(theme.elevation_prominent(p.alias_border_l1))
                .text_color(p.alias_label_primary)
                .child(content)
                .child(footer)
                .on_click(|_, _, cx| cx.stop_propagation());
            let overlay = div()
                .id("reference-failure")
                .w(size.width)
                .h(size.height)
                .flex()
                .items_center()
                .justify_center()
                .bg(p.alias_bg_mask_1)
                .child(dsh_ui_prelude::surface::surface("reference-failure", dsh_ui_prelude::surface::From::Center, panel))
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .on_key_down(cx.listener(|this, key: &KeyDownEvent, window, cx| {
                    let modifiers = key.keystroke.modifiers;
                    if modifiers.control || modifiers.alt || modifiers.platform {
                        return;
                    }
                    if key.keystroke.key == "escape" && !modifiers.shift {
                        window.prevent_default();
                        cx.stop_propagation();
                        if !key.is_held {
                            this.close(window, cx);
                        }
                        return;
                    }
                    if key.keystroke.key != "tab" {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    let reverse = modifiers.shift;
                    let target = if reverse {
                        if this.close_focus.is_focused(window) {
                            &this.close_x_focus
                        } else if this.close_x_focus.is_focused(window) {
                            &this.retry_focus
                        } else {
                            &this.close_focus
                        }
                    } else if this.close_x_focus.is_focused(window) {
                        &this.close_focus
                    } else if this.close_focus.is_focused(window) {
                        &this.retry_focus
                    } else {
                        &this.close_x_focus
                    };
                    let target = target.clone();
                    window.focus(&target);
                }));
            root = root.child(deferred(
                anchored().position(point(px(0.), px(0.))).child(dsh_ui_prelude::surface::surface("reference-failure-mask", dsh_ui_prelude::surface::From::Fade, overlay)),
            ));
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_file_open_errors_can_interpolate_the_failed_path() {
        for locale in Locale::ALL {
            let text = copy(locale);
            assert_eq!(text.failure.matches("{path}").count(), 1);
            assert!(!text.retry.is_empty() && !text.close.is_empty());
        }
    }

    #[test]
    fn context_menu_keys_match_the_oracle_trigger() {
        assert!(context_menu_key("ContextMenu", false));
        assert!(context_menu_key("menu", false));
        assert!(context_menu_key("f10", true));
        assert!(!context_menu_key("f10", false));
        assert!(context_menu_key("ContextMenu", true));
    }
}
