use gpui::{Modifiers, MouseButton, point, px};

use super::Tab;
use super::float::Rect;
use crate::app::Hero;

#[gpui::test]
fn a_floating_file_lets_go_when_the_button_came_up_elsewhere(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
    cx.simulate_resize(gpui::size(px(900.0), px(700.0)));
    let place = Rect::at(160.0, 120.0);
    hero.update(cx, |hero, cx| {
        let file = Tab::File {
            path: "/made-up/notes.txt".into(),
            name: "notes.txt".into(),
        };
        assert_eq!(hero.panels.floats.add(file, place, None), 1);
        cx.notify();
    });
    cx.run_until_parked();
    let grip = cx.debug_bounds("float-grip-1").expect("the window is drawn");
    cx.simulate_mouse_down(grip.center(), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert!(hero.read_with(cx, |hero, _| hero.panels.floats.dragging()));
    let outside = point(px(850.0), px(650.0));
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    cx.run_until_parked();
    hero.read_with(cx, |hero, _| {
        assert!(!hero.panels.floats.dragging());
        let rect = hero.panels.floats.get(1).map(|float| float.rect);
        assert_eq!(rect, Some(place), "the window stays where it was");
    });
}
