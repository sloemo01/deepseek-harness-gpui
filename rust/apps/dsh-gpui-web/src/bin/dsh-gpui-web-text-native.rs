//! Linux reference capture for the browser text fixture using the same font files.

#[path = "../fonts.rs"]
mod fonts;
#[path = "../text_fixture.rs"]
mod text_fixture;

use gpui::{
    App, AppContext as _, Application, Bounds, Context, IntoElement, Render, Window, WindowBounds,
    WindowOptions, px, size,
};

struct Reference;

impl Render for Reference {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        text_fixture::screen(0)
    }
}

fn main() {
    gpui_platform::install();
    Application::new().run(|cx: &mut App| {
        fonts::register(cx);
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |window, cx| {
                window.set_window_title("GPUI text reference");
                cx.new(|_| Reference)
            },
        )
        .expect("opening the native text fixture failed");
        cx.activate(true);
    });
}
