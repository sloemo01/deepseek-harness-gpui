//! Parts of the forge bundle that are switched off one by one.
//!
//! The bundle can be on while the profile disables rows of it. Code review and
//! the Session panel then have nothing to read, so they name those parts and
//! offer to turn them on.

use dsh_client_ui_plugin_manager::units::u153b::{
    protocol::{Application, LocalizedText},
    wire,
};
use dsh_ui_prelude::{
    Locale,
    gpui::{Context, SharedString, Window},
};
use serde_json::{Value, json};

use super::{Hero, forge_panel};
use crate::transport;

/// Rows without which no change request can be read.
const NEEDED: [&str; 3] = ["forge", "forge-session", "forge-panel"];

const REMEMBERED: &str = "dsh.forge-bundle.enabled";

/// Whether the bundle was on when the Host last answered.
pub(super) fn remembered() -> bool {
    crate::platform::local_storage()
        .and_then(|storage| storage.get_item(REMEMBERED).ok().flatten())
        .is_some_and(|value| value == "1")
}

fn remember(enabled: bool) {
    if let Some(storage) = crate::platform::local_storage() {
        let _ = storage.set_item(REMEMBERED, if enabled { "1" } else { "0" });
    }
}

/// One part that is switched off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Part {
    entry: String,
    needed: bool,
    pub(super) name: String,
}

/// Whether the bundle is on, with the parts that keep it from working. The
/// list is empty when change requests can be read.
pub(super) fn read(
    bundles: Value,
    plugins: Option<Value>,
    locale: Locale,
) -> Option<(bool, Vec<Part>)> {
    let bundle = wire::bundles(bundles)
        .ok()?
        .into_iter()
        .find(|bundle| bundle.name == forge_panel::BUNDLE);
    let Some(bundle) = bundle.filter(|bundle| bundle.enabled) else {
        return Some((false, Vec::new()));
    };
    let plugins = plugins
        .and_then(|value| wire::plugins(value).ok())
        .unwrap_or_default();
    let mut blocked = false;
    let mut off = Vec::new();
    for row in bundle.rows {
        let Some(entry) = row.entry_id else { continue };
        if plugins
            .iter()
            .any(|plugin| plugin.entry_id == entry && !plugin.enabled)
        {
            let needed = NEEDED.contains(&row.row_id.as_str());
            blocked |= needed;
            let title = row
                .meta
                .and_then(|meta| meta.title)
                .map(|title| match title {
                    LocalizedText::Literal(text) => text,
                    LocalizedText::Translations {
                        english,
                        mut values,
                    } => values.remove(locale.code()).unwrap_or(english),
                });
            off.push(Part {
                entry: entry.0,
                needed,
                name: title.unwrap_or(row.row_id),
            });
        }
    }
    if !blocked {
        off.clear();
    }
    Some((true, off))
}

pub(super) struct Copy {
    pub(super) title: &'static str,
    pub(super) detail: &'static str,
    pub(super) turn_on: &'static str,
    pub(super) settings: &'static str,
    failed: &'static str,
}

pub(super) fn copy(locale: Locale) -> Copy {
    let (title, detail, turn_on, settings, failed) = match locale.code() {
        "zh" => (
            "变更请求已关闭",
            "以下部分已关闭：",
            "开启",
            "插件设置",
            "无法开启变更请求",
        ),
        "ja" => (
            "変更リクエストはオフです",
            "オフになっている機能：",
            "オンにする",
            "プラグイン設定",
            "変更リクエストをオンにできませんでした",
        ),
        "es" => (
            "Las solicitudes de cambio están desactivadas",
            "Partes desactivadas:",
            "Activar",
            "Ajustes del plugin",
            "No se pudieron activar las solicitudes de cambio",
        ),
        "fr" => (
            "Les demandes de changement sont désactivées",
            "Éléments désactivés :",
            "Activer",
            "Réglages du plugin",
            "Impossible d’activer les demandes de changement",
        ),
        "de" => (
            "Änderungsanfragen sind ausgeschaltet",
            "Ausgeschaltete Teile:",
            "Einschalten",
            "Plugin-Einstellungen",
            "Änderungsanfragen konnten nicht eingeschaltet werden",
        ),
        "ru" => (
            "Запросы на изменение выключены",
            "Выключенные части:",
            "Включить",
            "Настройки плагина",
            "Не удалось включить запросы на изменение",
        ),
        "pt" => (
            "As solicitações de mudança estão desativadas",
            "Partes desativadas:",
            "Ativar",
            "Configurações do plugin",
            "Não foi possível ativar as solicitações de mudança",
        ),
        _ => (
            "Change requests are turned off",
            "These parts are off:",
            "Turn on",
            "Plugin settings",
            "Could not turn on change requests",
        ),
    };
    Copy {
        title,
        detail,
        turn_on,
        settings,
        failed,
    }
}

/// The parts in one line, as `detail` introduces them.
pub(super) fn names(parts: &[Part], locale: Locale) -> SharedString {
    let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
    let (gap, join) = if matches!(locale.code(), "zh" | "ja") {
        ("", "、")
    } else {
        (" ", ", ")
    };
    format!("{}{gap}{}", copy(locale).detail, names.join(join)).into()
}

impl Hero {
    /// Whether Code review has a place in the sidebar.
    pub(super) fn review_row(&self) -> bool {
        self.forge_enabled.unwrap_or(self.forge_remembered)
    }

    /// Take the Host's answer. One that failed leaves what is known.
    pub(super) fn forge_listed(
        &mut self,
        listed: Option<(bool, Vec<Part>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let first = !std::mem::replace(&mut self.forge_answered, true);
        let Some((enabled, off)) = listed else {
            // The page tries the lists itself and can offer Retry.
            if first {
                self.publish_forge_parts(cx);
            }
            return;
        };
        remember(enabled);
        self.forge_remembered = enabled;
        if !enabled {
            self.close_forge_tabs(window, cx);
        }
        if self.forge_enabled == Some(enabled) && self.forge_off == off {
            return;
        }
        self.forge_enabled = Some(enabled);
        self.forge_off = off;
        self.review_offered(window, cx);
        self.publish_forge_parts(cx);
        if self.forge_off.is_empty()
            && let Some(panel) = &self.session_forge
        {
            panel.update(cx, |panel, cx| panel.reconnect(cx));
        }
    }

    /// Turn on every part that is off, in the bundle's own order.
    pub(super) fn turn_on_forge_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.forge_turning_on, true) {
            return;
        }
        self.publish_forge_parts(cx);
        // The lists show as soon as their own parts run.
        let mut parts = self.forge_off.clone();
        parts.sort_by_key(|part| !part.needed);
        cx.spawn_in(window, async move |this, cx| {
            let mut failure = None;
            for part in parts {
                let args = json!({ "id": part.entry, "enabled": true });
                let answer =
                    transport::unary::<Value>("pluginManager/setPluginEnabled", args).await;
                let applied =
                    answer.and_then(|value| wire::change(value).map_err(|error| error.message));
                match applied {
                    Ok(change) if change.application != Application::Failed => {}
                    Ok(change) => {
                        let reason = change.error.and_then(|error| error.diagnostic);
                        failure = Some(reason.unwrap_or_default());
                    }
                    Err(message) => failure = Some(message),
                }
                if failure.is_some() {
                    break;
                }
            }
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.forge_turning_on = false;
                if let Some(reason) = failure {
                    log::warn!("turning on a forge part failed: {reason}");
                    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
                    hero.show_warning_toast(copy(locale).failed.into(), window, cx);
                }
                hero.publish_forge_parts(cx);
                hero.load_forge_bundle(window, cx);
            });
        })
        .detach();
    }

    /// Show the forge bundle's own page, where each part has a switch.
    pub(super) fn open_forge_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_panel(super::pages::Panel::Plugins, window, cx);
        if let Some(page) = self.pages.plugins() {
            page.update(cx, |page, cx| page.show_forge_bundle(cx));
        }
    }

    pub(super) fn publish_forge_parts(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = &self.pages.review {
            let (off, busy) = (self.forge_off.clone(), self.forge_turning_on);
            let waiting = !self.forge_answered;
            page.update(cx, |page, cx| {
                page.set_parts_off(off, busy, cx);
                page.set_waiting(waiting, cx);
            });
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundles(enabled: bool) -> Value {
        let row = |id: &str, title: &str| {
            json!({ "rowId": id, "moduleName": id, "entryId": format!("include:{id}"),
                "meta": { "title": { "en": title, "zh": format!("{title}-zh") } } })
        };
        json!([{ "name": forge_panel::BUNDLE, "official": true, "availability": "installation",
            "installed": false, "optional": true, "removable": false, "enabled": enabled,
            "rows": [row("worktree", "Worktrees"), row("forge", "Code hosts"), row("forge-panel", "Panel")] }])
    }

    fn plugins(off: &[&str]) -> Option<Value> {
        let entry = |id: &str| json!({ "entryId": format!("include:{id}"), "moduleName": id, "enabled": !off.contains(&id) });
        Some(json!([
            entry("worktree"),
            entry("forge"),
            entry("forge-panel")
        ]))
    }

    #[test]
    fn only_a_needed_part_that_is_off_blocks_change_requests() {
        let read = |enabled, off: &[&str], locale| {
            let (enabled, parts) = read(bundles(enabled), plugins(off), locale).unwrap();
            (
                enabled,
                parts.into_iter().map(|part| part.name).collect::<Vec<_>>(),
            )
        };
        assert_eq!(read(false, &["forge"], Locale::En), (false, vec![]));
        assert_eq!(read(true, &[], Locale::En), (true, vec![]));
        assert_eq!(read(true, &["worktree"], Locale::En), (true, vec![]));
        assert_eq!(
            read(true, &["worktree", "forge"], Locale::En),
            (true, vec!["Worktrees".into(), "Code hosts".into()])
        );
        assert_eq!(read(true, &["forge"], Locale::Zh).1, ["Code hosts-zh"]);
    }

    #[test]
    fn an_unreadable_listing_says_nothing() {
        assert!(super::read(json!("offline"), None, Locale::En).is_none());
    }
}
