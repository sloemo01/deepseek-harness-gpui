use std::{collections::BTreeMap, sync::Arc};

use dsh_ui_prelude::{Theme, theme::TOKEN_NAMES};
use gpui::{AnyElement, App, Global, Image, ImageFormat, IntoElement, ObjectFit, Rgba, prelude::*};
use serde::Deserialize;

#[derive(Default)]
pub(super) struct PluginTheme {
    colors: BTreeMap<String, Rgba>,
    wallpaper: Option<String>,
    image: Option<Arc<Image>>,
}

impl Global for PluginTheme {}

#[derive(Deserialize)]
struct Snapshot {
    colors: BTreeMap<String, String>,
    wallpaper: Option<String>,
}

pub(super) fn expression() -> String {
    let names: Vec<_> = TOKEN_NAMES.iter().flat_map(|name| {
        [format!("--{name}"), name.replacen("dsw-", "--dsh-", 1)]
    }).collect();
    format!("{}({})", include_str!("plugin_theme.js"), serde_json::json!(names))
}

fn color(value: &str) -> Option<Rgba> {
    let (function, args) = value.strip_suffix(')')?.split_once('(')?;
    let mut args = args.split(',').map(|component| component.trim().parse::<f32>().ok());
    let r = args.next()?? / 255.0;
    let g = args.next()?? / 255.0;
    let b = args.next()?? / 255.0;
    let a = match function {
        "rgb" => 1.0,
        "rgba" => args.next()??,
        _ => return None,
    };
    (args.next().is_none() && [r, g, b, a].iter().all(|value| (0.0..=1.0).contains(value)))
        .then_some(Rgba { r, g, b, a })
}

fn resolved_colors(colors: BTreeMap<String, String>) -> BTreeMap<String, Rgba> {
    TOKEN_NAMES.iter().filter_map(|name| {
        let canonical = format!("--{name}");
        let legacy = name.replacen("dsw-", "--dsh-", 1);
        let value = colors.get(&canonical).and_then(|value| color(value))
            .or_else(|| colors.get(&legacy).and_then(|value| color(value)))?;
        Some(((*name).to_owned(), value))
    }).collect()
}

fn wallpaper_path(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("//") && !path.contains('\\')
}

fn repaint(cx: &mut App) {
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| window.refresh());
    }
}

pub(super) fn apply(cx: &mut App, reply: &str) {
    let Ok(snapshot) = serde_json::from_str::<Snapshot>(reply) else { return };
    let colors = resolved_colors(snapshot.colors);
    let wallpaper = snapshot.wallpaper.filter(|path| wallpaper_path(path));
    if cx.try_global::<PluginTheme>().is_some_and(|old| old.colors == colors && old.wallpaper == wallpaper)
        || (cx.try_global::<PluginTheme>().is_none() && colors.is_empty() && wallpaper.is_none())
    {
        return;
    }
    let previous = cx.try_global::<PluginTheme>();
    let wallpaper_changed = previous.and_then(|old| old.wallpaper.as_ref()) != wallpaper.as_ref();
    let image = previous.filter(|_| !wallpaper_changed).and_then(|old| old.image.clone());
    cx.update_global::<Theme, _>(|theme, _| theme.set_token_overrides(colors.clone()));
    cx.set_global(PluginTheme { colors, wallpaper: wallpaper.clone(), image });
    repaint(cx);
    if let Some(path) = wallpaper.filter(|_| wallpaper_changed) {
        cx.spawn(async move |cx| {
            let Ok((200, mime, bytes)) = crate::transport::http_bytes("GET", &path, 8 * 1024 * 1024).await
                else { return };
            let Some(format @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Webp)) =
                ImageFormat::from_mime_type(mime.split(';').next().unwrap_or_default())
                else { return };
            let image = Arc::new(Image::from_bytes(format, bytes));
            let _ = cx.update(|cx| {
                if cx.global::<PluginTheme>().wallpaper.as_ref() == Some(&path) {
                    cx.update_global::<PluginTheme, _>(|theme, _| theme.image = Some(image));
                    repaint(cx);
                }
            });
        }).detach();
    }
}

pub(crate) fn wallpaper(cx: &App) -> Option<AnyElement> {
    let image = cx.try_global::<PluginTheme>()?.image.clone()?;
    Some(gpui::img(image).absolute().inset_0().size_full().object_fit(ObjectFit::Cover).into_any_element())
}

/// Whether an enabled plugin colors the window or gives it a wallpaper.
pub(super) fn themed(cx: &App) -> bool {
    cx.try_global::<PluginTheme>().is_some_and(|theme| !theme.colors.is_empty() || theme.wallpaper.is_some())
}

pub(crate) fn has_wallpaper(cx: &App) -> bool {
    cx.try_global::<PluginTheme>().is_some_and(|theme| theme.image.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::{Appearance, Platform, ThemePreference};

    #[test]
    fn projects_supported_colors_and_restores_native_defaults() {
        let colors = resolved_colors(BTreeMap::from([
            ("--dsh-alias-bg-base".into(), "rgb(0, 0, 0)".into()),
            ("--dsw-alias-bg-base".into(), "rgba(255, 0, 0, 0.5)".into()),
            ("--dsh-alias-label-primary".into(), "rgb(255, 255, 255)".into()),
            ("--dsw-unknown".into(), "rgb(0, 0, 0)".into()),
        ]));
        assert_eq!(colors.len(), 2);
        let mut theme = Theme::new(ThemePreference::System, Appearance::Light, Platform::MacOs);
        theme.set_token_overrides(colors);
        assert_eq!(theme.palette.alias_bg_base, Rgba { r: 1.0, g: 0.0, b: 0.0, a: 0.5 });
        assert_eq!(theme.palette.alias_label_primary, gpui::rgb(0xffffff));
        theme.set_token_overrides(BTreeMap::new());
        assert_eq!(theme.palette, Theme::palette_for(Appearance::Light, Platform::MacOs));
    }

    #[test]
    fn wallpaper_uses_only_relative_host_paths() {
        assert!(wallpaper_path("/holo-theme/assets/wheat.png?v=1"));
        assert!(!wallpaper_path("//example.com/wheat.png"));
        assert!(!wallpaper_path("https://example.com/wheat.png"));
        assert!(!wallpaper_path("/\\example.com/wheat.png"));
    }
}
