//! First-run bootstrap: the window opens before the supervised Host exists and
//! hosts the composer until the supervised Host is ready. Native only.

use std::sync::mpsc::Receiver;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, Focusable, IntoElement, Render, Window, div, point, prelude::*,
    px,
};

use dsh_client_ui_conversation::units::u119c::{InputBar, InputBarEvent};
use dsh_client_ui_core::composer::{InputPhase, InputSubmitMode};
use dsh_ui_prelude::ActiveTheme;

use crate::app::pages;
use crate::app::{self, Hero};
use crate::transport::Connection;

enum Phase {
    Loading,
    Ready(Entity<Hero>),
    Failed(String),
}

pub struct Bootstrap {
    phase: Phase,
    tick: usize,
    composer: Entity<InputBar>,
    held_submit: Option<(String, bool)>,
}

impl Bootstrap {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = Hero::bootstrap_composer(window, cx);
        cx.defer_in(window, |this, window, cx| {
            let editor = this.composer.read(cx).editor();
            window.focus(&editor.read(cx).focus_handle(cx));
        });
        cx.subscribe_in(&composer, window, |this, _, event, window, cx| {
            if matches!(this.phase, Phase::Loading)
                && this.held_submit.is_none()
                && let InputBarEvent::Submit { draft, mode, .. } = event
                && !draft.trim().is_empty()
            {
                this.held_submit = Some((draft.clone(), *mode == InputSubmitMode::Steer));
                this.update_bootstrap_composer(window, cx);
            }
        })
        .detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            if !matches!(this.phase, Phase::Ready(_)) {
                this.update_bootstrap_composer(window, cx);
            }
        })
        .detach();
        Self {
            phase: Phase::Loading,
            tick: 0,
            composer,
            held_submit: None,
        }
    }

    fn update_bootstrap_composer(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut props = Hero::composer_props(f32::from(window.viewport_size().width), cx);
        let draft = self.composer.read(cx).editor().read(cx).draft().text().to_owned();
        if self.held_submit.is_some() || matches!(self.phase, Phase::Failed(_)) {
            props.facts.phase = InputPhase::Submitting;
        }
        self.composer
            .update(cx, |composer, cx| composer.update_with_draft(props, &draft, cx));
    }

    fn spawn_pump(
        rx: Receiver<Result<(String, String), String>>,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            enum Event {
                Connected(String, String),
                Failed(String),
            }
            let event = loop {
                match rx.try_recv() {
                    Ok(Ok((url, cookie))) => break Event::Connected(url, cookie),
                    Ok(Err(error)) => break Event::Failed(error),
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Event::Failed("desktop backend did not start".into());
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let ticked = this.update_in(cx, |bootstrap, _window, cx| {
                    bootstrap.tick = bootstrap.tick.wrapping_add(1);
                    cx.notify();
                });
                if ticked.is_err() {
                    return;
                }
            };
            let foreground_runtime = runtime.clone();
            match event {
                Event::Connected(url, cookie) => {
                    let _ = this.update_in(cx, |bootstrap, window, cx| {
                        crate::transport::connect(
                            Connection {
                                base_url: url,
                                cookie,
                                runtime: foreground_runtime,
                            },
                            cx.foreground_executor().clone(),
                        );
                        let composer = bootstrap.composer.clone();
                        let held_submit = bootstrap.held_submit.take();
                        let hero =
                            cx.new(|cx| Hero::new_after_bootstrap(composer, held_submit, window, cx));
                        bootstrap.phase = Phase::Ready(hero);
                        cx.notify();
                    });
                }
                Event::Failed(error) => {
                    let _ = this.update_in(cx, |bootstrap, window, cx| {
                        bootstrap.phase = Phase::Failed(error);
                        bootstrap.held_submit = None;
                        bootstrap.update_bootstrap_composer(window, cx);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }
}

impl Render for Bootstrap {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.phase {
            Phase::Ready(hero) => hero.clone().into_any_element(),
            Phase::Failed(error) => splash(cx, Some(error), self.tick, &self.composer),
            Phase::Loading => splash(cx, None, self.tick, &self.composer),
        }
    }
}

fn splash(
    cx: &mut Context<Bootstrap>,
    error: Option<&String>,
    tick: usize,
    composer: &Entity<InputBar>,
) -> AnyElement {
    let palette = cx.theme().palette;
    let dots = (0..3)
        .map(|index| {
            let lit = (tick / 2) % 4 == index;
            div()
                .size(px(8.0))
                .rounded_full()
                .bg(if lit {
                    palette.alias_label_primary
                } else {
                    palette.alias_label_secondary
                })
                .into_any_element()
        })
        .collect::<Vec<_>>();
    let mut column = div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .gap_4()
        .child(div().flex().flex_row().gap_2().children(dots));
    if let Some(error) = error {
        column = column.child(
            div()
                .text_sm()
                .text_color(palette.alias_label_secondary)
                .child(error.clone()),
        );
    }
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.alias_bg_layer_2)
        .child(column.child(composer.clone()))
        .into_any_element()
}

/// Run the app behind a bootstrap splash: `wait` resolves to the Host origin
/// and its auth cookie once the supervised backend is ready.
pub fn run_native_bootstrapped(
    wait: impl std::future::Future<Output = Result<(String, String), String>> + Send + 'static,
    runtime: tokio::runtime::Handle,
    on_quit: impl FnOnce() + 'static,
) {
    gpui::Application::new()
        .with_assets(dsh_ui_prelude::DshAssets::new())
        .run(move |cx: &mut App| {
            crate::diagnostics::init_logging();
            crate::platform::install(cx);
            app::init_ui(cx);
            let on_quit = std::cell::RefCell::new(Some(on_quit));
            cx.on_app_quit(move |_| {
                if let Some(on_quit) = on_quit.borrow_mut().take() {
                    on_quit();
                }
                async {}
            })
            .detach();
            let (tx, rx) = std::sync::mpsc::channel();
            runtime.spawn(async move {
                let _ = tx.send(wait.await);
            });
            let options = app::main_window_options(cx);
            cx.open_window(options, |window, cx| {
                crate::diagnostics::install_global_hook(window.to_async(cx));
                pages::install_pages_hook();
                cx.new(|cx| {
                    let bootstrap = Bootstrap::new(window, cx);
                    Bootstrap::spawn_pump(rx, runtime.clone(), window, cx);
                    bootstrap
                })
            })
            .expect("opening the window failed");
            cx.activate(true);
        });
}
