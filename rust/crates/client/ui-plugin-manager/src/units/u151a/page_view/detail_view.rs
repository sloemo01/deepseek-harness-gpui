//! The page of one plugin: its head with the buttons and the preview, the tabs,
//! and the version information beside them.

use dsh_ui_prelude::gpui::ClipboardItem;

use super::super::{
    detail_copy::detail_text,
    detail_plan::{
        COLUMN_GAP, DetailGesture, DetailState, DetailTab, PREVIEW_BESIDE_FROM, RAIL_WIDTH, TabInputs, TabPlan,
        tab_plan,
    },
};
use super::*;

/// The chosen state of the plugin pages, and where a change of it goes.
pub struct DetailInput {
    pub state: DetailState,
    pub on: Rc<dyn Fn(DetailGesture, &mut Window, &mut App)>,
}

impl Default for DetailInput {
    fn default() -> Self {
        Self {
            state: DetailState::default(),
            on: Rc::new(|_, _, _| {}),
        }
    }
}

const ICON_BOX: f32 = 48.0;
const ACTION_HEIGHT: f32 = 36.0;
const TABS_TOP: f32 = 56.0;
const PREVIEW_STACKED_GAP: f32 = 24.0;

/// Which part of the page a section belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Overview,
    Settings,
    Information,
    /// Under the tabs, whichever is chosen.
    Below,
}

pub(super) fn place(kind: DetailSectionKind) -> Place {
    match kind {
        DetailSectionKind::Document => Place::Overview,
        DetailSectionKind::BundleConfig | DetailSectionKind::Settings | DetailSectionKind::Rows => Place::Settings,
        DetailSectionKind::Versions | DetailSectionKind::Source => Place::Information,
        DetailSectionKind::Contributed => Place::Below,
    }
}

/// The width of the page's column: as it was laid out, or a first guess.
fn page_width(input: &PageInput<'_>) -> f32 {
    let measured = input.detail.state.width.get();
    if measured > 0.0 {
        return measured;
    }
    let inset = style::page_inline_inset(input.viewport_width);
    if input.viewport_width < super::mine_view::ONE_COLUMN_BELOW {
        (input.viewport_width - 2.0 * inset).min(style::page::CONTENT_MAX_WIDTH)
    } else {
        (input.viewport_width - input.mine.width - 80.0).min(style::page::CONTENT_MAX_WIDTH)
    }
}

fn pressable(
    element: Div,
    id: ElementId,
    on_press: Rc<dyn Fn(&mut Window, &mut App)>,
    cx: &App,
) -> gpui::Stateful<Div> {
    let key = on_press.clone();
    element
        .id(id)
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_press(window, cx))
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                key(window, cx);
            }
        })
}

fn send(
    on: &Rc<dyn Fn(DetailGesture, &mut Window, &mut App)>,
    gesture: DetailGesture,
) -> Rc<dyn Fn(&mut Window, &mut App)> {
    let on = on.clone();
    Rc::new(move |window, cx| on(gesture.clone(), window, cx))
}

/// What stands at the top of a plugin's page.
pub struct Head {
    pub icon: AnyElement,
    pub title: String,
    pub tags: Vec<AnyElement>,
    /// Keeps the name in the first column even without a picture beside it, as
    /// the pages of the app's own entries do.
    pub narrow: bool,
    pub description: Vec<AnyElement>,
    pub notice: Option<AnyElement>,
    pub actions: Vec<AnyElement>,
    /// The picture and its width over its height.
    pub preview: Option<(AnyElement, f32)>,
}

pub fn head(head: Head, width: f32, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let columns = width >= PREVIEW_BESIDE_FROM;
    let beside = head.preview.is_some() && columns;
    let identity_width = if columns && (head.narrow || head.preview.is_some()) {
        ((width - COLUMN_GAP) * 0.36).max(260.0)
    } else {
        width
    };
    // Without a description the buttons stand further from the name.
    let actions_gap = if head.description.is_empty() { 24.0 } else { 16.0 };
    let identity = div()
        .debug_selector(|| "plugin-detail-identity".into())
        .flex()
        .flex_col()
        .flex_none()
        .min_w_0()
        // In pixels, since the layout engine tries a share of the page at no width
        // too, and the page then keeps the height that the description has there.
        .w(px(identity_width))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(ICON_BOX))
                .mb(px(14.0))
                .rounded(px(radius::MD))
                .bg(p.alias_bg_layer_2)
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
                .text_color(p.alias_label_secondary)
                .child(head.icon),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(head.title, 22.0, 30.0, p.alias_label_primary)
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_normal()
                        .max_w(px(identity_width)),
                )
                .children(head.tags),
        )
        .when(!head.description.is_empty(), |column| {
            column.child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(8.0))
                    .text_size(px(14.0))
                    .line_height(px(24.0))
                    .text_color(p.alias_label_secondary)
                    .whitespace_normal()
                    .children(head.description),
            )
        })
        .children(head.notice.map(|notice| div().mt(px(16.0)).child(notice)))
        .when(!head.actions.is_empty(), |column| {
            column.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .mt(px(actions_gap))
                    .children(head.actions),
            )
        });
    let preview = head.preview.map(|(picture, ratio)| {
        let stage_width = if beside {
            width - COLUMN_GAP - identity_width
        } else {
            width
        };
        let stage_height = stage_width * 9.0 / 16.0;
        let picture_width = stage_width.min(stage_height * ratio);
        div()
            .debug_selector(|| "plugin-detail-preview".into())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(stage_width))
            .h(px(stage_height))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .bg(p.alias_bg_layer_1)
            .child(
                div()
                    .flex_none()
                    .w(px(picture_width))
                    .h(px(picture_width / ratio))
                    .child(picture),
            )
    });
    div()
        .flex()
        .w_full()
        .when(beside, |row| row.items_start().gap(px(COLUMN_GAP)))
        .when(!beside, |column| column.flex_col().gap(px(PREVIEW_STACKED_GAP)))
        .child(identity)
        .children(preview)
        .into_any_element()
}

fn head_artwork(source: Option<&str>, fallback: PluginArtworkKind) -> AnyElement {
    let size = CARD_ARTWORK_SIZE;
    match source {
        Some(source) if source.starts_with("data:") => embedded_artwork(source)
            .map(|image| gpui::img(Arc::new(image)).size(px(size)))
            .unwrap_or_else(|| plugin_artwork_image(fallback, Some(size))),
        Some(source) => gpui::img(SharedString::from(source.to_owned())).size(px(size)),
        None => plugin_artwork_image(fallback, Some(size)),
    }
    .into_any_element()
}

/// The page's top: the crumb back to a contributed tab, then the head.
fn page_top(back: Option<PageGesture>, locale: Locale, dispatch: Dispatch, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .pt(px(style::detail::TOP_INSET))
        .children(back.map(|back| {
            div()
                .mb(px(style::detail::HEAD_TOP_MARGIN))
                .child(crumb(tr0(locale, "crumbRoot"), back, dispatch, cx))
        }))
}

/// An error of the plugin, with what the Host said behind "View details".
fn error_notice(pkg: &PackageView, input: &PageInput<'_>, cx: &App) -> Option<AnyElement> {
    use crate::units::u153b::protocol::ErrorCode;

    let error = pkg.error.as_ref()?;
    let locale = input.locale;
    let p = cx.theme().palette;
    let full = management_text(
        error.code,
        error.diagnostic.as_deref(),
        &error.incompatible,
        &error.platforms,
        false,
        &|key, params| tr(locale, key, params),
    );
    let (summary, details) = match error.code {
        ErrorCode::IncompatibleVersion => (detail_text(locale, "errorVersion").to_owned(), Some(full)),
        ErrorCode::OperationError => (detail_text(locale, "errorRead").to_owned(), Some(full)),
        ErrorCode::NotBundle => (detail_text(locale, "errorBundle").to_owned(), None),
        _ => (full, None),
    };
    let open = input.detail.state.error.as_deref() == Some(pkg.name.as_str());
    let toggle = details.is_some().then(|| {
        let name = pkg.name.clone();
        pressable(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(6.0))
                .rounded(px(radius::SM))
                .text_size(px(12.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_secondary)
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(detail_text(locale, if open { "hideDetails" } else { "viewDetails" }))
                .child(dsh_ui_prelude::icons::disclosure(
                    "plugin-detail-error-chevron",
                    open,
                    14.0,
                )),
            ElementId::Name("plugin-detail-error-toggle".into()),
            send(&input.detail.on, DetailGesture::ToggleError(name)),
            cx,
        )
        .debug_selector(|| "plugin-detail-error-toggle".into())
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .child(icon("warning-outline").size(16.0).color(p.alias_state_error_primary))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_primary)
                            .whitespace_normal()
                            .child(summary),
                    ),
            )
            .children(toggle.map(|toggle| div().flex().child(toggle)))
            .children(
                details
                    .filter(|_| open)
                    .map(|details| text(details, 12.0, 18.0, p.alias_label_secondary).whitespace_normal()),
            )
            .into_any_element(),
    )
}

/// The "…" button and its menu, which holds "Uninstall".
fn more_menu(pkg: &PackageView, busy: bool, input: &PageInput<'_>, dispatch: Dispatch, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let locale = input.locale;
    let open = input.detail.state.menu.as_deref() == Some(pkg.name.as_str());
    let allowed = !busy && pkg.removable && pkg.read_only_reason.is_none();
    let button = pressable(
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(ACTION_HEIGHT))
            .rounded(px(radius::MD))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(icon("ellipsis-outline").size(16.0).color(p.alias_label_primary))
            .child(hint(
                "plugin-detail-more-hint",
                detail_text(locale, "more"),
                Side::Bottom,
            )),
        ElementId::Name("plugin-detail-more".into()),
        send(&input.detail.on, DetailGesture::ToggleMenu(pkg.name.clone())),
        cx,
    )
    .debug_selector(|| "plugin-detail-more".into());
    let escape = input.detail.on.clone();
    let name = pkg.name.clone();
    let menu = open.then(|| {
        let item = clickable(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .h(px(32.0))
                .px(px(8.0))
                .rounded(px(radius::MD))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_state_error_primary)
                .when(allowed, |row| {
                    row.hover(move |style| style.bg(p.alias_interactive_bg_hover))
                })
                .child(icon("trash-outline").size(14.0).color(p.alias_state_error_primary))
                .child(tr0(locale, "uninstall")),
            ElementId::Name(SharedString::from(format!("uninstall-{}", pkg.name))),
            allowed,
            PageGesture::Manager(ManagerAction::Uninstall(pkg.name.clone())),
            dispatch,
            cx,
        )
        .debug_selector(|| "plugin-detail-uninstall".into());
        deferred(dsh_ui_prelude::surface::surface(
            "plugin-detail-menu",
            dsh_ui_prelude::surface::From::Pointer,
            div()
                .absolute()
                .left_0()
                .top_full()
                .mt(px(4.0))
                .w(px(200.0))
                .p(px(4.0))
                .rounded(px(radius::LG))
                .backdrop_filter(px(40.0), 1.5)
                .bg(p.alias_bg_layer_1)
                .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                .occlude()
                .flex()
                .flex_col()
                .child(item),
        ))
        .with_priority(100)
    });
    div()
        .id("plugin-detail-more-group")
        .relative()
        .flex()
        .flex_none()
        // The page's click closes the menu; a click on its button must not.
        .on_click(|_, _, cx| cx.stop_propagation())
        .on_key_down(move |event, window, cx| {
            let gesture = match event.keystroke.key.as_str() {
                "escape" if open => DetailGesture::CloseMenu,
                "down" if !open => DetailGesture::ToggleMenu(name.clone()),
                _ => return,
            };
            window.prevent_default();
            cx.stop_propagation();
            escape(gesture, window, cx);
        })
        .child(button)
        .children(menu)
        .into_any_element()
}

/// Whether the Host has this bundle to install and the profile does not.
fn needs_install(pkg: &PackageView) -> bool {
    !pkg.installed && pkg.availability == Availability::Missing && pkg.install_target.is_some()
}

/// Update, install, enable and uninstall, in that order.
fn package_actions(pkg: &PackageView, input: &mut PageInput<'_>, dispatch: Dispatch, cx: &App) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    let locale = input.locale;
    let busy = input.snapshot.bundle_busy(&pkg.name);
    let newer = version_update(input.snapshot.versions.get(&pkg.name));
    let install = needs_install(pkg);
    let update = update_available(pkg);
    // Only the first thing to do is filled.
    let enable_primary = !install && !update && newer.is_none() && !pkg.enabled;
    let mut actions = Vec::new();
    if update {
        actions.push(icon_text_button(
            ElementId::Name(SharedString::from(format!("update-{}", pkg.name))),
            "refresh-outline",
            tr0(locale, "update"),
            newer.is_none(),
            ButtonSize::Medium,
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
            ButtonSize::Medium,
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
    if install {
        actions.push(icon_text_button(
            ElementId::Name(SharedString::from(format!("install-{}", pkg.name))),
            "download-outline",
            detail_text(locale, "install").to_owned(),
            true,
            ButtonSize::Medium,
            ButtonTone::Normal,
            !busy && pkg.read_only_reason.is_none(),
            PageGesture::Manager(ManagerAction::UpdateCatalog(pkg.name.clone())),
            dispatch.clone(),
            cx,
        ));
    }
    let uninstall = pkg.installed || pkg.removable;
    // A broken plugin from elsewhere shows "Uninstall" itself.
    let direct = pkg.error.is_some()
        && pkg.installed
        && pkg.removable
        && pkg.read_only_reason.is_none()
        && !pkg.official
        && pkg.availability != Availability::Installation
        && pkg.install_target.is_none();
    if (!install || pkg.enabled) && (!direct || pkg.enabled) {
        let button = enable_toggle_button(
            ElementId::Name(SharedString::from(format!("enable-{}", pkg.name))),
            SharedString::from(format!("package-progress-{}", pkg.name)),
            pkg.enabled,
            enable_primary,
            busy,
            !can_switch(pkg, busy),
            locale,
            pressed(
                PageGesture::Manager(ManagerAction::SetEnabled {
                    package: pkg.name.clone(),
                    enabled: !pkg.enabled,
                }),
                dispatch.clone(),
            ),
            cx,
        );
        actions.push(
            div()
                .debug_selector(|| "plugin-detail-enable".into())
                .relative()
                .flex()
                .child(button)
                .children(input.slots.package_switch_overlays.remove(&pkg.name))
                .into_any_element(),
        );
    }
    if direct {
        actions.push(icon_text_button(
            ElementId::Name(SharedString::from(format!("uninstall-{}", pkg.name))),
            "trash-outline",
            tr0(locale, "uninstall"),
            false,
            ButtonSize::Medium,
            ButtonTone::Danger,
            !busy,
            PageGesture::Manager(ManagerAction::Uninstall(pkg.name.clone())),
            dispatch,
            cx,
        ));
    } else if uninstall {
        actions.push(more_menu(pkg, busy, input, dispatch, cx));
    }
    actions.extend(input.slots.detail_actions.remove(&pkg.name).unwrap_or_default());
    actions
}

fn tab_bar(name: &str, plan: &TabPlan, input: &PageInput<'_>, cx: &App) -> Option<AnyElement> {
    if plan.tabs.is_empty() {
        return None;
    }
    let p = cx.theme().palette;
    let locale = input.locale;
    Some(
        div()
            .flex()
            .flex_wrap()
            .w_full()
            .gap_x(px(28.0))
            .mt(px(TABS_TOP))
            .border_b(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .children(plan.tabs.iter().map(|&tab| {
                let (key, id) = match tab {
                    DetailTab::Settings => ("settings", "plugin-detail-tab-settings"),
                    DetailTab::Overview => ("overview", "plugin-detail-tab-overview"),
                    DetailTab::Information => ("information", "plugin-detail-tab-information"),
                };
                let active = plan.selected == Some(tab);
                pressable(
                    div()
                        .flex()
                        .items_center()
                        .h(px(38.0))
                        .pb(px(10.0))
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .border_b(px(2.0))
                        .border_color(if active {
                            Hsla::from(p.alias_label_primary)
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if active {
                            p.alias_label_primary
                        } else {
                            p.alias_label_secondary
                        })
                        .when(active, |el| el.font_weight(FontWeight::MEDIUM))
                        .hover(move |style| style.text_color(p.alias_label_primary))
                        .child(detail_text(locale, key)),
                    ElementId::Name(id.into()),
                    send(&input.detail.on, DetailGesture::Tab(name.to_owned(), tab)),
                    cx,
                )
                .debug_selector(move || id.into())
            }))
            .into_any_element(),
    )
}

pub(super) fn package_page(
    pkg: &PackageView,
    input: &mut PageInput<'_>,
    return_tab: Option<String>,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let locale = input.locale;
    let snapshot = input.snapshot;
    let ledger = input.ledger;
    let width = page_width(input);
    let busy = snapshot.bundle_busy(&pkg.name);
    let (title, description, beta) = display_package(pkg, |text| resolve_text(text, locale));
    let status = package_status(pkg);
    let newer = version_update(snapshot.versions.get(&pkg.name));

    let mut tags = Vec::new();
    if let Some(version) = &pkg.version {
        // Oracle `.versionTag`: tabular numerals.
        let mut font = dsh_ui_prelude::gpui::font(cx.theme().typography.text_family.clone());
        font.features = dsh_ui_prelude::gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
        tags.push(
            div()
                .flex_none()
                .font(font)
                .flex()
                .items_center()
                .h(px(19.0))
                .px(px(8.0))
                .rounded_full()
                .bg(cx.theme().palette.alias_bg_module_platform)
                .text_size(px(11.0))
                .line_height(px(17.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(tr(locale, "versionTag", &[("version", version)]))
                .into_any_element(),
        );
    }
    if beta {
        tags.push(tag(tr0(locale, "statusBeta"), Some(p.alias_state_business_primary), cx));
    }
    tags.extend(status_tag(status, locale, cx));
    if pkg.availability == Availability::Missing {
        let key = if pkg.installed {
            "statusMissingFiles"
        } else {
            "statusNotInstalled"
        };
        tags.push(tag(tr0(locale, key), None, cx));
    }
    if update_available(pkg) || newer.is_some() {
        tags.push(tag(
            tr0(locale, "statusUpdateAvailable"),
            Some(p.alias_state_business_primary),
            cx,
        ));
    }
    tags.extend(input.slots.detail_badges.remove(&pkg.name).unwrap_or_default());

    let notice = error_notice(pkg, input, cx);
    let actions = package_actions(pkg, input, dispatch.clone(), cx);
    let preview = input.slots.preview.take();
    let head_element = head(
        Head {
            icon: head_artwork(
                pkg.meta.as_ref().and_then(|meta| meta.icon.as_deref()),
                PluginArtworkKind::Default,
            ),
            title,
            tags,
            narrow: false,
            description: description
                .into_iter()
                .map(|description| div().child(description).into_any_element())
                .collect(),
            notice,
            actions,
            preview,
        },
        width,
        cx,
    );

    let documents = input.slots.bundle_documents.remove(&pkg.name).unwrap_or_default();
    let bundle_configs = if ledger.bundles.contains(&pkg.name) {
        input.slots.bundle_configs.remove(&pkg.name).unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut settings_sections = Vec::new();
    for section in ledger
        .sections
        .iter()
        .filter(|s| s.module.as_deref() == Some(pkg.name.as_str()))
    {
        settings_sections.extend(input.slots.settings_sections.remove(&section.id).unwrap_or_default());
    }
    let contributions = input.slots.detail_sections.remove(&pkg.name).unwrap_or_default();
    let kinds = detail_section_plan(DetailSectionInputs {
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
    let has_rows = kinds.contains(&DetailSectionKind::Rows);
    let has_forms = !bundle_configs.is_empty() || !settings_sections.is_empty();
    let plan = tab_plan(TabInputs {
        width,
        has_files: pkg.availability != Availability::Missing,
        has_forms,
        has_overview: !documents.is_empty(),
        has_information: kinds.iter().any(|&kind| place(kind) == Place::Information),
        chosen: input.detail.state.tabs.get(&pkg.name).copied(),
    });
    let tabs = tab_bar(&pkg.name, &plan, input, cx);

    let settings = plan.selected == Some(DetailTab::Settings);
    let column = || div().flex().flex_col().w_full().gap(px(style::detail::SECTIONS_GAP));
    let mut main = div().flex().flex_col().flex_1().min_w_0();
    if has_forms {
        // The forms stay in the page while another tab is chosen, so that a
        // plugin's own surface keeps what was typed into it.
        let forms = column().children(bundle_configs).children(settings_sections);
        main = main.child(if settings {
            div().w_full().mb(px(style::detail::SECTIONS_GAP)).child(forms)
        } else {
            div().w_full().overflow_hidden().max_h(px(0.0)).child(forms)
        });
    }
    if settings {
        if has_rows {
            let key = pkg.name.clone();
            // A line parts the list from what stands above it. The forms
            // bring their own distance.
            let part = div()
                .debug_selector(|| "plugin-detail-components".into())
                .w_full()
                .pt(px(style::detail::SECTIONS_GAP))
                .border_t(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
                .when(!has_forms, |part| part.mt(px(style::detail::SECTIONS_GAP)));
            main = main.child(part.child(rows_section(
                pkg,
                &pkg.rows,
                input.row_filters.get(&key).map(String::as_str),
                input.row_filter_editors.get(&key).cloned(),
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
                    ledger.rows.contains(&row_config_key(&pkg.name, &row.declared.row_id))
                        || ledger
                            .sections
                            .iter()
                            .any(|s| s.module.as_deref() == Some(row.declared.module_name.as_str()))
                },
                dispatch.clone(),
                cx,
            )));
        } else if !has_forms {
            main = main.child(
                text(detail_text(locale, "noSettings"), 13.0, 22.0, p.alias_label_secondary).whitespace_normal(),
            );
        }
    }
    if plan.selected == Some(DetailTab::Overview) {
        main = main.child(column().children(documents));
    }

    let mut information = (plan.rail || plan.selected == Some(DetailTab::Information)).then(|| {
        let mut facts = column().gap(px(20.0));
        // In pixels: a share of the page is tried at no width too, where a long
        // package name takes a line per character.
        let facts_width = if plan.rail { RAIL_WIDTH } else { width };
        for &kind in &kinds {
            match kind {
                DetailSectionKind::Versions => {
                    // A registry bundle's page mounts the list before its check answers, as
                    // the section does on mount; the Host reports a check once it starts.
                    let check = snapshot.versions.get(&pkg.name).map_or(
                        crate::units::u153c::versions::Check::Checking,
                        super::super::version_bridge::check,
                    );
                    let disclosure = input
                        .version_disclosures
                        .get(&pkg.name)
                        .map_or_else(Default::default, |state| crate::units::u153c::versions::Disclosure {
                            open: state.open,
                            prereleases: state.prereleases,
                        });
                    let version_dispatch = super::super::version_bridge::dispatch(pkg.name.clone(), dispatch.clone());
                    facts = facts.child(crate::units::u153c::versions::render_section(
                        &check,
                        &disclosure,
                        busy,
                        &super::super::version_bridge::VersionCopy { locale },
                        &version_dispatch,
                        cx,
                    ));
                }
                DetailSectionKind::Source => {
                    let titled = !kinds.contains(&DetailSectionKind::Versions);
                    facts = facts.children(source_section(pkg, titled, facts_width, locale, cx));
                }
                _ => {}
            }
        }
        facts.debug_selector(|| "plugin-detail-information".into())
    });
    // Without room beside the tabs it is a tab's content.
    if plan.selected == Some(DetailTab::Information) {
        main = main.children(information.take());
    }

    page_top(return_tab.map(PageGesture::Tab), locale, dispatch.clone(), cx)
        .child(head_element)
        .children(
            pkg.meta
                .as_ref()
                .and_then(|meta| meta.error.as_ref())
                .map(|error| reason_line(tr(locale, "metadataError", &[("error", error)]), cx)),
        )
        .children(pkg.read_only_reason.map(|reason| {
            use crate::units::u153b::protocol::{ErrorCode, ReadOnlyReason};
            let code = match reason {
                ReadOnlyReason::ManagementRequired => ErrorCode::ManagementRequired,
                ReadOnlyReason::Unaddressable => ErrorCode::Unaddressable,
            };
            reason_line(
                management_text(code, None, &[], &[], false, &|key, params| tr(locale, key, params)),
                cx,
            )
        }))
        .children(tabs)
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(COLUMN_GAP))
                .w_full()
                .mt(px(style::detail::SECTIONS_TOP_MARGIN))
                .child(main)
                .children(information.map(|rail| div().flex_none().w(px(RAIL_WIDTH)).child(rail))),
        )
        .when(!contributions.is_empty(), |page| {
            page.child(
                column()
                    .mt(px(style::detail::SECTIONS_TOP_MARGIN))
                    .children(contributions),
            )
        })
        .into_any_element()
}

/// The page of one of the app's own entries, such as "Shell".
pub(super) fn item_page(item: &OfficialItem, input: &mut PageInput<'_>, dispatch: Dispatch, cx: &App) -> AnyElement {
    let width = page_width(input);
    let locale = input.locale;
    let subject = format!("item:{}", item.id);
    let slots = &mut input.slots;
    let mut actions = slots.item_controls.remove(&item.id).unwrap_or_default();
    actions.extend(slots.detail_actions.remove(&subject).unwrap_or_default());
    let description = slots.item_summaries.remove(&item.id).unwrap_or_default();
    let page = slots.item_pages.remove(&item.id).unwrap_or_default();
    let tags = slots.detail_badges.remove(&subject).unwrap_or_default();
    let sections = slots.detail_sections.remove(&subject).unwrap_or_default();
    let preview = slots.preview.take();
    let head_element = head(
        Head {
            icon: head_artwork(item.icon.as_deref(), item_artwork_kind(&item.id)),
            title: item.label.clone(),
            tags,
            narrow: true,
            description,
            notice: None,
            actions,
            preview,
        },
        width,
        cx,
    );
    page_top(None, locale, dispatch, cx)
        .child(head_element)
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

/// The dialog behind a failed action's "View details".
pub(super) fn failure_dialog(input: &PageInput<'_>, viewport: (f32, f32), cx: &App) -> Option<AnyElement> {
    let failure = input.detail.state.failure.clone()?;
    let locale = input.locale;
    let p = cx.theme().palette;
    let copied = failure.text.clone();
    let button = |id: &'static str, label: String, on_press: Rc<dyn Fn(&mut Window, &mut App)>| {
        pressable(
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(ACTION_HEIGHT))
                .px(px(14.0))
                .rounded(px(radius::MD))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
                .text_size(px(14.0))
                .line_height(px(22.0))
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(label),
            ElementId::Name(id.into()),
            on_press,
            cx,
        )
        .debug_selector(move || id.into())
    };
    let footer = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .child(button(
            "plugin-failure-copy",
            detail_text(locale, "copy").to_owned(),
            Rc::new(move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))),
        ))
        .child(button(
            "plugin-failure-close",
            tr0(locale, "close"),
            send(&input.detail.on, DetailGesture::CloseFailure),
        ));
    let body = div().child(text(failure.text, 13.0, 20.0, p.alias_label_secondary).whitespace_normal());
    let on = input.detail.on.clone();
    let props = ModalProps {
        title: failure.title,
        close_label: Some(tr0(locale, "close")),
        width: Some(440.0),
        max_height: Some(viewport.1 * 0.8),
        ..ModalProps::default()
    };
    let close: UiAction = Rc::new(move |window, cx| on(DetailGesture::CloseFailure, window, cx));
    let card = modal(
        &props,
        Some(body.into_any_element()),
        Some(footer.into_any_element()),
        close,
        cx,
    );
    Some(
        deferred(
            anchored().position(point(px(0.0), px(0.0))).child(
                div()
                    .id("plugin-failure-dialog")
                    .relative()
                    .w(px(viewport.0))
                    .h(px(viewport.1))
                    .child(card),
            ),
        )
        .with_priority(1000)
        .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_of_a_plugin_has_its_place_on_the_page() {
        use DetailSectionKind as Kind;
        for (kind, expected) in [
            (Kind::Document, Place::Overview),
            (Kind::BundleConfig, Place::Settings),
            (Kind::Settings, Place::Settings),
            (Kind::Rows, Place::Settings),
            (Kind::Versions, Place::Information),
            (Kind::Source, Place::Information),
            (Kind::Contributed, Place::Below),
        ] {
            assert_eq!(place(kind), expected, "{kind:?}");
        }
    }

    #[test]
    fn the_components_count_only_how_many_there_are() {
        let row = PackageRow {
            declared: crate::units::u153b::protocol::BundleRow {
                entry_id: None,
                row_id: "row".into(),
                module_name: "module".into(),
                meta: None,
            },
            enabled: false,
            phase: None,
            diagnostic: None,
            read_only_reason: None,
        };
        let t = |key: &str, args: &[(&str, &str)]| format!("{key} {}", args[0].1);
        assert_eq!(parts_summary(&[row], &t), "partsCountTotal 1");
    }
}
