use dsh_client_ui_goal::units::u141a::{
    Activation, ActivationSnapshot, GoalCommandInputGeometry, GoalCommandReference, GoalSnapshot,
    GoalStrip, GoalStripGeometry, Phase, goal_command_input_view,
};
use dsh_ui_prelude::{
    ActiveTheme, Appearance, DshAssets, Locale, Theme, ThemePreference,
    gpui::prelude::*,
    gpui::{
        App, Application, Bounds, Context, IntoElement, Render, Window, WindowBounds,
        WindowOptions, div, point, px, size,
    },
};

struct Harness {
    strip: gpui::Entity<GoalStrip>,
}

use dsh_ui_prelude::gpui;

impl Harness {
    fn new(cx: &mut Context<Self>) -> Self {
        let strip = cx.new(|_| GoalStrip::new(Locale::En));
        let goal = GoalSnapshot {
            id: "goal-visual".into(),
            revision: 1,
            objective: "Inspect every inch of the application with an intentionally long objective that must end in an ellipsis rather than a hard clip".into(),
            phase: Phase::Active,
            blocked_reason: None,
            max_goal_rounds: 256,
        };
        let activation = ActivationSnapshot {
            id: Some("goal-visual".into()),
            revision: Some(1),
            activation: Some(Activation::Disarmed),
        };
        strip.update(cx, |strip, cx| {
            strip.project(Some(goal), activation, Locale::En, cx);
            strip.set_geometry(
                GoalStripGeometry {
                    composer_card_max_width: 774.4,
                    side_clearance: 16.0,
                    dock_inset: 8.0,
                },
                cx,
            );
        });
        Self { strip }
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .size_full()
            .bg(p.alias_bg_base)
            .flex()
            .flex_col()
            .items_center()
            .pt(px(24.))
            .child(div().w(px(835.2)).child(goal_command_input_view(
                "/goal Inspect every inch of the application",
                Locale::En,
                GoalCommandInputGeometry {
                    chat_content_width: Some(742.4),
                    parent_width: 835.2,
                },
                |input, cx| {
                    let raw = input.text.clone();
                    let rest = input.text.get(5..).unwrap_or_default().to_owned();
                    div()
                        .flex()
                        .flex_wrap()
                        .items_baseline()
                        .child(
                            GoalCommandReference {
                                name: "goal".into(),
                                raw,
                            }
                            .element("goal-command-chip".into(), cx),
                        )
                        .child(rest)
                        .into_any_element()
                },
                cx,
            )))
            .child(div().h(px(420.)))
            .child(div().w(px(835.2)).child(self.strip.clone()))
    }
}

fn main() {
    gpui_platform::install();
    Application::new()
        .with_assets(DshAssets::new())
        .run(|cx: &mut App| {
            dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En);
            cx.update_global::<Theme, _>(|theme, _| theme.set_preference(ThemePreference::Dark));
            let bounds = Bounds {
                origin: point(px(80.), px(80.)),
                size: size(px(960.), px(620.)),
            };
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    focus: true,
                    show: true,
                    ..Default::default()
                },
                |_, cx| cx.new(Harness::new),
            )
            .expect("open goal rows harness");
            cx.activate(true);
        });
}
