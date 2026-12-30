//! The "Preferences" card: the switches "Show live previews" and "Allow
//! requests to use the system mouse and keyboard". It reads and saves by itself.

use dsh_client_ui_primitives::units::u129a::switch;
use dsh_ui_prelude::Locale;
use dsh_ui_prelude::locale::Catalog;
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div,
    prelude::*, px,
};
use serde_json::{Value, json};

use super::locales::keys;
use super::{
    block_previews, body, card, copy, heading, notice, permission_row, previews_blocked, separator,
};
use crate::transport;

const CONFIGURATION: &str = "cuaAccess/systemInputConfiguration";
const SET_BLOCKED: &str = "cuaAccess/setSystemInputBlocked";

/// The write of `ui-cua.blockPreview` for a switch turned `on`.
fn preview_write(on: bool) -> Value {
    json!({ "ns": "ui-cua", "ops": [{ "op": "set", "path": ["blockPreview"], "value": !on }] })
}

/// Title, what it does, and the failure to save.
fn words(locale: Locale) -> [&'static str; 3] {
    match locale.code() {
        "zh" => [
            "允许请求使用系统鼠标和键盘",
            "允许智能体在会话中申请接管你的鼠标和键盘。每次会话仍需你手动确认后才会生效。",
            "设置未保存，请重试",
        ],
        "ja" => [
            "システムのマウスとキーボードの使用リクエストを許可",
            "セッション中にエージェントがマウスとキーボードの操作をリクエストできるようにします。セッションごとに手動での承認が必要です。",
            "設定を保存できませんでした。もう一度お試しください。",
        ],
        "es" => [
            "Permitir solicitudes para usar el ratón y el teclado del sistema",
            "Permite que el agente solicite el control de tu ratón y teclado durante una sesión. Seguirá necesitando tu aprobación manual una vez por sesión.",
            "No se guardó la configuración. Inténtalo de nuevo.",
        ],
        "fr" => [
            "Autoriser les demandes d’utilisation de la souris et du clavier du système",
            "Permet à l’agent de demander le contrôle de votre souris et de votre clavier pendant une session. Votre approbation manuelle reste requise une fois par session.",
            "Le réglage n’a pas été enregistré. Réessayez.",
        ],
        "de" => [
            "Anfragen zur Nutzung von Systemmaus und Systemtastatur erlauben",
            "Erlaubt dem Agenten, während einer Sitzung die Steuerung von Maus und Tastatur anzufordern. Ihre manuelle Freigabe bleibt einmal pro Sitzung erforderlich.",
            "Die Einstellung wurde nicht gespeichert. Bitte erneut versuchen.",
        ],
        "ru" => [
            "Разрешить запросы на использование системной мыши и клавиатуры",
            "Позволяет агенту запрашивать управление вашей мышью и клавиатурой во время сессии. Один раз за сессию вам по-прежнему нужно вручную дать разрешение.",
            "Настройка не сохранена. Попробуйте ещё раз.",
        ],
        "pt" => [
            "Permitir solicitações para usar o mouse e o teclado do sistema",
            "Permite que o agente solicite o controle do seu mouse e teclado durante uma sessão. Sua aprovação manual continua sendo necessária uma vez por sessão.",
            "A configuração não foi salva. Tente novamente.",
        ],
        _ => [
            "Allow requests to use the system mouse and keyboard",
            "Let the agent request control of your mouse and keyboard during a session. Your manual approval is still required once per session.",
            "The setting was not saved. Try again.",
        ],
    }
}

/// `(blocked, writable)` of the Host's answer.
fn parse(answer: &Value) -> Option<(bool, bool)> {
    Some((answer["blocked"].as_bool()?, answer["writable"].as_bool()?))
}

#[derive(Default)]
struct SystemInputRow {
    /// `None` until the Host answered; the row is not shown until then.
    state: Option<(bool, bool)>,
    saving: bool,
    failed: bool,
    preview_saving: bool,
    preview_failed: bool,
}

impl SystemInputRow {
    fn show_previews(&mut self, on: bool, cx: &mut Context<Self>) {
        self.preview_saving = true;
        cx.spawn(async move |row, cx| {
            let saved = transport::unary::<Value>("settings/mutate", preview_write(on)).await;
            let _ = row.update(cx, |row, cx| {
                row.preview_saving = false;
                row.preview_failed = saved.is_err();
                if saved.is_ok() {
                    block_previews(!on, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The row "Show live previews". The Host's value arrives with the settings.
    fn preview_row(&self, not_saved: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let locale = cx.global::<Catalog>().locale();
        let owner = cx.weak_entity();
        let save = (!self.preview_saving).then_some(move |on: bool, _: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |row, cx| {
                row.show_previews(on, cx);
                cx.notify();
            });
        });
        let control = switch("cua-live-previews", !previews_blocked(cx), save, cx)
            .debug_selector(|| "cua-live-previews".into());
        let left = div()
            .flex()
            .flex_col()
            .child(div().font_weight(FontWeight::MEDIUM).child(copy(locale, keys::SHOW_PREVIEW_TITLE)))
            .child(body(copy(locale, keys::SHOW_PREVIEW_BODY), cx))
            .children(self.preview_failed.then(|| notice(not_saved.into(), cx)));
        permission_row(left, control, cx)
    }

    /// Save `blocked`, when given, then read what holds.
    fn sync(&mut self, blocked: Option<bool>, cx: &mut Context<Self>) {
        self.saving = blocked.is_some();
        cx.spawn(async move |row, cx| {
            let saved = match blocked {
                Some(blocked) => transport::call(SET_BLOCKED, json!({ "blocked": blocked })).await,
                None => Ok(()),
            };
            let now = transport::unary::<Value>(CONFIGURATION, json!({})).await;
            let _ = row.update(cx, |row, cx| {
                row.saving = false;
                row.failed = saved.is_err();
                row.state = now.ok().as_ref().and_then(parse).or(row.state);
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for SystemInputRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locale = cx.global::<Catalog>().locale();
        let [title, about, not_saved] = words(locale);
        let mut preferences = card(cx).child(self.preview_row(not_saved, cx));
        // The system input row waits for the Host.
        if let Some((blocked, writable)) = self.state {
            let owner = cx.weak_entity();
            let save =
                (writable && !self.saving).then_some(move |on: bool, _: &mut Window, cx: &mut App| {
                    let _ = owner.update(cx, |row, cx| {
                        row.sync(Some(!on), cx);
                        cx.notify();
                    });
                });
            let control = switch("cua-system-input", !blocked, save, cx)
                .debug_selector(|| "cua-system-input".into());
            let left = div()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::MEDIUM).child(title))
                .child(body(about.into(), cx))
                .children(self.failed.then(|| notice(not_saved.into(), cx)));
            preferences = preferences.child(separator(cx)).child(permission_row(left, control, cx));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .pt(px(32.0))
            .child(heading(copy(locale, keys::PREFERENCES_TITLE), cx))
            .child(preferences)
    }
}

/// The row, kept for as long as the page shows it.
pub(super) fn row(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("cua-system-input-row", cx, |_, cx| {
            let mut row = SystemInputRow::default();
            row.sync(None, cx);
            row
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_switch_saves_whether_previews_are_blocked() {
        for (on, blocked) in [(false, true), (true, false)] {
            let write = preview_write(on);
            assert_eq!(write["ns"], "ui-cua");
            assert_eq!(write["ops"][0]["path"], json!(["blockPreview"]));
            assert_eq!(write["ops"][0]["value"], blocked);
        }
    }

    #[test]
    fn the_switch_has_its_words_in_every_language() {
        let english = words(Locale::En);
        for locale in [
            Locale::Zh,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            let words = words(locale);
            assert!(
                words
                    .iter()
                    .zip(english)
                    .all(|(word, english)| *word != english),
                "{}",
                locale.code()
            );
        }
        assert_eq!(
            parse(&json!({ "blocked": false, "writable": true })),
            Some((false, true))
        );
        assert_eq!(parse(&json!({ "blocked": null, "writable": true })), None);
    }
}
