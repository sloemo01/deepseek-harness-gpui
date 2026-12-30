//! The question before Cmd+Q or "Quit" ends work that still runs. Only those
//! two ask: a quit from the Dock, a log-out or another program never comes
//! through here.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, Keystroke, MouseButton, Window,
    div, prelude::*, px,
};

use dsh_ui_prelude::{ActiveTheme, Locale};

use super::Hero;
use super::session_menu::local_copy;

type Words = &'static [(Locale, &'static str)];

const TITLE: Words = &[
    (Locale::En, "Quit DeepSeek Harness?"),
    (Locale::Zh, "退出 DeepSeek Harness？"),
    (Locale::Ja, "DeepSeek Harness を終了しますか？"),
    (Locale::Es, "¿Salir de DeepSeek Harness?"),
    (Locale::Fr, "Quitter DeepSeek Harness ?"),
    (Locale::De, "DeepSeek Harness beenden?"),
    (Locale::Ru, "Выйти из DeepSeek Harness?"),
    (Locale::Pt, "Sair de DeepSeek Harness?"),
];
const ACTIVE: Words = &[
    (Locale::En, "Running tasks will be interrupted."),
    (Locale::Zh, "当前正在运行的任务将会中断"),
    (Locale::Ja, "実行中のタスクは中断されます。"),
    (Locale::Es, "Las tareas en ejecución se interrumpirán."),
    (Locale::Fr, "Les tâches en cours seront interrompues."),
    (Locale::De, "Laufende Aufgaben werden unterbrochen."),
    (Locale::Ru, "Выполнение задач будет прервано."),
    (Locale::Pt, "As tarefas em execução serão interrompidas."),
];
const SCHEDULED: Words = &[
    (
        Locale::En,
        "Scheduled tasks will not run while the app is closed.",
    ),
    (Locale::Zh, "应用关闭期间，定时任务不会运行"),
    (
        Locale::Ja,
        "アプリの終了中はスケジュールされたタスクが実行されません。",
    ),
    (
        Locale::Es,
        "Las tareas programadas no se ejecutarán mientras la aplicación esté cerrada.",
    ),
    (
        Locale::Fr,
        "Les tâches planifiées ne s'exécuteront pas lorsque l'application est fermée.",
    ),
    (
        Locale::De,
        "Geplante Aufgaben werden nicht ausgeführt, während die App geschlossen ist.",
    ),
    (
        Locale::Ru,
        "Запланированные задачи не будут выполняться, пока приложение закрыто.",
    ),
    (
        Locale::Pt,
        "As tarefas agendadas não serão executadas enquanto o aplicativo estiver fechado.",
    ),
];
const BOTH: Words = &[
    (
        Locale::En,
        "Running tasks will be interrupted, and scheduled tasks will not run while the app is closed.",
    ),
    (
        Locale::Zh,
        "当前正在运行的任务将会中断，且应用关闭期间，定时任务不会运行",
    ),
    (
        Locale::Ja,
        "実行中のタスクは中断され、アプリの終了中はスケジュールされたタスクが実行されません。",
    ),
    (
        Locale::Es,
        "Las tareas en ejecución se interrumpirán y las tareas programadas no se ejecutarán mientras la aplicación esté cerrada.",
    ),
    (
        Locale::Fr,
        "Les tâches en cours d'exécution seront interrompues et les tâches planifiées ne s'exécuteront pas tant que l'application sera fermée.",
    ),
    (
        Locale::De,
        "Laufende Aufgaben werden unterbrochen und geplante Aufgaben werden nicht ausgeführt, während die App geschlossen ist.",
    ),
    (
        Locale::Ru,
        "Выполнение задач будет прервано, а запланированные задачи не будут выполняться, пока приложение закрыто.",
    ),
    (
        Locale::Pt,
        "As tarefas em execução serão interrompidas e as tarefas agendadas não serão executadas enquanto o aplicativo estiver fechado.",
    ),
];
const QUIT: Words = &[
    (Locale::En, "Quit"),
    (Locale::Zh, "退出"),
    (Locale::Ja, "終了"),
    (Locale::Es, "Salir"),
    (Locale::Fr, "Quitter"),
    (Locale::De, "Beenden"),
    (Locale::Ru, "Выйти"),
    (Locale::Pt, "Sair"),
];
const CANCEL: Words = &[
    (Locale::En, "Cancel"),
    (Locale::Zh, "取消"),
    (Locale::Ja, "キャンセル"),
    (Locale::Es, "Cancelar"),
    (Locale::Fr, "Annuler"),
    (Locale::De, "Abbrechen"),
    (Locale::Ru, "Отмена"),
    (Locale::Pt, "Cancelar"),
];

/// What the backend says quitting now would end.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Inspection {
    active_tasks: bool,
    scheduled_tasks: bool,
}

/// What the question says, or nothing to quit at once. No answer quits too:
/// a backend that is gone or stuck must not keep DSH open.
fn body(answer: Option<Inspection>) -> Option<Words> {
    match answer.map(|answer| (answer.active_tasks, answer.scheduled_tasks))? {
        (true, true) => Some(BOTH),
        (true, false) => Some(ACTIVE),
        (false, true) => Some(SCHEDULED),
        (false, false) => None,
    }
}

#[derive(Default)]
pub(super) enum QuitQuestion {
    #[default]
    Closed,
    /// The backend is being asked what runs.
    Checking,
    Open {
        body: Words,
        focus: FocusHandle,
        /// Where the keyboard goes back to on Cancel.
        before: Option<FocusHandle>,
    },
}

/// Cmd+Q or the menu item "Quit" was used. `main` is the main window.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn quit_asked(main: Option<gpui::AnyWindowHandle>, cx: &mut gpui::App) {
    // The window is still busy with the key press or menu click.
    cx.defer(move |cx| {
        // Without the window's own page or a backend there is no question to show.
        let Some(main) = main.and_then(|window| window.downcast::<Hero>()) else {
            return cx.quit();
        };
        if super::plugin_bridge::full_client_active() || crate::transport::host_origin().is_none() {
            return cx.quit();
        }
        let asked = main.update(cx, |hero, _, cx| match hero.quit_question {
            QuitQuestion::Closed => {
                hero.quit_question = QuitQuestion::Checking;
                inspect(main, cx);
            }
            QuitQuestion::Checking => {}
            QuitQuestion::Open { .. } => cx.quit(),
        });
        if asked.is_err() {
            cx.quit();
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn inspect(main: gpui::WindowHandle<Hero>, cx: &mut Context<Hero>) {
    /// How long a quit waits to learn what runs.
    const DEADLINE: std::time::Duration = std::time::Duration::from_secs(2);
    cx.spawn(async move |_, cx| {
        let deadline = cx.background_executor().timer(DEADLINE);
        let answer = Box::pin(crate::transport::unary::<Inspection>(
            "desktop/quitInspection",
            serde_json::json!({}),
        ));
        let answer = match futures::future::select(answer, deadline).await {
            futures::future::Either::Left((answer, _)) => answer.ok(),
            futures::future::Either::Right(_) => None,
        };
        let Some(body) = body(answer) else {
            let _ = cx.update(|cx| cx.quit());
            return;
        };
        // A window that is closed or minimized comes back, so the question is seen.
        let _ = cx.update(crate::platform::show_main_window);
        if main
            .update(cx, |hero, window, cx| {
                hero.open_quit_question(body, window, cx)
            })
            .is_err()
        {
            let _ = cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

impl Hero {
    #[cfg(not(target_arch = "wasm32"))]
    fn open_quit_question(&mut self, body: Words, window: &mut Window, cx: &mut Context<Self>) {
        let before = window.focused(cx);
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.quit_question = QuitQuestion::Open {
            body,
            focus,
            before,
        };
        cx.notify();
    }

    pub(super) fn quit_question_open(&self) -> bool {
        matches!(self.quit_question, QuitQuestion::Open { .. })
    }

    /// While the question is open, plain keys are its own: Escape keeps DSH
    /// open and Return quits. True if the key was taken.
    pub(super) fn quit_question_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.quit_question_open() || key.modifiers.modified() {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.close_quit_question(window, cx),
            "enter" => cx.quit(),
            _ => {}
        }
        true
    }

    fn close_quit_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let QuitQuestion::Open {
            before: Some(before),
            ..
        } = std::mem::take(&mut self.quit_question)
        {
            window.focus(&before);
        }
        cx.notify();
    }

    pub(super) fn quit_question(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let QuitQuestion::Open { body, focus, .. } = &self.quit_question else {
            return None;
        };
        let p = cx.theme().palette;
        let button = |id: &'static str, words: Words| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(36.0))
                .px(px(14.0))
                .rounded(px(12.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .child(local_copy(words, cx))
        };
        let card = div()
            .id("quit-question")
            .track_focus(focus)
            .flex()
            .flex_col()
            .w(px(380.0))
            .max_w_full()
            .px(px(24.0))
            .pt(px(22.0))
            .pb(px(24.0))
            .rounded(px(28.0))
            .bg(p.alias_bg_layer_2)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(|_: &KeyDownEvent, _, cx| cx.stop_propagation())
            .child(
                div()
                    .pb(px(12.0))
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_primary)
                    .child(local_copy(TITLE, cx)),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(p.alias_label_primary)
                    .child(local_copy(body, cx)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .mt(px(40.0))
                    .child(
                        button("quit-cancel", CANCEL)
                            .border_1()
                            .border_color(p.alias_border_l3)
                            .text_color(p.alias_label_primary)
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(|hero, _, window, cx| {
                                hero.close_quit_question(window, cx)
                            })),
                    )
                    .child(
                        button("quit-confirm", QUIT)
                            .bg(p.alias_label_primary)
                            .text_color(p.alias_bg_base)
                            .on_click(|_, _, cx| cx.quit()),
                    ),
            );
        Some(
            gpui::deferred(super::motion::mask(
                "quit-question-mask",
                div()
                    .id("quit-question-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(cx.theme().palette.alias_bg_mask_1)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, window, cx| hero.close_quit_question(window, cx)),
                    )
                    .child(super::motion::dialog("quit-question-card", card)),
            ))
            .with_priority(5)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(active_tasks: bool, scheduled_tasks: bool) -> Option<&'static str> {
        body(Some(Inspection {
            active_tasks,
            scheduled_tasks,
        }))
        .map(|words| words[0].1)
    }

    #[test]
    fn quitting_asks_only_when_something_would_be_lost() {
        assert_eq!(said(false, false), None);
        assert_eq!(said(true, false), Some(ACTIVE[0].1));
        assert_eq!(said(false, true), Some(SCHEDULED[0].1));
        assert_eq!(said(true, true), Some(BOTH[0].1));
    }

    #[test]
    fn a_backend_that_does_not_answer_does_not_keep_dsh_open() {
        assert!(body(None).is_none());
    }

    #[test]
    fn every_text_is_there_in_eight_languages() {
        for words in [TITLE, ACTIVE, SCHEDULED, BOTH, QUIT, CANCEL] {
            assert_eq!(words.len(), 8);
        }
    }
}
