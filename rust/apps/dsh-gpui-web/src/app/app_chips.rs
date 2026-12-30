//! The applications computer use may always use. While computer use is on,
//! their names are marked in the message box and in sent messages, where each
//! also shows the application's icon.

use std::sync::Arc;

use dsh_ui_prelude::app_names::{self, AppIcons, AppNames};
use gpui::{App, Global, RenderImage, SharedString};
use serde_json::{Value, json};

use super::cua_authorize::decode_icon;
use crate::transport::unary;

#[derive(Clone)]
struct Allowed {
    name: SharedString,
    /// What the Host files the icon under; without it there is none.
    path: Option<String>,
    icon: Option<Arc<RenderImage>>,
}

impl PartialEq for Allowed {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.path == other.path
            && self.icon.as_ref().map(|icon| icon.id) == other.icon.as_ref().map(|icon| icon.id)
    }
}

#[derive(Default)]
struct AppChips {
    on: bool,
    /// Supersedes reads that are still on the way.
    generation: u64,
    revision: u64,
    apps: Vec<Allowed>,
}

impl Global for AppChips {}

/// Changes whenever sent messages have to be drawn anew.
pub(super) fn revision(cx: &App) -> u64 {
    cx.try_global::<AppChips>()
        .map_or(0, |chips| chips.revision)
}

/// The icon of the application `name`, if it has one: `Some(None)` while it is
/// on the way.
pub(super) fn icon(name: &str, cx: &App) -> Option<Option<Arc<RenderImage>>> {
    cx.try_global::<AppIcons>()?.of(name)
}

/// Follow computer use being on or off.
pub(super) fn sync(on: bool, cx: &mut App) {
    let chips = cx.default_global::<AppChips>();
    chips.on = on;
    if on {
        reload(cx);
    } else {
        chips.generation += 1;
        publish(Vec::new(), cx);
    }
}

/// Read the list again, after something that can have changed it.
pub(super) fn reload(cx: &mut App) {
    if !cx.try_global::<AppChips>().is_some_and(|chips| chips.on) {
        return;
    }
    let chips = cx.default_global::<AppChips>();
    chips.generation += 1;
    let generation = chips.generation;
    cx.spawn(
        async move |cx| match unary::<Value>("cuaAccess/applications", json!({})).await {
            Ok(value) => {
                let _ = cx.update(|cx| receive(generation, &value, cx));
            }
            Err(error) => log::warn!("always-allowed applications: {error}"),
        },
    )
    .detach();
}

fn current(generation: u64, cx: &App) -> bool {
    cx.try_global::<AppChips>()
        .is_some_and(|chips| chips.generation == generation)
}

/// Take the answer of `cuaAccess/applications` and fetch the icons it lacks.
fn receive(generation: u64, value: &Value, cx: &mut App) {
    if !current(generation, cx) {
        return;
    }
    let Some(allowed) = value["allowedApps"].as_array() else {
        return;
    };
    let known = cx
        .try_global::<AppChips>()
        .map(|chips| chips.apps.clone())
        .unwrap_or_default();
    let apps: Vec<Allowed> = allowed
        .iter()
        .filter_map(|app| {
            let path = app["executablePath"].as_str().map(str::to_owned);
            let icon = known
                .iter()
                .find(|known| known.path == path)
                .and_then(|known| known.icon.clone());
            Some(Allowed {
                name: app["name"].as_str()?.trim().to_owned().into(),
                path,
                icon,
            })
        })
        .collect();
    let lacking = apps
        .iter()
        .any(|app| app.path.is_some() && app.icon.is_none());
    publish(apps, cx);
    if !lacking {
        return;
    }
    let renderer = cx.svg_renderer();
    cx.spawn(async move |cx| {
        let icons = match unary::<Value>("cuaAccess/applicationIcons", json!({})).await {
            Ok(icons) => icons,
            Err(error) => return log::warn!("application icons: {error}"),
        };
        let decoding = cx.update(|cx| {
            cx.background_executor().spawn(async move {
                let Value::Object(icons) = icons else {
                    return Vec::new();
                };
                icons
                    .into_iter()
                    .filter_map(|(path, url)| {
                        let url = url.as_str().filter(|url| url.len() <= 65_536)?;
                        Some((path, decode_icon(url)?.to_image_data(renderer.clone()).ok()?))
                    })
                    .collect::<Vec<_>>()
            })
        });
        let Ok(decoding) = decoding else { return };
        let decoded = decoding.await;
        let _ = cx.update(|cx| {
            if !current(generation, cx) {
                return;
            }
            let mut apps = cx.default_global::<AppChips>().apps.clone();
            for app in apps.iter_mut() {
                if let Some((_, icon)) = decoded
                    .iter()
                    .find(|(path, _)| Some(path) == app.path.as_ref())
                {
                    app.icon = Some(icon.clone());
                }
            }
            publish(apps, cx);
        });
    })
    .detach();
}

/// Show `apps` in the windows, if they differ from what is shown.
fn publish(apps: Vec<Allowed>, cx: &mut App) {
    let chips = cx.default_global::<AppChips>();
    if chips.apps == apps {
        return;
    }
    let renamed = !chips
        .apps
        .iter()
        .map(|app| &app.name)
        .eq(apps.iter().map(|app| &app.name));
    chips.apps = apps;
    chips.revision += 1;
    // The message box reads its whole text again when the names are replaced.
    if renamed {
        let names = app_names::sorted(chips.apps.iter().map(|app| app.name.clone()));
        cx.set_global(AppNames(names));
    }
    let with_path = cx
        .default_global::<AppChips>()
        .apps
        .iter()
        .filter(|app| app.path.is_some());
    let icons = with_path
        .map(|app| (app.name.clone(), app.icon.clone()))
        .collect();
    cx.set_global(AppIcons(icons));
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn the_list_is_marked_while_computer_use_is_on_and_follows_changes(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(|cx| {
            cx.default_global::<AppChips>().on = true;
            let listed = json!({"allowedApps": [
                {"id": "a", "name": "Chrome"},
                {"id": "b", "name": "Google Chrome", "executablePath": "/fixture/Chrome.app"},
            ]});
            // Without a path for either, no icon is asked for.
            let plain = json!({"allowedApps": [{"id": "a", "name": "Chrome"}]});
            receive(0, &plain, cx);
            assert!(icon("Chrome", cx).is_none());
            let before = revision(cx);
            receive(7, &json!({"allowedApps": []}), cx);
            assert_eq!(revision(cx), before, "a late answer changes nothing");
            let names = |cx: &App| -> Vec<String> {
                cx.try_global::<AppNames>().map_or_else(Vec::new, |names| {
                    names.0.iter().map(ToString::to_string).collect()
                })
            };
            assert_eq!(names(cx), ["Chrome"]);
            let apps = listed["allowedApps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|app| Allowed {
                    name: app["name"].as_str().unwrap().to_owned().into(),
                    path: app["executablePath"].as_str().map(str::to_owned),
                    icon: None,
                });
            publish(apps.collect(), cx);
            assert_eq!(names(cx), ["Google Chrome", "Chrome"]);
            assert!(
                icon("google chrome", cx).is_some_and(|icon| icon.is_none()),
                "room before the icon is there"
            );
            let before = revision(cx);
            sync(false, cx);
            assert!(names(cx).is_empty());
            assert!(revision(cx) > before);
        });
    }
}
