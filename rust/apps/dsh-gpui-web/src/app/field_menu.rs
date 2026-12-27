//! Cut, Copy, Paste and Select all over a text field that a finger pressed.
//!
//! Only Safari on a touch screen asks for it: the page draws its own text, so
//! Safari has no field to show its menu on.

use dsh_ui_prelude::{Locale, Localize as _};
use futures::StreamExt as _;
use gpui::{AnyElement, App, Context, Keystroke, Modifiers, Window, prelude::*};
use gpui_platform::field_menu::{self, FieldMenu, FieldWish};

use super::Hero;
use super::quotes::{ActionPart, TOUCH_PADDING_X, action_part, action_pill};
use super::session_menu::local_copy;

const CUT: &[(Locale, &str)] = &[
    (Locale::Zh, "剪切"),
    (Locale::En, "Cut"),
    (Locale::Ja, "カット"),
    (Locale::Es, "Cortar"),
    (Locale::Fr, "Couper"),
    (Locale::De, "Ausschneiden"),
    (Locale::Ru, "Вырезать"),
    (Locale::Pt, "Recortar"),
];

const PASTE: &[(Locale, &str)] = &[
    (Locale::Zh, "粘贴"),
    (Locale::En, "Paste"),
    (Locale::Ja, "ペースト"),
    (Locale::Es, "Pegar"),
    (Locale::Fr, "Coller"),
    (Locale::De, "Einsetzen"),
    (Locale::Ru, "Вставить"),
    (Locale::Pt, "Colar"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// What `menu` offers, in the order of the system's own menu.
fn parts(menu: &FieldMenu) -> Vec<Part> {
    let readable = menu.selected && !menu.secret;
    [
        (Part::Cut, readable),
        (Part::Copy, readable),
        (Part::Paste, true),
        (Part::SelectAll, !menu.selected && !menu.empty),
    ]
    .into_iter()
    .filter_map(|(part, offered)| offered.then_some(part))
    .collect()
}

impl Part {
    fn button(self, cx: &App) -> ActionPart {
        let (id, label) = match self {
            Self::Cut => ("field-menu-cut", local_copy(CUT, cx)),
            Self::Copy => ("field-menu-copy", cx.t("common", "copy")),
            Self::Paste => ("field-menu-paste", local_copy(PASTE, cx)),
            Self::SelectAll => ("field-menu-select-all", local_copy(super::session_select::SELECT_ALL, cx)),
        };
        action_part(id, label, TOUCH_PADDING_X, cx)
    }

    /// Does the part to the focused field, as its key does.
    fn press(self, window: &mut Window, cx: &mut App) {
        let key = match self {
            Self::Cut => "x",
            Self::Copy => "c",
            Self::Paste => return field_menu::wish_for_field(FieldWish::Paste),
            Self::SelectAll => {
                field_menu::wish_for_field(FieldWish::Again);
                "a"
            }
        };
        window.dispatch_keystroke(
            Keystroke { modifiers: Modifiers::secondary_key(), key: key.into(), key_char: None },
            cx,
        );
    }
}

impl Hero {
    /// Show the menus that the page's text fields ask for from now on.
    pub(super) fn begin_field_menus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut menus = field_menu::field_menus();
        cx.spawn_in(window, async move |hero, cx| {
            while let Some(menu) = menus.next().await {
                let shown = hero.update(cx, |hero, cx| {
                    hero.field_menu = menu;
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn close_field_menu(&mut self, cx: &mut Context<Self>) {
        field_menu::field_menu_closed();
        self.field_menu = None;
        cx.notify();
    }

    pub(super) fn field_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.field_menu?;
        let page = gpui::Bounds::new(gpui::Point::default(), window.viewport_size());
        let parts = parts(&menu)
            .into_iter()
            .map(|part| {
                part.button(cx).on_click(cx.listener(move |hero, _, window, cx| {
                    cx.stop_propagation();
                    // The field goes on being typed in.
                    window.keep_soft_keyboard();
                    hero.close_field_menu(cx);
                    window.defer(cx, move |window, cx| part.press(window, cx));
                }))
            })
            .collect();
        let pill = action_pill(menu.at, page, parts, super::quotes::Side::Above, cx)?
            .on_mouse_down_out(cx.listener(|hero, _, _, cx| hero.close_field_menu(cx)));
        // Over dialogs, which have fields too.
        Some(gpui::deferred(pill).with_priority(4).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, TestAppContext, point, px, size};

    fn menu(selected: bool) -> FieldMenu {
        let at = Bounds::new(point(px(120.0), px(400.0)), size(px(1.0), px(22.0)));
        FieldMenu { at, selected, empty: false, secret: false }
    }

    #[test]
    fn a_menu_offers_what_the_field_can_do() {
        use Part::*;
        assert_eq!(parts(&menu(false)), [Paste, SelectAll]);
        assert_eq!(parts(&menu(true)), [Cut, Copy, Paste]);
        assert_eq!(parts(&FieldMenu { empty: true, ..menu(false) }), [Paste]);
        assert_eq!(parts(&FieldMenu { secret: true, ..menu(true) }), [Paste], "a password is not copied");
    }

    #[gpui::test]
    fn the_menu_acts_on_the_field_that_is_typed_in(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        dsh_ui_prelude::touch::set(true);
        cx.simulate_resize(size(px(390.0), px(660.0)));
        cx.run_until_parked();
        hero.update_in(cx, |hero, window, cx| {
            hero.begin_field_menus(window, cx);
            hero.focus_composer(window, cx);
        });
        cx.run_until_parked();
        let typed = |cx: &mut gpui::VisualTestContext| {
            hero.read_with(cx, |hero, cx| hero.composer.read(cx).editor().read(cx).draft().text().to_owned())
        };
        cx.simulate_input("one two");
        assert_eq!(typed(cx), "one two");
        let press = |cx: &mut gpui::VisualTestContext, id: &'static str| {
            let button = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is shown"));
            cx.simulate_click(button.center(), Modifiers::default());
            cx.run_until_parked();
        };

        let first = Bounds::new(point(px(32.0), px(400.0)), size(px(1.0), px(22.0)));
        field_menu::open(FieldMenu { at: first, ..menu(false) });
        cx.run_until_parked();
        let paste = cx.debug_bounds("field-menu-paste").expect("Paste is shown");
        assert!(paste.left() >= px(8.0), "off the edge of the screen: {paste:?}");

        field_menu::open(menu(false));
        cx.run_until_parked();
        assert!(cx.debug_bounds("field-menu-cut").is_none());
        press(cx, "field-menu-select-all");
        assert!(hero.read_with(cx, |hero, _| hero.field_menu.is_none()), "the menu closed");
        assert_eq!(field_menu::take_wish(), Some(FieldWish::Again));

        field_menu::open(menu(true));
        cx.run_until_parked();
        press(cx, "field-menu-cut");
        assert_eq!(typed(cx), "", "all of it was selected, and cut");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("one two"));

        field_menu::open(menu(false));
        cx.run_until_parked();
        cx.simulate_click(point(px(200.0), px(120.0)), Modifiers::default());
        cx.run_until_parked();
        assert!(hero.read_with(cx, |hero, _| hero.field_menu.is_none()), "a tap elsewhere closes it");
        assert!(!field_menu::is_open());
    }
}
