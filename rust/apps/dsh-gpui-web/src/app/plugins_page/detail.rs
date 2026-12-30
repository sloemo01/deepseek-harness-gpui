//! What the person chose on a plugin's page, and what follows the page's actions.

use std::rc::Rc;

use dsh_client_ui_plugin_manager::units::{
    u151a::{
        DetailInput,
        detail_copy::detail_text,
        detail_plan::{DetailTab, Failure},
    },
    u153b::{
        effects::Action,
        presentation::{management_text, translate},
        protocol::ErrorCode,
        state::{FailedAction, NoticeKind},
    },
};
use dsh_ui_prelude::{ActiveTheme as _, FocusRing as _, Locale, metrics::radius};
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, px,
};

use super::PluginManagerSurface;

impl PluginManagerSurface {
    /// The plugin pages' state as this frame draws it.
    pub(super) fn detail_input(&self, cx: &mut Context<Self>) -> DetailInput {
        let surface = cx.weak_entity();
        DetailInput {
            state: self.detail.clone(),
            on: Rc::new(move |gesture, _, cx| {
                let _ = surface.update(cx, |surface, cx| {
                    surface.detail.apply(gesture);
                    cx.notify();
                });
            }),
        }
    }

    /// An action closes the page's menu; switching a plugin on shows its settings.
    pub(super) fn detail_follow(&mut self, action: &Action) {
        self.detail.menu = None;
        let switched_on = match action {
            Action::SetEnabled { package, enabled: true } => Some(package.clone()),
            Action::EnableInstalled => self.manager.snapshot().install.installed.clone(),
            _ => None,
        };
        if let Some(name) = switched_on {
            self.detail.tabs.insert(name, DetailTab::Settings);
        }
    }

    /// The toast's way to the whole text of a failure.
    pub(super) fn details_button(&self, failure: Failure, cx: &mut Context<Self>) -> AnyElement {
        let open = cx.listener(move |surface: &mut Self, _: &gpui::ClickEvent, _, cx| {
            surface.detail.failure = Some(failure.clone());
            surface.act(Action::DismissNotice, cx);
            cx.notify();
        });
        dsh_ui_prelude::div()
            .id("plugin-toast-details")
            .debug_selector(|| "plugin-toast-details".into())
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .flex_none()
            .px(px(6.0))
            .rounded(px(radius::SM))
            .cursor_pointer()
            .text_color(cx.theme().palette.alias_toast_label)
            .underline()
            .child(detail_text(self.locale, "viewDetails"))
            .on_click(open)
            .into_any_element()
    }
}

/// What the toast says of a notice. A failed action is named shortly there, and
/// its whole text waits behind "View details".
pub(super) fn toast_text(kind: &NoticeKind, full: String, locale: Locale) -> (String, Option<Failure>) {
    let NoticeKind::Failed {
        action,
        code,
        platforms,
        ..
    } = kind
    else {
        return (full, None);
    };
    if *code == Some(ErrorCode::UnsupportedPlatform) {
        let t = |key: &str, params: &[(&str, &str)]| translate(locale.code(), key, params);
        return (
            management_text(ErrorCode::UnsupportedPlatform, None, &[], platforms, false, &t),
            None,
        );
    }
    let key = match action {
        FailedAction::Enable | FailedAction::RowEnable => "couldNotEnable",
        FailedAction::Disable | FailedAction::RowDisable => "couldNotDisable",
        FailedAction::Uninstall => "couldNotUninstall",
    };
    let title = detail_text(locale, key).to_owned();
    (title.clone(), Some(Failure { title, text: full }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_action_is_short_in_the_toast_and_whole_in_its_dialog() {
        let kind = NoticeKind::Failed {
            action: FailedAction::Enable,
            package: "a".into(),
            reason: "the profile is locked".into(),
            code: None,
            incompatible: Vec::new(),
            platforms: Vec::new(),
        };
        let full = "Could not enable: the profile is locked".to_owned();
        let (short, failure) = toast_text(&kind, full.clone(), Locale::En);
        assert_eq!(short, "Could not enable");
        assert_eq!(failure.map(|failure| failure.text), Some(full));
        let other = toast_text(&NoticeKind::Cancelled, "Cancelled".into(), Locale::En);
        assert_eq!(other, ("Cancelled".to_owned(), None));
    }
}
