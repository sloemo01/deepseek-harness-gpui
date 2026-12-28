//! The widths the person gave the two sidebars, kept across restarts under the
//! original's key and in its form.

use dsh_client_ui_core::layout::shell::{RIGHTBAR_MIN, SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN};
use serde_json::{Value, json};

const KEY: &str = "dsh.layout.widths";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Widths {
    pub sidebar: f32,
    /// `None` until the person drags the right sidebar's edge.
    pub right: Option<f32>,
}

impl Widths {
    /// `restoreWidths`: a missing or invalid width keeps its default. The
    /// original saves 0 for a closed sidebar.
    fn read(saved: &str) -> Self {
        let saved: Value = serde_json::from_str(saved).unwrap_or_default();
        let width = |name: &str| saved[name].as_f64().map(|width| width.round() as f32);
        Self {
            sidebar: width("sidebar")
                .filter(|width| *width > 0.0)
                .map_or(SIDEBAR_DEFAULT, |width| width.clamp(SIDEBAR_MIN, SIDEBAR_MAX)),
            right: width("rightbar").map(|width| width.max(RIGHTBAR_MIN)),
        }
    }

    pub(super) fn saved() -> Self {
        let saved = crate::platform::local_storage().and_then(|storage| storage.get_item(KEY).ok().flatten());
        Self::read(saved.as_deref().unwrap_or_default())
    }

    fn written(self) -> String {
        json!({ "sidebar": self.sidebar.round(), "rightbar": self.right.map(f32::round) }).to_string()
    }

    pub(super) fn save(self) {
        let saved = crate::platform::local_storage().map(|storage| storage.set_item(KEY, &self.written()));
        if let Some(Err(error)) = saved {
            log::warn!("the sidebars' widths were not saved: {error:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_come_back_within_their_limits() {
        let read = |saved: &str| {
            let widths = Widths::read(saved);
            (widths.sidebar, widths.right)
        };
        assert_eq!(read(""), (SIDEBAR_DEFAULT, None));
        assert_eq!(read("[1]"), (SIDEBAR_DEFAULT, None));
        assert_eq!(read(r#"{"sidebar":0,"rightbar":null}"#), (SIDEBAR_DEFAULT, None));
        assert_eq!(read(r#"{"sidebar":333.4,"rightbar":720}"#), (333.0, Some(720.0)));
        assert_eq!(read(r#"{"sidebar":9000,"rightbar":10}"#), (SIDEBAR_MAX, Some(RIGHTBAR_MIN)));
        let widths = Widths { sidebar: 301.0, right: Some(555.0) };
        assert_eq!(Widths::read(&widths.written()), widths);
    }
}
