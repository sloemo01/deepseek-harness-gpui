//! Application entry point for the browser build.

use gpui::{
    App, AppContext as _, Application, Context, IntoElement, ParentElement, Render, Styled, Window, WindowOptions,
    div, px, rgb,
};
use wasm_bindgen::prelude::wasm_bindgen;

/// Id of the canvas the host page provides; created when absent.
const CANVAS_ID: &str = "dsh-gpui";

/// Milestone-1 surface: proves the window, frame loop, and quad pipeline.
///
/// It requests a frame from every render and animates one quad's width, so
/// every frame re-runs layout, paint, and instance upload. That makes it the
/// steady-state workload for the linear-memory smoke test.
struct BootSurface {
    frame: u64,
}

impl Render for BootSurface {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.frame += 1;
        window.request_animation_frame();
        let pulse = (self.frame % 120) as f32 / 120.0;
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0xf7f7f8))
            .child(
                div()
                    .w(px(240.0))
                    .h(px(120.0))
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(rgb(0xd0d0d6))
                    .bg(rgb(0x4d6bfe))
                    .shadow_lg(),
            )
            .child(
                div()
                    .ml(px(24.0))
                    .w(px(40.0 + 160.0 * pulse))
                    .h(px(12.0))
                    .rounded(px(6.0))
                    .bg(rgb(0x9aa5ff)),
            )
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    crate::diagnostics::init_logging();
    crate::diagnostics::install_global_hook();
    gpui::web::set_launch_options(gpui::web::WebLaunchOptions {
        canvas_id: Some(CANVAS_ID.into()),
        default_font_family: None,
    });
    Application::new().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_window, cx| cx.new(|_| BootSurface { frame: 0 }))
            .expect("opening the browser window failed");
        log::info!(
            "dsh-gpui-web started; linear memory {} bytes",
            crate::diagnostics::linear_memory_bytes()
        );
    });
}
