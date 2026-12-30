//! The connectors and MCP servers in the left column of "My plugins".

use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_plugin_manager::units::{
    u151a::{
        INSTALLED_TAB,
        mine_model::{MineSection, SectionGesture},
        page_model::toast_hold_ms,
    },
    u153b::navigation::{Navigation, View},
};
use dsh_ui_prelude::{ActiveTheme as _, metrics::radius};
use gpui::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window, px};

use super::PluginManagerSurface;
use crate::app::connectors;

/// What the section adds to one frame.
pub(super) struct Frame {
    pub(super) section: MineSection,
    pub(super) page: Option<AnyElement>,
    pub(super) modal: Option<AnyElement>,
    pub(super) notice: Option<AnyElement>,
}

impl PluginManagerSurface {
    /// Whether "My plugins" is shown and the connectors bundle runs.
    pub(super) fn connectors_listed(&self) -> bool {
        self.navigation.tab == INSTALLED_TAB
            && self.tabs.iter().any(|tab| tab.id == connectors::TAB)
    }

    /// A server's page on "My plugins", from whichever tab asked.
    pub(super) fn open_server_page(&mut self, page: String, cx: &mut Context<Self>) {
        self.navigation = Navigation {
            tab: INSTALLED_TAB.into(),
            view: View::TabPage {
                tab: connectors::TAB.into(),
                page,
            },
        };
        cx.notify();
    }

    pub(super) fn mine_connectors(
        &mut self,
        account_section: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Frame {
        self.ensure_connectors(cx);
        let controller = self.connectors.clone().expect("made above");
        let page = match &self.navigation.view {
            View::TabPage { tab, page } if tab == connectors::TAB => Some(page.clone()),
            _ => None,
        };
        let official = connectors::official_page(page.as_deref());
        let locale = self.locale;
        let language = locale.code();
        let column = controller.update(cx, |controller, cx| {
            controller.account_slots(&self.accounts, account_section, locale, cx);
            controller.column(page.as_deref(), language, window, cx)
        });
        let mut detail = column.page;
        if official {
            let dispatch = self.connectors_dispatch(cx);
            detail = Some(connectors::render(
                page.as_deref(),
                self.manager.snapshot(),
                language,
                dispatch,
                Default::default(),
                cx,
            ));
        }
        let (rows, (title, actions), refusal) = {
            let controller = controller.read(cx);
            (
                controller.section_rows(self.manager.snapshot(), language),
                controller.section_texts(language),
                controller.refusal(),
            )
        };
        self.time_refusal(refusal, cx);
        let surface = cx.weak_entity();
        let section = MineSection {
            title,
            rows,
            owned: connectors::packages(),
            actions,
            menu_open: self.mine.menu_open,
            on: Rc::new(move |gesture, _, cx| {
                let _ = surface.update(cx, |surface, cx| surface.section_gesture(gesture, cx));
            }),
        };
        let notice = column.notice.map(|notice| {
            let p = cx.theme().palette;
            dsh_ui_prelude::div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(40.0))
                .flex()
                .justify_center()
                .px(px(24.0))
                .child(
                    dsh_ui_prelude::div()
                        .w_full()
                        .max_w(px(420.0))
                        .p(px(12.0))
                        .rounded(px(radius::LG))
                        .bg(p.alias_bg_layer_1)
                        .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                        .child(notice),
                )
                .into_any_element()
        });
        Frame {
            section,
            page: detail,
            modal: column.modal,
            notice,
        }
    }

    /// A refusal leaves by itself after the time its length asks for.
    fn time_refusal(&mut self, refusal: Option<(u64, String)>, cx: &mut Context<Self>) {
        let Some((seq, text)) = refusal else {
            return;
        };
        if self
            .mine
            .refusal
            .as_ref()
            .is_some_and(|(timed, _)| *timed == seq)
        {
            return;
        }
        let hold = Duration::from_millis(toast_hold_ms(&text));
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(hold).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(controller) = &this.connectors {
                    controller.update(cx, |controller, cx| controller.drop_refusal(seq, cx));
                }
            });
        });
        self.mine.refusal = Some((seq, timer));
    }

    pub(super) fn section_gesture(&mut self, gesture: SectionGesture, cx: &mut Context<Self>) {
        self.mine.menu_open = gesture == SectionGesture::Menu(true);
        let Some(controller) = self.connectors.clone() else {
            return;
        };
        match gesture {
            SectionGesture::Menu(_) => {}
            SectionGesture::Add => self.open_server_page("new".into(), cx),
            SectionGesture::Import => {
                controller.update(cx, |controller, cx| controller.open_import(cx))
            }
            SectionGesture::Switch(key, next) => {
                controller.update(cx, |controller, cx| controller.switch_row(&key, next, cx));
            }
        }
        cx.notify();
    }
}
