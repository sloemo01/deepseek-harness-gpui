//! The applications computer use worked in for the open chat: a section of the
//! Session panel (rc.4 `computer-use-apps`, `app-activity.ts`,
//! `session-apps-resource.ts` and `app-icon-resource.ts`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use dsh_client_ui_session_panel::units::u126b::activities::{
    ActivityItem, ActivityStatus, ActivityTime, activity_row_time, group_activity_items,
};
use dsh_client_ui_session_panel::units::u126b::{
    PanelDetailsStatus, PanelDetailsStatusState, panel_details,
};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::Locale;
use dsh_ui_prelude::hint::hover_card;
use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::metrics::radius;
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Image, SharedString, Task, Window, div, img, px};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use super::cua_authorize::{decode_icon, locales};
use super::header_menus::HeaderMenu;
use super::live_mark::live_mark;
use crate::transport::{Mux, unary};

/// The longest icon the Host sends, as a data URL.
const ICON_BYTES: usize = 65_536;
/// How often an open panel writes the times anew.
pub(super) const CLOCK: Duration = Duration::from_secs(60);

pub(super) struct ComputerApps {
    session: String,
    apps: Vec<UsedApp>,
    /// By application. `None` until the Host answered. One that failed is not
    /// here, so that the next list asks for it again.
    icons: HashMap<String, Option<Arc<Image>>>,
    _follow: Option<Mux>,
    /// Runs while an application shows a time.
    clock: Option<Task<()>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct UsedApp {
    app_id: String,
    app_name: String,
    last_used_at: i64,
    status: Status,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Status {
    /// The agent works in it now, or did a moment ago.
    Running,
    /// The agent may still work in it.
    Done,
    /// Its access ended.
    Inactive,
}

impl Status {
    fn activity(self) -> ActivityStatus {
        match self {
            Self::Running => ActivityStatus::Running,
            Self::Done => ActivityStatus::Done,
            Self::Inactive => ActivityStatus::Inactive,
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Running => locales::keys::APPS_ACTIVE,
            Self::Done => locales::keys::APPS_IDLE,
            Self::Inactive => locales::keys::APPS_FINISHED,
        }
    }
}

impl UsedApp {
    fn item(&self, locale: Locale) -> ActivityItem {
        ActivityItem {
            id: self.app_id.clone(),
            status: self.status.activity(),
            text: self.app_name.trim().to_owned(),
            time: Some(match self.status {
                Status::Done => ActivityTime::At(self.last_used_at),
                status => ActivityTime::Label(locales::get(locale, status.text()).to_owned()),
            }),
            weight: None,
            action: None,
            stoppable: false,
        }
    }
}

impl ComputerApps {
    fn new(session: String) -> Self {
        Self {
            session,
            apps: Vec::new(),
            icons: HashMap::new(),
            _follow: None,
            clock: None,
        }
    }

    fn shows_a_time(&self) -> bool {
        self.apps.iter().any(|app| app.status == Status::Done)
    }
}

/// The name of the section and of its part of the Session island.
pub(super) fn title(cx: &App) -> SharedString {
    locales::get(cx.global::<Catalog>().locale(), locales::keys::COMPUTER_USE).into()
}

impl Hero {
    /// Follow the applications of the open chat while computer use is on.
    pub(super) fn sync_computer_apps(&mut self, window: &Window, cx: &mut Context<Self>) {
        let on = super::computer_use::platform(cx).is_some();
        let Some(session) = self.turn.session.clone().filter(|_| on) else {
            self.computer_apps = None;
            return;
        };
        if self
            .computer_apps
            .as_ref()
            .is_some_and(|apps| apps.session == session)
        {
            return;
        }
        let mut apps = ComputerApps::new(session.clone());
        let owner = cx.weak_entity();
        let target = window.to_async(cx);
        let follow = Mux::open(
            &[(
                "cuaAccess/sessionApps",
                json!({ "sessionId": session.clone() }),
            )],
            move |_, value| {
                let _ = target.clone().update(|_, cx| {
                    let _ = owner.update(cx, |hero, cx| {
                        hero.receive_computer_apps(&session, value, cx)
                    });
                });
            },
            |error| log::warn!("computer use applications: {error}"),
        );
        match follow {
            Ok(follow) => apps._follow = Some(follow),
            Err(error) => log::warn!("computer use applications: {error}"),
        }
        self.computer_apps = Some(apps);
    }

    /// The whole list of `session`, as the Host has it now.
    pub(super) fn receive_computer_apps(
        &mut self,
        session: &str,
        value: Value,
        cx: &mut Context<Self>,
    ) {
        let list: Vec<UsedApp> = match serde_json::from_value(value) {
            Ok(list) => list,
            Err(error) => return log::warn!("computer use applications: {error}"),
        };
        let Some(known) = self
            .computer_apps
            .as_mut()
            .filter(|apps| apps.session == session)
        else {
            return;
        };
        if known.apps == list {
            return;
        }
        let new: Vec<String> = list
            .iter()
            .filter(|app| !known.icons.contains_key(&app.app_id))
            .map(|app| app.app_id.clone())
            .collect();
        known.icons.extend(new.iter().map(|id| (id.clone(), None)));
        known.apps = list;
        self.follow_app_times(cx);
        // An application worked in may have just been allowed for good.
        super::app_chips::reload(cx);
        cx.notify();
        for id in new {
            let session = session.to_owned();
            cx.spawn(async move |hero, cx| {
                let args = json!({ "sessionId": session, "id": id });
                let answer = unary::<Value>("cuaAccess/sessionAppIcon", args).await;
                let _ = hero.update(cx, |hero, cx| match answer {
                    Ok(Value::String(url)) => hero.receive_app_icon(&session, &id, &url, cx),
                    Ok(_) => {}
                    Err(error) => {
                        log::warn!("computer use icon: {error}");
                        hero.forget_app_icon(&session, &id);
                    }
                });
            })
            .detach();
        }
    }

    fn forget_app_icon(&mut self, session: &str, id: &str) {
        let known = self.computer_apps.as_mut();
        if let Some(known) = known.filter(|apps| apps.session == session) {
            known.icons.remove(id);
        }
    }

    /// Write "1m ago" anew once a minute while the panel shows one.
    fn follow_app_times(&mut self, cx: &mut Context<Self>) {
        let Some(known) = self.computer_apps.as_mut() else {
            return;
        };
        if !known.shows_a_time() {
            known.clock = None;
        } else if known.clock.is_none() {
            known.clock = Some(cx.spawn(async move |hero, cx| {
                loop {
                    cx.background_executor().timer(CLOCK).await;
                    let open = |hero: &mut Self, cx: &mut Context<Self>| {
                        // Beside the chat in a wide window, over it in others.
                        if hero.session_panel_pinned || hero.header_menu == Some(HeaderMenu::Panel)
                        {
                            cx.notify();
                        }
                    };
                    if hero.update(cx, open).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    fn receive_app_icon(&mut self, session: &str, id: &str, url: &str, cx: &mut Context<Self>) {
        let Some(known) = self
            .computer_apps
            .as_mut()
            .filter(|apps| apps.session == session)
        else {
            return;
        };
        let image = Some(url)
            .filter(|url| url.len() <= ICON_BYTES)
            .and_then(decode_icon);
        if let (Some(image), Some(icon)) = (image, known.icons.get_mut(id)) {
            *icon = Some(image);
            cx.notify();
        }
    }

    /// The applications the open chat works in now.
    pub(super) fn active_computer_apps(&self) -> usize {
        let session = self.turn.session.as_ref();
        let apps = self
            .computer_apps
            .as_ref()
            .filter(|apps| Some(&apps.session) == session);
        apps.map_or(0, |apps| {
            apps.apps
                .iter()
                .filter(|app| app.status == Status::Running)
                .count()
        })
    }

    /// The rows of the section, or `None` before the first application.
    pub(super) fn computer_apps_section(&self, cx: &App) -> Option<AnyElement> {
        let session = self.turn.session.as_ref();
        let known = self
            .computer_apps
            .as_ref()
            .filter(|apps| Some(&apps.session) == session)?;
        if known.apps.is_empty() {
            return None;
        }
        let locale = cx.global::<Catalog>().locale();
        // The one used last first, among the active ones and among the others.
        let mut apps: Vec<&UsedApp> = known.apps.iter().collect();
        apps.sort_by_key(|app| std::cmp::Reverse(app.last_used_at));
        let items: Vec<ActivityItem> = apps.into_iter().map(|app| app.item(locale)).collect();
        let (active, settled) = group_activity_items(&items);
        let now = crate::platform::date_now() as i64;
        let rows = active.into_iter().chain(settled).map(|item| {
            let image = known.icons.get(&item.id).cloned().flatten();
            row(item, image, locale, now, cx)
        });
        Some(div().flex().flex_col().children(rows).into_any_element())
    }
}

fn row(
    item: &ActivityItem,
    image: Option<Arc<Image>>,
    locale: Locale,
    now: i64,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let status = match item.status {
        ActivityStatus::Running => Status::Running,
        ActivityStatus::Done => Status::Done,
        _ => Status::Inactive,
    };
    let time = activity_row_time(locale.code(), item, now, now).unwrap_or_default();
    let mut state = locales::get(locale, status.text()).to_owned();
    if time != state {
        state = format!("{state} · {time}");
    }
    let name = item.text.clone();
    let id = format!("computer-app-{}", item.id);
    let selector = id.clone();
    div()
        .debug_selector(move || selector)
        .relative()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(28.0))
        .px(px(6.0))
        .py(px(4.0))
        .rounded(px(radius::SM))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .child(match image {
                    Some(image) => img(image)
                        .size(px(16.0))
                        .rounded(px(radius::XS))
                        .into_any_element(),
                    None => live_mark(&id, "cursor-outline", status == Status::Running, 16.0, p.alias_label_secondary.into())
                        .into_any_element(),
                }),
        )
        .child(div().flex_1().min_w_0().truncate().child(name.clone()))
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(12.0))
                .text_color(p.alias_label_tertiary)
                .child(time),
        )
        .child(hover_card(format!("{id}-card"), move |cx| {
            panel_details(
                "computer-app-dot",
                Some(name.clone()),
                Vec::new(),
                Some(PanelDetailsStatus {
                    state: match status {
                        Status::Running => PanelDetailsStatusState::Ongoing,
                        Status::Done => PanelDetailsStatusState::Done,
                        Status::Inactive => PanelDetailsStatusState::Idle,
                    },
                    label: state.clone(),
                }),
                Vec::new(),
                cx,
            )
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, at: i64, status: Status) -> UsedApp {
        UsedApp {
            app_id: id.into(),
            app_name: name.into(),
            last_used_at: at,
            status,
        }
    }

    #[test]
    fn a_row_says_what_the_application_does_in_every_language() {
        let now = 1_000_000_000;
        let five_minutes_ago = now - 5 * 60_000;
        for locale in Locale::ALL {
            let said = |status| {
                let item = app("com.example.one", " One ", five_minutes_ago, status).item(locale);
                assert_eq!(item.text, "One");
                activity_row_time(locale.code(), &item, now, now).expect("a state or a time")
            };
            let all = [
                said(Status::Running),
                said(Status::Done),
                said(Status::Inactive),
            ];
            assert!(all[1].contains('5'), "{locale:?} {all:?}");
            assert!(
                all.iter()
                    .all(|text| !text.is_empty() && !text.contains("apps.")),
                "{locale:?} {all:?}"
            );
            assert!(
                all[0] != all[1] && all[1] != all[2] && all[0] != all[2],
                "{locale:?} {all:?}"
            );
        }
        let item = app("a", "One", five_minutes_ago, Status::Running).item(Locale::En);
        assert_eq!(
            activity_row_time("en", &item, now, now).as_deref(),
            Some("Active")
        );
        let item = app("a", "One", five_minutes_ago, Status::Inactive).item(Locale::En);
        assert_eq!(
            activity_row_time("en", &item, now, now).as_deref(),
            Some("Finished")
        );
    }

    #[gpui::test]
    fn an_icon_that_failed_is_asked_for_again(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        hero.update(cx, |hero, _| {
            let mut apps = ComputerApps::new("chat".into());
            apps.icons.insert("one".into(), None);
            hero.computer_apps = Some(apps);
            hero.forget_app_icon("other", "one");
            assert_eq!(hero.computer_apps.as_ref().unwrap().icons.len(), 1);
            hero.forget_app_icon("chat", "one");
            assert!(hero.computer_apps.as_ref().unwrap().icons.is_empty());
        });
    }
}
