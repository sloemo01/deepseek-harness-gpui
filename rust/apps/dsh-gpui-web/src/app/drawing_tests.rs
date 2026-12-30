//! Tests of how the vendored GPUI draws text and pictures. Its own test
//! targets are outside this workspace, so they run here.

use std::{cell::Cell, rc::Rc, sync::Arc};

use dsh_client_ui_conversation::units::u117c::{
    ContextBreakdown, ContextMeterDispatch, ContextMeterState, ContextPressureProjection, PopoverViewport,
    render_context_meter,
};
use dsh_client_ui_subagent::units::u156a::{
    Activity, CatalogActions, CatalogRow, CatalogTreeView, Catalogs, ProjectionState,
    SubagentCatalogSnapshot, SubagentCopy, SubagentMode, Summaries,
};
use gpui::{
    AppContext, Context, Entity, Image, ImageFormat, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    StyledText, SvgRenderer, TestAppContext, TextLayout, Window, div, point, px, size,
    svg_raster_width,
};

struct Page(TextLayout, SharedString);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let text = StyledText::new(self.1.clone());
        self.0 = text.layout().clone();
        // Layout asks for the narrowest width of a shrinking text, and for its own.
        div().flex().flex_col().child(
            div()
                .flex()
                .items_center()
                .w(px(600.0))
                .child(div().min_w_0().child(text)),
        )
    }
}

#[gpui::test]
fn a_narrow_probe_leaves_the_text_on_its_line(cx: &mut TestAppContext) {
    let text = "Only affects conversation content";
    let (page, cx) = cx.add_window_view(|_, _| Page(TextLayout::default(), text.into()));
    cx.simulate_resize(size(px(800.0), px(400.0)));
    cx.run_until_parked();
    let layout = page.update(cx, |page, _| page.0.clone());
    let first = layout.position_for_index(0).unwrap();
    let last = layout.position_for_index(text.len()).unwrap();
    assert_eq!(first.y, last.y, "one line, not a column of letters");
    assert!(last.x > first.x);
}

#[test]
fn an_svg_is_drawn_from_pixels_of_the_size_it_is_shown_at() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="12"><path d="M0 0h48v12H0z"/></svg>"#;
    let image = Image::from_bytes(ImageFormat::Svg, svg.to_vec());
    assert_eq!(
        svg_raster_width(&image, 48, 96.2),
        Some(96),
        "a small picture gets its own pixels"
    );
    assert_eq!(
        svg_raster_width(&image, 48, 300.0),
        Some(512),
        "wide ones share a step"
    );
    assert_eq!(svg_raster_width(&image, 48, 9000.0), Some(2048));
    assert_eq!(
        svg_raster_width(&image, 48, 48.0),
        None,
        "the natural decode is already right"
    );
    assert_eq!(
        svg_raster_width(&image, 4000, 9000.0),
        None,
        "never below the natural decode"
    );
    assert_eq!(svg_raster_width(&image, 48, 0.0), None);
    let png = Image::from_bytes(ImageFormat::Png, Vec::new());
    assert_eq!(svg_raster_width(&png, 48, 96.0), None);

    let drawn = image
        .rasterize_svg(SvgRenderer::new(Arc::new(())), 96)
        .unwrap();
    assert_eq!((drawn.size(0).width.0, drawn.size(0).height.0), (96, 24));
}

/// The context figure this far from the left edge, with its panel open.
struct ContextFigure(f32);

impl Render for ContextFigure {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = ContextMeterState {
            pressure: Some(ContextPressureProjection {
                pressure_tokens: Some(32_000),
                projected_tokens: None,
                context_window: Some(128_000),
            }),
            breakdown: Some(ContextBreakdown { system_tokens: 1, tools_tokens: 1, message_tokens: 1 }),
            open: true,
        };
        let size = window.viewport_size();
        let viewport = PopoverViewport::new(size.width.into(), size.height.into());
        let dispatch: ContextMeterDispatch = std::rc::Rc::new(|_, _, _| ());
        let meter = render_context_meter(&state, "en", &dispatch, viewport, cx);
        div().size_full().child(div().absolute().left(px(self.0)).bottom(px(20.0)).children(meter))
    }
}

#[gpui::test]
fn the_context_panel_stays_in_the_window(cx: &mut TestAppContext) {
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Light, dsh_ui_prelude::Locale::En));
    for (width, left) in [(402.0, 300.0), (320.0, 250.0), (1200.0, 300.0)] {
        let (_, cx) = cx.add_window_view(|_, _| ContextFigure(left));
        cx.simulate_resize(size(px(width), px(700.0)));
        cx.run_until_parked();
        let panel = cx.debug_bounds("context-meter-panel").unwrap();
        assert!(panel.left() >= px(12.0) && panel.right() <= px(width - 12.0), "{panel:?} in {width}");
        if width > 1000.0 {
            assert_eq!(panel.left(), px(left), "with room it starts at the figure");
        }
    }
}

/// The open list of a chat's subagents, in a box that scrolls.
struct SubagentList(Entity<CatalogTreeView>, ScrollHandle);

impl Render for SubagentList {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("list")
            .w(px(360.0))
            .h(px(400.0))
            .overflow_y_scroll()
            .track_scroll(&self.1)
            .child(self.0.clone())
    }
}

#[gpui::test]
fn a_list_of_thousands_of_subagents_draws_the_rows_in_view(cx: &mut TestAppContext) {
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Light, dsh_ui_prelude::Locale::En));
    let entries = (0..5000)
        .map(|index| CatalogRow {
            id: format!("child-{index}"),
            created_at: index,
            mode: SubagentMode::Continuable,
            label: Some(format!("Task {index}")),
            name: None,
            activity: Activity::Inactive,
        })
        .collect();
    let level = SubagentCatalogSnapshot { state: ProjectionState::Ready, error: None, entries };
    let catalogs = Catalogs::from([("root".to_owned(), level)]);
    let scroll = ScrollHandle::new();
    let (_, cx) = cx.add_window_view(|_, cx| {
        let list = cx.new(|cx| {
            let actions = CatalogActions {
                open_child: std::rc::Rc::new(|_, _, _| ()),
                open_child_aside: std::rc::Rc::new(|_, _, _| ()),
                prepare_level: std::rc::Rc::new(|_, _, _| ()),
                on_opened: std::rc::Rc::new(|_, _| ()),
            };
            let copy = SubagentCopy::new(dsh_ui_prelude::Locale::En);
            let mut list = CatalogTreeView::new("root".to_owned(), None, true, copy, actions);
            list.set_data(catalogs, Summaries::new(), None, None, cx);
            list
        });
        SubagentList(list, scroll.clone())
    });
    cx.simulate_resize(size(px(800.0), px(600.0)));
    cx.run_until_parked();
    let row = cx.debug_bounds("subagent-row-child-0").expect("the first row").size.height;
    assert!(cx.debug_bounds("subagent-row-child-200").is_none(), "a row out of view");
    let all = f32::from(scroll.max_offset().height + px(400.0));
    assert!((all - 5000.0 * f32::from(row)).abs() < 1.0, "{all} for rows of {row:?}");

    // A jump into the middle, as with the scroll bar.
    let middle = 2500.0 * f32::from(row);
    scroll.set_offset(point(px(0.0), px(-middle)));
    // The list asks for a second frame, which a test window does not draw by itself.
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let shown = cx.debug_bounds("subagent-row-child-2500").expect("the row jumped to");
    assert!(f32::from(shown.top()).abs() < 1.0, "it is at the top of the box: {shown:?}");
    assert!(cx.debug_bounds("subagent-row-child-2300").is_none());
}

#[gpui::test]
fn two_open_catalog_views_share_one_large_snapshot(cx: &mut TestAppContext) {
    let entries = (0..5_000).map(|index| CatalogRow {
        id: format!("child-{index}"), created_at: index, mode: SubagentMode::Continuable,
        label: None, name: None, activity: Activity::Inactive,
    }).collect();
    let catalogs = Rc::new(Catalogs::from([("root".to_owned(), SubagentCatalogSnapshot {
        state: ProjectionState::Ready, error: None, entries,
    })]));
    let summaries = Rc::new(Summaries::new());
    let (a, b) = cx.update(|cx| {
        let mut make = || cx.new(|cx| {
            let actions = CatalogActions {
                open_child: Rc::new(|_, _, _| ()), open_child_aside: Rc::new(|_, _, _| ()),
                prepare_level: Rc::new(|_, _, _| ()), on_opened: Rc::new(|_, _| ()),
            };
            let copy = SubagentCopy::new(dsh_ui_prelude::Locale::En);
            let mut view = CatalogTreeView::new("root".to_owned(), None, false, copy, actions);
            view.set_shared_data(catalogs.clone(), summaries.clone(), None, None, cx);
            assert_eq!(view.visible_row_ids().len(), 5_000);
            view
        });
        (make(), make())
    });
    assert_eq!(Rc::strong_count(&catalogs), 3);
    assert_eq!(Rc::strong_count(&summaries), 3);
    drop((a, b));
}

struct StableList(gpui::ListState, Rc<Cell<usize>>);

impl Render for StableList {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let built = self.1.clone();
        gpui::list(self.0.clone(), move |ix, _, _| {
            built.set(built.get() + 1);
            div()
                .id(ix)
                .w_full()
                .h(px(24.0))
                .on_click(|_, _, _| {})
                .child("A finished row")
                .into_any_element()
        })
        .keep_items(1)
        .size_full()
    }
}

#[gpui::test]
fn replaying_list_rows_does_not_add_more_layout_state_uses(cx: &mut TestAppContext) {
    let list = gpui::ListState::new(8, gpui::ListAlignment::Top, px(0.0));
    let built = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view(|_, _| StableList(list, built.clone()));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
        let uses = window.frame_state_uses();
        assert!(built.get() >= 8 && uses > 0);
        built.set(0);
        for _ in 0..20 {
            window.draw(cx).clear();
            assert_eq!(window.frame_state_uses(), uses);
        }
        assert!(built.get() <= 20, "at most the normal age-based renewal");
    });
}

struct InteractionTip;

impl Render for InteractionTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("Finished reply details")
    }
}

#[derive(Default)]
struct RetainedHits {
    built: Cell<usize>,
    tip: Cell<bool>,
    hover: Cell<Option<usize>>,
    click: Cell<Option<usize>>,
}

struct RetainedRows(gpui::ListState, gpui::TextSelection, Rc<RetainedHits>, bool);

impl Render for RetainedRows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.1.begin_frame(gpui::hsla(0.2, 0.5, 0.5, 1.0));
        let (selection, hits, taller) = (self.1.clone(), self.2.clone(), self.3);
        gpui::list(self.0.clone(), move |ix, _, _| {
            hits.built.set(hits.built.get() + 1);
            let (tip, hover, click) = (hits.clone(), hits.clone(), hits.clone());
            let row = div().id(ix).w_full().h(px(if ix == 3 && taller { 80.0 } else { 24.0 }))
                .text_size(px(14.0)).line_height(px(20.0))
                .child(StyledText::new(format!("Finished reply {ix}")))
                .on_hover(move |over, _, _| hover.hover.set(over.then_some(ix)))
                .tooltip(move |_, cx| { tip.tip.set(true); cx.new(|_| InteractionTip).into() })
                .on_click(move |_, _, _| click.click.set(Some(ix)));
            gpui::selectable_row(&selection, ix, row).into_any_element()
        }).keep_items(1).size_full()
    }
}

#[gpui::test]
fn kept_transcript_rows_preserve_anchor_hover_click_and_selected_text(cx: &mut TestAppContext) {
    let list = gpui::ListState::new(40, gpui::ListAlignment::Top, px(72.0));
    let selection = gpui::TextSelection::default();
    let hits = Rc::new(RetainedHits::default());
    let (view, cx) = cx.add_window_view(|_, _| RetainedRows(list.clone(), selection.clone(), hits.clone(), false));
    cx.simulate_resize(size(px(390.0), px(160.0)));
    let here = gpui::ListOffset { item_ix: 5, offset_in_item: px(4.0) };
    list.scroll_to(here);
    cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(); });
    let first = list.bounds_for_item(5).unwrap();
    hits.built.set(0);
    view.update_in(cx, |view, window, cx| {
        view.3 = true;
        list.remeasure(3..4);
        window.only_moves(|_| cx.notify());
    });
    cx.update(|window, cx| { window.draw(cx).clear(); assert!(window.still()); });
    assert_eq!(list.bounds_for_item(5).unwrap().top(), first.top());
    assert!(hits.built.get() <= 4, "rows outside the height change can replay");
    let at = list.bounds_for_item(7).unwrap().origin + point(px(12.0), px(9.0));
    cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
    assert_eq!(hits.hover.get(), Some(7));
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert!(hits.tip.get());
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(hits.click.get(), Some(7));

    let copy = selection.clone();
    cx.update(|window, cx| {
        window.with_all_painted(cx, move |_, _| { copy.press(at, 3, false); copy.release(); });
    });
    cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(); });
    assert_eq!(selection.text().as_deref(), Some("Finished reply 7"));
}
