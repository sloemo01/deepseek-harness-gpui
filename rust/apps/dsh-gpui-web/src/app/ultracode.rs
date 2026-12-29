//! The ultracode toggle of a Claude chat, which takes the place of Agent
//! teamwork in the model picker: Claude then plans larger tasks as workflows.

use dsh_ui_prelude::{
    ActiveTheme, Locale,
    hint::{Side, hint},
};
use gpui::{AnyElement, App, Context, Svg, WeakEntity, Window, prelude::*, px, svg};
use serde_json::json;

use super::{Hero, session_menu::local_copy, transport};

const TITLE: &str = "Ultracode";
const ABOUT: &[(Locale, &str)] = &[
    (
        Locale::En,
        "Claude splits larger tasks between many agents that check each other. Most thorough, but uses many more tokens.",
    ),
    (
        Locale::Zh,
        "Claude 会把较大的任务分给多个智能体，并让它们互相检查。结果最全面，但会消耗更多 token。",
    ),
    (
        Locale::Ja,
        "Claude が大きなタスクを多数のエージェントに分担させ、互いに確認させます。最も徹底的ですが、トークンの使用量は大幅に増えます。",
    ),
    (
        Locale::Es,
        "Claude reparte las tareas grandes entre muchos agentes que se revisan entre sí. Es lo más minucioso, pero usa muchos más tokens.",
    ),
    (
        Locale::Fr,
        "Claude répartit les grandes tâches entre de nombreux agents qui se vérifient entre eux. C'est le plus approfondi, mais cela utilise beaucoup plus de jetons.",
    ),
    (
        Locale::De,
        "Claude verteilt größere Aufgaben auf viele Agenten, die sich gegenseitig prüfen. Am gründlichsten, verbraucht aber viel mehr Tokens.",
    ),
    (
        Locale::Ru,
        "Claude распределяет крупные задачи между многими агентами, которые проверяют друг друга. Это самый тщательный режим, но он расходует намного больше токенов.",
    ),
    (
        Locale::Pt,
        "O Claude divide tarefas maiores entre muitos agentes que verificam uns aos outros. É o mais completo, mas usa muito mais tokens.",
    ),
];
const NOT_SAVED: &[(Locale, &str)] = &[
    (Locale::En, "Couldn't change ultracode"),
    (Locale::Zh, "无法更改 Ultracode"),
    (Locale::Ja, "Ultracode を変更できませんでした"),
    (Locale::Es, "No se pudo cambiar Ultracode"),
    (Locale::Fr, "Impossible de modifier Ultracode"),
    (Locale::De, "Ultracode konnte nicht geändert werden"),
    (Locale::Ru, "Не удалось изменить Ultracode"),
    (Locale::Pt, "Não foi possível alterar o Ultracode"),
];

/// Whether Claude Code offers ultracode at a model with these effort levels. It
/// names no models itself, and ignores the setting at those without `xhigh`.
pub(super) fn offered<'a>(mut efforts: impl Iterator<Item = &'a str>) -> bool {
    efforts.any(|effort| effort == "xhigh")
}

pub(super) fn mark() -> Svg {
    svg().flex_none().path("picker/ultracode.svg")
}

/// The toggle in the picker's toolbar. Only its mark changes: blue while on.
pub(super) fn button(enabled: bool, idle: bool, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    const ID: &str = "composer-ultracode";
    let p = cx.theme().palette;
    let hero = hero.clone();
    super::codex::picker::tool(ID, !idle)
        .when(idle, |button| {
            button.on_click(move |_, window, cx| {
                cx.stop_propagation();
                let _ = hero.update(cx, |hero, cx| hero.choose_ultracode(!enabled, window, cx));
            })
        })
        .child(
            mark()
                .size(px(18.0))
                .text_color(if enabled {
                    p.alias_brand_primary_new_colorprimary_new_color
                } else {
                    p.alias_label_secondary
                })
                .when(idle && !enabled, |mark| {
                    mark.group_hover(ID, move |style| style.text_color(p.alias_label_primary))
                }),
        )
        .child(
            hint("composer-ultracode-tip", local_copy(ABOUT, cx), Side::Top)
                .title(TITLE)
                .delay(300)
                .max_width(300.0)
                .live(),
        )
        .into_any_element()
}

impl Hero {
    /// Whether ultracode is on in the shown chat, or in the one a draft becomes.
    /// `None` in a subagent's chat, which never has it.
    pub(super) fn ultracode_mode(&self) -> Option<bool> {
        let Some(session) = self.turn.session.as_deref() else {
            return Some(self.turn.pending_ultracode.unwrap_or_default());
        };
        let saved = self.turn.projections.borrow().claude_ultracode;
        let main = self.subagents.root_of(session).is_none();
        main.then(|| self.ultracode_changes.target(session).or(saved).unwrap_or_default())
    }

    pub(super) fn ultracode_saving(&self) -> bool {
        self.turn.session.as_deref()
            .is_some_and(|id| self.ultracode_changes.in_flight(id).is_some())
    }

    fn choose_ultracode(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.ultracode_saving() {
            return;
        }
        if let Some(session) = self.turn.session.clone() {
            self.save_ultracode(session, enabled, window, cx);
        } else {
            self.turn.pending_ultracode = Some(enabled);
            self.ensure_composer_session(window, cx);
            self.sync_composer(window, cx);
            cx.notify();
        }
    }

    pub(super) fn save_ultracode(
        &mut self,
        session: String,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(version) = self.ultracode_changes.start(&session, enabled) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let request = json!({ "sessionId": &session, "enabled": enabled });
            let result = transport::call("claude/setUltracode", request).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.finish_ultracode_save(&session, version, result, window, cx);
            });
        })
        .detach();
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn finish_ultracode_save(
        &mut self,
        session: &str,
        version: u64,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = result.is_ok();
        if self.ultracode_changes.finish(session, version, saved).is_none() {
            return;
        }
        let open = self.turn.session.as_deref() == Some(session);
        if let Err(error) = result {
            log::warn!("claude/setUltracode: {error}");
            if open {
                self.show_composer_toast(local_copy(NOT_SAVED, cx), window, cx);
            }
        }
        if open {
            self.resume_after_setting_save(saved, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_model_with_the_level_xhigh_offers_it() {
        assert!(offered(["low", "high", "xhigh", "max"].into_iter()));
        assert!(!offered(["low", "medium", "high", "max"].into_iter()));
        assert!(!offered([].into_iter()));
    }
}
