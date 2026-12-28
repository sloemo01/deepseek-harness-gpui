//! Activation guidance for Computer Use (oracle `PermissionSetup`, which the
//! Computer use item's switch shows after it turns the feature on).
//!
//! After the user switches Computer Use on, the plugin page seats this card. It
//! reads the permission state once, then opens a modal while Accessibility and
//! Screen Recording (or the Windows desktop conditions) still need attention.
//! "Later" and the close control dismiss it; "Open settings" opens the item's
//! page, where the permission panel lives. Ready permissions dismiss it.

use std::rc::Rc;

use dsh_client_ui_primitives::units::{
    u129a::{ButtonKind, ButtonSize, button},
    u131a::render::{ModalProps, modal},
};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::locale::Catalog;
use gpui::{
    AnyView, App, ClickEvent, Context, Entity, IntoElement, ParentElement, Styled, Subscription,
    WeakEntity, Window, div, point, prelude::*, px,
};

use super::model::{self, SetupPresentation};
use super::{Hero, copy, locales};

/// A page-owned action: close the entry, or close it and open the details.
pub(in crate::app) type SetupAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// The activation entry; draws from the Hero-owned permission state.
pub(in crate::app) struct CuaSetupCard {
    hero: WeakEntity<Hero>,
    on_dismiss: SetupAction,
    on_open_details: SetupAction,
    /// The mount refresh was queued; a dismissal waits for it so a stale
    /// observation from an earlier visit cannot close a fresh entry.
    refreshed: bool,
    /// `onDismiss` was called; the page drops this card next.
    dismissed: bool,
    _observe: Subscription,
}

impl CuaSetupCard {
    /// One activation entry bound to the page's callbacks.
    pub(in crate::app) fn view(
        hero: &Entity<Hero>,
        on_dismiss: SetupAction,
        on_open_details: SetupAction,
        cx: &mut App,
    ) -> AnyView {
        cx.new(|cx| Self {
            hero: hero.downgrade(),
            on_dismiss,
            on_open_details,
            refreshed: false,
            dismissed: false,
            _observe: cx.observe(hero, |_, _, cx| cx.notify()),
        })
        .into()
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dismissed {
            return;
        }
        self.dismissed = true;
        let action = self.on_dismiss.clone();
        // The page owns this card and is mid-frame; it changes on the next cycle.
        window.defer(cx, move |window, cx| action(window, cx));
    }
}

impl gpui::Render for CuaSetupCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first = !self.refreshed;
        if first {
            self.refreshed = true;
            let hero = self.hero.clone();
            window.defer(cx, move |window, cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.refresh_cua_authorize(window, cx);
                    cx.notify();
                });
            });
        }
        let presentation = self.hero.upgrade().map(|hero| {
            model::setup_presentation(&hero.read(cx).settings.cua_authorize.system)
        });
        let (title, body) = match presentation {
            Some(SetupPresentation::Open { title, body }) if !self.dismissed => (title, body),
            Some(SetupPresentation::Dismiss) if !first => {
                self.dismiss(window, cx);
                return div().into_any_element();
            }
            _ => return div().into_any_element(),
        };
        let locale = cx.global::<Catalog>().locale();
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let close: SetupAction = {
            let owner = owner.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |card, cx| card.dismiss(window, cx));
            })
        };
        let later = close.clone();
        let open = {
            let owner = owner.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |card, cx| {
                    if card.dismissed {
                        return;
                    }
                    card.dismissed = true;
                    let action = card.on_open_details.clone();
                    window.defer(cx, move |window, cx| action(window, cx));
                });
            }
        };
        let footer = div()
            .flex()
            .justify_end()
            .gap(px(8.0))
            .child(button(
                "cua-setup-later",
                ButtonKind::Ghost,
                ButtonSize::Medium,
                copy(locale, locales::keys::LATER),
                Some(move |_: &ClickEvent, window: &mut Window, cx: &mut App| later(window, cx)),
                cx,
            ))
            .child(button(
                "cua-setup-open",
                ButtonKind::Primary,
                ButtonSize::Medium,
                copy(locale, locales::keys::OPEN_SETUP),
                Some(open),
                cx,
            ))
            .into_any_element();
        let text = div()
            .text_size(px(14.0))
            .line_height(px(22.0))
            .text_color(p.alias_label_secondary)
            .child(copy(locale, body))
            .into_any_element();
        let dialog = modal(
            &ModalProps {
                title: locales::get(locale, title).to_owned(),
                close_label: Some(locales::get(locale, locales::keys::CLOSE).to_owned()),
                width: Some(440.0),
                backdrop_blur: true,
                ..ModalProps::default()
            },
            Some(text),
            Some(footer),
            close,
            cx,
        );
        let viewport = window.viewport_size();
        gpui::deferred(
            gpui::anchored().position(point(px(0.0), px(0.0))).child(
                div()
                    .relative()
                    .w(viewport.width)
                    .h(viewport.height)
                    .child(dialog),
            ),
        )
        .with_priority(3)
        .into_any_element()
    }
}
