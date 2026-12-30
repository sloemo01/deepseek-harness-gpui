//! Native GPUI render adapter for `PluginManagerPage`.
//!
//! The adapter is deliberately data-in/gesture-out: stores, Host calls, slot
//! rendering, focus retention, and scroll measurement remain owned by the
//! composition layer while this file reproduces the source page's render tree,
//! hit behavior, copy resolution, and geometry.

use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    sync::{Arc, OnceLock},
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use dsh_client_ui_primitives::units::{
    u131a::render::{ModalProps, UiAction, modal},
    u131b::artwork::{PluginArtworkKind, plugin_artwork_image},
};
use dsh_ui_prelude::{
    ActiveTheme, FocusRing, Locale,
    components::truncated,
    composer::ComposerInput,
    div,
    gpui::{
        self, Animation, AnimationExt, AnyElement, App, Div, ElementId, Entity, FontWeight, Hsla,
        MouseButton, SharedString, Window, anchored, canvas, deferred, point, prelude::*, rgba,
    },
    hint::{Side, hint},
    icon,
    metrics::{motion, radius},
    px,
};
use web_time::Instant;

use crate::units::{
    u153a::config_ledger::{ConfigLedger, OfficialItem, row_config_key},
    u153b::{
        effects::Action as ManagerAction,
        navigation::{Navigation, Origin, View},
        presentation::management_text,
        protocol::{Availability, EntryId, FiberPhase, LocalizedText, UpdateKind},
        state::{PackageRow, PackageView, Snapshot, Status, row_key},
    },
    u153c::slots::Tab,
    u159a::{NoCommon, PluginManagerCopy},
};

use super::{
    page_model::{
        self, CARD_ARTWORK_SIZE, INSTALLED_TAB, PackageStatus, ROW_ARTWORK_SIZE, derive_lists,
        derive_page, display_package, display_row, filter_rows, package_status, parts_summary,
        row_dot_state, row_state_key, rows_visibility, update_available, updates_note,
        version_update,
    },
    style,
};

/// Gesture emitted by the page. `Manager` payloads are exactly the reducer's actions;
/// navigation and activation are registration-owned local state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageGesture {
    Manager(ManagerAction),
    Navigate(View),
    Tab(String),
    Activate(Option<String>),
    /// Toggle a Versions section disclosure; `prereleases` selects which disclosure control.
    VersionDisclosure {
        package: String,
        prereleases: bool,
    },
    /// Toggle local visibility of the install guide.
    InstallGuideToggle,
}

pub type Dispatch = Rc<dyn Fn(PageGesture, &mut Window, &mut App)>;

/// Opt-in counts for native Installed list fixtures. A paint visit is entry to
/// the card's paint, whether or not its bounds intersect the GPUI content mask.
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub struct InstalledCardProbe {
    pub page_built: fn(),
    pub card_built: fn(name: &str),
    pub card_painted: fn(name: &str, in_clip: bool),
}

#[cfg(feature = "test-support")]
impl gpui::Global for InstalledCardProbe {}

#[cfg(feature = "test-support")]
struct ProbedCard {
    card: AnyElement,
    name: String,
    painted: fn(&str, bool),
}

#[cfg(feature = "test-support")]
impl IntoElement for ProbedCard {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

#[cfg(feature = "test-support")]
impl gpui::Element for ProbedCard {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        (self.card.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.card.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        (self.painted)(&self.name, bounds.intersects(&window.content_mask().bounds));
        self.card.paint(window, cx);
    }
}

fn emit(dispatch: &Dispatch, gesture: PageGesture, window: &mut Window, cx: &mut App) {
    dispatch(gesture, window, cx)
}

/// Contribution content already rendered by the slot host. Keeping these as elements
/// preserves the feature-plugin isolation rule: this page never reaches into another plugin.
#[derive(Default)]
pub struct SlotContent {
    pub add_actions: Vec<AnyElement>,
    pub tabs: HashMap<String, Vec<AnyElement>>,
    pub item_summaries: HashMap<String, Vec<AnyElement>>,
    pub item_pages: HashMap<String, Vec<AnyElement>>,
    /// `plugins.item.control`: an official item's switch, at its card's end and
    /// among its page's actions.
    pub item_controls: HashMap<String, Vec<AnyElement>>,
    pub bundle_configs: HashMap<String, Vec<AnyElement>>,
    pub row_summaries: HashMap<String, Vec<AnyElement>>,
    pub row_pages: HashMap<String, Vec<AnyElement>>,
    pub detail_actions: HashMap<String, Vec<AnyElement>>,
    pub detail_badges: HashMap<String, Vec<AnyElement>>,
    pub detail_sections: HashMap<String, Vec<AnyElement>>,
    pub bundle_activations: HashMap<String, Vec<AnyElement>>,
    pub settings_sections: HashMap<String, Vec<AnyElement>>,
    pub bundle_documents: HashMap<String, Vec<AnyElement>>,
    pub package_switch_overlays: HashMap<String, AnyElement>,
}

/// Inputs normally assembled from the framework seats.
pub struct PageInput<'a> {
    pub snapshot: &'a Snapshot,
    pub navigation: &'a Navigation,
    pub ledger: &'a ConfigLedger,
    pub tabs: &'a [Tab],
    pub locale: Locale,
    pub animate_loading: bool,
    /// Layout viewport width used by the stylesheet's clamp/media decisions.
    pub viewport_width: f32,
    /// Window height, which dialog masks cover.
    pub viewport_height: f32,
    /// The install dialog's package field has focus.
    pub install_spec_focused: bool,
    /// Scroll position of the page body; the list header shrinks with it.
    pub scroll: gpui::ScrollHandle,
    /// Optional scrollbar rendered outside the scroll clip.
    pub body_scrollbar: Option<AnyElement>,
    pub slots: SlotContent,
    /// Row filter text keyed as `package#row`; ownership stays in the adapter/controller.
    pub row_filters: &'a HashMap<String, String>,
    /// Per-package Versions disclosure state owned by the adapter/controller.
    pub version_disclosures: &'a HashMap<String, crate::units::u153c::versions::Disclosure>,
    /// Local guide disclosure in the install dialog.
    pub install_guide_open: bool,
    /// Controlled native spec editor; its draft is synchronized to `snapshot.install.spec`.
    pub install_spec_editor: Option<Entity<ComposerInput>>,
    /// Controlled custom-registry editor while the registry panel is open.
    pub install_registry_editor: Option<Entity<ComposerInput>>,
    /// Controlled native row filter editors keyed as `package#row`.
    pub row_filter_editors: &'a HashMap<String, Entity<ComposerInput>>,
    pub activated: Option<&'a str>,
}

pub(crate) fn tr(locale: Locale, key: &str, params: &[(&str, &str)]) -> String {
    PluginManagerCopy::new(locale).t_key(key, Some(params), &NoCommon)
}

pub(crate) fn tr0(locale: Locale, key: &str) -> String {
    tr(locale, key, &[])
}

fn resolve_text(text: &LocalizedText, locale: Locale) -> String {
    match text {
        LocalizedText::Literal(value) => value.clone(),
        LocalizedText::Translations { english, values } => {
            crate::units::u159a::fallback_chain(locale)
                .iter()
                .find_map(|locale| values.get(locale.code()))
                .cloned()
                .unwrap_or_else(|| english.clone())
        }
    }
}

fn color_for_dot(state: page_model::DotState, p: dsh_ui_prelude::Palette) -> Hsla {
    match state {
        page_model::DotState::Idle => p.alias_state_idle_primary.into(),
        page_model::DotState::Ongoing => p.alias_label_tertiary.into(),
        page_model::DotState::Done => p.alias_state_success_primary.into(),
        page_model::DotState::Error => p.alias_state_error_primary.into(),
    }
}

fn spinner_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn circle_point(
    bounds: gpui::Bounds<gpui::Pixels>,
    radius: f32,
    degrees: f32,
) -> gpui::Point<gpui::Pixels> {
    let radians = degrees.to_radians();
    point(
        bounds.origin.x + bounds.size.width / 2.0 + px(radius * radians.cos()),
        bounds.origin.y + bounds.size.height / 2.0 + px(radius * radians.sin()),
    )
}

fn paint_state_spinner(
    bounds: gpui::Bounds<gpui::Pixels>,
    progress: f32,
    color: Hsla,
    window: &mut Window,
) {
    let width: f32 = bounds.size.width.into();
    let scale = width / 24.0;
    let radius = 9.5 * scale;
    let stroke = 2.0 * scale;
    let point_at = |degrees| circle_point(bounds, radius, degrees);
    let track_color = Hsla {
        a: color.a * 0.25,
        ..color
    };
    let mut track = gpui::PathBuilder::stroke(px(stroke));
    track.move_to(point_at(0.0));
    track.arc_to(
        point(px(radius), px(radius)),
        px(0.0),
        true,
        true,
        point_at(180.0),
    );
    track.arc_to(
        point(px(radius), px(radius)),
        px(0.0),
        true,
        true,
        point_at(360.0),
    );
    if let Ok(path) = track.build() {
        window.paint_path(path, track_color);
    }

    let circumference = 2.0 * std::f32::consts::PI * 9.5;
    let eased = if progress < 0.5 {
        motion::cubic_bezier((0.42, 0.0, 0.58, 1.0), progress * 2.0)
    } else {
        1.0 - motion::cubic_bezier((0.42, 0.0, 0.58, 1.0), (progress - 0.5) * 2.0)
    };
    let dash_units = 12.0 + 12.0 * eased;
    let arc_degrees = dash_units / circumference * 360.0;
    let center_degrees = progress * 360.0 + 6.0 / circumference * 360.0;
    let start = center_degrees - arc_degrees / 2.0;
    let end = start + arc_degrees.min(359.999);
    let mut arc = gpui::PathBuilder::stroke(px(stroke));
    arc.move_to(point_at(start));
    arc.arc_to(
        point(px(radius), px(radius)),
        px(0.0),
        arc_degrees > 180.0,
        true,
        point_at(end),
    );
    if let Ok(path) = arc.build() {
        window.paint_path(path, color);
    }
    // Round line caps; GPUI's stroke builder does not expose cap style.
    for degrees in [start, end] {
        let center = point_at(degrees);
        let cap_radius = stroke / 2.0;
        let mut cap = gpui::PathBuilder::fill();
        cap.move_to(point(center.x + px(cap_radius), center.y));
        cap.arc_to(
            point(px(cap_radius), px(cap_radius)),
            px(0.0),
            true,
            true,
            point(center.x - px(cap_radius), center.y),
        );
        cap.arc_to(
            point(px(cap_radius), px(cap_radius)),
            px(0.0),
            true,
            true,
            point(center.x + px(cap_radius), center.y),
        );
        if let Ok(path) = cap.build() {
            window.paint_path(path, color);
        }
    }
}

pub(crate) fn state_dot_sized(
    state: page_model::DotState,
    size: Option<f32>,
    id: impl Into<ElementId>,
    cx: &App,
) -> AnyElement {
    let edge = size.unwrap_or(if state == page_model::DotState::Ongoing {
        14.0
    } else {
        10.0
    });
    let color = color_for_dot(state, cx.theme().palette);
    if state == page_model::DotState::Ongoing {
        let progress = Rc::new(Cell::new(0.0_f32));
        let paint_progress = progress.clone();
        return canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                paint_state_spinner(bounds, paint_progress.get(), color, window);
            },
        )
        .size(px(edge))
        .flex_none()
        .with_animation(
            id.into(),
            Animation::new(Duration::from_millis(1500)).repeat(),
            move |element, _delta| {
                progress.set(gpui::cycle_at(spinner_epoch(), Duration::from_millis(1500)));
                element
            },
        )
        .into_any_element();
    }
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(edge))
        .child(div().size(px(edge * 0.6)).rounded_full().bg(color))
        .into_any_element()
}

fn state_dot(state: page_model::DotState, id: impl Into<ElementId>, cx: &App) -> AnyElement {
    state_dot_sized(state, None, id, cx)
}

pub(crate) fn text(
    text: impl Into<SharedString>,
    size: f32,
    line: f32,
    color: impl Into<Hsla>,
) -> Div {
    div()
        .text_size(px(size))
        .line_height(px(line))
        .text_color(color)
        .child(text.into())
}

fn tag(text: String, tone: Option<dsh_ui_prelude::gpui::Rgba>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let color: Hsla = tone.unwrap_or(p.alias_label_secondary).into();
    let fill = tone.map_or(p.alias_bg_module_platform.into(), |tone| {
        Hsla::from(tone).opacity(0.1)
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(style::cards::STATUS_TAG_HEIGHT))
        .px(px(style::cards::STATUS_TAG_PAD_X))
        .rounded_full()
        .bg(fill)
        .text_size(px(style::cards::STATUS_TAG_FONT))
        .line_height(px(style::cards::STATUS_TAG_FONT))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(text)
        .into_any_element()
}

fn color_mix_in_srgb(first: gpui::Rgba, first_amount: f32, second: gpui::Rgba) -> gpui::Rgba {
    let second_amount = 1.0 - first_amount;
    gpui::Rgba {
        r: first.r * first_amount + second.r * second_amount,
        g: first.g * first_amount + second.g * second_amount,
        b: first.b * first_amount + second.b * second_amount,
        a: first.a * first_amount + second.a * second_amount,
    }
}

fn clickable(
    element: Div,
    id: ElementId,
    enabled: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let click = dispatch.clone();
    let key = dispatch;
    let click_gesture = gesture.clone();
    element
        .id(id)
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .when(enabled, |el| {
            el.cursor_pointer()
                .on_click(move |_, window, cx| emit(&click, click_gesture.clone(), window, cx))
                .on_key_down(move |event, window, cx| {
                    if enabled
                        && !event.is_held
                        && matches!(event.keystroke.key.as_str(), "enter" | "space")
                    {
                        cx.stop_propagation();
                        emit(&key, gesture.clone(), window, cx);
                    }
                })
        })
        .when(!enabled, |el| el.opacity(0.45).cursor_default())
}

/// Primitive `Button` sizes used by this page. `Add` is the toolbar's local
/// 32px variant (`.addButton`); `Small` is the primitive's 28px `sm` size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonSize {
    Small,
    Medium,
    Add,
    /// Oracle `.wide`: a 40px action across its column.
    Wide,
}

/// Destructive buttons keep the primitive shape but rebind ink/outline/fill
/// exactly as `.danger` and `.dangerButton` do in the oracle sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonTone {
    Normal,
    Danger,
}

pub(crate) fn button_element(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    primary: bool,
    size: ButtonSize,
    tone: ButtonTone,
    enabled: bool,
    square_right: bool,
    square_left: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let (height, pad_x, font, line, corner) = match size {
        ButtonSize::Small => (28.0, 10.0, 12.0, 18.0, radius::SM),
        ButtonSize::Medium => (36.0, 14.0, 14.0, 22.0, radius::MD),
        ButtonSize::Wide => (40.0, 14.0, 14.0, 22.0, radius::MD),
        ButtonSize::Add => (
            style::add_menu::BUTTON_HEIGHT,
            style::add_menu::BUTTON_PAD_X,
            style::add_menu::BUTTON_FONT,
            style::add_menu::BUTTON_LINE,
            radius::MD,
        ),
    };
    let error: Hsla = p.alias_state_error_primary.into();
    let (fill, foreground, outline, hover): (Option<Hsla>, Hsla, Option<Hsla>, Hsla) =
        match (primary, tone) {
            (true, ButtonTone::Normal) => (
                Some(p.alias_button_primary_fill.into()),
                p.alias_label_primary_foreground.into(),
                None,
                p.alias_button_primary_hover.into(),
            ),
            (true, ButtonTone::Danger) => (
                Some(error),
                p.alias_label_primary_foreground.into(),
                None,
                error,
            ),
            (false, ButtonTone::Normal) => (
                None,
                p.alias_label_primary.into(),
                Some(p.alias_border_l3.into()),
                p.alias_interactive_bg_hover.into(),
            ),
            (false, ButtonTone::Danger) => {
                (None, error, Some(error.opacity(0.3)), error.opacity(0.08))
            }
        };
    let mut base = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .h(px(height))
        .px(px(pad_x))
        .rounded(px(corner))
        .text_size(px(font))
        .line_height(px(line))
        .text_color(foreground)
        .whitespace_nowrap()
        .child(content);
    if size == ButtonSize::Wide {
        base = base.w_full();
    }
    if square_right {
        base = base.rounded_tr(px(0.0)).rounded_br(px(0.0));
    }
    if square_left {
        base = base.rounded_tl(px(0.0)).rounded_bl(px(0.0));
    }
    if let Some(fill) = fill {
        base = base.bg(fill);
    }
    if let Some(outline) = outline {
        base = base
            .border(dsh_ui_prelude::components::hairline())
            .border_color(outline);
    }
    if enabled {
        base = base.hover(move |style| style.bg(hover));
    }
    let control = clickable(base, id.into(), enabled, gesture, dispatch, cx);
    if enabled {
        control.into_any_element()
    } else {
        control.opacity(0.4).into_any_element()
    }
}

pub(crate) fn button_sized(
    id: impl Into<ElementId>,
    label: String,
    primary: bool,
    size: ButtonSize,
    tone: ButtonTone,
    enabled: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    button_element(
        id, label, primary, size, tone, enabled, false, false, gesture, dispatch, cx,
    )
}

fn icon_button_content(glyph: &'static str, label: String, foreground: impl Into<Hsla>) -> Div {
    let foreground = foreground.into();
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(icon(glyph).size(13.0).color(foreground))
        .child(label)
}

fn icon_text_button(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: String,
    primary: bool,
    size: ButtonSize,
    tone: ButtonTone,
    enabled: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let foreground = match (primary, tone) {
        (true, _) => p.alias_label_primary_foreground,
        (false, ButtonTone::Normal) => p.alias_label_primary,
        (false, ButtonTone::Danger) => p.alias_state_error_primary,
    };
    button_element(
        id,
        icon_button_content(glyph, label, foreground),
        primary,
        size,
        tone,
        enabled,
        false,
        false,
        gesture,
        dispatch,
        cx,
    )
}

pub(crate) fn button(
    id: impl Into<ElementId>,
    label: String,
    primary: bool,
    enabled: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    button_sized(
        id,
        label,
        primary,
        ButtonSize::Add,
        ButtonTone::Normal,
        enabled,
        gesture,
        dispatch,
        cx,
    )
}

fn icon_button(
    id: impl Into<ElementId>,
    glyph: &'static str,
    _label: String,
    enabled: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let ink = cx.theme().palette.alias_label_caption;
    let glyph = icon(glyph).size(14.0).color(ink);
    ghost_button(id, glyph, enabled, gesture, dispatch, cx)
}

/// The primitive's 28px ghost button around a glyph.
fn ghost_button(
    id: impl Into<ElementId>,
    glyph: impl IntoElement,
    enabled: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    clickable(
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded(px(radius::SM))
            .when(enabled, |el| {
                el.hover(move |style| style.bg(p.alias_interactive_bg_hover))
            })
            .child(glyph),
        id.into(),
        enabled,
        gesture,
        dispatch,
        cx,
    )
    .into_any_element()
}

fn switch(
    id: impl Into<ElementId>,
    checked: bool,
    enabled: bool,
    gesture: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let track = if checked {
        p.alias_brand_primary
    } else {
        p.alias_border_l3
    };
    let body = div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(36.0))
        .h(px(20.0))
        .px(px(2.0))
        .rounded_full()
        .bg(track)
        .when(checked, |el| el.justify_end())
        .child(div().size(px(16.0)).rounded_full().bg(if checked {
            p.alias_label_primary_foreground
        } else {
            p.alias_switch_thumb
        }));
    if enabled {
        clickable(body, id.into(), true, gesture, dispatch, cx).into_any_element()
    } else {
        body.opacity(0.5).into_any_element()
    }
}

fn item_artwork_kind(id: &str) -> PluginArtworkKind {
    match id {
        "shell" => PluginArtworkKind::Terminal,
        "agent-loop" => PluginArtworkKind::Loop,
        "subagent" => PluginArtworkKind::Subagent,
        "web-search" => PluginArtworkKind::Search,
        _ => PluginArtworkKind::Default,
    }
}

/// The picture in a data URL.
pub fn embedded_artwork(source: &str) -> Option<gpui::Image> {
    let (header, contents) = source.split_once(',')?;
    let format = match header {
        "data:image/svg+xml;base64" => gpui::ImageFormat::Svg,
        "data:image/png;base64" => gpui::ImageFormat::Png,
        "data:image/jpeg;base64" => gpui::ImageFormat::Jpeg,
        "data:image/webp;base64" => gpui::ImageFormat::Webp,
        _ => return None,
    };
    Some(gpui::Image::from_bytes(
        format,
        STANDARD.decode(contents).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        DetailSectionInputs, DetailSectionKind, detail_section_plan, embedded_artwork,
    };
    use crate::units::u153b::protocol::{Availability, UpdateKind};

    /// An installed registry bundle that shows every section.
    fn installed_registry_bundle() -> DetailSectionInputs {
        DetailSectionInputs {
            availability: Availability::Profile,
            error: false,
            row_count: 3,
            configured: true,
            settings_sections: true,
            update: Some(UpdateKind::Registry),
            source: true,
            installed: true,
            optional: false,
        }
    }

    #[test]
    fn artwork_accepts_embedded_svg_and_rejects_invalid_data() {
        assert!(embedded_artwork("data:image/svg+xml;base64,PHN2Zy8+").is_some());
        assert!(embedded_artwork("data:image/svg+xml;base64,?").is_none());
        assert!(embedded_artwork("data:text/html;base64,PHN2Zy8+").is_none());
    }

    #[test]
    fn detail_page_orders_sections_like_the_source() {
        // Oracle: PackageDetail (PluginManagerPage.tsx:843-870).
        assert_eq!(
            detail_section_plan(installed_registry_bundle()),
            vec![
                DetailSectionKind::Document,
                DetailSectionKind::BundleConfig,
                DetailSectionKind::Settings,
                DetailSectionKind::Rows,
                DetailSectionKind::Versions,
                DetailSectionKind::Source,
                DetailSectionKind::Contributed,
            ],
        );
    }

    #[test]
    fn detail_page_keeps_the_document_first_and_contributions_last() {
        let plan = detail_section_plan(DetailSectionInputs {
            availability: Availability::Installation,
            error: false,
            row_count: 0,
            configured: false,
            settings_sections: false,
            update: None,
            source: false,
            installed: false,
            optional: false,
        });
        // An offered bundle keeps its Components section: the source hides it
        // only for missing files or a Host error with no rows.
        assert_eq!(
            plan,
            vec![
                DetailSectionKind::Document,
                DetailSectionKind::Rows,
                DetailSectionKind::Contributed,
            ],
        );
    }

    #[test]
    fn detail_page_hides_components_when_the_bundle_files_are_missing() {
        let plan = detail_section_plan(DetailSectionInputs {
            availability: Availability::Missing,
            ..installed_registry_bundle()
        });
        assert!(!plan.contains(&DetailSectionKind::Rows));
    }

    #[test]
    fn detail_page_hides_components_only_for_a_host_error_with_no_rows() {
        let without_rows = detail_section_plan(DetailSectionInputs {
            error: true,
            row_count: 0,
            ..installed_registry_bundle()
        });
        assert!(!without_rows.contains(&DetailSectionKind::Rows));

        let with_rows = detail_section_plan(DetailSectionInputs {
            error: true,
            row_count: 1,
            ..installed_registry_bundle()
        });
        assert!(with_rows.contains(&DetailSectionKind::Rows));
    }

    #[test]
    fn detail_page_lists_versions_only_for_registry_bundles() {
        for update in [None, Some(UpdateKind::Git)] {
            let plan = detail_section_plan(DetailSectionInputs {
                update,
                ..installed_registry_bundle()
            });
            assert!(!plan.contains(&DetailSectionKind::Versions));
        }
        let registry = detail_section_plan(installed_registry_bundle());
        assert!(registry.contains(&DetailSectionKind::Versions));
    }

    #[test]
    fn detail_page_hides_the_source_section_for_an_offered_uninstalled_bundle() {
        let hidden = detail_section_plan(DetailSectionInputs {
            availability: Availability::Installation,
            source: false,
            installed: false,
            optional: false,
            ..installed_registry_bundle()
        });
        assert!(!hidden.contains(&DetailSectionKind::Source));

        // An optional installation bundle, a declared source, and an installed
        // package each keep the section (PluginManagerPage.tsx:374).
        for visible in [
            DetailSectionInputs {
                availability: Availability::Installation,
                source: false,
                installed: false,
                optional: true,
                ..installed_registry_bundle()
            },
            DetailSectionInputs {
                availability: Availability::Installation,
                source: true,
                installed: false,
                optional: false,
                ..installed_registry_bundle()
            },
            DetailSectionInputs {
                availability: Availability::Installation,
                source: false,
                installed: true,
                optional: false,
                ..installed_registry_bundle()
            },
        ] {
            assert!(detail_section_plan(visible).contains(&DetailSectionKind::Source));
        }
    }

    #[test]
    fn detail_page_shows_configuration_and_settings_only_when_registered() {
        let none = detail_section_plan(DetailSectionInputs {
            configured: false,
            settings_sections: false,
            ..installed_registry_bundle()
        });
        assert!(!none.contains(&DetailSectionKind::BundleConfig));
        assert!(!none.contains(&DetailSectionKind::Settings));

        let both = detail_section_plan(installed_registry_bundle());
        assert!(both.contains(&DetailSectionKind::BundleConfig));
        assert!(both.contains(&DetailSectionKind::Settings));
    }
}

fn artwork(
    source: Option<&str>,
    fallback: PluginArtworkKind,
    size: f32,
    row: bool,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    // The card frame is drawn outside its icon size.
    let edge = px(if row { 40.0 } else { style::cards::ICON })
        + dsh_ui_prelude::components::hairline() * 2.0;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(edge)
        .rounded(px(if row { radius::MD } else { radius::LG }))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .text_color(p.alias_label_secondary)
        .child(match source {
            Some(source) if source.starts_with("data:") => embedded_artwork(source)
                .map(|image| gpui::img(Arc::new(image)).size(px(size)))
                .unwrap_or_else(|| plugin_artwork_image(fallback, Some(size))),
            Some(source) => gpui::img(SharedString::from(source.to_owned())).size(px(size)),
            None => plugin_artwork_image(fallback, Some(size)),
        })
        .into_any_element()
}

fn status_tag(status: PackageStatus, locale: Locale, cx: &App) -> Option<AnyElement> {
    status.tag_key().map(|key| {
        tag(
            tr0(locale, key),
            Some(cx.theme().palette.alias_state_error_primary.into()),
            cx,
        )
    })
}

fn reason_line(text: String, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_state_error_primary)
        .whitespace_normal()
        .child(text)
        .into_any_element()
}

fn enable_switch(
    pkg: &PackageView,
    _title: &str,
    busy: bool,
    _locale: Locale,
    dispatch: Dispatch,
    cx: &App,
    overlay: Option<AnyElement>,
) -> AnyElement {
    let enabled = !(busy
        || pkg.read_only_reason.is_some()
        || (!pkg.enabled
            && pkg.error.as_ref().is_some_and(|error| {
                error.code == crate::units::u153b::protocol::ErrorCode::UnsupportedPlatform
                    || !(pkg.availability == Availability::Missing && pkg.install_target.is_some())
            })));
    let name = pkg.name.clone();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(style::cards::TOGGLE_GAP))
        // The surrounding card opens the plugin; the switch does not.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(style::cards::PROGRESS))
                .when(busy, |el| {
                    el.child(state_dot(
                        page_model::DotState::Ongoing,
                        ElementId::Name(SharedString::from(format!(
                            "package-progress-{}",
                            pkg.name
                        ))),
                        cx,
                    ))
                }),
        )
        .child(
            div()
                .relative()
                .child(switch(
                    ElementId::Name(SharedString::from(format!("enable-{}", pkg.name))),
                    pkg.enabled,
                    enabled,
                    PageGesture::Manager(ManagerAction::SetEnabled {
                        package: name,
                        enabled: !pkg.enabled,
                    }),
                    dispatch,
                    cx,
                ))
                .children(overlay),
        )
        .into_any_element()
}

/// A card whose whole surface opens its details.
fn card_link(
    id: String,
    open: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let p = cx.theme().palette;
    clickable(
        div()
            .flex()
            .flex_col()
            .flex_none()
            .min_w_0()
            .mx(px(style::cards::CARD_MARGIN_X))
            .rounded(px(radius::XL))
            .hover(move |style| style.bg(p.alias_interactive_bg_hover)),
        ElementId::Name(SharedString::from(id)),
        true,
        open,
        dispatch,
        cx,
    )
}

fn card_head(
    title: &str,
    description: Option<String>,
    description_elements: Vec<AnyElement>,
    tags: Vec<AnyElement>,
    artwork_el: AnyElement,
    end: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let title = div()
        .min_w_0()
        .max_w_full()
        .text_size(px(style::cards::TITLE_FONT))
        .line_height(px(style::cards::TITLE_LINE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.alias_label_primary)
        .whitespace_nowrap()
        .text_ellipsis()
        .overflow_hidden()
        .child(title.to_owned());
    div()
        .flex()
        .items_center()
        .gap(px(style::cards::CARD_HEAD_GAP))
        .p(px(style::cards::HEAD_INSET))
        .child(artwork_el)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(style::cards::MAIN_GAP))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(style::cards::TITLE_ROW_GAP))
                        .min_w_0()
                        .child(title)
                        .children(tags),
                )
                .children(description.map(|description| {
                    truncated(description)
                        .text_size(px(style::cards::DESCRIPTION_FONT))
                        .line_height(px(style::cards::DESCRIPTION_LINE))
                        .text_color(p.alias_label_tertiary)
                        .into_any_element()
                }))
                .children(description_elements.into_iter().map(|description| {
                    truncated(description)
                        .text_size(px(style::cards::DESCRIPTION_FONT))
                        .line_height(px(style::cards::DESCRIPTION_LINE))
                        .text_color(p.alias_label_tertiary)
                })),
        )
        .children(end)
        .into_any_element()
}

fn package_card(
    pkg: &PackageView,
    locale: Locale,
    busy: bool,
    highlighted: bool,
    newer: Option<&str>,
    in_more: bool,
    dispatch: Dispatch,
    cx: &App,
    switch_overlay: Option<AnyElement>,
) -> AnyElement {
    let p = cx.theme().palette;
    let (title, description, beta) = display_package(pkg, |text| resolve_text(text, locale));
    let status = package_status(pkg);
    let mut tags = Vec::new();
    if beta {
        tags.push(tag(
            tr0(locale, "statusBeta"),
            Some(p.alias_state_business_primary),
            cx,
        ));
    }
    tags.extend(status_tag(status, locale, cx));
    if pkg.availability == Availability::Missing {
        tags.push(tag(
            tr0(
                locale,
                if pkg.installed {
                    "statusMissingFiles"
                } else {
                    "statusNotInstalled"
                },
            ),
            None,
            cx,
        ));
    }
    if update_available(pkg) || newer.is_some() {
        tags.push(tag(
            tr0(locale, "statusUpdateAvailable"),
            Some(p.alias_state_business_primary),
            cx,
        ));
    }
    let open = PageGesture::Navigate(View::Package {
        name: pkg.name.clone(),
        origin: Origin {
            from_more: in_more,
            return_tab: None,
        },
    });
    let mut card = card_link(
        format!("package-{}-open", pkg.name),
        open,
        dispatch.clone(),
        cx,
    )
    .child(card_head(
        &title,
        description,
        Vec::new(),
        tags,
        artwork(
            pkg.meta.as_ref().and_then(|meta| meta.icon.as_deref()),
            PluginArtworkKind::Default,
            CARD_ARTWORK_SIZE,
            false,
            cx,
        ),
        Some(enable_switch(
            pkg,
            &title,
            busy,
            locale,
            dispatch,
            cx,
            switch_overlay,
        )),
        cx,
    ));
    if let Some(meta) = &pkg.meta
        && let Some(error) = &meta.error
    {
        card = card.child(reason_line(
            tr(locale, "metadataError", &[("error", error)]),
            cx,
        ));
    }
    if let Some(error) = &pkg.error
        && (status == PackageStatus::NotRunning
            || error.code == crate::units::u153b::protocol::ErrorCode::UnsupportedPlatform)
    {
        card = card.child(reason_line(
            management_text(
                error.code,
                error.diagnostic.as_deref(),
                &[],
                &error.platforms,
                false,
                &|key, params| tr(locale, key, params),
            ),
            cx,
        ));
    }
    if !highlighted {
        return card.into_any_element();
    }
    // `dsh-plugin-highlight`: a 2 px ring at 40% accent fading out over
    // 2400 ms ease-out.
    let accent = Hsla::from(p.alias_state_business_primary);
    card.with_animation(
        SharedString::from(format!("plugin-highlight-{}", pkg.name)),
        Animation::new(Duration::from_millis(2400))
            .with_easing(|t| motion::cubic_bezier((0.0, 0.0, 0.58, 1.0), t)),
        move |card, t| {
            card.shadow(vec![gpui::BoxShadow {
                color: accent.opacity(0.4 * (1.0 - t)),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(2.0 * (1.0 - t)),
            }])
        },
    )
    .into_any_element()
}

fn item_card(
    item: &OfficialItem,
    summary: Vec<AnyElement>,
    controls: Vec<AnyElement>,
    _locale: Locale,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let mut tags = Vec::new();
    let end = (!controls.is_empty()).then(|| {
        div()
            .flex()
            .flex_none()
            .items_center()
            // The surrounding card opens the item; its control does not.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(controls)
            .into_any_element()
    });
    let open = PageGesture::Navigate(View::Item {
        id: item.id.clone(),
    });
    card_link(format!("item-{}-open", item.id), open, dispatch, cx)
        .child(card_head(
            &item.label,
            None,
            summary,
            std::mem::take(&mut tags),
            artwork(
                item.icon.as_deref(),
                item_artwork_kind(&item.id),
                CARD_ARTWORK_SIZE,
                false,
                cx,
            ),
            end,
            cx,
        ))
        .into_any_element()
}

/// An official item's on/off switch for the row that registers it, laid out
/// as a bundle card's switch: a progress mark while the change runs, then the
/// switch. A row the profile does not let the page change keeps its switch
/// dimmed.
pub fn item_enable_switch(
    id: &str,
    entry: EntryId,
    checked: bool,
    busy: bool,
    writable: bool,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(style::cards::TOGGLE_GAP))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(style::cards::PROGRESS))
                .when(busy, |el| {
                    el.child(state_dot(
                        page_model::DotState::Ongoing,
                        ElementId::Name(SharedString::from(format!("item-progress-{id}"))),
                        cx,
                    ))
                }),
        )
        .child(switch(
            ElementId::Name(SharedString::from(format!("item-enable-{id}"))),
            checked,
            writable && !busy,
            PageGesture::Manager(ManagerAction::SetRowEnabled {
                entry,
                enabled: !checked,
            }),
            dispatch,
            cx,
        ))
        .into_any_element()
}

fn render_group(
    id: &'static str,
    heading: String,
    cards: Vec<AnyElement>,
    more_action: Option<(String, PageGesture, Dispatch)>,
    cx: &App,
) -> Option<AnyElement> {
    if cards.is_empty() && more_action.is_none() {
        return None;
    }
    let p = cx.theme().palette;
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(style::cards::GROUP_GAP))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(style::cards::GROUP_HEAD_GAP))
                    .child(
                        text(
                            heading,
                            style::cards::GROUP_TITLE_FONT,
                            style::cards::GROUP_TITLE_LINE,
                            p.alias_label_primary,
                        )
                        .flex_1()
                        .font_weight(FontWeight::MEDIUM),
                    )
                    .children(more_action.map(|(label, gesture, dispatch)| {
                        let ink =
                            color_mix_in_srgb(p.alias_label_secondary, 0.6, p.alias_label_tertiary);
                        clickable(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(style::cards::MORE_GAP))
                                .h(px(style::cards::MORE_HEIGHT))
                                .mr(px(-style::cards::MORE_OVERRUN))
                                .px(px(style::cards::MORE_OVERRUN))
                                .rounded(px(radius::SM))
                                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                .child(text(label, 14.0, 22.0, ink))
                                .child(
                                    icon("chevron-right-outline")
                                        .size(style::cards::MORE_ICON)
                                        .color(ink),
                                ),
                            ElementId::Name(SharedString::from(format!("{id}-more"))),
                            true,
                            gesture,
                            dispatch,
                            cx,
                        )
                        .into_any_element()
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(style::cards::LIST_GAP))
                    .children(cards),
            )
            .into_any_element(),
    )
}

fn row_view(
    pkg: &PackageView,
    row: &PackageRow,
    last: bool,
    locale: Locale,
    can_toggle: bool,
    busy: bool,
    configured: bool,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let (title, description) = display_row(row, |text| resolve_text(text, locale));
    let off = !row.enabled;
    let failed = row.phase == Some(FiberPhase::Failed);
    let entry = row.declared.entry_id.clone();
    let mut title_row: AnyElement = text(
        title.clone(),
        style::detail::ROW_ID_FONT,
        style::detail::ROW_ID_LINE,
        if off {
            p.alias_label_secondary
        } else {
            p.alias_label_primary
        },
    )
    .font_weight(FontWeight::MEDIUM)
    .into_any_element();
    if configured {
        title_row = clickable(
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(text(
                    title.clone(),
                    style::detail::ROW_ID_FONT,
                    style::detail::ROW_ID_LINE,
                    p.alias_label_primary,
                ))
                .child(
                    icon("chevron-right-outline")
                        .size(14.0)
                        .color(p.alias_label_tertiary),
                ),
            ElementId::Name(SharedString::from(format!(
                "configure-{}-{}",
                pkg.name, row.declared.row_id
            ))),
            true,
            PageGesture::Navigate(View::Row {
                name: pkg.name.clone(),
                row_id: row.declared.row_id.clone(),
                origin: Origin::default(),
            }),
            dispatch.clone(),
            cx,
        )
        .into_any_element();
    }
    let mut main = div()
        .flex()
        .flex_1()
        .min_w_0()
        .flex_col()
        .gap(px(style::detail::ROW_MAIN_GAP))
        .child(title_row);
    if let Some(description) = description {
        main = main.child(
            text(
                description,
                style::detail::ROW_MODULE_FONT,
                style::detail::ROW_MODULE_LINE,
                p.alias_label_tertiary,
            )
            .font_family(cx.theme().typography.code_family.clone()),
        );
    }
    if title != row.declared.row_id {
        main = main.child(
            text(
                row.declared.row_id.clone(),
                style::detail::ROW_MODULE_FONT,
                style::detail::ROW_MODULE_LINE,
                p.alias_label_tertiary,
            )
            .font_family(cx.theme().typography.code_family.clone()),
        );
    }
    if title != row.declared.module_name {
        main = main.child(
            text(
                row.declared.module_name.clone(),
                style::detail::ROW_MODULE_FONT,
                style::detail::ROW_MODULE_LINE,
                p.alias_label_tertiary,
            )
            .font_family(cx.theme().typography.code_family.clone()),
        );
    }
    let mut line = div()
        .flex()
        .items_center()
        .gap(px(style::detail::ROW_LINE_GAP))
        .py(px(style::detail::ROW_PAD_Y))
        .px(px(2.0))
        .child(artwork(
            row.declared
                .meta
                .as_ref()
                .and_then(|meta| meta.icon.as_deref()),
            PluginArtworkKind::Subagent,
            ROW_ARTWORK_SIZE,
            true,
            cx,
        ))
        .child(main)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .child(state_dot(
                    row_dot_state(row),
                    ElementId::Name(SharedString::from(format!(
                        "row-state-{}",
                        row.declared.row_id
                    ))),
                    cx,
                ))
                .child(text(
                    tr0(locale, row_state_key(row)),
                    style::detail::ROW_STATE_FONT,
                    style::detail::ROW_STATE_LINE,
                    if failed {
                        p.alias_state_error_primary
                    } else {
                        p.alias_label_secondary
                    },
                )),
        );
    if can_toggle && let Some(entry) = entry {
        line = line.child(switch(
            ElementId::Name(SharedString::from(format!("row-{}", entry.0))),
            row.enabled,
            !busy && !page_model::row_locked(row),
            PageGesture::Manager(ManagerAction::SetRowEnabled {
                entry,
                enabled: !row.enabled,
            }),
            dispatch,
            cx,
        ));
    }
    let mut item = div()
        .flex()
        .flex_col()
        .when(!last, |item| {
            item.border_b(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
        })
        .child(line);
    if let Some(meta) = &row.declared.meta
        && let Some(error) = &meta.error
    {
        item = item.child(reason_line(
            tr(locale, "metadataError", &[("error", error)]),
            cx,
        ));
    }
    if let Some(error) = &row.diagnostic {
        item = item.child(reason_line(
            format!("{}: {error}", tr0(locale, "reasonLabel")),
            cx,
        ));
    }
    item.into_any_element()
}

fn rows_section(
    pkg: &PackageView,
    rows: &[PackageRow],
    filter: Option<&str>,
    filter_editor: Option<Entity<ComposerInput>>,
    locale: Locale,
    can_toggle: bool,
    busy: bool,
    row_busy: impl Fn(&PackageRow) -> bool,
    configured: impl Fn(&PackageRow) -> bool,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let shown = filter.map_or_else(
        || rows.iter().collect::<Vec<_>>(),
        |query| filter_rows(rows, query),
    );
    let visibility = rows_visibility(rows.len(), shown.len());
    let t = |key: &str, params: &[(&str, &str)]| tr(locale, key, params);
    div()
        .flex()
        .flex_col()
        .gap(px(style::detail::SECTION_GAP))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(text(
                    tr0(locale, "partsLabel"),
                    style::detail::SECTION_TITLE_FONT,
                    style::detail::SECTION_TITLE_LINE,
                    p.alias_label_primary,
                ))
                .when(!rows.is_empty(), |el| {
                    el.child(text(
                        parts_summary(rows, &t),
                        style::detail::SECTION_COUNT_FONT,
                        style::detail::SECTION_COUNT_LINE,
                        p.alias_label_tertiary,
                    ))
                }),
        )
        .when(visibility.empty, |el| {
            el.child(text(
                tr0(locale, "partsEmpty"),
                13.0,
                20.0,
                p.alias_label_tertiary,
            ))
        })
        .when(visibility.show_filter, |el| {
            el.child(
                div()
                    .w(px(style::detail::FILTER_WIDTH))
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(radius::MD))
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l4)
                    .bg(p.alias_bg_layer_3)
                    .text_size(px(13.0))
                    .text_color(p.alias_label_tertiary)
                    .child(
                        filter_editor
                            .map(IntoElement::into_any_element)
                            .unwrap_or_else(|| {
                                filter.unwrap_or_default().to_owned().into_any_element()
                            }),
                    ),
            )
        })
        .when(visibility.filter_empty, |el| {
            el.child(text(
                tr0(locale, "partsFilterEmpty"),
                13.0,
                20.0,
                p.alias_label_tertiary,
            ))
        })
        .when(!shown.is_empty(), |el| {
            el.child(
            div()
                .flex()
                .flex_col()
                .children(shown.iter().enumerate().map(|(i, &row)| {
                    row_view(
                        pkg,
                        row,
                        i + 1 == shown.len(),
                        locale,
                        can_toggle,
                        busy || row_busy(row),
                        configured(row),
                        dispatch.clone(),
                        cx,
                    )
                })),
            )
        })
        .into_any_element()
}

fn source_section(pkg: &PackageView, locale: Locale, cx: &App) -> Option<AnyElement> {
    if pkg.source.is_none()
        && !pkg.installed
        && pkg.availability == Availability::Installation
        && !pkg.optional
    {
        return None;
    }
    let p = cx.theme().palette;
    let spec = pkg.source.clone().unwrap_or_else(|| {
        if pkg.availability == Availability::Missing {
            tr0(
                locale,
                if pkg.installed {
                    "statusMissingFiles"
                } else {
                    "sourceNotInstalled"
                },
            )
        } else {
            tr0(locale, "sourceBuiltIn")
        }
    });
    let mut facts = vec![(tr0(locale, "sourceSpec"), spec, pkg.source.is_some())];
    if let Some(version) = &pkg.version {
        facts.push((tr0(locale, "sourceVersion"), version.clone(), false));
    }
    if let Some(target) = &pkg.install_target {
        facts.push((tr0(locale, "sourceTargetSpec"), target.spec.clone(), true));
        facts.push((tr0(locale, "sourceTargetVersion"), target.version.clone(), false));
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(style::detail::SECTION_GAP))
            .child(text(
                tr0(locale, "sourceTitle"),
                style::detail::SECTION_TITLE_FONT,
                style::detail::SECTION_TITLE_LINE,
                p.alias_label_primary,
            ))
            .child(div().flex().flex_col().children(facts.into_iter().map(
                |(name, value, code)| {
                    // Oracle `.facts div`: label left, value right, one hairline apart.
                    let value = if code {
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(p.alias_bg_module_platform)
                            .font_family(cx.theme().typography.code_family.clone())
                            .text_size(px(12.0))
                            .child(value)
                    } else {
                        div().child(value)
                    };
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        // CSS min-height 44 is content-box: plus 8px padding twice and the 1px rule.
                        .min_h(px(61.0))
                        .py(px(8.0))
                        .px(px(2.0))
                        .border_b(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l2)
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .child(div().flex_none().text_color(p.alias_label_secondary).child(name))
                        .child(value.min_w_0().text_color(p.alias_label_primary))
                        .into_any_element()
                },
            )))
            .into_any_element(),
    )
}

/// The back link above a detail or a contributed tab's page (`DetailTop` crumb).
fn crumb(label: String, back: PageGesture, dispatch: Dispatch, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let crumb_icon = dsh_ui_prelude::gpui::svg()
        .path(dsh_ui_prelude::icons::icon_asset_path(
            "chevron-down-outline",
            dsh_ui_prelude::icons::IconWeight::Regular,
        ))
        .size(px(14.0))
        .text_color(p.alias_label_tertiary)
        .with_transformation(dsh_ui_prelude::gpui::Transformation::rotate(
            dsh_ui_prelude::gpui::radians(std::f32::consts::FRAC_PI_2),
        ));
    let crumb_body = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(12.5))
        .line_height(px(15.0))
        .text_color(p.alias_label_tertiary)
        .hover(move |style| style.text_color(p.alias_label_primary))
        .child(crumb_icon)
        .child(label);
    clickable(crumb_body, ElementId::Name("plugin-detail-back".into()), true, back, dispatch, cx).into_any_element()
}

fn detail_top(
    crumb: String,
    icon_el: AnyElement,
    actions: Vec<AnyElement>,
    back: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .pt(px(style::detail::TOP_INSET))
        .child(self::crumb(crumb, back, dispatch.clone(), cx))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(style::detail::HEAD_GAP))
                .mt(px(style::detail::HEAD_TOP_MARGIN))
                .child(icon_el)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(style::detail::ACTIONS_GAP))
                        .children(actions),
                ),
        )
        .into_any_element()
}

/// One section of a package's page, in the order the source renders it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailSectionKind {
    /// The bundle's detail document, the page's first section.
    Document,
    /// The configuration the bundle registered for itself.
    BundleConfig,
    /// One settings page the bundle's own package registered.
    Settings,
    /// The bundle's rows, headed "Components".
    Rows,
    /// The registry version list.
    Versions,
    /// Declared install source and versions.
    Source,
    /// Contributed `plugins.detail.section` content.
    Contributed,
}

/// Facts the source's section guards read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetailSectionInputs {
    /// Whether the Host can read the bundle's files.
    pub availability: Availability,
    /// Whether the Host reports a management error for the bundle.
    pub error: bool,
    pub row_count: usize,
    /// Whether the bundle registered a configuration of its own.
    pub configured: bool,
    /// Whether the bundle's own package registered settings pages.
    pub settings_sections: bool,
    /// How the Host updates the bundle.
    pub update: Option<UpdateKind>,
    /// Whether the Host declares the bundle's install source.
    pub source: bool,
    pub installed: bool,
    pub optional: bool,
}

/// The sections a package page shows, in source order.
///
/// Oracle: `PackageDetail` (`PluginManagerPage.tsx:843-870`) renders the detail
/// document, the bundle's configuration, each registered settings page, the
/// rows section, the version list, the install source, and the
/// `plugins.detail.section` contributions, in that order.
pub fn detail_section_plan(inputs: DetailSectionInputs) -> Vec<DetailSectionKind> {
    let mut plan = vec![DetailSectionKind::Document];
    if inputs.configured {
        plan.push(DetailSectionKind::BundleConfig);
    }
    if inputs.settings_sections {
        plan.push(DetailSectionKind::Settings);
    }
    // A missing bundle's patch may be unreadable, and a Host error with no rows
    // may mean the Host never read the patch: neither claims the bundle has no
    // rows (`PluginManagerPage.tsx:857-864`).
    if inputs.availability != Availability::Missing && !(inputs.error && inputs.row_count == 0) {
        plan.push(DetailSectionKind::Rows);
    }
    // Only a registry bundle lists versions; `versions.tsx:246-248` returns null
    // for every other update kind.
    if inputs.update == Some(UpdateKind::Registry) {
        plan.push(DetailSectionKind::Versions);
    }
    // `SourceSection` hides for an installation bundle that is neither installed
    // nor optional and declares no source (`PluginManagerPage.tsx:373-374`).
    if inputs.source
        || inputs.installed
        || inputs.availability != Availability::Installation
        || inputs.optional
    {
        plan.push(DetailSectionKind::Source);
    }
    plan.push(DetailSectionKind::Contributed);
    plan
}

#[allow(clippy::too_many_arguments)]
fn package_detail(
    pkg: &PackageView,
    snapshot: &Snapshot,
    ledger: &ConfigLedger,
    row_filters: &HashMap<String, String>,
    row_filter_editors: &HashMap<String, Entity<ComposerInput>>,
    version_disclosures: &HashMap<String, crate::units::u153c::versions::Disclosure>,
    locale: Locale,
    busy: bool,
    in_more: bool,
    return_tab: Option<String>,
    slots: &mut SlotContent,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let (title, description, beta) = display_package(pkg, |text| resolve_text(text, locale));
    let status = package_status(pkg);
    let newer = version_update(snapshot.versions.get(&pkg.name));
    let mut actions = slots.detail_actions.remove(&pkg.name).unwrap_or_default();
    if update_available(pkg) {
        actions.push(icon_text_button(
            ElementId::Name(SharedString::from(format!("update-{}", pkg.name))),
            "refresh-outline",
            tr0(locale, "update"),
            false,
            ButtonSize::Small,
            ButtonTone::Normal,
            !busy,
            PageGesture::Manager(ManagerAction::UpdateCatalog(pkg.name.clone())),
            dispatch.clone(),
            cx,
        ));
    }
    if let Some(version) = newer {
        actions.push(icon_text_button(
            ElementId::Name(SharedString::from(format!("update-version-{}", pkg.name))),
            "refresh-outline",
            tr(locale, "versionsUpdateLabel", &[("version", version)]),
            true,
            ButtonSize::Small,
            ButtonTone::Normal,
            !busy,
            PageGesture::Manager(ManagerAction::OpenUpdate {
                package: pkg.name.clone(),
                version: version.to_owned(),
            }),
            dispatch.clone(),
            cx,
        ));
    }
    if pkg.installed || pkg.removable {
        actions.push(icon_text_button(
            ElementId::Name(SharedString::from(format!("uninstall-{}", pkg.name))),
            "trash-outline",
            tr0(locale, "uninstall"),
            false,
            ButtonSize::Small,
            ButtonTone::Danger,
            !busy && pkg.removable && pkg.read_only_reason.is_none(),
            PageGesture::Manager(ManagerAction::Uninstall(pkg.name.clone())),
            dispatch.clone(),
            cx,
        ));
    }
    actions.push(enable_switch(
        pkg,
        &title,
        busy,
        locale,
        dispatch.clone(),
        cx,
        None,
    ));

    let mut tags = Vec::new();
    if let Some(version) = &pkg.version {
        // Oracle `.versionTag`: tabular numerals.
        let mut font = dsh_ui_prelude::gpui::font(cx.theme().typography.text_family.clone());
        font.features =
            dsh_ui_prelude::gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
        tags.push(
            div()
                .flex_none()
                .font(font)
                .child(tag(tr(locale, "versionTag", &[("version", version)]), None, cx))
                .into_any_element(),
        );
    }
    if beta {
        tags.push(tag(
            tr0(locale, "statusBeta"),
            Some(p.alias_state_business_primary),
            cx,
        ));
    }
    tags.extend(status_tag(status, locale, cx));
    if pkg.availability == Availability::Missing {
        tags.push(tag(
            tr0(
                locale,
                if pkg.installed {
                    "statusMissingFiles"
                } else {
                    "statusNotInstalled"
                },
            ),
            None,
            cx,
        ));
    }
    if update_available(pkg) || newer.is_some() {
        tags.push(tag(
            tr0(locale, "statusUpdateAvailable"),
            Some(p.alias_state_business_primary),
            cx,
        ));
    }
    tags.extend(slots.detail_badges.remove(&pkg.name).unwrap_or_default());

    let crumb_root = tr0(locale, if in_more { "moreTitle" } else { "crumbRoot" });
    let back = if let Some(tab) = return_tab {
        PageGesture::Tab(tab)
    } else if in_more {
        PageGesture::Navigate(View::More)
    } else {
        PageGesture::Navigate(View::List)
    };
    let mut documents = slots.bundle_documents.remove(&pkg.name).unwrap_or_default();
    let mut bundle_configs = if ledger.bundles.contains(&pkg.name) {
        slots.bundle_configs.remove(&pkg.name).unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut settings_sections = Vec::new();
    for section in ledger
        .sections
        .iter()
        .filter(|s| s.module.as_deref() == Some(pkg.name.as_str()))
    {
        settings_sections.extend(
            slots
                .settings_sections
                .remove(&section.id)
                .unwrap_or_default(),
        );
    }
    let mut contributions = slots.detail_sections.remove(&pkg.name).unwrap_or_default();
    let plan = detail_section_plan(DetailSectionInputs {
        availability: pkg.availability,
        error: pkg.error.is_some(),
        row_count: pkg.rows.len(),
        configured: ledger.bundles.contains(&pkg.name),
        settings_sections: !settings_sections.is_empty(),
        update: pkg.update,
        source: pkg.source.is_some(),
        installed: pkg.installed,
        optional: pkg.optional,
    });
    let mut sections = Vec::new();
    for kind in plan {
        match kind {
            DetailSectionKind::Document => sections.append(&mut documents),
            DetailSectionKind::BundleConfig => sections.append(&mut bundle_configs),
            DetailSectionKind::Settings => sections.append(&mut settings_sections),
            DetailSectionKind::Rows => {
                let key = pkg.name.clone();
                sections.push(rows_section(
                    pkg,
                    &pkg.rows,
                    row_filters.get(&key).map(String::as_str),
                    row_filter_editors.get(&key).cloned(),
                    locale,
                    pkg.enabled,
                    busy,
                    |row| {
                        row.declared
                            .entry_id
                            .as_ref()
                            .is_some_and(|id| snapshot.busy.contains(&row_key(id)))
                    },
                    |row| {
                        ledger
                            .rows
                            .contains(&row_config_key(&pkg.name, &row.declared.row_id))
                            || ledger
                                .sections
                                .iter()
                                .any(|s| s.module.as_deref() == Some(row.declared.module_name.as_str()))
                    },
                    dispatch.clone(),
                    cx,
                ));
            }
            DetailSectionKind::Versions => {
                // A registry bundle's page mounts the list before its check answers, as
                // the section does on mount; the Host reports a check once it starts.
                let view_check = snapshot.versions.get(&pkg.name).map_or(
                    crate::units::u153c::versions::Check::Checking,
                    super::version_bridge::check,
                );
                let disclosure =
                    version_disclosures
                        .get(&pkg.name)
                        .map_or_else(Default::default, |state| {
                            crate::units::u153c::versions::Disclosure {
                                open: state.open,
                                prereleases: state.prereleases,
                            }
                        });
                let version_dispatch =
                    super::version_bridge::dispatch(pkg.name.clone(), dispatch.clone());
                sections.push(
                    crate::units::u153c::versions::render_section(
                        &view_check,
                        &disclosure,
                        busy,
                        &super::version_bridge::VersionCopy { locale },
                        &version_dispatch,
                        cx,
                    )
                    .into_any_element(),
                );
            }
            DetailSectionKind::Source => {
                if let Some(source) = source_section(pkg, locale, cx) {
                    sections.push(source);
                }
            }
            DetailSectionKind::Contributed => sections.append(&mut contributions),
        }
    }

    div()
        .flex()
        .flex_col()
        .child(detail_top(
            crumb_root,
            artwork(
                pkg.meta.as_ref().and_then(|meta| meta.icon.as_deref()),
                PluginArtworkKind::Default,
                CARD_ARTWORK_SIZE,
                false,
                cx,
            ),
            actions,
            back,
            dispatch,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(style::detail::MAIN_GAP))
                .mt(px(style::detail::MAIN_TOP_MARGIN))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            text(
                                title,
                                style::detail::TITLE_FONT,
                                style::detail::TITLE_LINE,
                                p.alias_label_primary,
                            )
                            .font_weight(FontWeight::MEDIUM),
                        )
                        .children(tags),
                )
                .child(
                    text(
                        pkg.name.clone(),
                        style::detail::NAME_FONT,
                        style::detail::NAME_LINE,
                        p.alias_label_tertiary,
                    )
                    .font_family(cx.theme().typography.code_family.clone()),
                )
                .children(description.map(|d| {
                    text(
                        d,
                        style::detail::DESCRIPTION_FONT,
                        style::detail::DESCRIPTION_LINE,
                        p.alias_label_secondary,
                    )
                    .into_any_element()
                })),
        )
        .children(
            pkg.meta
                .as_ref()
                .and_then(|meta| meta.error.as_ref())
                .map(|error| reason_line(tr(locale, "metadataError", &[("error", error)]), cx)),
        )
        .children(pkg.error.as_ref().map(|error| {
            reason_line(
                format!(
                    "{}: {}",
                    tr0(locale, "reasonLabel"),
                    management_text(
                        error.code,
                        error.diagnostic.as_deref(),
                        &error.incompatible,
                        &error.platforms,
                        false,
                        &|key, params| tr(locale, key, params)
                    )
                ),
                cx,
            )
        }))
        .children(pkg.read_only_reason.map(|reason| {
            let code = match reason {
                crate::units::u153b::protocol::ReadOnlyReason::ManagementRequired => {
                    crate::units::u153b::protocol::ErrorCode::ManagementRequired
                }
                crate::units::u153b::protocol::ReadOnlyReason::Unaddressable => {
                    crate::units::u153b::protocol::ErrorCode::Unaddressable
                }
            };
            reason_line(
                management_text(code, None, &[], &[], false, &|key, params| {
                    tr(locale, key, params)
                }),
                cx,
            )
        }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(style::detail::SECTIONS_GAP))
                .mt(px(style::detail::SECTIONS_TOP_MARGIN))
                .children(sections),
        )
        .into_any_element()
}

fn item_detail(
    item: &OfficialItem,
    locale: Locale,
    slots: &mut SlotContent,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let subject = format!("item:{}", item.id);
    let mut actions = slots.item_controls.remove(&item.id).unwrap_or_default();
    actions.extend(slots.detail_actions.remove(&subject).unwrap_or_default());
    let summary = slots.item_summaries.remove(&item.id).unwrap_or_default();
    let page = slots.item_pages.remove(&item.id).unwrap_or_default();
    let badges = slots.detail_badges.remove(&subject).unwrap_or_default();
    let sections = slots.detail_sections.remove(&subject).unwrap_or_default();
    div()
        .flex()
        .flex_col()
        .child(detail_top(
            tr0(locale, "crumbRoot"),
            artwork(
                item.icon.as_deref(),
                item_artwork_kind(&item.id),
                CARD_ARTWORK_SIZE,
                false,
                cx,
            ),
            actions,
            PageGesture::Navigate(View::List),
            dispatch,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(style::detail::MAIN_GAP))
                .mt(px(style::detail::MAIN_TOP_MARGIN))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            text(
                                item.label.clone(),
                                style::detail::TITLE_FONT,
                                style::detail::TITLE_LINE,
                                p.alias_label_primary,
                            )
                            .font_weight(FontWeight::MEDIUM),
                        )
                        .children(badges),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .text_size(px(style::detail::DESCRIPTION_FONT))
                        .line_height(px(style::detail::DESCRIPTION_LINE))
                        .text_color(p.alias_label_secondary)
                        .children(summary),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(style::detail::SECTIONS_GAP))
                .mt(px(style::detail::SECTIONS_TOP_MARGIN))
                .children(page)
                .children(sections),
        )
        .into_any_element()
}

fn skeleton(animate: bool, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let bar = move |width: f32| {
        div()
            .h(px(style::cards::SKELETON_BAR_HEIGHT))
            .w(px(width))
            .rounded(px(radius::XS))
            .bg(p.alias_bg_skeleton)
            .into_any_element()
    };
    let body = move || div()
        .flex()
        .flex_col()
        .gap(px(style::cards::GROUP_GAP))
        .child(bar(style::cards::SKELETON_HEADING_WIDTH))
        .children((0..4).map(move |_| {
            div()
                .flex()
                .items_center()
                .gap(px(style::cards::CARD_HEAD_GAP))
                .p(px(style::cards::HEAD_INSET))
                .child(
                    div()
                        .size(px(style::cards::ICON))
                        .rounded(px(radius::LG))
                        .bg(p.alias_bg_skeleton),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .flex_col()
                        .gap(px(8.0))
                        .child(bar(style::cards::SKELETON_TITLE_WIDTH))
                        .child(bar(style::cards::SKELETON_DESCRIPTION_WIDTH)),
                )
                .child(
                    div()
                        .w(px(style::cards::SKELETON_ACTIONS_WIDTH))
                        .h(px(style::cards::SKELETON_ACTIONS_HEIGHT)),
                )
                .into_any_element()
        }));
    if !animate {
        return body().into_any_element();
    }
    gpui::live("plugin-loading-pulse", Duration::from_secs(2), move |time| {
        let delta = if time <= 0.4 {
            time / 0.4
        } else {
            (0.8 - time) / 0.4
        };
        let eased = motion::cubic_bezier((0.36, 0.0, 0.64, 1.0), delta);
        body().w_full().opacity(1.0 - 0.4 * eased)
    })
    .filling()
    .into_any_element()
}

fn add_existing_menu_item(
    locale: Locale,
    enabled: bool,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let row = div()
        .flex()
        .items_center()
        .gap(px(style::add_menu::ITEM_GAP))
        .h(px(style::add_menu::ITEM_HEIGHT))
        .px(px(style::add_menu::ITEM_PAD_X))
        .py(px(style::add_menu::ITEM_PAD_Y))
        .rounded(px(radius::MD))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .when(enabled, |el| {
            el.hover(move |style| style.bg(p.alias_interactive_bg_hover))
        })
        .child(
            div()
                .flex_none()
                .size(px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("download-outline").size(14.0).color(p.alias_menu_icon)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(style::add_menu::TEXT_GAP))
                .child(tr0(locale, "installExisting"))
                .child(
                    div()
                        .max_h(px(style::add_menu::DESCRIPTION_MAX_HEIGHT))
                        .overflow_hidden()
                        .line_clamp(2)
                        .text_size(px(style::add_menu::DESCRIPTION_FONT))
                        .line_height(px(style::add_menu::DESCRIPTION_LINE))
                        .text_color(p.alias_label_secondary)
                        .child(tr0(locale, "installExistingDescription")),
                ),
        );
    clickable(
        row,
        ElementId::Name("plugin-add-install-existing".into()),
        enabled,
        PageGesture::Manager(ManagerAction::OpenInstall),
        dispatch,
        cx,
    )
    .into_any_element()
}

fn add_plugin_menu(
    input: &PageInput<'_>,
    enabled: bool,
    slots: Vec<AnyElement>,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let locale = input.locale;
    let p = cx.theme().palette;
    let foreground = p.alias_label_primary_foreground;
    let primary = button_element(
        ElementId::Name("plugin-add".into()),
        icon_button_content("plus-outline", tr0(locale, "addPlugin"), foreground),
        true,
        ButtonSize::Add,
        ButtonTone::Normal,
        enabled,
        true,
        false,
        PageGesture::Manager(ManagerAction::OpenInstall),
        dispatch.clone(),
        cx,
    );
    let separator: Hsla = foreground.into();
    let more = div()
        .debug_selector(|| "plugin-installed-add-disclosure".into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(style::add_menu::MORE_WIDTH))
        .h(px(style::add_menu::BUTTON_HEIGHT))
        .rounded(px(radius::MD))
        .rounded_tl(px(0.0))
        .rounded_bl(px(0.0))
        .border_l(dsh_ui_prelude::components::hairline())
        .border_color(separator.opacity(0.3))
        .bg(p.alias_button_primary_fill)
        .text_color(foreground)
        .when(enabled, |el| {
            el.hover(move |style| style.bg(p.alias_button_primary_hover))
        })
        .child(icon("chevron-down-outline").size(12.0).color(foreground));
    let more = clickable(
        more,
        ElementId::Name("plugin-add-more".into()),
        enabled,
        PageGesture::Manager(ManagerAction::ToggleAddMenu),
        dispatch.clone(),
        cx,
    );
    let more = if enabled {
        more.into_any_element()
    } else {
        more.opacity(0.4).into_any_element()
    };
    let open = input.snapshot.add_menu_open;
    let key_dispatch = dispatch.clone();
    let mut group = div()
        .id("plugin-add-group")
        .relative()
        .flex()
        .flex_none()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(primary)
        .child(more)
        .on_key_down(move |event, window, cx| {
            if event.keystroke.key == "arrowdown" && !open && enabled {
                window.prevent_default();
                cx.stop_propagation();
                emit(
                    &key_dispatch,
                    PageGesture::Manager(ManagerAction::ToggleAddMenu),
                    window,
                    cx,
                );
            } else if event.keystroke.key == "escape" && open {
                window.prevent_default();
                cx.stop_propagation();
                emit(
                    &key_dispatch,
                    PageGesture::Manager(ManagerAction::CloseAddMenu),
                    window,
                    cx,
                );
            }
        });
    if open {
        let max_width = (input.viewport_width - style::add_menu::VIEWPORT_MARGIN).max(0.0);
        group = group.child(
            deferred(
                dsh_ui_prelude::surface::surface("plugin-add-menu", dsh_ui_prelude::surface::From::Pointer, div()
                    .absolute()
                    .right_0()
                    .top_full()
                    .mt(px(4.0))
                    .w(px(style::add_menu::WIDTH))
                    .max_w(px(max_width))
                    .p(px(4.0))
                    .rounded(px(radius::LG))
                    .backdrop_filter(px(40.0), 1.5)
                    .bg(p.alias_bg_layer_1)
                    .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                    .occlude()
                    .flex()
                    .flex_col()
                    .child(add_existing_menu_item(
                        locale,
                        enabled,
                        dispatch.clone(),
                        cx,
                    ))
                    .children(slots)),
            )
            .with_priority(100)
            .into_any_element(),
        );
    }
    group.into_any_element()
}

fn page_header(
    input: &PageInput<'_>,
    loaded: bool,
    refreshing: bool,
    updates: Option<(String, Option<page_model::UpdateNoteTone>)>,
    slots: Vec<AnyElement>,
    dispatch: Dispatch,
    cx: &App,
) -> HeaderParts {
    let locale = input.locale;
    let p = cx.theme().palette;
    let has_install_task = input.snapshot.install.request_id.is_some();
    let add_label = tr0(
        locale,
        if has_install_task {
            "installViewTask"
        } else {
            "addPlugin"
        },
    );
    let mut toolbar = div()
        .flex()
        .items_center()
        .justify_end()
        .flex_wrap()
        .gap_y(px(style::page::TOOLBAR_ROW_GAP))
        .gap_x(px(style::page::TOOLBAR_COLUMN_GAP))
        .min_w_0();
    if let Some((note, tone)) = updates.filter(|_| input.snapshot.refresh_progress.is_none()) {
        toolbar = toolbar.child(text(
            note,
            12.0,
            18.0,
            match tone {
                Some(page_model::UpdateNoteTone::Info) => p.alias_state_business_primary,
                Some(page_model::UpdateNoteTone::Error) => p.alias_state_error_primary,
                None => p.alias_label_tertiary,
            },
        ));
    }
    let refresh_content = if refreshing {
        let label = input.snapshot.refresh_check().map_or_else(
            || tr0(locale, "refresh"),
            |check| check.label("refreshCount", &|name, args| tr(locale, name, args)),
        );
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(state_dot_sized(
                page_model::DotState::Ongoing,
                Some(13.0),
                ElementId::Name("plugin-refresh-spinner".into()),
                cx,
            ))
            .child(label)
            .into_any_element()
    } else {
        icon_button_content(
            "refresh-outline",
            tr0(locale, "refresh"),
            p.alias_label_primary,
        )
        .into_any_element()
    };
    let refresh = div().relative().child(button_element(
        ElementId::Name("plugin-refresh".into()),
        refresh_content,
        false,
        ButtonSize::Add,
        ButtonTone::Normal,
        loaded && !refreshing,
        false,
        false,
        PageGesture::Manager(ManagerAction::Refresh),
        dispatch.clone(),
        cx,
    ));
    toolbar = toolbar.child(refresh.when(loaded, |refresh| {
        let description = input.snapshot.refresh_check().map_or_else(
            || tr0(locale, if input.snapshot.refresh_progress.is_some() { "loading" } else { "refresh" }),
            |check| check.label("refreshChecking", &|name, args| tr(locale, name, args)),
        );
        refresh.child(hint("plugin-refresh-hint", description, Side::Bottom).delay(500))
    }));
    if has_install_task {
        toolbar = toolbar.child(icon_text_button(
            ElementId::Name("plugin-add".into()),
            "plus-outline",
            add_label,
            true,
            ButtonSize::Add,
            ButtonTone::Normal,
            loaded,
            PageGesture::Manager(ManagerAction::OpenInstall),
            dispatch.clone(),
            cx,
        ));
    } else {
        toolbar = toolbar.child(add_plugin_menu(input, loaded, slots, dispatch.clone(), cx));
    }

    let ink = p.alias_label_caption;
    let title = text(
        tr0(locale, "title"),
        style::page::TITLE_FONT,
        style::page::TITLE_LINE,
        p.alias_label_primary,
    )
    .font_weight(FontWeight::MEDIUM);
    let intro = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(style::page::INTRO_LINE))
        .child(text(
            tr0(locale, "intro"),
            style::page::INTRO_FONT,
            style::page::INTRO_LINE,
            p.alias_label_secondary,
        ))
        .child(
            div()
                .id("plugin-info")
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(style::page::INFO_BUTTON))
                .rounded(px(radius::SM))
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(icon("info-outline").size(12.0).color(ink))
                .child(
                    hint(
                        "plugin-info-hint",
                        tr0(locale, "infoDescription"),
                        Side::Bottom,
                    )
                    .delay(300)
                    .max_width(300.0)
                    .live(),
                ),
        );
    HeaderParts {
        title,
        intro,
        toolbar: (input.navigation.tab == INSTALLED_TAB).then_some(toolbar),
    }
}

/// The list header's three pieces, which move apart as the page scrolls.
struct HeaderParts {
    title: Div,
    intro: Div,
    toolbar: Option<Div>,
}

impl HeaderParts {
    const HEIGHT: f32 = 80.0;
    const COMPACT_HEIGHT: f32 = 64.0;
    const TITLE_Y: f32 = style::page::TOP_INSET;
    const COMPACT_TITLE_Y: f32 = 18.0;
    const COMPACT_TOOLBAR_Y: f32 = style::page::COMPACT_TOP_INSET;
    const INTRO_Y: f32 = Self::TITLE_Y + style::page::TITLE_LINE + 4.0;

    /// The header scrolling with the page; it wraps when narrow.
    fn in_flow(self) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap(px(16.0))
            .pt(px(style::page::TOP_INSET))
            .child(
                div()
                    .min_w_0()
                    .max_w_full()
                    .child(self.title)
                    .child(self.intro.mt(px(4.0))),
            )
            .children(self.toolbar)
    }

    /// Height of the header with its tab strip below it.
    const TABBED_HEIGHT: f32 = Self::HEIGHT + Self::TABS_GAP + Self::TABS_HEIGHT;
    const TABS_GAP: f32 = 16.0;
    const TABS_HEIGHT: f32 = 34.0;
    /// Compact row height, its bottom hairline included.
    const TABBED_COMPACT_HEIGHT: f32 = 66.0;
    const COMPACT_TABS_Y: f32 = 16.0;
    /// The 32px toolbar centres on the 34px tab strip in the compact row.
    const COMPACT_TABBED_TOOLBAR_Y: f32 = Self::COMPACT_TABS_Y + 1.0;

    /// The tabbed header over the page at `offset` scrolled pixels: title and
    /// intro scroll away while the toolbar and then the tab strip stop in one
    /// compact row with a bottom hairline.
    fn over_page_with_tabs(self, tabs: AnyElement, offset: f32, inset: f32, cx: &App) -> Div {
        let p = cx.theme().palette;
        let height = (Self::TABBED_HEIGHT - offset).max(Self::TABBED_COMPACT_HEIGHT);
        let tabs_y = (Self::HEIGHT + Self::TABS_GAP - offset).max(Self::COMPACT_TABS_Y);
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(height))
            .px(px(inset))
            .flex()
            .justify_center()
            .overflow_hidden()
            .block_mouse_except_scroll()
            .bg(p.alias_bg_base)
            .when(height <= Self::TABBED_COMPACT_HEIGHT, |bar| {
                bar.border_b(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l3)
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_w(px(style::page::CONTENT_MAX_WIDTH))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(Self::TITLE_Y - offset))
                            .child(self.title)
                            .child(self.intro.mt(px(4.0))),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(tabs_y - Self::TABS_GAP))
                            .child(tabs),
                    )
                    .children(self.toolbar.map(|toolbar| {
                        div()
                            .absolute()
                            .right_0()
                            .top(px((Self::TITLE_Y - offset).max(Self::COMPACT_TABBED_TOOLBAR_Y)))
                            .child(toolbar)
                    })),
            )
    }

    /// The bar over the page at `offset` scrolled pixels: the title and
    /// toolbar rise to the compact row while the intro slips behind them.
    fn over_page(self, offset: f32, inset: f32, cx: &App) -> Div {
        let p = cx.theme().palette;
        let title_y = (Self::TITLE_Y - offset).max(Self::COMPACT_TITLE_Y);
        let compact_title_end = Self::COMPACT_TITLE_Y + style::page::TITLE_LINE;
        let hidden =
            (offset - (Self::INTRO_Y - compact_title_end)).clamp(0.0, style::page::INTRO_LINE);
        let compact = offset >= Self::INTRO_Y - compact_title_end + style::page::INTRO_LINE;
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px((Self::HEIGHT - offset).max(Self::COMPACT_HEIGHT)))
            .px(px(inset))
            .flex()
            .justify_center()
            .block_mouse_except_scroll()
            .bg(p.alias_bg_base)
            .when(compact, |bar| {
                bar.border_b(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l3)
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_w(px(style::page::CONTENT_MAX_WIDTH))
                    .child(div().absolute().left_0().top(px(title_y)).child(self.title))
                    .when(hidden < style::page::INTRO_LINE, |row| {
                        row.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(Self::INTRO_Y - offset + hidden))
                                .h(px(style::page::INTRO_LINE - hidden))
                                .overflow_hidden()
                                .child(self.intro.mt(px(-hidden))),
                        )
                    })
                    .children(self.toolbar.map(|toolbar| {
                        div()
                            .absolute()
                            .right_0()
                            .top(px((Self::TITLE_Y - offset).max(Self::COMPACT_TOOLBAR_Y)))
                            .child(toolbar)
                    })),
            )
    }
}

fn tab_strip(input: &PageInput<'_>, dispatch: Dispatch, cx: &App) -> Option<AnyElement> {
    if input.tabs.is_empty() {
        return None;
    }
    let p = cx.theme().palette;
    let selected = input.navigation.tab.clone();
    let mut tabs = vec![(INSTALLED_TAB.to_owned(), tr0(input.locale, "installedTab"))];
    tabs.extend(
        input
            .tabs
            .iter()
            .map(|tab| (tab.id.clone(), tab.label.clone())),
    );
    // Oracle `.pageTabList`: `width: fit-content; min-width: 240px` over
    // SegmentedTabs' `repeat(n, minmax(0, 1fr))`, so every tab is as wide as
    // the widest label. The row keeps the column from stretching the bar.
    let count = u16::try_from(tabs.len()).unwrap_or(u16::MAX);
    Some(
        div().flex().mt(px(16.0)).max_w_full().child(
        div()
            .grid()
            .grid_cols(count)
            .items_center()
            .min_w(px(style::page::TAB_MIN_WIDTH))
            .max_w_full()
            .p(px(2.0))
            .rounded(px(radius::MD + 2.0))
            .bg(p.alias_bg_module_platform)
            .children(tabs.into_iter().map(|(id, label)| {
                let active = id == selected;
                clickable(
                    div()
                        .h(px(30.0))
                        .min_w_0()
                        .px(px(12.0))
                        .whitespace_nowrap()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::MD))
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(if active {
                            p.alias_label_primary
                        } else {
                            p.alias_label_secondary
                        })
                        .when(active, |el| {
                            el.bg(p.alias_bg_layer_3)
                                .border(dsh_ui_prelude::components::hairline())
                                .border_color(p.alias_border_l3)
                                .font_weight(FontWeight::MEDIUM)
                        })
                        .child(label),
                    ElementId::Name(SharedString::from(format!("plugin-tab-{id}"))),
                    true,
                    PageGesture::Tab(id.clone()),
                    dispatch.clone(),
                    cx,
                )
                .into_any_element()
            })),
        )
        .into_any_element(),
    )
}

/// Centered modal chrome matching the page's dialog metrics. The host adapter owns
/// focus containment/restoration; this shell carries the visual, dismissal and Escape contract.
/// A dialog over the whole window (oracle `Modal`): the shared native modal
/// card on its mask, placed in the window overlay layer.
pub(crate) fn modal_shell(
    id: &'static str,
    shell: ModalShell,
    body: Option<Div>,
    footer: Option<Div>,
    close: PageGesture,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let props = ModalProps {
        title: shell.title,
        description: shell.description,
        close_label: shell.dismissible.then_some(shell.close_label),
        headless: shell.headless,
        width: Some(shell.width),
        ..ModalProps::default()
    };
    let on_close: UiAction = if shell.dismissible {
        Rc::new(move |window, cx| emit(&dispatch, close.clone(), window, cx))
    } else {
        Rc::new(|_, _| {})
    };
    let card = modal(
        &props,
        body.map(IntoElement::into_any_element),
        footer.map(IntoElement::into_any_element),
        on_close,
        cx,
    );
    deferred(
        anchored().position(point(px(0.0), px(0.0))).child(
            div()
                .id(id)
                .relative()
                .w(px(shell.viewport.0))
                .h(px(shell.viewport.1))
                .child(card),
        ),
    )
    .with_priority(1000)
    .into_any_element()
}

/// The chrome of a [`modal_shell`] dialog.
pub(crate) struct ModalShell {
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) close_label: String,
    pub(crate) dismissible: bool,
    pub(crate) headless: bool,
    pub(crate) width: f32,
    /// Window width and height the mask covers.
    pub(crate) viewport: (f32, f32),
}

/// The package-read failure row of `PluginManagerPage`: a red state dot,
/// neutral copy, and the outline Retry action (`css.failure`).
fn read_failure(locale: Locale, refresh_failed: bool, dispatch: Dispatch, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(state_dot(
                    page_model::DotState::Error,
                    ElementId::Name("plugin-error-dot".into()),
                    cx,
                ))
                .child(text(
                    tr0(
                        locale,
                        if refresh_failed {
                            "refreshError"
                        } else {
                            "error"
                        },
                    ),
                    13.0,
                    20.0,
                    p.alias_label_tertiary,
                )),
        )
        .child(button_sized(
            ElementId::Name("plugin-retry".into()),
            tr0(locale, "retry"),
            false,
            ButtonSize::Small,
            ButtonTone::Normal,
            true,
            PageGesture::Manager(ManagerAction::Refresh),
            dispatch,
            cx,
        ))
        .into_any_element()
}

/// Render the complete page for one synchronous snapshot.
pub fn render_plugin_manager_page(
    mut input: PageInput<'_>,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let snapshot = input.snapshot;
    let lists = derive_lists(&snapshot.packages);
    let selected_tab_exists = input.tabs.iter().any(|tab| tab.id == input.navigation.tab);
    let derived = derive_page(
        snapshot,
        &lists,
        &input.navigation.view,
        &input.navigation.tab,
        selected_tab_exists,
    );
    #[cfg(feature = "test-support")]
    let card_probe = cx.try_global::<InstalledCardProbe>();
    #[cfg(feature = "test-support")]
    if let Some(probe) = card_probe {
        (probe.page_built)();
    }
    let updates = updates_note(
        &lists
            .mine
            .iter()
            .map(|pkg| (*pkg).clone())
            .collect::<Vec<_>>(),
        &snapshot.versions,
        &|key, params| tr(input.locale, key, params),
    );
    let loaded = derived.loaded;
    let refreshing = derived.refreshing;

    // The width is a basis that may shrink. With a maximum, the layout engine
    // takes a trial that ends at the maximum for the layout at that width, and
    // the parts of the page keep the widths they had in the trial.
    let mut body = div()
        .flex()
        .flex_col()
        .flex_basis(px(style::page::CONTENT_MAX_WIDTH))
        .min_w_0()
        .debug_selector(|| "plugin-page-column".into())
        .gap(px(style::page::BODY_GAP));

    let inset = style::page_inline_inset(input.viewport_width);
    // The More list keeps its heading above the scrolling body.
    let more_head = derived.shows_more_list.then(|| {
        div()
            .flex()
            .flex_none()
            .justify_center()
            .w_full()
            .px(px(inset))
            .pt(px(style::page::TOP_INSET))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .max_w(px(style::page::CONTENT_MAX_WIDTH))
                    .child(ghost_button(
                        ElementId::Name("plugin-more-back".into()),
                        icon("chevron-left-outline")
                            .medium()
                            .size(20.0)
                            .color(p.alias_label_secondary),
                        true,
                        PageGesture::Navigate(View::List),
                        dispatch.clone(),
                        cx,
                    ))
                    .child(
                        text(
                            tr0(input.locale, "moreTitle"),
                            style::page::TITLE_FONT,
                            style::page::TITLE_LINE,
                            p.alias_label_primary,
                        )
                        .font_weight(FontWeight::MEDIUM),
                    ),
            )
    });

    let mut bar = None;
    if derived.shows_main_list {
        let add_actions = std::mem::take(&mut input.slots.add_actions);
        let header = page_header(
            &input,
            loaded,
            refreshing,
            updates,
            add_actions,
            dispatch.clone(),
            cx,
        );
        let wide = input.viewport_width >= 768.0;
        if let Some(tabs) = tab_strip(&input, dispatch.clone(), cx).filter(|_| wide) {
            let offset = (-f32::from(input.scroll.offset().y)).max(0.0);
            bar = Some(header.over_page_with_tabs(tabs, offset, inset, cx));
            body = body.child(div().flex_none().h(px(HeaderParts::TABBED_HEIGHT)));
        } else if let Some(tabs) = tab_strip(&input, dispatch.clone(), cx) {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .child(header.in_flow())
                    .child(tabs),
            );
        } else if !wide {
            body = body.child(header.in_flow());
        } else {
            let offset = (-f32::from(input.scroll.offset().y)).max(0.0);
            bar = Some(header.over_page(offset, inset, cx));
            body = body.child(div().flex_none().h(px(HeaderParts::HEIGHT)));
        }
    }

    if !derived.on_installed {
        if let Some(children) = input.slots.tabs.remove(&input.navigation.tab) {
            let label = input
                .tabs
                .iter()
                .find(|tab| tab.id == input.navigation.tab)
                .map(|tab| tab.label.clone())
                .unwrap_or_default();
            body = body.child(if derived.tab_page {
                // rc.3 `.tabPage`: the crumb named by the tab, then the tab's page 32px below it.
                div()
                    .flex()
                    .flex_col()
                    .gap(px(style::page::TAB_PAGE_GAP))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .pt(px(style::detail::TOP_INSET))
                            .child(crumb(label, PageGesture::Navigate(View::List), dispatch.clone(), cx)),
                    )
                    .children(children)
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(style::page::TAB_PANEL_GAP))
                    .children(children)
            });
        }
    }

    if derived.installed_cards && !loaded {
        if snapshot.status == Status::Loading {
            body = body.child(skeleton(input.animate_loading, cx));
        } else if snapshot.status == Status::Unavailable {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(state_dot(
                        page_model::DotState::Idle,
                        ElementId::Name("plugin-unavailable-dot".into()),
                        cx,
                    ))
                    .child(text(
                        tr0(input.locale, "unavailable"),
                        13.0,
                        20.0,
                        p.alias_label_tertiary,
                    )),
            );
        }
    }

    if !derived.shows_cards && snapshot.status == Status::Error && !refreshing {
        body = body.child(read_failure(
            input.locale,
            snapshot.refresh_status == crate::units::u153b::state::RefreshStatus::Failed,
            dispatch.clone(),
            cx,
        ));
    }

    if loaded && derived.on_installed {
        if let (Some(pkg), Some(row)) = (derived.open_package, derived.open_row) {
            // A row detail keeps package identity and the row configuration surface. The full form
            // arrives through `row_pages`; native metadata/error structure remains owned here.
            let key = row_config_key(&pkg.name, &row.declared.row_id);
            let subject = format!("row:{key}");
            let actions = input
                .slots
                .detail_actions
                .remove(&subject)
                .unwrap_or_default();
            let page = input.slots.row_pages.remove(&key).unwrap_or_default();
            let summary = input.slots.row_summaries.remove(&key).unwrap_or_default();
            let badges = input
                .slots
                .detail_badges
                .remove(&subject)
                .unwrap_or_default();
            let sections = input
                .slots
                .detail_sections
                .remove(&subject)
                .unwrap_or_default();
            let (row_title, row_desc) = display_row(row, |text| resolve_text(text, input.locale));
            let (pkg_title, _, _) = display_package(pkg, |text| resolve_text(text, input.locale));
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .child(detail_top(
                        pkg_title,
                        artwork(
                            row.declared
                                .meta
                                .as_ref()
                                .and_then(|meta| meta.icon.as_deref()),
                            PluginArtworkKind::Subagent,
                            CARD_ARTWORK_SIZE,
                            false,
                            cx,
                        ),
                        actions,
                        PageGesture::Navigate(View::Package {
                            name: pkg.name.clone(),
                            origin: Origin::default(),
                        }),
                        dispatch.clone(),
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(style::detail::MAIN_GAP))
                            .mt(px(style::detail::MAIN_TOP_MARGIN))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(8.0))
                                    .child(
                                        text(
                                            row_title.clone(),
                                            style::detail::TITLE_FONT,
                                            style::detail::TITLE_LINE,
                                            p.alias_label_primary,
                                        )
                                        .font_weight(FontWeight::MEDIUM),
                                    )
                                    .children(badges),
                            )
                            .when(row_title != row.declared.row_id, |el| {
                                el.child(
                                    text(
                                        row.declared.row_id.clone(),
                                        style::detail::NAME_FONT,
                                        style::detail::NAME_LINE,
                                        p.alias_label_tertiary,
                                    )
                                    .font_family(cx.theme().typography.code_family.clone()),
                                )
                            })
                            .child(
                                text(
                                    row.declared.module_name.clone(),
                                    style::detail::NAME_FONT,
                                    style::detail::NAME_LINE,
                                    p.alias_label_tertiary,
                                )
                                .font_family(cx.theme().typography.code_family.clone()),
                            )
                            .when(row_desc.is_none() && !summary.is_empty(), |el| {
                                el.child(div().text_size(px(style::detail::DESCRIPTION_FONT))
                                    .line_height(px(style::detail::DESCRIPTION_LINE))
                                    .text_color(p.alias_label_secondary).children(summary))
                            })
                            .children(row_desc.map(|d| {
                                text(
                                    d,
                                    style::detail::DESCRIPTION_FONT,
                                    style::detail::DESCRIPTION_LINE,
                                    p.alias_label_secondary,
                                )
                                .into_any_element()
                            })),
                    )
                    .children(
                        row.declared
                            .meta
                            .as_ref()
                            .and_then(|meta| meta.error.as_ref())
                            .map(|error| {
                                reason_line(
                                    tr(input.locale, "metadataError", &[("error", error)]),
                                    cx,
                                )
                            }),
                    )
                    .children(row.diagnostic.as_ref().map(|error| {
                        reason_line(format!("{}: {error}", tr0(input.locale, "reasonLabel")), cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(style::detail::SECTIONS_GAP))
                            .mt(px(style::detail::SECTIONS_TOP_MARGIN))
                            .children(page)
                            .children(sections),
                    ),
            );
        } else if let Some(pkg) = derived.open_package {
            let busy = snapshot.bundle_busy(&pkg.name);
            body = body.child(package_detail(
                pkg,
                snapshot,
                input.ledger,
                input.row_filters,
                input.row_filter_editors,
                input.version_disclosures,
                input.locale,
                busy,
                derived.back_to_more,
                derived.return_tab.clone(),
                &mut input.slots,
                dispatch.clone(),
                cx,
            ));
        } else if let View::Item { id } = &input.navigation.view
            && let Some(item) = input.ledger.items.iter().find(|item| &item.id == id)
        {
            body = body.child(item_detail(
                item,
                input.locale,
                &mut input.slots,
                dispatch.clone(),
                cx,
            ));
        }
    }

    if loaded && derived.installed_cards && derived.open_package.is_none() {
        let in_more = derived.shows_more_list;
        let mut installed = div()
            .flex()
            .flex_col()
            .gap(px(style::page::INSTALLED_PANEL_GAP));
        if in_more {
            let cards = lists
                .more
                .iter()
                .map(|pkg| {
                    package_card(
                        pkg,
                        input.locale,
                        snapshot.bundle_busy(&pkg.name),
                        snapshot.highlight.as_deref() == Some(pkg.name.as_str()),
                        version_update(snapshot.versions.get(&pkg.name)),
                        true,
                        dispatch.clone(),
                        cx,
                        input.slots.package_switch_overlays.remove(&pkg.name),
                    )
                })
                .collect::<Vec<_>>();
            installed = installed.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(style::cards::LIST_GAP))
                    .children(cards),
            );
        } else {
            let basics = input
                .ledger
                .items
                .iter()
                .map(|item| {
                    item_card(
                        item,
                        input
                            .slots
                            .item_summaries
                            .remove(&item.id)
                            .unwrap_or_default(),
                        input
                            .slots
                            .item_controls
                            .remove(&item.id)
                            .unwrap_or_default(),
                        input.locale,
                        dispatch.clone(),
                        cx,
                    )
                })
                .collect::<Vec<_>>();
            let ext_cards = lists
                .extensions
                .iter()
                .map(|pkg| {
                    package_card(
                        pkg,
                        input.locale,
                        snapshot.bundle_busy(&pkg.name),
                        snapshot.highlight.as_deref() == Some(pkg.name.as_str()),
                        version_update(snapshot.versions.get(&pkg.name)),
                        false,
                        dispatch.clone(),
                        cx,
                        input.slots.package_switch_overlays.remove(&pkg.name),
                    )
                })
                .collect::<Vec<_>>();
            let mine_cards = lists
                .mine
                .iter()
                .map(|pkg| {
                    let card = package_card(
                        pkg,
                        input.locale,
                        snapshot.bundle_busy(&pkg.name),
                        snapshot.highlight.as_deref() == Some(pkg.name.as_str()),
                        version_update(snapshot.versions.get(&pkg.name)),
                        false,
                        dispatch.clone(),
                        cx,
                        input.slots.package_switch_overlays.remove(&pkg.name),
                    );
                    #[cfg(feature = "test-support")]
                    if let Some(probe) = card_probe {
                        (probe.card_built)(&pkg.name);
                        return ProbedCard {
                            card,
                            name: pkg.name.clone(),
                            painted: probe.card_painted,
                        }
                        .into_any_element();
                    }
                    card
                })
                .collect::<Vec<_>>();
            if basics.is_empty()
                && ext_cards.is_empty()
                && mine_cards.is_empty()
                && snapshot.status != Status::Error
            {
                installed = installed.child(text(
                    tr0(input.locale, "empty"),
                    13.0,
                    20.0,
                    p.alias_label_tertiary,
                ));
            } else {
                if let Some(group) =
                    render_group("basic", tr0(input.locale, "basicTitle"), basics, None, cx)
                {
                    installed = installed.child(group);
                }
                let more_action = (!lists.more.is_empty()).then(|| {
                    (
                        tr0(input.locale, "moreAction"),
                        PageGesture::Navigate(View::More),
                        dispatch.clone(),
                    )
                });
                if let Some(group) = render_group(
                    "extensions",
                    tr0(input.locale, "extensionsTitle"),
                    ext_cards,
                    more_action,
                    cx,
                ) {
                    installed = installed.child(group);
                }
                if let Some(group) = render_group(
                    "bundles",
                    tr0(input.locale, "bundlesTitle"),
                    mine_cards,
                    None,
                    cx,
                ) {
                    installed = installed.child(group);
                }
            }
        }
        if snapshot.status == Status::Error && !refreshing {
            installed = installed.child(read_failure(
                input.locale,
                snapshot.refresh_status == crate::units::u153b::state::RefreshStatus::Failed,
                dispatch.clone(),
                cx,
            ));
        }
        body = body.child(installed);
    }

    if let Some(activated) = input.activated
        && derived.on_installed
        && !snapshot.install.open
        && let Some(children) = input.slots.bundle_activations.remove(activated)
    {
        body = body.child(div().children(children));
    }

    // Full width, so a card's highlight can reach past the column.
    let scroll_body = div()
        .id("plugin-page-body")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .w_full()
        .items_center()
        .px(px(inset))
        .when(derived.shows_more_list, |page| {
            page.pt(px(style::page::BODY_INITIAL_TOP_PADDING))
        })
        .pb(px(style::page::BODY_BOTTOM_PADDING))
        .overflow_y_scroll()
        .track_scroll(&input.scroll)
        .child(div().flex().flex_none().justify_center().w_full().child(body));
    let scroll_body = if let Some(scrollbar) = input.body_scrollbar {
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(scroll_body)
            .children(bar.take())
            .child(scrollbar)
            .into_any_element()
    } else {
        scroll_body.into_any_element()
    };
    let mut root = div()
        .id("plugin-manager-root")
        .flex()
        .flex_col()
        .relative()
        .items_center()
        .h_full()
        .w_full()
        .text_color(p.alias_label_primary)
        .children(more_head)
        .child(scroll_body)
        .children(bar);

    if snapshot.add_menu_open {
        let close_dispatch = dispatch.clone();
        root = root.on_click(move |_, window, cx| {
            emit(
                &close_dispatch,
                PageGesture::Manager(ManagerAction::CloseAddMenu),
                window,
                cx,
            );
        });
    }

    let viewport = (input.viewport_width, input.viewport_height);
    if snapshot.install.open {
        root = root.child(super::install_view::install_dialog(
            &snapshot.install,
            input.locale,
            viewport,
            input.install_spec_focused,
            input.install_guide_open,
            input.install_spec_editor.clone(),
            input.install_registry_editor.clone(),
            dispatch.clone(),
            cx,
        ));
    }

    if let Some(name) = &snapshot.confirm {
        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .child(button_sized(
                "confirm-uninstall-cancel",
                tr0(input.locale, "cancel"),
                false,
                ButtonSize::Medium,
                ButtonTone::Normal,
                true,
                PageGesture::Manager(ManagerAction::CancelConfirm),
                dispatch.clone(),
                cx,
            ))
            .child(button_sized(
                "confirm-uninstall-confirm",
                tr0(input.locale, "confirmUninstall"),
                true,
                ButtonSize::Medium,
                ButtonTone::Danger,
                true,
                PageGesture::Manager(ManagerAction::Confirm),
                dispatch.clone(),
                cx,
            ));
        root = root.child(modal_shell(
            "plugin-confirm-dialog",
            ModalShell {
                title: tr(input.locale, "confirmUninstallTitle", &[("name", name)]),
                description: Some(tr0(input.locale, "confirmUninstallDescription")),
                close_label: tr0(input.locale, "close"),
                dismissible: true,
                headless: false,
                width: 380.0,
                viewport,
            },
            None,
            Some(footer),
            PageGesture::Manager(ManagerAction::CancelConfirm),
            dispatch.clone(),
            cx,
        ));
    }

    if let Some(update) = &snapshot.update {
        let update_view = super::version_bridge::update(update);
        let update_dispatch =
            super::version_bridge::dispatch(update.package.clone(), dispatch.clone());
        let dialog = crate::units::u153c::versions::render_dialog(
            &update_view,
            &snapshot
                .packages
                .iter()
                .find(|pkg| pkg.name == update.package)
                .map(|pkg| display_package(pkg, |text| resolve_text(text, input.locale)).0)
                .unwrap_or_else(|| update.package.clone()),
            &super::version_bridge::VersionCopy {
                locale: input.locale,
            },
            &update_dispatch,
            cx,
        );
        root = root.child(modal_shell(
            "plugin-update-dialog",
            ModalShell {
                title: dialog.title,
                description: None,
                close_label: dialog.close_label,
                dismissible: dialog.dismissible,
                headless: false,
                width: dialog.max_width,
                viewport,
            },
            Some(dialog.body),
            Some(dialog.footer),
            PageGesture::Manager(ManagerAction::CloseUpdate),
            dispatch.clone(),
            cx,
        ));
    }

    root.into_any_element()
}
