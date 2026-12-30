//! The picture in the head of an official plugin's page: `docs/preview.svg` of
//! its package, in Chinese `docs/preview.zh.svg`.

use std::{collections::HashMap, sync::Arc};

use dsh_client_ui_plugin_manager::units::{
    u151a::SlotContent,
    u153a::detail::DetailController,
    u153b::{navigation::View, protocol::Availability},
};
use dsh_ui_prelude::{Locale, metrics::radius};
use gpui::{AnyElement, Context, Image, ImageFormat, IntoElement as _, ParentElement as _, Styled as _, img};

use super::PluginManagerSurface;
use crate::transport;

/// The previews lie beside this name, whether or not the package has the file.
const DOCUMENT: &str = "docs/DETAIL.md";
const MAX_BYTES: u32 = 5 * 1024 * 1024;
/// The longest side the renderer accepts for one image.
const MAX_SIDE: f32 = 1024.0;

/// One picture, cut into its two halves so that each stays sharp.
#[derive(Clone)]
pub(super) struct Picture {
    halves: [Arc<Image>; 2],
    /// Width over height.
    ratio: f32,
}

type Key = (String, Option<String>, bool);

#[derive(Default)]
pub(super) struct Previews {
    read: HashMap<Key, Option<Picture>>,
    loading: Option<(Key, gpui::Task<()>)>,
}

impl Previews {
    pub(super) fn clear(&mut self) {
        self.read.clear();
        self.loading = None;
    }
}

impl PluginManagerSurface {
    /// Put the open package's picture into the page's head, reading it first.
    pub(super) fn package_preview(&mut self, slots: &mut SlotContent, cx: &mut Context<Self>) {
        let View::Package { name, .. } = &self.navigation.view else {
            return;
        };
        let chinese = matches!(self.locale, Locale::Zh);
        let Some(key) = self
            .manager
            .snapshot()
            .packages
            .iter()
            .find(|pkg| {
                pkg.name == *name
                    && pkg.availability != Availability::Missing
                    && (pkg.official || super::super::connectors::page_of(&pkg.name).is_some())
            })
            .map(|pkg| (pkg.name.clone(), pkg.version.clone(), chinese))
        else {
            return;
        };
        if let Some(read) = self.previews.read.get(&key) {
            slots.preview = read.as_ref().map(|picture| (element(&picture.halves), picture.ratio));
        } else if self
            .previews
            .loading
            .as_ref()
            .is_none_or(|(loading, _)| *loading != key)
        {
            let wanted = key.clone();
            let task = cx.spawn(async move |this, cx| {
                let picture = load(&wanted.0, wanted.2).await;
                let _ = this.update(cx, |surface, cx| {
                    surface.previews.read.insert(wanted, picture);
                    surface.previews.loading = None;
                    cx.notify();
                });
            });
            self.previews.loading = Some((key, task));
        }
    }
}

/// A picture in two halves, filling the box it is given.
pub(super) fn element(halves: &[Arc<Image>; 2]) -> AnyElement {
    gpui::div()
        .flex()
        .size_full()
        .children(halves.iter().enumerate().map(|(ix, half)| {
            // The frame clips to a rectangle, so each half rounds its own outer corners.
            let half = img(half.clone()).w_1_2().h_full();
            if ix == 0 {
                half.rounded_l(gpui::px(radius::XL))
            } else {
                half.rounded_r(gpui::px(radius::XL))
            }
        }))
        .into_any_element()
}

fn picture(svg: &str) -> Option<Picture> {
    let (halves, ratio) = halves(&super::super::connectors::sixteen_by_nine(svg))?;
    Some(Picture {
        halves: halves.map(|svg| Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))),
        ratio,
    })
}

async fn load(name: &str, chinese: bool) -> Option<Picture> {
    if name == super::super::connectors::BUNDLE {
        // The picture in the package shows a tab that the page no longer has.
        return picture(if chinese {
            include_str!("../../../assets/connectors/previews/connectors.zh.svg")
        } else {
            include_str!("../../../assets/connectors/previews/connectors.svg")
        });
    }
    let base = crate::platform::page_base_url()?;
    let files: &[&str] = if chinese {
        &["preview.zh.svg", "preview.svg"]
    } else {
        &["preview.svg"]
    };
    for file in files {
        let url = DetailController::default().image(&base, name, DOCUMENT, file, false)?;
        let read = transport::http_bytes("GET", url.as_str(), MAX_BYTES)
            .await
            .inspect_err(|error| log::warn!("{error}"));
        if let Ok((200, _, bytes)) = read
            && let Some(picture) = std::str::from_utf8(&bytes).ok().and_then(picture)
        {
            return Some(picture);
        }
    }
    None
}

/// Where the value of the root tag's attribute `name` begins and ends.
fn attribute(tag: &str, name: &str) -> Option<(usize, usize)> {
    let needle = format!("{name}=\"");
    let (start, _) = tag
        .match_indices(&needle)
        .find(|(at, _)| tag[..*at].ends_with(|c: char| c.is_ascii_whitespace()))?;
    let value = start + needle.len();
    Some((start, value + tag[value..].find('"')?))
}

/// The left and the right half of an SVG at twice its size, and its proportions.
pub(super) fn halves(svg: &str) -> Option<([String; 2], f32)> {
    let start = svg.find("<svg")?;
    let end = start + svg[start..].find('>')?;
    let tag = &svg[start..end];
    let value = |name: &str| {
        let (at, close) = attribute(tag, name)?;
        Some(&tag[at + name.len() + 2..close])
    };
    let number = |text: &str| text.trim_end_matches("px").parse::<f32>().ok();
    let view = value("viewBox").and_then(|view| {
        let parts: Vec<f32> = view
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|part| !part.is_empty())
            .filter_map(number)
            .collect();
        <[f32; 4]>::try_from(parts).ok()
    });
    let [x, y, width, height] = match view {
        Some(view) => view,
        None => [
            0.0,
            0.0,
            value("width").and_then(number)?,
            value("height").and_then(number)?,
        ],
    };
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let half = width / 2.0;
    let scale = 2.0f32.min(MAX_SIDE / half).min(MAX_SIDE / height);
    let mut rest = tag.to_owned();
    for name in ["width", "height", "viewBox"] {
        if let Some((at, close)) = attribute(&rest, name) {
            rest.replace_range(at..=close, "");
        }
    }
    let halves = [x, x + half].map(|left| {
        format!(
            r#"{}<svg width="{}" height="{}" viewBox="{left} {y} {half} {height}"{}{}"#,
            &svg[..start],
            half * scale,
            height * scale,
            &rest["<svg".len()..],
            &svg[end..],
        )
    });
    Some((halves, width / height))
}

#[cfg(test)]
mod tests {
    use super::halves;

    #[test]
    fn a_preview_is_cut_into_two_sharp_halves() {
        let svg = r#"<svg xmlns="x" width="640" height="360" viewBox="0 0 640 360"><svg width="640"/></svg>"#;
        let ([left, right], ratio) = halves(svg).unwrap();
        assert!((ratio - 16.0 / 9.0).abs() < 0.001);
        assert!(
            left.starts_with(r#"<svg width="640" height="720" viewBox="0 0 320 360" xmlns="x""#),
            "{left}"
        );
        assert!(right.contains(r#"viewBox="320 0 320 360""#), "{right}");
        assert!(
            right.ends_with(r#"><svg width="640"/></svg>"#),
            "the inside stays: {right}"
        );
        assert!(halves("<svg/>").is_none());
    }
}
