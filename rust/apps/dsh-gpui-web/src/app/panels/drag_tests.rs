use gpui::{point, px};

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
    hero.update(cx, |hero, cx| {
        hero.panels.float = Some("/made-up/notes.txt".into());
        hero.panels.float_drag = Some(point(px(5.0), px(5.0)));
        cx.notify();
    });
    cx.run_until_parked();
    let outside = point(px(850.0), px(650.0));
    cx.simulate_mouse_move(outside, None, gpui::Modifiers::default());
    cx.run_until_parked();
    hero.read_with(cx, |hero, _| {
        assert_eq!(hero.panels.float_drag, None);
        assert_eq!(hero.panels.float_pos, None, "the window stays where it was");
    });
}
