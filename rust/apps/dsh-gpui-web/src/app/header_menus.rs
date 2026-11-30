//! Conversation header popovers: the session `…` menu, the session panel's
//! Environment popover and the view-tab overflow menu, plus the shell toast.

use dsh_ui_prelude::{ActiveTheme, Locale, Localize, icon, locale::Catalog};
use gpui::{
    AnyElement, App, ClipboardItem, Context, MouseButton, SharedString, Window, div, prelude::*, px,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::Hero;
use super::chat::ChatLine;

/// Which header popover is open.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HeaderMenu {
    More,
    Panel,
    Views,
}

/// `session-log-download` copy, generated from the oracle dictionary in
/// `packages/session-query/session-log-export/src/client/locales.ts`; this
/// namespace is not part of the shared client catalog.
const SESSION_LOG_COPY: &[(Locale, &str, &str)] = &[
    (Locale::Zh, "menu.copyMarkdown", "复制会话为 Markdown"),
    (Locale::Zh, "menu.download", "下载 Session 日志"),
    (Locale::Zh, "menu.feedback", "反馈"),
    (Locale::Zh, "toast.copied", "Session 已复制为 Markdown"),
    (Locale::Zh, "dialog.errorTitle", "Session 导出失败"),
    (Locale::En, "menu.copyMarkdown", "Copy Session as Markdown"),
    (Locale::En, "menu.download", "Download session log"),
    (Locale::En, "menu.feedback", "Feedback"),
    (Locale::En, "toast.copied", "Session copied as Markdown."),
    (Locale::En, "dialog.errorTitle", "Session export failed"),
    (
        Locale::Ja,
        "menu.copyMarkdown",
        "セッションを Markdown としてコピー",
    ),
    (Locale::Ja, "menu.download", "セッションログをダウンロード"),
    (Locale::Ja, "menu.feedback", "フィードバック"),
    (
        Locale::Ja,
        "toast.copied",
        "セッションを Markdown としてコピーしました",
    ),
    (
        Locale::Ja,
        "dialog.errorTitle",
        "セッションのエクスポートに失敗しました",
    ),
    (
        Locale::Es,
        "menu.copyMarkdown",
        "Copiar sesión como Markdown",
    ),
    (Locale::Es, "menu.download", "Descargar registro de sesión"),
    (Locale::Es, "menu.feedback", "Comentarios"),
    (Locale::Es, "toast.copied", "Sesión copiada como Markdown."),
    (
        Locale::Es,
        "dialog.errorTitle",
        "Error al exportar la sesión",
    ),
    (
        Locale::Fr,
        "menu.copyMarkdown",
        "Copier la session sous Markdown",
    ),
    (
        Locale::Fr,
        "menu.download",
        "Télécharger le journal de session",
    ),
    (Locale::Fr, "menu.feedback", "Commentaires"),
    (
        Locale::Fr,
        "toast.copied",
        "Session copiée sous le nom Markdown.",
    ),
    (
        Locale::De,
        "menu.copyMarkdown",
        "Kopieren Sie die Sitzung als Markdown",
    ),
    (
        Locale::De,
        "menu.download",
        "Sitzungsprotokoll herunterladen",
    ),
    (Locale::De, "menu.feedback", "Rückmeldung"),
    (Locale::De, "toast.copied", "Sitzung als Markdown kopiert."),
    (
        Locale::De,
        "dialog.errorTitle",
        "Der Sitzungsexport ist fehlgeschlagen",
    ),
    (
        Locale::Ru,
        "menu.copyMarkdown",
        "Скопировать сеанс как Markdown",
    ),
    (Locale::Ru, "menu.download", "Скачать журнал сеанса"),
    (Locale::Ru, "menu.feedback", "Обратная связь"),
    (
        Locale::Ru,
        "toast.copied",
        "Сессия скопирована как Markdown.",
    ),
    (Locale::Ru, "dialog.errorTitle", "Экспорт сеанса не удался"),
    (
        Locale::Pt,
        "menu.copyMarkdown",
        "Copiar sessão como Markdown",
    ),
    (Locale::Pt, "menu.download", "Baixar registro da sessão"),
    (Locale::Pt, "menu.feedback", "Comentários"),
    (Locale::Pt, "toast.copied", "Sessão copiada como Markdown."),
    (
        Locale::Pt,
        "dialog.errorTitle",
        "Falha na exportação da sessão",
    ),
];

fn session_log_text(cx: &App, key: &str) -> SharedString {
    let locale = cx.global::<Catalog>().locale();
    let find = |locale| {
        SESSION_LOG_COPY
            .iter()
            .find(|(l, k, _)| *l == locale && *k == key)
            .map(|(_, _, text)| *text)
    };
    SharedString::from(
        find(locale)
            .or_else(|| find(Locale::En))
            .unwrap_or(key)
            .to_owned(),
    )
}

/// Toast lifetime, as the oracle shell overlay shows a copy confirmation.
const TOAST_MS: u64 = 2_400;

impl Hero {
    pub(super) fn toggle_header_menu(&mut self, menu: HeaderMenu, cx: &mut Context<Self>) {
        self.header_menu = (self.header_menu != Some(menu)).then_some(menu);
        cx.notify();
    }

    pub(super) fn show_toast(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toast_seq += 1;
        let seq = self.toast_seq;
        self.toast = Some(text);
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(TOAST_MS))
                .await;
            let _ = owner.update(cx, |hero, cx| {
                if hero.toast_seq == seq {
                    hero.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Markdown of the visible transcript, titled with the session title.
    fn session_markdown(&self, cx: &App) -> String {
        let mut out = format!("# {}\n\n", self.session_title(cx));
        for line in self.turn.lines.borrow().iter() {
            match line {
                ChatLine::User { text, .. } => {
                    out.push_str("## User\n\n");
                    out.push_str(text.trim());
                    out.push_str("\n\n");
                }
                ChatLine::Assistant { text, .. } if !text.trim().is_empty() => {
                    out.push_str("## Assistant\n\n");
                    out.push_str(text.trim());
                    out.push_str("\n\n");
                }
                _ => {}
            }
        }
        out
    }

    fn copy_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.session_markdown(cx)));
        let text = session_log_text(cx, "toast.copied");
        self.show_toast(text, window, cx);
    }

    /// Download the Host session ZIP through `/api/session.export`.
    fn download_session_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let failed = session_log_text(cx, "dialog.errorTitle");
        cx.spawn_in(window, async move |owner, cx| {
            let result = download(&session).await;
            if let Err(error) = result {
                log::warn!("session.export: {error}");
                let _ = owner.update_in(cx, |hero, window, cx| hero.show_toast(failed, window, cx));
            }
        })
        .detach();
    }

    fn run_header_item(&mut self, item: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.header_menu = None;
        match item {
            "copy" => self.copy_markdown(window, cx),
            "download" => self.download_session_log(window, cx),
            "feedback" => self.claim_feedback(window, cx),
            "plugins" => self.open_panel(super::pages::Panel::Plugins, window, cx),
            "create-plugin" => self.create_plugin("createPrompt.conversation", window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// The open header popover anchored under its button.
    pub(super) fn header_popover(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.header_menu?;
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let item = |id: &'static str, glyph: &'static str, label: SharedString| {
            let owner = owner.clone();
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(34.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .text_size(px(13.0))
                .text_color(p.alias_label_primary)
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.run_header_item(id, window, cx));
                })
                .child(icon(glyph).size(14.0).color(p.alias_label_secondary))
                .child(label)
        };
        let surface = || {
            div()
                .flex()
                .flex_col()
                .p(px(4.0))
                .rounded(px(12.0))
                .bg(p.alias_bg_base)
                .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let separator = || {
            div()
                .my(px(2.0))
                .mx(px(8.0))
                .h(px(1.0))
                .bg(p.alias_border_l2)
        };
        let width = f32::from(window.viewport_size().width) - super::RIGHT_WIDTH.get();
        let (body, position, corner) = match menu {
            HeaderMenu::More => (
                surface()
                    .w(px(215.0))
                    .child(item(
                        "copy",
                        "copy-outline",
                        session_log_text(cx, "menu.copyMarkdown"),
                    ))
                    .child(item(
                        "download",
                        "download-outline",
                        session_log_text(cx, "menu.download"),
                    ))
                    .child(separator())
                    .child(item(
                        "feedback",
                        "paper-plane-outline",
                        session_log_text(cx, "menu.feedback"),
                    )),
                gpui::point(px(width - 12.0), px(43.0)),
                gpui::Corner::TopRight,
            ),
            HeaderMenu::Panel => {
                let cwd = self
                    .turn
                    .session
                    .as_deref()
                    .and_then(|id| self.sessions.cwd_of(id))
                    .unwrap_or_default();
                let (parent, name) = match cwd.rfind('/') {
                    Some(at) if at > 0 => (cwd[..at].to_owned(), cwd[at + 1..].to_owned()),
                    _ => (String::new(), cwd.clone()),
                };
                (
                    surface()
                        .border_1()
                        .border_color(p.alias_border_l2)
                        .w(px(282.0))
                        .px(px(14.0))
                        .py(px(10.0))
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(p.alias_label_tertiary)
                                .child(cx.t("sessionPanel", "section.environment")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .h(px(24.0))
                                .text_size(px(13.0))
                                .child(
                                    icon("folder-close")
                                        .size(14.0)
                                        .color(p.alias_label_secondary),
                                )
                                .child(div().text_color(p.alias_label_primary).child(name))
                                .when(!parent.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .text_color(p.alias_label_tertiary)
                                            .child(format!("· {parent}")),
                                    )
                                }),
                        ),
                    gpui::point(px(width - 14.0), px(88.0)),
                    gpui::Corner::TopRight,
                )
            }
            HeaderMenu::Views => (
                surface()
                    .w(px(200.0))
                    .child(item(
                        "plugins",
                        "plugin-pinwheel-outline",
                        cx.t("entryCustomization", "install"),
                    ))
                    .child(item(
                        "create-plugin",
                        "plus-outline",
                        cx.t("entryCustomization", "create"),
                    )),
                gpui::point(px(super::SIDEBAR_WIDTH.get() + 172.0), px(72.0)),
                gpui::Corner::TopLeft,
            ),
        };
        let dismiss = cx.weak_entity();
        Some(
            gpui::deferred(
                div()
                    .id("header-menu-scrim")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        let _ = dismiss.update(cx, |hero, cx| {
                            hero.header_menu = None;
                            cx.notify();
                        });
                    })
                    .child(
                        gpui::anchored()
                            .anchor(corner)
                            .position(position)
                            .snap_to_window_with_margin(px(8.0))
                            .child(body),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// Bottom-center confirmation pill.
    pub(super) fn toast_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = self.toast.clone()?;
        let p = cx.theme().palette;
        Some(
            gpui::deferred(
                div()
                    .absolute()
                    .bottom(px(120.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(px(12.0))
                            .bg(p.alias_tooltip_bg)
                            .text_size(px(13.0))
                            .text_color(p.alias_tooltip_label)
                            .child(text),
                    ),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }
}

/// Fetch the export ZIP and hand it to the browser as a download.
async fn download(session: &str) -> Result<(), String> {
    let error = |value: wasm_bindgen::JsValue| format!("{value:?}");
    let window = web_sys::window().ok_or("no window")?;
    let url = format!("/api/session.export?sessionId={session}");
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str(&url))
        .await
        .map_err(error)?
        .dyn_into()
        .map_err(error)?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    let blob: web_sys::Blob = JsFuture::from(response.blob().map_err(error)?)
        .await
        .map_err(error)?
        .dyn_into()
        .map_err(error)?;
    let href =
        web_sys::Url::create_object_url_with_blob(&blob).map_err(|value| format!("{value:?}"))?;
    let document = window.document().ok_or("no document")?;
    let anchor: web_sys::HtmlAnchorElement = document
        .create_element("a")
        .map_err(error)?
        .dyn_into()
        .map_err(|_| "created element is not an anchor".to_owned())?;
    anchor.set_href(&href);
    anchor.set_download(&format!("dsh-session-{session}.zip"));
    anchor.click();
    web_sys::Url::revoke_object_url(&href).map_err(|value| format!("{value:?}"))?;
    Ok(())
}
