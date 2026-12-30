//! "My plugins": the left column with its search, and the columns around it.

use std::collections::BTreeSet;

use super::super::{
    mine_copy::mine_text,
    mine_model::{self, Entry, Group, GroupId, Line, MineSection, SectionGesture, SectionRow},
    page_model::ListDerivation,
};
use super::*;

/// What the person did in the left column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MineGesture {
    ToggleGroup(GroupId),
    ClearSearch,
    /// The pointer went down on the column's edge, at this window position.
    ResizeStart(f32),
    ResizeMove(f32),
    ResizeEnd,
    /// An arrow, Home or End key on the edge asked for this width.
    Resize(f32),
}

/// The left column's state, owned by the composition layer.
pub struct MineInput {
    pub width: f32,
    pub expanded: BTreeSet<GroupId>,
    pub query: String,
    pub search: Option<Entity<ComposerInput>>,
    pub scroll: gpui::ScrollHandle,
    pub scrollbar: Option<AnyElement>,
    pub resizing: bool,
    pub on: Rc<dyn Fn(MineGesture, &mut Window, &mut App)>,
    /// Connectors and MCP servers, while their bundle runs.
    pub section: Option<MineSection>,
    /// The right column's page for a row of the section that has no package page.
    pub detail: Option<AnyElement>,
}

impl Default for MineInput {
    fn default() -> Self {
        Self {
            width: mine_model::SIDEBAR_MIN,
            expanded: BTreeSet::new(),
            query: String::new(),
            search: None,
            scroll: Default::default(),
            scrollbar: None,
            resizing: false,
            on: Rc::new(|_, _, _| {}),
            section: None,
            detail: None,
        }
    }
}

/// Windows narrower than this show the list or the plugin, not both.
pub(super) const ONE_COLUMN_BELOW: f32 = 768.0;
/// Space between the columns, and the widest the two are together.
pub(super) const COLUMN_GAP: f32 = 32.0;

/// Everything the column reads from the page.
pub(super) struct Column<'a, 'b> {
    pub input: &'b mut PageInput<'a>,
    pub lists: &'b ListDerivation<'a>,
    pub dispatch: Dispatch,
}

/// The left column. `fill` gives it the whole width, as in a narrow window.
pub(super) fn sidebar(column: Column<'_, '_>, fill: bool, cx: &App) -> AnyElement {
    let Column { input, lists, dispatch } = column;
    let p = cx.theme().palette;
    let locale = input.locale;
    let snapshot = input.snapshot;
    let loaded = matches!(snapshot.status, Status::Ready | Status::Error);
    let width = input.mine.width;
    // Out of `input`, so that its rows can be borrowed while others are built.
    let section = input.mine.section.take();

    let note = |content: String| {
        div()
            .px(px(6.0))
            .pb(px(8.0))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_tertiary)
            .whitespace_normal()
            .child(content)
    };
    let mut list = div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .px(px(if fill { 0.0 } else { 6.0 }));
    if !loaded {
        list = if snapshot.status == Status::Loading {
            list.child(column_skeleton(input.animate_loading, cx))
        } else {
            list.pt(px(mine_model::LIST_TOP))
                .child(note(tr0(locale, "unavailable")))
        };
    } else {
        let owned = section.as_ref().map_or(&[][..], |section| &section.owned);
        let lists = mine_model::without(lists, owned);
        let mut groups = mine_model::groups(
            &lists,
            &input.ledger.items,
            &input.navigation.view,
            &input.mine.expanded,
            &input.mine.query,
            |text| resolve_text(text, locale),
        );
        if let Some(section) = &section {
            mine_model::add_section(
                &mut groups,
                &section.rows,
                &input.navigation.view,
                &input.mine.expanded,
                &input.mine.query,
            );
        }
        if snapshot.status == Status::Error && snapshot.refresh_progress.is_none() {
            list = list.child(div().pt(px(mine_model::LIST_TOP)).child(read_failure(
                locale,
                snapshot.refresh_status == crate::units::u153b::state::RefreshStatus::Failed,
                dispatch.clone(),
                cx,
            )));
        }
        if groups.is_empty() {
            if !input.mine.query.trim().is_empty() {
                list = list
                    .pt(px(mine_model::LIST_TOP))
                    .child(note(mine_text(locale, "searchEmpty").into()));
            } else if snapshot.status != Status::Error {
                list = list.pt(px(mine_model::LIST_TOP)).child(note(tr0(locale, "empty")));
            }
        } else {
            let lines = mine_model::lines(&groups);
            let shown = f32::from(input.mine.scroll.bounds().size.height);
            let view_height = if shown > 0.0 { shown } else { input.viewport_height };
            let scrolled = -f32::from(input.mine.scroll.offset().y);
            let (range, above, below) = mine_model::visible(&lines, scrolled, view_height);
            list = list.child(div().flex_none().h(px(above)));
            for line in &lines[range] {
                list = list.child(match *line {
                    Line::Space(height) => div().flex_none().h(px(height)).into_any_element(),
                    Line::Title(group) => match (&section, groups[group].id) {
                        (Some(section), GroupId::Connectors) => section_title(section, cx),
                        _ => group_title(&groups[group], locale, cx),
                    },
                    Line::Row(group, row) => match (&section, groups[group].entries[row]) {
                        (Some(section), Entry::Section(row)) => {
                            section_row(row, section, input, dispatch.clone(), cx)
                        }
                        (_, entry) => entry_row(entry, input, dispatch.clone(), cx),
                    },
                    Line::More(group) => more_button(&groups[group], locale, input.mine.on.clone(), cx),
                });
            }
            list = list.child(div().flex_none().h(px(below)));
        }
    }

    let scroller = div()
        .id("plugin-mine-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .track_scroll(&input.mine.scroll)
        .child(list);
    let mut column = div()
        .debug_selector(|| "plugin-mine-column".into())
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .child(search_field(input, cx))
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(scroller)
                .children(input.mine.scrollbar.take()),
        );
    column = if fill {
        column.w_full().flex_1()
    } else {
        column
            .flex_none()
            .h_full()
            .w(px(width))
            .border_r(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .child(resize_edge(
                width,
                input.mine.resizing,
                locale,
                input.mine.on.clone(),
                cx,
            ))
    };
    column.into_any_element()
}

fn search_field(input: &PageInput<'_>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let locale = input.locale;
    let typed = !input.mine.query.is_empty();
    let escape = input.mine.on.clone();
    let clear = input.mine.on.clone();
    let clear_key = input.mine.on.clone();
    div()
        .flex_none()
        .w_full()
        .py(px(14.0))
        .px(px(4.0))
        .child(
            div()
                .debug_selector(|| "plugin-mine-search".into())
                .flex()
                .items_center()
                .w_full()
                .h(px(32.0))
                .pr(px(4.0))
                .rounded(px(radius::MD))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .on_key_down(move |event, window, cx| {
                    if typed && event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        escape(MineGesture::ClearSearch, window, cx);
                    }
                })
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .child(icon("search-outline").size(12.0).color(p.alias_label_caption)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_primary)
                        .child(match &input.mine.search {
                            Some(editor) => editor.clone().into_any_element(),
                            None => div()
                                .text_color(p.alias_label_tertiary)
                                .child(mine_text(locale, "search"))
                                .into_any_element(),
                        }),
                )
                .when(typed, |field| {
                    field.child(
                        div()
                            .id("plugin-mine-search-clear")
                            .focusable()
                            .tab_index(0)
                            .focus_ring(cx)
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .child(icon("close-fill").size(12.0).color(p.alias_label_secondary))
                            .child(hint(
                                "plugin-mine-search-clear-hint",
                                mine_text(locale, "searchClear"),
                                Side::Bottom,
                            ))
                            .on_click(move |_, window, cx| clear(MineGesture::ClearSearch, window, cx))
                            .on_key_down(move |event, window, cx| {
                                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                    cx.stop_propagation();
                                    clear_key(MineGesture::ClearSearch, window, cx);
                                }
                            }),
                    )
                }),
        )
        .into_any_element()
}

/// The 8px strip on the column's right edge.
fn resize_edge(
    width: f32,
    resizing: bool,
    locale: Locale,
    on: Rc<dyn Fn(MineGesture, &mut Window, &mut App)>,
    cx: &App,
) -> AnyElement {
    let down = on.clone();
    let keys = on.clone();
    div()
        .id("plugin-mine-resize")
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .absolute()
        .right(px(-4.0))
        .top_0()
        .bottom_0()
        .w(px(8.0))
        .cursor_col_resize()
        .occlude()
        .child(hint("plugin-mine-resize-hint", mine_text(locale, "resize"), Side::Bottom).delay(800))
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            cx.stop_propagation();
            down(MineGesture::ResizeStart(f32::from(event.position.x)), window, cx);
        })
        .on_key_down(move |event, window, cx| {
            let next = match event.keystroke.key.as_str() {
                "left" => width - mine_model::SIDEBAR_STEP,
                "right" => width + mine_model::SIDEBAR_STEP,
                "home" => mine_model::SIDEBAR_MIN,
                "end" => mine_model::SIDEBAR_MAX,
                _ => return,
            };
            cx.stop_propagation();
            keys(MineGesture::Resize(next), window, cx);
        })
        .when(resizing, |edge| {
            edge.child(
                canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        let moved = on.clone();
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, window, cx| {
                            moved(MineGesture::ResizeMove(f32::from(event.position.x)), window, cx);
                        });
                        let on = on.clone();
                        window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, window, cx| {
                            on(MineGesture::ResizeEnd, window, cx);
                        });
                    },
                )
                .size_full(),
            )
        })
        .into_any_element()
}

fn group_title(group: &Group<'_>, locale: Locale, cx: &App) -> AnyElement {
    let key = match group.id {
        GroupId::Installed => "installed",
        GroupId::BuiltIn => "builtIn",
        // The section draws its own title.
        GroupId::Connectors => "",
        GroupId::Experimental => "experimental",
    };
    div()
        .flex_none()
        .h(px(mine_model::TITLE_HEIGHT))
        .px(px(6.0))
        .text_size(px(14.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(truncated(mine_text(locale, key)))
        .into_any_element()
}

fn more_button(
    group: &Group<'_>,
    locale: Locale,
    on: Rc<dyn Fn(MineGesture, &mut Window, &mut App)>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let id = group.id;
    let label = if group.expanded {
        mine_text(locale, "showLess").to_owned()
    } else {
        mine_text(locale, "showMore").replace("{count}", &group.hidden.to_string())
    };
    let key = on.clone();
    let slot: usize = match id {
        GroupId::Installed => 0,
        GroupId::BuiltIn => 1,
        GroupId::Experimental => 2,
        GroupId::Connectors => 3,
    };
    div()
        .flex_none()
        .h(px(mine_model::MORE_HEIGHT))
        .pt(px(mine_model::ROW_GAP))
        .child(
            div()
                .id(("plugin-mine-more", slot))
                .debug_selector(move || format!("plugin-mine-more-{slot}"))
                .focusable()
                .tab_index(0)
                .focus_ring(cx)
                .flex()
                .items_center()
                .w_full()
                .h(px(28.0))
                .px(px(6.0))
                .rounded(px(radius::SM))
                .cursor_pointer()
                .text_size(px(12.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_tertiary)
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(label)
                .on_click(move |_, window, cx| on(MineGesture::ToggleGroup(id), window, cx))
                .on_key_down(move |event, window, cx| {
                    if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        key(MineGesture::ToggleGroup(id), window, cx);
                    }
                }),
        )
        .into_any_element()
}

fn row_artwork(source: Option<&str>, fallback: PluginArtworkKind) -> AnyElement {
    let size = px(22.0);
    match source {
        Some(source) if source.starts_with("data:") => embedded_artwork(source)
            .map(|image| gpui::img(Arc::new(image)).size(size).into_any_element())
            .unwrap_or_else(|| plugin_artwork_image(fallback, Some(22.0)).into_any_element()),
        Some(source) => gpui::img(SharedString::from(source.to_owned()))
            .size(size)
            .into_any_element(),
        None => plugin_artwork_image(fallback, Some(22.0)).into_any_element(),
    }
}

/// One plugin: picture, name, its state, and DSH's switch.
fn entry_row(entry: Entry<'_>, input: &mut PageInput<'_>, dispatch: Dispatch, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let locale = input.locale;
    let selected = entry.selected(&input.navigation.view);
    let (id, name, title, picture, muted, newer, failed, open) = match entry {
        // `section_row` draws these.
        Entry::Section(_) => return div().into_any_element(),
        Entry::Item(item) => (
            format!("item-{}-open", item.id),
            item.id.clone(),
            item.label.clone(),
            row_artwork(item.icon.as_deref(), item_artwork_kind(&item.id)),
            false,
            false,
            false,
            View::Item { id: item.id.clone() },
        ),
        Entry::Package(pkg) => {
            let (title, _, _) = display_package(pkg, |text| resolve_text(text, locale));
            let status = package_status(pkg);
            (
                format!("package-{}-open", pkg.name),
                pkg.name.clone(),
                title,
                row_artwork(
                    pkg.meta.as_ref().and_then(|meta| meta.icon.as_deref()),
                    PluginArtworkKind::Default,
                ),
                !pkg.enabled || pkg.availability == Availability::Missing,
                update_available(pkg) || version_update(input.snapshot.versions.get(&pkg.name)).is_some(),
                status.tag_key().is_some() || pkg.meta.as_ref().is_some_and(|meta| meta.error.is_some()),
                View::Package {
                    name: pkg.name.clone(),
                    origin: Origin::default(),
                },
            )
        }
    };
    // The open plugin's controls are on its page, so its row has none.
    let end = match entry {
        Entry::Item(item) if !selected => input.slots.item_controls.remove(&item.id).map(|controls| {
            div()
                .flex()
                .flex_none()
                .items_center()
                // The row opens the item; its control does not.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(controls)
                .into_any_element()
        }),
        Entry::Item(_) | Entry::Section(_) => None,
        Entry::Package(pkg) => Some(row_switch(
            pkg,
            input.snapshot.bundle_busy(&pkg.name),
            input.slots.package_switch_overlays.remove(&pkg.name),
            selected,
            dispatch.clone(),
            cx,
        )),
    };
    let row = clickable(
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .h(px(mine_model::ROW_HEIGHT))
            .px(px(6.0))
            .rounded(px(radius::MD))
            .when(selected, |row| row.bg(p.alias_interactive_bg_hover))
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(24.0))
                    .text_color(p.alias_label_secondary)
                    .when(muted, |picture| picture.opacity(0.65))
                    .child(picture),
            )
            .child(
                truncated(title)
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .line_height(px(22.0))
                    .text_color(if muted {
                        p.alias_label_tertiary
                    } else {
                        p.alias_label_primary
                    }),
            )
            .when(failed, |row| {
                row.child(
                    div()
                        .flex_none()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(p.alias_state_error_primary),
                )
            })
            .when(newer, |row| {
                row.child(
                    div()
                        .debug_selector({
                            let name = name.clone();
                            move || format!("plugin-mine-update-{name}")
                        })
                        .flex_none()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(p.alias_state_business_primary),
                )
            })
            .children(end),
        ElementId::Name(SharedString::from(id)),
        true,
        PageGesture::Navigate(open),
        dispatch,
        cx,
    )
    .debug_selector({
        let name = name.clone();
        move || format!("plugin-mine-row-{name}")
    });
    let row = if input.snapshot.highlight.as_deref() == Some(name.as_str()) {
        // A ring at 40% accent that fades out after an install.
        let accent = Hsla::from(p.alias_state_business_primary);
        row.with_animation(
            SharedString::from(format!("plugin-highlight-{name}")),
            Animation::new(Duration::from_millis(2400))
                .with_easing(|t| motion::cubic_bezier((0.0, 0.0, 0.58, 1.0), t)),
            move |row, t| {
                row.shadow(vec![gpui::BoxShadow {
                    color: accent.opacity(0.4 * (1.0 - t)),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(0.0),
                    spread_radius: px(2.0 * (1.0 - t)),
                }])
            },
        )
        .into_any_element()
    } else {
        row.into_any_element()
    };
    let line = div()
        .flex_none()
        .h(px(mine_model::ROW_HEIGHT + mine_model::ROW_GAP))
        .child(row);
    #[cfg(feature = "test-support")]
    if let Entry::Package(pkg) = entry
        && !pkg.official
        && let Some(probe) = cx.try_global::<InstalledCardProbe>()
    {
        (probe.card_built)(&pkg.name);
        return ProbedCard {
            card: line.into_any_element(),
            name,
            painted: probe.card_painted,
        }
        .into_any_element();
    }
    line.into_any_element()
}

/// The section's title, with the "+" that adds or imports a server.
fn section_title(section: &MineSection, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let title = div()
        .flex_none()
        .flex()
        .items_start()
        .gap(px(6.0))
        .h(px(mine_model::TITLE_HEIGHT))
        .px(px(6.0))
        .text_size(px(14.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_tertiary)
        .child(truncated(section.title.clone()).flex_1().min_w_0());
    let Some((add, import)) = &section.actions else {
        return title.into_any_element();
    };
    let open = section.menu_open;
    let toggle = section.on.clone();
    let toggle_key = section.on.clone();
    let mut button = div()
        .id("plugin-mine-add-server")
        .debug_selector(|| "plugin-mine-add-server".into())
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .mt(px(-2.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(icon("plus-outline").size(13.0).color(p.alias_label_secondary))
        .when(!open, |button| {
            button.child(hint("plugin-mine-add-server-hint", add.clone(), Side::Bottom))
        })
        // On the press, not the click: the press also closes an open menu, and the
        // click would reach a button that already counts it as closed.
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            toggle(SectionGesture::Menu(!open), window, cx);
        })
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                toggle_key(SectionGesture::Menu(!open), window, cx);
            } else if open && event.keystroke.key == "escape" {
                cx.stop_propagation();
                toggle_key(SectionGesture::Menu(false), window, cx);
            }
        });
    if open {
        let item = |index: usize, label: &str, gesture: SectionGesture| {
            let click = section.on.clone();
            let key = section.on.clone();
            let chosen = gesture.clone();
            div()
                .id(("plugin-mine-add-item", index))
                .debug_selector(move || format!("plugin-mine-add-item-{index}"))
                .focusable()
                .tab_index(0)
                .focus_ring(cx)
                .flex()
                .items_center()
                .w_full()
                .min_h(px(32.0))
                .px(px(8.0))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_primary)
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(label.to_owned())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    click(gesture.clone(), window, cx);
                })
                .on_key_down(move |event, window, cx| {
                    if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        key(chosen.clone(), window, cx);
                    } else if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        key(SectionGesture::Menu(false), window, cx);
                    }
                })
        };
        let out = section.on.clone();
        let menu = div()
            .occlude()
            .min_w(px(180.0))
            .p(px(4.0))
            .rounded(px(radius::LG))
            .bg(p.alias_bg_layer_1)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(move |_, window, cx| out(SectionGesture::Menu(false), window, cx))
            .child(item(0, add, SectionGesture::Add))
            .child(item(1, import, SectionGesture::Import));
        button = button.child(
            div().absolute().left_0().top_full().child(
                deferred(anchored().snap_to_window_with_margin(px(8.0)).child(menu)).with_priority(100),
            ),
        );
    }
    title.child(button).into_any_element()
}

/// A connector or server, with the same height and fills as a plugin's row.
fn section_row(
    entry: &SectionRow,
    section: &MineSection,
    input: &mut PageInput<'_>,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let selected = Entry::Section(entry).selected(&input.navigation.view);
    let installed = entry
        .package
        .as_ref()
        .and_then(|name| input.snapshot.packages.iter().find(|pkg| pkg.name == *name));
    let open = match installed {
        Some(pkg) => View::Package {
            name: pkg.name.clone(),
            origin: Origin::default(),
        },
        None => View::TabPage {
            tab: "connectors".into(),
            page: entry.key.clone(),
        },
    };
    let muted = !entry.on;
    let end = match (installed, entry.switch) {
        (Some(pkg), _) => Some(row_switch(
            pkg,
            input.snapshot.bundle_busy(&pkg.name),
            input.slots.package_switch_overlays.remove(&pkg.name),
            selected,
            dispatch.clone(),
            cx,
        )),
        // The open server's switch is on its page.
        (None, Some(_)) if selected => None,
        (None, Some((checked, usable))) => {
            let on = section.on.clone();
            let key = entry.key.clone();
            Some(
                div()
                    .id(SharedString::from(format!("section-switch-slot-{}", entry.key)))
                    .flex()
                    .flex_none()
                    // The row opens the server; its switch does not.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .debug_selector({
                        let key = entry.key.clone();
                        move || format!("plugin-mine-switch-{key}")
                    })
                    .child(dsh_client_ui_primitives::units::u129a::switch(
                        SharedString::from(format!("section-switch-{}", entry.key)),
                        checked,
                        usable.then_some(move |next: bool, window: &mut Window, cx: &mut App| {
                            on(SectionGesture::Switch(key.clone(), next), window, cx)
                        }),
                        cx,
                    ))
                    .into_any_element(),
            )
        }
        (None, None) => None,
    };
    let picture = match &entry.picture {
        Some(image) => gpui::img(image.clone()).size(px(22.0)).into_any_element(),
        None => plugin_artwork_image(PluginArtworkKind::Default, Some(22.0)).into_any_element(),
    };
    let key = entry.key.clone();
    let row = clickable(
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .h(px(mine_model::ROW_HEIGHT))
            .px(px(6.0))
            .rounded(px(radius::MD))
            .when(selected, |row| row.bg(p.alias_interactive_bg_hover))
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(24.0))
                    .text_color(p.alias_label_secondary)
                    .when(muted, |picture| picture.opacity(0.65))
                    .child(picture),
            )
            .child(
                truncated(entry.label.clone())
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .line_height(px(22.0))
                    .text_color(if muted {
                        p.alias_label_tertiary
                    } else {
                        p.alias_label_primary
                    }),
            )
            .when(entry.failed, |row| {
                row.child(
                    div()
                        .flex_none()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(p.alias_state_error_primary),
                )
            })
            .children(end),
        ElementId::Name(SharedString::from(format!("section-{}-open", entry.key))),
        true,
        PageGesture::Navigate(open),
        dispatch,
        cx,
    )
    .debug_selector(move || format!("plugin-mine-row-{key}"));
    div()
        .flex_none()
        .h(px(mine_model::ROW_HEIGHT + mine_model::ROW_GAP))
        .child(row)
        .into_any_element()
}

fn row_switch(
    pkg: &PackageView,
    busy: bool,
    overlay: Option<AnyElement>,
    selected: bool,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    // The open plugin's switch is on its page, under the same id.
    if selected {
        return div().into_any_element();
    }
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        // The row opens the plugin; the switch does not.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(busy, |el| {
            el.child(state_dot(
                page_model::DotState::Ongoing,
                ElementId::Name(SharedString::from(format!("package-progress-{}", pkg.name))),
                cx,
            ))
        })
        .child(
            div()
                .relative()
                .child(switch(
                    ElementId::Name(SharedString::from(format!("enable-{}", pkg.name))),
                    pkg.enabled,
                    can_switch(pkg, busy),
                    PageGesture::Manager(ManagerAction::SetEnabled {
                        package: pkg.name.clone(),
                        enabled: !pkg.enabled,
                    }),
                    dispatch,
                    cx,
                ))
                .children(overlay),
        )
        .into_any_element()
}

fn column_skeleton(animate: bool, cx: &App) -> AnyElement {
    let fill = cx.theme().palette.alias_bg_skeleton;
    let bar = move |width: f32, height: f32| div().w(px(width)).h(px(height)).rounded(px(radius::XS)).bg(fill);
    let body = move || {
        div()
            .flex()
            .flex_col()
            .w_full()
            .pt(px(mine_model::LIST_TOP))
            .px(px(6.0))
            .gap(px(mine_model::GROUP_GAP))
            .children((0..2).map(|_| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(mine_model::ROW_GAP))
                    .child(div().h(px(mine_model::TITLE_HEIGHT)).child(bar(72.0, 12.0)))
                    .children((0..4).map(|row| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(mine_model::ROW_HEIGHT))
                            .child(bar(22.0, 22.0))
                            .child(bar(if row % 2 == 0 { 110.0 } else { 84.0 }, 12.0))
                    }))
            }))
    };
    if !animate {
        return body().into_any_element();
    }
    gpui::live("plugin-loading-pulse", Duration::from_secs(2), move |time| {
        let delta = if time <= 0.4 { time / 0.4 } else { (0.8 - time) / 0.4 };
        let eased = motion::cubic_bezier((0.36, 0.0, 0.64, 1.0), delta);
        body().opacity(1.0 - 0.4 * eased)
    })
    .filling()
    .into_any_element()
}

/// What the right column shows while no plugin is open.
pub(super) fn nothing_open(input: &PageInput<'_>, lists: &ListDerivation<'_>, cx: &App) -> AnyElement {
    static LIGHT: OnceLock<Arc<gpui::Image>> = OnceLock::new();
    static DARK: OnceLock<Arc<gpui::Image>> = OnceLock::new();
    let picture = |store: &'static OnceLock<Arc<gpui::Image>>, bytes: &'static [u8]| {
        store
            .get_or_init(|| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Svg, bytes.to_vec())))
            .clone()
    };
    let art = if cx.theme().appearance == dsh_ui_prelude::Appearance::Dark {
        picture(&DARK, include_bytes!("../../../assets/plugin-manager-empty-dark.svg"))
    } else {
        picture(&LIGHT, include_bytes!("../../../assets/plugin-manager-empty-light.svg"))
    };
    let p = cx.theme().palette;
    let (title, hint) = if lists.mine.is_empty() {
        ("emptyTitle", "emptyHint")
    } else {
        ("selectTitle", "selectHint")
    };
    let line = |content: &'static str, size: f32, height: f32, color: gpui::Rgba| {
        div()
            .w_full()
            .text_center()
            .whitespace_normal()
            .text_size(px(size))
            .line_height(px(height))
            .text_color(color)
            .child(content)
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .pt(px((input.viewport_height * 0.12).clamp(32.0, 120.0)))
        .child(gpui::img(art).size(px(120.0)).mb(px(12.0)))
        .child(
            line(mine_text(input.locale, title), 16.0, 24.0, p.alias_label_primary)
                .font_weight(FontWeight::MEDIUM),
        )
        .child(line(mine_text(input.locale, hint), 14.0, 20.0, p.alias_label_tertiary).mt(px(8.0)))
        .into_any_element()
}

/// The narrow window's way from a plugin back to the list.
pub(super) fn back_bar(locale: Locale, dispatch: Dispatch, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .w_full()
        .px(px(12.0))
        .py(px(8.0))
        .border_b(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .child(
            clickable(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .min_h(px(32.0))
                    .px(px(8.0))
                    .rounded(px(radius::MD))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .child(icon("chevron-left-outline").size(14.0).color(p.alias_label_primary))
                    .child(mine_text(locale, "back")),
                ElementId::Name("plugin-mine-back".into()),
                true,
                PageGesture::Navigate(View::List),
                dispatch,
                cx,
            )
            .debug_selector(|| "plugin-mine-back".into()),
        )
        .into_any_element()
}
