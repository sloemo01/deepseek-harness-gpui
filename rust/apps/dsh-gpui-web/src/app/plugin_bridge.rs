//! Third-party plugin surfaces hosted by the platform layer.

use gpui::Styled as _;

pub(crate) use crate::platform::plugin_bridge::{
    booting, catalog, catalog_of, composer_style, content_settled, conversation_activity, ensure_mounted, full_client_active, has_place, has_section_icon, has_slot, section_open, section_picture, section_order, sync_fullscreen, intern, measure,
    observe_first_frame, Failure, Notice, OpenChat, PLUGIN_CHOICES, answers_approvals, choices_with, corner, plugin_choices_changed, plugin_page, enter_full_client, focus_full_client, full_client_stuck, leave_keyboard, set_in_use, take_notice,
    take_open_chat, warn_about_files, warned_about_files, use_native_interface, use_original_interface, visit_native_interface, original_waits, return_to_original,
    guest_pages, hide_guest_pages, look_again, overlay, pending, plugins_changed, probe_after_input, sections, set_drawer, set_modal, set_session, Drawer, shared_overlay, surface,
    surface_with_callbacks, surfaces_report, sweep, unhosted_report, viewport,
    code_block, code_block_heights, reply_code_blocks, takes_code_blocks,
    ToolCallRow, may_draw_tool, may_draw_tool_calls, on_open_file, on_open_plugins, on_open_settings, on_sidebar_call, on_add_workspace, workspace_added, set_side_panel, takes_tool_call, tool_call, tool_calls,
};
#[cfg(test)]
pub(crate) use crate::platform::plugin_bridge::{drawer_for_test, list_for_test};

/// What of the Plugins page a plugin's page half opens.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "view", content = "id", rename_all = "camelCase")]
pub(crate) enum PluginsTarget {
    List,
    Bundle(String),
    /// A page of the app's own there, by its id.
    Item(String),
}

/// Opens the Plugins page for a plugin.
pub(crate) type PluginsOpener = std::rc::Rc<dyn Fn(PluginsTarget, &mut gpui::App)>;

/// Opens the Settings dialog on the page of this id for a plugin.
pub(crate) type SettingsOpener = std::rc::Rc<dyn Fn(String, &mut gpui::App)>;

/// What a plugin asks of the right sidebar through `ctx.sidebarRight`, and of
/// the rest of the window through `ctx.layout`. A tab's `id` is one that
/// [`set_side_panel`] gave the page.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum SidebarCall {
    Open {
        kind: String,
        provider_id: Option<String>,
        #[serde(default)]
        options: serde_json::Value,
    },
    OpenResource {
        address: String,
        kind: String,
        provider_id: Option<String>,
        #[serde(default)]
        options: serde_json::Value,
    },
    Close { id: String },
    Focus {
        id: String,
        /// Opens the sidebar as well.
        #[serde(default)]
        reveal: bool,
    },
    Expand { expanded: bool },
    /// Through `ctx.layout`: a page of the main column, or the chat.
    Page { id: Option<String> },
    /// Through `ctx.layout`: the left sidebar.
    ToggleSidebar,
    /// Through `ctx.uiWorkspace`: a chat, or the New Session page.
    Chat(ChatCall),
    /// Not a request: how the page's tab types are called.
    Types(SidebarTabTypes),
}

/// A chat a plugin opens. Without an `id`, a new one.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub(crate) struct ChatCall {
    pub id: Option<String>,
    /// Where the chat is found, if it is a subagent's.
    pub address: Option<ChatAddress>,
    pub draft: Option<ChatDraft>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatAddress {
    pub parent_session_id: String,
    pub child_session_id: String,
    pub mode: String,
}

/// The text a chat starts with.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(crate) struct ChatDraft {
    pub prompt: Option<String>,
    /// What becomes of a message already begun there.
    pub existing: ExistingDraft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ExistingDraft {
    Replace,
    Append,
    Keep,
}

/// The names of the page's tab types, and their Start page cards in order.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub(crate) struct SidebarTabTypes {
    /// By the type's id, which is the key of its `sidebar.right.pane.tab` entry.
    pub titles: std::collections::HashMap<String, String>,
    pub cards: Vec<SidebarCard>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(crate) struct SidebarCard {
    /// The id of the type the card opens.
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
}

/// Carries out a plugin's call on the right sidebar.
pub(crate) type SidebarCaller = std::rc::Rc<dyn Fn(SidebarCall, &mut gpui::App)>;

/// The plugins' entries of a place the page draws by itself
/// (`plugin_tool_views.js`): the surface's name says which place and with what
/// owner props. Its own content is the page's `stand_in` for that slot, laid out
/// alike and empty: only a slot that takes a list can be asked for no entry.
fn place_surface(slot: &str, owner: &serde_json::Value, stand_in: &str) -> (String, impl gpui::IntoElement + use<>) {
    let id = if owner.is_null() { format!("place:{slot}") } else { format!("place:{slot}?{owner}") };
    let content = serde_json::json!({ "kind": "slot", "slot": stand_in, "only": "gpui.nothing" }).to_string();
    (id.clone(), surface(id, content))
}

/// A row of small controls plugins add, `height` tall and as wide as they are,
/// for a row with `gap` between its children. While `shown` is false the
/// entries keep their state out of sight.
pub(crate) fn row_place(slot: &str, owner: &serde_json::Value, height: f32, gap: f32, shown: bool) -> Option<gpui::AnyElement> {
    use gpui::{IntoElement as _, ParentElement as _, px};
    if !has_place(slot) {
        return None;
    }
    let (id, surface) = place_surface(slot, owner, "conversation.session.header.utilities");
    let width = measure(&id).map_or(0.0, |(width, _)| width);
    let seat = gpui::div().h_full().w(px(width.max(1.0))).child(surface);
    let seat = if width < 1.0 { gpui::div().ml(px(-gap - 1.0)).child(seat) } else { gpui::div().child(seat) };
    let seat = seat.flex_none().h(px(height));
    // A clipped-away surface is transparent and takes no clicks.
    Some(if shown { seat } else { seat.overflow_hidden().max_h(px(0.0)) }.into_any_element())
}

/// The width of a `row_place` without owner props, once it is drawn.
pub(crate) fn row_place_width(slot: &str) -> f32 {
    measure(&format!("place:{slot}")).map_or(0.0, |(width, _)| width)
}

/// The last picture of the icon `id`: `panel:` with a page's id for the left
/// sidebar, `card:` with a tab type's for the right sidebar's Start page.
pub(crate) fn picture(id: &str) -> Option<gpui::AnyElement> {
    use gpui::{IntoElement as _, px};
    let picture = section_picture(id, false)?;
    Some(gpui::img(picture.image).flex_none().w(px(picture.width)).h(px(picture.height)).into_any_element())
}

/// The icon a plugin gives its settings page `id` (`has_section_icon`), with
/// `stand_in` in its place until it is drawn. While a plugin's settings page is
/// open the page draws only that one, and a picture of the icon stands here.
pub(crate) fn section_icon(id: &str, size: f32, active: bool, stand_in: gpui::AnyElement) -> gpui::AnyElement {
    use gpui::{IntoElement as _, ParentElement as _, px};
    const SLOT: &str = "settings.section.icon";
    let owner = |active: bool| serde_json::json!({ "only": id, "size": size, "active": active });
    // A stand-in without height: it may come before the icon in the surface.
    let (place, surface) = place_surface(SLOT, &owner(active), "plugins.detail.section");
    let drawn = |place: &str| measure(place).is_some_and(|(width, height)| width >= 1.0 && height >= 1.0);
    // Between the two states neither may be drawn; the stand-in would flash.
    let shown = !section_open() && (drawn(&place) || drawn(&format!("place:{SLOT}?{}", owner(!active))));
    let stand_in = match section_picture(id, active) {
        Some(picture) => gpui::div()
            .size_full()
            .flex()
            .items_center()
            .child(gpui::img(picture.image).flex_none().w(px(picture.width)).h(px(picture.height)))
            .into_any_element(),
        None => stand_in,
    };
    gpui::div()
        .flex_none()
        .relative()
        .size(px(size))
        .children((!shown).then_some(stand_in))
        .child(gpui::div().absolute().inset_0().child(surface))
        .into_any_element()
}

/// Rows plugins add to a column, as tall as they are.
pub(crate) fn column_place(slot: &str) -> Option<gpui::AnyElement> {
    use gpui::{IntoElement as _, ParentElement as _, px};
    if !has_place(slot) {
        return None;
    }
    let (id, surface) = place_surface(slot, &serde_json::Value::Null, "plugins.detail.section");
    let height = measure(&id).map_or(48.0, |(_, height)| height.max(1.0));
    Some(gpui::div().flex_none().w_full().h(px(height)).child(surface).into_any_element())
}

/// Composer text layout a composer seat plugin's stylesheet computes on the
/// runtime's stand-ins for the original composer anchors.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ComposerStyle {
    /// Computed `--dsh-composer-text-max-height` of the seat, as CSS text.
    pub(crate) text_max_height: String,
    /// `min-height` of the text scrollport in CSS pixels.
    pub(crate) scroll_min_height: f32,
    /// `min-height` of the editable host in CSS pixels.
    pub(crate) input_min_height: f32,
}

/// The original seat's `--dsh-composer-text-max-height`.
const COMPOSER_TEXT_MAX_HEIGHT: &str = "336px";

impl ComposerStyle {
    /// The `composer` field of a runtime measure reply.
    pub(crate) fn from_json(value: &serde_json::Value) -> Option<Self> {
        let value = value.get("composer")?;
        let number = |name: &str| value.get(name).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32;
        Some(Self {
            text_max_height: value.get("textMaxHeight")?.as_str()?.to_owned(),
            scroll_min_height: number("scrollMinHeight"),
            input_min_height: number("inputMinHeight"),
        })
    }

    /// Whether a plugin changed the original layout.
    pub(crate) fn restyled(&self) -> bool {
        self.text_max_height != COMPOSER_TEXT_MAX_HEIGHT || self.scroll_min_height > 0.0 || self.input_min_height > 0.0
    }

    /// Text scrollport cap in pixels against a viewport `viewport_height` tall,
    /// for the `px` and `vh` lengths a seat variable holds.
    pub(crate) fn text_max_height(&self, viewport_height: f32) -> Option<f32> {
        let text = self.text_max_height.trim();
        if let Some(value) = text.strip_suffix("px") {
            value.trim().parse().ok()
        } else if let Some(value) = text.strip_suffix("vh") {
            value.trim().parse::<f32>().ok().map(|value| value * viewport_height / 100.0)
        } else {
            None
        }
    }
}

/// The composer layout the first restyling surface of `ids` reports.
pub(crate) fn composer_restyle(ids: &[&str]) -> Option<ComposerStyle> {
    ids.iter().filter_map(|id| composer_style(id)).find(ComposerStyle::restyled)
}

/// Handles one owner callback a plugin entry called: its issued name and JSON arguments.
pub(crate) type CallbackHandler = std::rc::Rc<dyn Fn(&str, &[serde_json::Value], &mut gpui::App)>;

/// Callback names the `{ "$callback": name }` markers of surface content `content` issue.
pub(crate) fn issued_callbacks(content: &str) -> Vec<String> {
    fn walk(value: &serde_json::Value, names: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                if map.len() == 1
                    && let Some(serde_json::Value::String(name)) = map.get("$callback")
                {
                    names.push(name.clone());
                    return;
                }
                map.values().for_each(|item| walk(item, names));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, names)),
            _ => {}
        }
    }
    let mut names = Vec::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(content) {
        walk(&value, &mut names);
    }
    names
}

/// One plugin-registered settings section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PluginSection {
    pub id: String,
    pub label: String,
}

/// One third-party registration of a slot GPUI hosts.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SlotEntry {
    pub slot: String,
    pub key: Option<String>,
    pub id: Option<String>,
    pub label: Option<String>,
    /// Its place among the entries of the slot, the lowest first.
    pub order: f64,
}

#[cfg(test)]
mod composer_style_tests {
    use super::ComposerStyle;

    #[test]
    fn reads_the_measure_reply_and_resolves_viewport_lengths() {
        let reply = serde_json::json!({
            "width": 80, "height": 24, "rects": [],
            "composer": { "textMaxHeight": "70vh", "scrollMinHeight": 300, "inputMinHeight": 260 },
        });
        let style = ComposerStyle::from_json(&reply).expect("composer field");
        assert!(style.restyled());
        assert_eq!(style.text_max_height(1000.0), Some(700.0));
        assert_eq!(style.scroll_min_height, 300.0);
        assert_eq!(style.input_min_height, 260.0);
    }

    #[test]
    fn the_original_layout_is_not_a_restyle() {
        let reply = serde_json::json!({ "composer": { "textMaxHeight": "336px", "scrollMinHeight": 0, "inputMinHeight": 0 } });
        let style = ComposerStyle::from_json(&reply).expect("composer field");
        assert!(!style.restyled());
        assert_eq!(style.text_max_height(1000.0), Some(336.0));
        assert_eq!(ComposerStyle::from_json(&serde_json::json!({ "width": 1 })), None);
    }
}
