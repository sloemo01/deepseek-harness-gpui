//! A text of several lines in the forms of the changes view.

use std::cell::Cell;
use std::rc::Rc;

use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::metrics::radius;
use gpui::{
    AnyElement, App, Context, Div, Entity, Focusable, MouseButton, ScrollHandle, SharedString,
    Subscription, Window, div, prelude::*, px,
};

use super::ChangesView;

pub(super) struct TextField {
    input: Entity<ComposerInput>,
    scroll: ScrollHandle,
    /// Whether the keyboard is in the text.
    focused: Rc<Cell<bool>>,
    _events: [Subscription; 3],
}

impl TextField {
    /// A field with `text` that takes the keyboard. `changed` runs after every
    /// edit.
    pub(super) fn open(
        text: &str,
        placeholder: SharedString,
        changed: impl Fn(&mut ChangesView, &mut Context<ChangesView>) + 'static,
        window: &mut Window,
        cx: &mut Context<ChangesView>,
    ) -> Self {
        let scroll = ScrollHandle::new();
        let caret = scroll.clone();
        let input = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(text), placeholder, cx);
            input.placeholder_color(|palette| palette.alias_label_dimmed);
            input.inherit_text_size();
            input.follow_caret(caret);
            input.set_can_submit(|_| true);
            input
        });
        let edited = cx.subscribe(&input, move |view, input, event, cx| match event {
            ComposerInputEvent::Submit { .. } => {
                input.update(cx, |input, cx| input.insert_text("\n", cx));
            }
            ComposerInputEvent::DraftChanged => {
                changed(view, cx);
                cx.notify();
            }
        });
        let handle = input.focus_handle(cx);
        let focused = Rc::new(Cell::new(false));
        let (gained, lost) = (focused.clone(), focused.clone());
        let gained = cx.on_focus(&handle, window, move |_, _, cx| {
            gained.set(true);
            cx.notify();
        });
        let lost = cx.on_blur(&handle, window, move |_, _, cx| {
            lost.set(false);
            cx.notify();
        });
        // The press that opened the form gives the keyboard to the files.
        window.defer(cx, move |window, _| window.focus(&handle));
        Self {
            input,
            scroll,
            focused,
            _events: [edited, gained, lost],
        }
    }

    pub(super) fn text(&self, cx: &App) -> String {
        self.input.read(cx).draft().text().to_owned()
    }

    pub(super) fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &App) {
        window.focus(&self.input.focus_handle(cx));
    }

    pub(super) fn focused(&self) -> bool {
        self.focused.get()
    }

    /// The field in a frame, at least `height` tall. A locked one only shows
    /// its text.
    pub(super) fn draw(&self, id: SharedString, height: f32, locked: bool, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let field = div()
            .px(px(12.0))
            .py(px(10.0))
            .border(hairline())
            .border_color(if self.focused.get() && !locked {
                p.alias_state_business_primary
            } else {
                p.alias_border_l4
            })
            .rounded(px(radius::MD))
            .bg(p.alias_bg_layer_3);
        self.filled(field, id, height, locked, cx)
    }

    /// The field without a frame, for a card that has one.
    pub(super) fn draw_bare(
        &self,
        id: SharedString,
        height: f32,
        locked: bool,
        cx: &App,
    ) -> AnyElement {
        self.filled(div(), id, height, locked, cx)
    }

    fn filled(
        &self,
        field: Div,
        id: SharedString,
        height: f32,
        locked: bool,
        cx: &App,
    ) -> AnyElement {
        let focus = self.input.focus_handle(cx);
        let field = field
            .id(id)
            .w_full()
            .min_h(px(height))
            .max_h(px(240.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if locked {
            return field.opacity(0.6).child(self.text(cx)).into_any_element();
        }
        field
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus);
                cx.stop_propagation();
            })
            .child(self.input.clone())
            .into_any_element()
    }
}
