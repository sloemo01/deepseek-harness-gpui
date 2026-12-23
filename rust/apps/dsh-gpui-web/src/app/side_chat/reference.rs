//! A Session list row dropped over a composer references the Session rather
//! than opening it in the sidebar or reordering it in the list.
use super::*;
use crate::app::trigger::session_mention;
use dsh_ui_prelude::{Catalog, Locale};

pub(in crate::app) struct ReferenceDrop {
    source: SharedString,
    target: Option<String>,
    workspace: Option<String>,
    over: bool,
}

// ui-reference: drop.reference / drop.referenceFailed.
fn copy(locale: Locale) -> (&'static str, &'static str) {
    match locale {
        Locale::En => (
            "Reference this session",
            "Couldn’t reference this session. Try again.",
        ),
        Locale::Zh => ("引用此对话", "无法引用此对话，请重试"),
        Locale::Ja => (
            "このセッションを参照",
            "このセッションを参照できませんでした。再試行してください。",
        ),
        Locale::Es => (
            "Referenciar esta sesión",
            "No se pudo referenciar esta sesión. Inténtalo de nuevo.",
        ),
        Locale::Fr => (
            "Référencer cette séance",
            "Impossible de référencer cette séance. Réessayez.",
        ),
        Locale::De => (
            "Diese Sitzung referenzieren",
            "Diese Sitzung konnte nicht referenziert werden. Versuchen Sie es erneut.",
        ),
        Locale::Ru => (
            "Сослаться на эту сессию",
            "Не удалось сослаться на эту сессию. Повторите попытку.",
        ),
        Locale::Pt => (
            "Referenciar esta sessão",
            "Não foi possível referenciar esta sessão. Tente novamente.",
        ),
    }
}

impl Hero {
    // Embedded composers share the list of the window that owns the drag.
    fn reference_host<'a>(&'a self, cx: &'a App) -> Option<&'a Hero> {
        match &self.embedding {
            Some(side) => Some(side.host.upgrade()?.read(cx)),
            None => Some(self),
        }
    }

    fn reference_label(&self, source: &str, cx: &App) -> Option<SharedString> {
        let host = self.reference_host(cx)?;
        let list = &host.sessions;
        if !self.accepts_files() || list.narrow_open || list.removed.contains(source) {
            return None;
        }
        match self.turn.session.as_deref() {
            Some(id)
                if id == source
                    || self.sessions.removed.contains(id)
                    || list.removed.contains(id) =>
            {
                return None;
            }
            None if self.selected_workspace.is_none() => return None,
            _ => {}
        }
        let row = list
            .items
            .iter()
            .find(|row| row.session_id.as_ref() == source)?;
        Some(row.title().unwrap_or(&row.session_id).clone())
    }

    pub(in crate::app) fn reference_file_target(&self, cx: &mut Context<Self>) -> Div {
        let card = self.file_target();
        let mut binding = self.trigger.reference_drop.borrow_mut();
        if !cx.is_dragging::<DraggedRow>() {
            *binding = None;
            return card;
        }
        let Some(host) = self.reference_host(cx) else {
            *binding = None;
            return card;
        };
        let list = host.sessions.list.clone();
        let Some(source) = list.read(cx).dragged_session() else {
            *binding = None;
            return card;
        };
        if binding
            .as_ref()
            .is_none_or(|active| active.source != source)
        {
            *binding = self.reference_label(&source, cx).map(|_| ReferenceDrop {
                source: source.clone(),
                target: self.turn.session.clone(),
                workspace: self.selected_workspace.clone(),
                over: false,
            });
        }
        let Some(active) = binding.as_ref() else {
            return card;
        };
        let target = active.target.clone();
        let workspace = active.workspace.clone();
        let zone = div()
            .absolute()
            .occlude()
            .inset_0()
            .p(px(8.0))
            .when(active.over, |zone| {
                zone.child(Self::session_drop_card(
                    true,
                    "new-chat-outline",
                    copy(cx.global::<Catalog>().locale()).0.into(),
                    cx,
                ))
            })
            .on_drag_move::<DraggedRow>(cx.listener(
                move |hero, event: &gpui::DragMoveEvent<DraggedRow>, _, cx| {
                    let inside = event.bounds.contains(&event.event.position);
                    let mut binding = hero.trigger.reference_drop.borrow_mut();
                    let Some(active) = binding.as_mut() else {
                        return;
                    };
                    if active.over != inside {
                        active.over = inside;
                        let claimed = inside
                            || hero
                                .reference_host(cx)
                                .is_some_and(|host| host.aside_over.is_some());
                        list.update(cx, |list, _| list.claim_drop(claimed));
                        cx.notify();
                    }
                },
            ))
            .on_drop(cx.listener(move |hero, row: &DraggedRow, window, cx| {
                hero.trigger.reference_drop.take();
                if row.session() == Some(&source)
                    && (target.is_some() || hero.selected_workspace == workspace)
                {
                    hero.drop_reference(target.as_deref(), &source, window, cx);
                }
            }));
        // Raised above the sidebar's priority-2 target, even when collapsed.
        card.child(gpui::deferred(zone).with_priority(3))
    }

    fn drop_reference(
        &mut self,
        target: Option<&str>,
        source: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Never redirect a drop to a different draft after navigation.
        if self.turn.session.as_deref() != target {
            return;
        }
        let Some(label) = self.reference_label(source, cx) else {
            self.show_composer_toast(copy(cx.global::<Catalog>().locale()).1.into(), window, cx);
            return;
        };
        self.focus_composer(window, cx);
        let editor = self.composer.read(cx).editor();
        editor.update(cx, |input, cx| {
            // The original inserts after the selection without replacing it.
            let draft = input.draft();
            let span = draft.selection();
            let mut text = draft.text()[span.clone()].to_owned();
            if draft.text()[..span.end]
                .chars()
                .next_back()
                .is_some_and(|c| !c.is_whitespace())
            {
                text.push(' ');
            }
            text.push_str(&session_mention(source, &label));
            text.push(' ');
            input.insert_text(&text, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext, size};
    use serde_json::json;

    fn chat(cx: &mut TestAppContext) -> (Entity<Hero>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(size(px(900.), px(700.)));
        cx.run_until_parked();
        chat.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("target".into());
            hero.sessions.items = serde_json::from_value(json!([
                {"sessionId":"source", "projections":{"values":{"title":"A ] B"}}},
                {"sessionId":"target"}, {"sessionId":"untitled"}
            ]))
            .unwrap();
            hero.put_message(("前 text after".into(), vec![]), window, cx);
        });
        (chat, cx)
    }

    #[gpui::test]
    fn reference_drop_inserts_after_selection_and_focuses(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |hero, window, cx| {
            let editor = hero.composer.read(cx).editor();
            let mut draft = dsh_ui_prelude::composer::Draft::new("前 text after");
            draft.select_to("前 ".len(), false);
            draft.select_to("前 text".len(), true);
            editor.update(cx, |input, cx| input.set_draft(draft, cx));
            window.blur();
            hero.drop_reference(Some("target"), "source", window, cx);
        });
        cx.run_until_parked();
        chat.update_in(cx, |hero, window, cx| {
            assert!(hero.composer_focused(window, cx));
            let inserted = "前 text @[A \\] B](dsh-session:InNvdXJjZSI) ";
            assert_eq!(hero.turn.draft, format!("{inserted} after"));
            let editor = hero.composer.read(cx).editor();
            assert_eq!(editor.read(cx).draft().caret(), inserted.len());
        });
    }

    #[gpui::test]
    fn reference_drop_rechecks_both_sessions_and_writability(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |hero, window, cx| {
            assert!(hero.reference_label("target", cx).is_none());
            assert_eq!(
                hero.reference_label("untitled", cx).expect("fallback label"),
                "untitled"
            );
            hero.turn.submitting_files = true;
            assert!(hero.reference_label("source", cx).is_none());
            hero.turn.submitting_files = false;
            hero.sessions.removed.insert("target".into());
            assert!(hero.reference_label("source", cx).is_none());
            hero.sessions.removed.clear();
            hero.turn.session = None;
            hero.selected_workspace = None;
            assert!(hero.reference_label("source", cx).is_none());
            hero.selected_workspace = Some("work".into());
            assert!(hero.reference_label("source", cx).is_some());
            window.blur();
            hero.drop_reference(Some("target"), "source", window, cx);
            assert!(!hero.composer_focused(window, cx));
            hero.sessions.items.clear();
            hero.drop_reference(None, "source", window, cx);
            assert!(hero.toast.is_some());
            assert_eq!(
                hero.composer.read(cx).editor().read(cx).draft().text(),
                "前 text after"
            );
        });
    }
}
