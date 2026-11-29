//! Behavior tests for the contract/measurement/pointer layer, mirroring the
//! TypeScript package's DOM-side oracles where a native measured-node tree can
//! express them.

use std::cell::RefCell;
use std::rc::Rc;

use indexmap::IndexMap;

use super::*;
use crate::units::u128c::geometry::{HalvesFit, Rect};

fn rect(width: f64, height: f64) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    }
}

/// A pane node with the strip parts measurement reads; `width` is the pane's,
/// `fixed` the strip's non-chip non-fill width.
fn pane(id: &str, width: f64, fixed: f64) -> MeasureNode {
    let strip_width = width - 2.0;
    let chips = MeasureNode::new(rect(60.0, 34.0)).with_attr("dockkit-strip-tabs", id);
    let fill = MeasureNode::new(rect((strip_width - 60.0 - fixed).max(0.0), 34.0))
        .with_attr("dockkit-strip-fill", "");
    let strip = MeasureNode::new(rect(strip_width, 36.0))
        .with_attr("dockkit-strip", id)
        .with_child(chips)
        .with_child(fill);
    MeasureNode::new(rect(width, 600.0))
        .with_attr("dockkit-pane", id)
        .with_child(strip)
}

fn chip(style: MeasuredStyle) -> MeasureNode {
    MeasureNode {
        rect: rect(80.0, 28.0),
        style,
        attributes: IndexMap::from([("dockkit-tab".to_string(), "t".to_string())]),
        children: Vec::new(),
    }
}

fn root(children: Vec<MeasureNode>) -> MeasureNode {
    MeasureNode {
        rect: NO_RECT,
        style: MeasuredStyle::default(),
        attributes: IndexMap::new(),
        children,
    }
}

#[test]
fn pane_elements_are_document_ordered_and_unlaid_panes_fit() {
    let wide = pane("wide", 520.0, 104.0);
    let bare = MeasureNode::new(NO_RECT).with_attr("dockkit-pane", "bare");
    let root = root(vec![wide, bare]);
    let ids: Vec<String> = pane_elements(&root)
        .into_iter()
        .map(|(id, _)| id.to_string())
        .collect();
    assert_eq!(ids, vec!["wide", "bare"]);
    let fits = measure_pane_fits(&root, false);
    assert_eq!(
        fits.get(&PaneId::new("wide")),
        Some(&HalvesFit {
            row: true,
            column: true
        })
    );
    assert_eq!(
        fits.get(&PaneId::new("bare")),
        Some(&HalvesFit {
            row: true,
            column: true
        })
    );
}

#[test]
fn chip_minimum_reads_box_sizing_and_padding_like_the_dom_rule() {
    let narrow = pane("p", 308.0, 104.0);
    let root_without_chip = root(vec![narrow.clone()]);
    assert!(!measure_pane_fits(&root_without_chip, false)[&PaneId::new("p")].row);

    let style = MeasuredStyle {
        min_width: "44px".to_string(),
        padding_left: "4px".to_string(),
        padding_right: "4px".to_string(),
        box_sizing: "content-box".to_string(),
        ..MeasuredStyle::default()
    };
    let mut with_chip = narrow;
    let strip = &mut with_chip.children[0];
    let chips = &mut strip.children[0];
    chips.children.push(chip(style));
    let content_root = root(vec![with_chip.clone()]);
    assert!(!measure_pane_fits(&content_root, false)[&PaneId::new("p")].row);

    with_chip.children[0].children[0].children[0]
        .style
        .box_sizing = "border-box".to_string();
    let border_root = root(vec![with_chip.clone()]);
    assert!(measure_pane_fits(&border_root, false)[&PaneId::new("p")].row);

    with_chip.children[0].children[0].children[0]
        .style
        .min_width = "0px".to_string();
    let zero_root = root(vec![with_chip]);
    assert!(!measure_pane_fits(&zero_root, false)[&PaneId::new("p")].row);
}

#[test]
fn divider_thickness_is_read_only_from_a_laid_divider() {
    let measured = pane("p", 416.0, 104.0);
    let root_without_divider = root(vec![measured.clone()]);
    assert!(measure_pane_fits(&root_without_divider, false)[&PaneId::new("p")].row);

    let divider = MeasureNode::new(rect(8.0, 600.0)).with_attr("dockkit-divider", "s:0");
    let root_with_divider = root(vec![measured.clone(), divider]);
    assert!(!measure_pane_fits(&root_with_divider, false)[&PaneId::new("p")].row);

    let unlaid = MeasureNode::new(NO_RECT).with_attr("dockkit-divider", "s:0");
    let root_unlaid = root(vec![measured, unlaid]);
    assert!(measure_pane_fits(&root_unlaid, false)[&PaneId::new("p")].row);
}

#[test]
fn fit_of_defaults_to_fit_and_same_fits_compares_key_sets() {
    let blocked = HalvesFit {
        row: false,
        column: true,
    };
    let fits = IndexMap::from([(PaneId::new("p"), blocked)]);
    assert_eq!(fit_of(&fits, &PaneId::new("p")), blocked);
    assert_eq!(fit_of(&fits, &PaneId::new("q")), UNMEASURED);

    let same = IndexMap::from([(PaneId::new("p"), blocked)]);
    let different_key = IndexMap::from([(PaneId::new("q"), blocked)]);
    let different_fit = IndexMap::from([(
        PaneId::new("p"),
        HalvesFit {
            row: true,
            column: true,
        },
    )]);
    assert!(same_fits(&fits, &same));
    assert!(!same_fits(&fits, &different_key));
    assert!(!same_fits(&fits, &different_fit));
}

#[test]
fn px_uses_javascript_parse_float_prefix_semantics() {
    assert_eq!(px("10px"), 10.0);
    assert_eq!(px("  -2.5px"), -2.5);
    assert_eq!(px(".5rem"), 0.5);
    assert_eq!(px("1e2px"), 100.0);
    assert_eq!(px("1e"), 1.0);
    assert_eq!(px("abc"), 0.0);
    assert_eq!(px(""), 0.0);
}

#[derive(Clone, Default)]
struct Target {
    captures: Rc<RefCell<Vec<PointerId>>>,
    marker: Rc<RefCell<Option<PointerId>>>,
}

impl PointerCaptureTarget for Target {
    fn capture_pointer(&mut self, pointer_id: PointerId) {
        self.captures.borrow_mut().push(pointer_id);
    }

    fn dockkit_pointer(&self) -> Option<PointerId> {
        *self.marker.borrow()
    }

    fn set_dockkit_pointer(&mut self, pointer_id: Option<PointerId>) {
        *self.marker.borrow_mut() = pointer_id;
    }
}

#[test]
fn gesture_owner_filters_pointer_ids_and_resets_before_up() {
    let events: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
    let reset_events = Rc::clone(&events);
    let mut owner = GestureOwner::new(move || reset_events.borrow_mut().push("reset"));
    let target_state = Target::default();
    let captures = Rc::clone(&target_state.captures);
    let marker = Rc::clone(&target_state.marker);
    let target: SharedCaptureTarget = Rc::new(RefCell::new(target_state));
    let move_events = Rc::clone(&events);
    let up_events = Rc::clone(&events);
    owner.begin(
        Rc::clone(&target),
        7,
        GestureFollowers::new(
            move |_| move_events.borrow_mut().push("move"),
            move |_| up_events.borrow_mut().push("up"),
        ),
    );

    assert!(!owner.pointer_move(&PointerEventData::at(2, 10.0, 10.0)));
    assert!(owner.pointer_move(&PointerEventData::at(7, 20.0, 10.0)));
    assert!(!owner.pointer_up(&PointerEventData::at(2, 20.0, 10.0)));
    assert!(owner.pointer_up(&PointerEventData::at(7, 20.0, 10.0)));
    assert_eq!(*events.borrow(), vec!["move", "reset", "up"]);
    assert!(!owner.is_active());
    assert_eq!(*captures.borrow(), vec![7]);
    assert_eq!(*marker.borrow(), None);
}

#[test]
fn a_new_press_supersedes_and_stop_does_not_reset() {
    let resets = Rc::new(RefCell::new(0usize));
    let reset_count = Rc::clone(&resets);
    let mut owner = GestureOwner::new(move || *reset_count.borrow_mut() += 1);
    let target_one: SharedCaptureTarget = Rc::new(RefCell::new(Target::default()));
    let target_two: SharedCaptureTarget = Rc::new(RefCell::new(Target::default()));
    let followers = GestureFollowers::new(|_| {}, |_| {});
    owner.begin(target_one, 1, followers.clone());
    owner.begin(target_two, 2, followers);
    assert_eq!(*resets.borrow(), 1);
    assert_eq!(owner.active_pointer(), Some(2));
    assert!(owner.stop());
    assert_eq!(*resets.borrow(), 1);
}

#[test]
fn labels_answer_every_drop_zone() {
    let zones = DropZoneLabels {
        center: "Move here".to_string(),
        top: "Split above".to_string(),
        right: "Split right".to_string(),
        bottom: "Split below".to_string(),
        left: "Split left".to_string(),
    };
    assert_eq!(zones.get(DockZone::Center), "Move here");
    assert_eq!(zones.get(DockZone::Top), "Split above");
    assert_eq!(zones.get(DockZone::Right), "Split right");
    assert_eq!(zones.get(DockZone::Bottom), "Split below");
    assert_eq!(zones.get(DockZone::Left), "Split left");
}

#[test]
fn stylesheet_constants_match_the_source_sheet_metrics() {
    use super::stylesheet::*;
    assert_eq!(DOCKKIT_MODULE_CSS.len(), 24_312);
    assert!(DOCKKIT_MODULE_CSS.contains(".tabStrip"));
    assert!(DOCKKIT_MODULE_CSS.contains("height: 28px;"));
    assert!(DOCKKIT_MODULE_CSS.contains("width: 40%;"));
    assert_eq!(STRIP_ROW_HEIGHT, 38.0);
    assert_eq!(TAB_MINIMUM_FOOTPRINT, 100.0);
    assert_eq!(MENU_LAYER, FLOAT_LAYER + 10.0);
    assert_eq!(DROP_EDGE_REGION_FRACTION, 0.40);
}

fn hit_surface() -> MeasureNode {
    let tab_one = MeasureNode::new(Rect {
        x: 110.0,
        y: 50.0,
        width: 80.0,
        height: 28.0,
    })
    .with_attr("dockkit-tab", "t1");
    let tab_two = MeasureNode::new(Rect {
        x: 190.0,
        y: 50.0,
        width: 80.0,
        height: 28.0,
    })
    .with_attr("dockkit-tab", "t2");
    let strip = MeasureNode::new(Rect {
        x: 100.0,
        y: 50.0,
        width: 200.0,
        height: 38.0,
    })
    .with_attr("dockkit-strip", "p")
    .with_child(tab_one)
    .with_child(tab_two);
    let pane = MeasureNode::new(Rect {
        x: 100.0,
        y: 50.0,
        width: 200.0,
        height: 200.0,
    })
    .with_attr("dockkit-pane", "p")
    .with_child(strip);
    MeasureNode {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: 500.0,
            height: 600.0,
        },
        style: MeasuredStyle::default(),
        attributes: IndexMap::new(),
        children: vec![pane],
    }
}

fn room(row: bool, column: bool) -> IndexMap<PaneId, HalvesFit> {
    IndexMap::from([(PaneId::new("p"), HalvesFit { row, column })])
}

#[test]
fn hit_test_reads_strips_zones_budget_and_room_like_the_surface() {
    let root = hit_surface();
    let tab = TabId::new("t1");
    let fits = room(true, true);
    assert_eq!(
        hit_test(&root, 200.0, 120.0, &tab, true, &fits, DropZones::Edges),
        Some(crate::units::u128c::geometry::DropTarget::Zone {
            pane_id: PaneId::new("p"),
            zone: DockZone::Center,
        })
    );
    assert_eq!(
        hit_test(&root, 298.0, 120.0, &tab, true, &fits, DropZones::Edges),
        Some(crate::units::u128c::geometry::DropTarget::Zone {
            pane_id: PaneId::new("p"),
            zone: DockZone::Right,
        })
    );
    assert_eq!(
        hit_test(&root, 298.0, 120.0, &tab, false, &fits, DropZones::Edges),
        None
    );
    assert_eq!(
        hit_test(
            &root,
            298.0,
            120.0,
            &tab,
            true,
            &room(false, true),
            DropZones::Edges
        ),
        None
    );
    assert_eq!(
        hit_test(
            &root,
            120.0,
            120.0,
            &tab,
            true,
            &fits,
            DropZones::Horizontal
        ),
        Some(crate::units::u128c::geometry::DropTarget::Zone {
            pane_id: PaneId::new("p"),
            zone: DockZone::Left,
        })
    );
    assert_eq!(
        hit_test(
            &root,
            120.0,
            120.0,
            &tab,
            false,
            &fits,
            DropZones::Horizontal
        ),
        Some(crate::units::u128c::geometry::DropTarget::Zone {
            pane_id: PaneId::new("p"),
            zone: DockZone::Center,
        })
    );
}

#[test]
fn hit_test_suppresses_caret_slots_that_preserve_the_dragged_tab() {
    let root = hit_surface();
    let tab = TabId::new("t1");
    let fits = room(true, true);
    assert_eq!(
        hit_test(&root, 120.0, 60.0, &tab, true, &fits, DropZones::Edges),
        None
    );
    assert_eq!(
        hit_test(&root, 160.0, 60.0, &tab, true, &fits, DropZones::Edges),
        None
    );
    assert_eq!(
        hit_test(&root, 231.0, 60.0, &tab, true, &fits, DropZones::Edges),
        Some(crate::units::u128c::geometry::DropTarget::Strip {
            pane_id: PaneId::new("p"),
            index: 2,
        })
    );
}

#[test]
fn tab_drag_waits_for_threshold_then_settles_exactly_one_intent() {
    let root = hit_surface();
    let fits = room(true, true);
    let mut drag = TabDrag::press(TabId::new("t1"), 150.0, 60.0);
    assert!(
        drag.pointer_move(&root, 152.0, 62.0, true, &fits, DropZones::Edges)
            .is_none()
    );
    assert!(!drag.is_dragging());
    assert_eq!(
        drag.pointer_up(&root, 152.0, 62.0, true, &fits, DropZones::Edges),
        TabDragSettlement::None
    );

    let mut drag = TabDrag::press(TabId::new("t1"), 150.0, 60.0);
    let frame = drag
        .pointer_move(&root, 154.0, 60.0, true, &fits, DropZones::Edges)
        .expect("4px of travel lifts the chip");
    assert_eq!(frame.tab_id, TabId::new("t1"));
    assert_eq!(
        drag.pointer_up(&root, 231.0, 60.0, true, &fits, DropZones::Edges),
        TabDragSettlement::PlaceTab {
            tab_id: TabId::new("t1"),
            pane_id: PaneId::new("p"),
            index: 2,
        }
    );

    let mut floating = TabDrag::press(TabId::new("t1"), 150.0, 60.0);
    floating.pointer_move(&root, 154.0, 60.0, true, &fits, DropZones::Edges);
    assert_eq!(
        floating.pointer_up(&root, 600.0, 500.0, true, &fits, DropZones::Edges),
        TabDragSettlement::FloatTab {
            tab_id: TabId::new("t1"),
            rect: FloatRect {
                x: 540.0,
                y: 486.0,
                width: 380.0,
                height: 300.0,
            },
        }
    );
}

#[test]
fn divider_drag_clamps_previews_and_reports_only_a_net_change() {
    let split = SplitNode {
        id: SplitId::new("s"),
        axis: SplitAxis::Row,
        children: vec![
            crate::units::u128b::types::NodeId::Pane(PaneId::new("a")),
            crate::units::u128b::types::NodeId::Pane(PaneId::new("b")),
        ],
        sizes: vec![0.5, 0.5],
    };
    let drag = DividerDrag::press(
        &split,
        0,
        200.0,
        10.0,
        Rect {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 100.0,
        },
    );
    assert_eq!(drag.sizes_at(300.0, 10.0, None), vec![0.75, 0.25]);
    assert_eq!(drag.sizes_at(-1000.0, 10.0, None), vec![0.12, 0.88]);
    assert_eq!(drag.release(200.0, 10.0, None), None);
    assert_eq!(drag.release(300.0, 10.0, None), Some(vec![0.75, 0.25]));
    assert!(same_sizes(&[0.5], &[0.5 + SIZE_TOLERANCE / 2.0]));
    assert!(!same_sizes(&[0.5], &[0.5 + SIZE_TOLERANCE * 2.0]));
}

fn float_rect(x: f64, y: f64, width: f64, height: f64) -> FloatRect {
    FloatRect {
        x,
        y,
        width,
        height,
    }
}

fn bounds() -> crate::units::u128c::geometry::FloatBounds {
    crate::units::u128c::geometry::FloatBounds {
        top: 0.0,
        width: 800.0,
        height: 600.0,
    }
}

#[test]
fn float_bounds_follow_windows_caption_and_fullscreen_rules() {
    assert_eq!(
        float_bounds(true, false, Some(32.0), 800.0, 600.0).top,
        52.0
    );
    assert_eq!(float_bounds(true, true, Some(32.0), 800.0, 600.0).top, 20.0);
    assert_eq!(float_bounds(true, false, None, 800.0, 600.0).top, 20.0);
    assert_eq!(
        float_bounds(false, false, Some(32.0), 800.0, 600.0).top,
        0.0
    );
}

#[test]
fn drawn_velocity_uses_only_the_last_hundred_milliseconds_and_caps_speed() {
    let mut samples = Vec::new();
    sample_drawn(&mut samples, 0.0, &float_rect(0.0, 0.0, 10.0, 10.0));
    sample_drawn(&mut samples, 50.0, &float_rect(100.0, 50.0, 10.0, 10.0));
    sample_drawn(&mut samples, 120.0, &float_rect(150.0, 80.0, 10.0, 10.0));
    assert_eq!(samples.len(), 2);
    assert_eq!(samples[0].t, 50.0);
    let velocity = release_velocity(&samples);
    assert_eq!(velocity.x, 714.2857142857143);
    assert_eq!(velocity.y, 428.57142857142856);

    let mut fast = Vec::new();
    sample_drawn(&mut fast, 0.0, &float_rect(0.0, 0.0, 10.0, 10.0));
    sample_drawn(&mut fast, 10.0, &float_rect(1000.0, -1000.0, 10.0, 10.0));
    assert_eq!(
        release_velocity(&fast),
        Velocity {
            x: 1500.0,
            y: -1500.0,
        }
    );
}

#[test]
fn float_move_release_records_the_legal_rect_and_starts_a_resistance_return() {
    let shown = float_rect(100.0, 100.0, 200.0, 150.0);
    let mut gesture = FloatGesture::press(
        FloatGestureMode::Move,
        PaneId::new("f"),
        150.0,
        120.0,
        shown,
        bounds(),
        false,
        1000.0,
    );
    let drawn = gesture.pointer_move(-500.0, 120.0, 1016.0);
    assert!(drawn.x < 0.0);
    assert!(drawn.x > -120.0);
    let release = gesture.pointer_up(-500.0, 120.0, 1032.0);
    assert_eq!(
        release.settlement,
        FloatSettlement::MoveFloat {
            pane_id: PaneId::new("f"),
            x: 0.0,
            y: 100.0,
        }
    );
    let spring = release.spring.expect("resisted draw springs back inside");
    assert_eq!(spring.pane_id, PaneId::new("f"));
    assert_eq!(spring.target.x, 0.0);
    assert_eq!(spring.target.y, 100.0);
    assert_eq!(spring.from, drawn);
    assert!(spring.velocity.x < 0.0);
}

#[test]
fn float_click_raises_and_reduced_motion_draws_only_the_legal_rect() {
    let shown = float_rect(100.0, 100.0, 200.0, 150.0);
    let mut click = FloatGesture::press(
        FloatGestureMode::Move,
        PaneId::new("f"),
        150.0,
        120.0,
        shown,
        bounds(),
        false,
        0.0,
    );
    let release = click.pointer_up(150.0, 120.0, 10.0);
    assert_eq!(
        release.settlement,
        FloatSettlement::Raise {
            pane_id: PaneId::new("f")
        }
    );
    assert_eq!(release.spring, None);

    let mut reduced = FloatGesture::press(
        FloatGestureMode::Move,
        PaneId::new("f"),
        150.0,
        120.0,
        shown,
        bounds(),
        true,
        0.0,
    );
    let drawn = reduced.pointer_move(-500.0, 120.0, 16.0);
    assert_eq!(drawn.x, 0.0);
    assert_eq!(drawn.y, 100.0);
}

#[test]
fn float_resize_holds_the_minimum_and_legal_bounds() {
    let shown = float_rect(100.0, 100.0, 300.0, 200.0);
    let mut gesture = FloatGesture::press(
        FloatGestureMode::Resize,
        PaneId::new("f"),
        400.0,
        300.0,
        shown,
        bounds(),
        false,
        0.0,
    );
    gesture.pointer_move(0.0, 0.0, 16.0);
    let release = gesture.pointer_up(0.0, 0.0, 32.0);
    assert_eq!(
        release.settlement,
        FloatSettlement::ResizeFloat {
            pane_id: PaneId::new("f"),
            rect: float_rect(100.0, 100.0, 220.0, 140.0),
        }
    );
    assert_eq!(release.spring, None);
}

#[test]
fn float_return_integrates_frames_and_ends_on_stall_deadline_or_record_mismatch() {
    let start = FloatSpringStart {
        pane_id: PaneId::new("f"),
        from: float_rect(-80.0, 100.0, 200.0, 150.0),
        target: float_rect(0.0, 100.0, 200.0, 150.0),
        velocity: Velocity { x: -400.0, y: 0.0 },
    };
    let mut running = FloatReturn::start(&start, 1000.0);
    let first = running.frame(1016.0, true);
    let FloatFrame::Continue(drawn) = first else {
        panic!("the first frame continues the return");
    };
    assert!(drawn.x < -80.0, "outward release velocity carries first");
    assert!(matches!(running.frame(1300.0, true), FloatFrame::Finish));

    let mut running = FloatReturn::start(&start, 1000.0);
    assert!(matches!(running.frame(1016.0, false), FloatFrame::Finish));

    let mut running = FloatReturn::start(&start, 1000.0);
    assert!(matches!(running.frame(1900.0, true), FloatFrame::Finish));
}

fn floating_layout(rect: FloatRect) -> LayoutState {
    let root = PaneNode {
        id: PaneId::new("root"),
        host: PaneHost::Dock,
        tabs: Vec::new(),
        active_tab_id: None,
        rect: None,
    };
    let floating = PaneNode {
        id: PaneId::new("f"),
        host: PaneHost::Float,
        tabs: vec![TabId::new("t")],
        active_tab_id: Some(TabId::new("t")),
        rect: Some(rect),
    };
    LayoutState {
        nodes: IndexMap::from([
            (
                crate::units::u128b::types::NodeId::Pane(root.id.clone()),
                LayoutNode::Pane(root),
            ),
            (
                crate::units::u128b::types::NodeId::Pane(floating.id.clone()),
                LayoutNode::Pane(floating.clone()),
            ),
        ]),
        tabs: IndexMap::from([(
            TabId::new("t"),
            TabRecord {
                id: TabId::new("t"),
                kind: "guide".to_string(),
                content_id: "guide".to_string(),
                title: "Guide".to_string(),
            },
        )]),
        root_id: crate::units::u128b::types::NodeId::Pane(PaneId::new("root")),
        floats: vec![floating.id.clone()],
        active_pane_id: floating.id,
        expanded: true,
        mode: DockMode::Push,
    }
}

#[test]
fn float_layer_projects_resting_rectangles_through_viewport_resize_without_recording() {
    let mut layer = FloatLayerGestures::new(bounds());
    let stored = float_rect(750.0, 500.0, 100.0, 100.0);
    assert_eq!(
        layer.rect_of(&PaneId::new("f"), &stored),
        float_rect(700.0, 500.0, 100.0, 100.0)
    );
    layer.resize_viewport(crate::units::u128c::geometry::FloatBounds {
        top: 0.0,
        width: 500.0,
        height: 400.0,
    });
    assert_eq!(
        layer.rect_of(&PaneId::new("f"), &stored),
        float_rect(400.0, 300.0, 100.0, 100.0)
    );
    assert!(layer.preview().is_none());
    assert!(layer.settling().is_none());
}

#[test]
fn float_layer_catches_a_return_where_drawn_and_supersedes_it() {
    let mut layer = FloatLayerGestures::new(bounds());
    let mut gesture = layer.press(
        FloatGestureMode::Move,
        PaneId::new("f"),
        150.0,
        120.0,
        float_rect(100.0, 100.0, 200.0, 150.0),
        bounds(),
        false,
        1000.0,
    );
    let drawn = gesture.pointer_move(-500.0, 120.0, 1016.0);
    layer.gesture_preview(PaneId::new("f"), drawn);
    let release = gesture.pointer_up(-500.0, 120.0, 1032.0);
    layer.complete_release(&release, 1032.0);
    assert!(layer.settling().is_some());
    assert_eq!(layer.preview().map(|(_, rect)| rect), Some(drawn));

    let caught = layer.press(
        FloatGestureMode::Move,
        PaneId::new("f"),
        -500.0,
        120.0,
        float_rect(0.0, 100.0, 200.0, 150.0),
        bounds(),
        false,
        1048.0,
    );
    assert!(layer.settling().is_none());
    assert_eq!(caught.reached(-500.0, 120.0).drawn, drawn);
}

#[test]
fn float_layer_return_frames_follow_committed_state_or_clear() {
    let target = float_rect(0.0, 100.0, 200.0, 150.0);
    let state = floating_layout(target);
    let mut layer = FloatLayerGestures::new(bounds());
    let start = FloatSpringStart {
        pane_id: PaneId::new("f"),
        from: float_rect(-80.0, 100.0, 200.0, 150.0),
        target,
        velocity: Velocity { x: -400.0, y: 0.0 },
    };
    layer.complete_release(
        &FloatRelease {
            settlement: FloatSettlement::MoveFloat {
                pane_id: PaneId::new("f"),
                x: target.x,
                y: target.y,
            },
            spring: Some(start.clone()),
        },
        1000.0,
    );
    assert!(layer.frame(1016.0, &state).is_some());
    assert!(layer.preview().is_some());

    let mismatched = floating_layout(float_rect(20.0, 100.0, 200.0, 150.0));
    assert_eq!(layer.frame(1032.0, &mismatched), None);
    assert!(layer.preview().is_none());
    assert!(layer.settling().is_none());
}

#[test]
fn tab_strip_keyboard_click_close_and_quiet_rules_match_the_oracle() {
    let tabs = vec![TabId::new("a"), TabId::new("b"), TabId::new("c")];
    assert_eq!(
        chip_to_focus("ArrowLeft", &tabs, &TabId::new("a")),
        Some(TabId::new("c"))
    );
    assert_eq!(
        chip_to_focus("ArrowRight", &tabs, &TabId::new("c")),
        Some(TabId::new("a"))
    );
    assert_eq!(
        chip_to_focus("Home", &tabs, &TabId::new("c")),
        Some(TabId::new("a"))
    );
    assert_eq!(
        chip_to_focus("End", &tabs, &TabId::new("a")),
        Some(TabId::new("c"))
    );
    assert_eq!(chip_to_focus("x", &tabs, &TabId::new("a")), None);
    assert!(selects("Enter"));
    assert!(selects(" "));
    assert!(!selects("Space"));

    let pane = PaneNode {
        id: PaneId::new("p"),
        host: PaneHost::Dock,
        tabs: tabs.clone(),
        active_tab_id: Some(TabId::new("b")),
        rect: None,
    };
    assert!(!activation_changes(
        &PaneId::new("p"),
        &pane,
        &TabId::new("b")
    ));
    assert!(activation_changes(
        &PaneId::new("p"),
        &pane,
        &TabId::new("a")
    ));
    assert!(activation_changes(
        &PaneId::new("q"),
        &pane,
        &TabId::new("b")
    ));
    assert!(middle_click_closes(1, 0, true));
    assert!(!middle_click_closes(1, 1, true));
    assert!(!middle_click_closes(1, 0, false));
    assert!(!middle_click_closes(0, 0, true));
    assert!(quiet_chip(false, 1));
    assert!(!quiet_chip(false, 2));
    assert!(!quiet_chip(true, 1));

    let a = TabId::new("a");
    assert_eq!(
        chip_key_action(
            "ArrowRight",
            &tabs,
            &a,
            true,
            false,
            false,
            false,
            false,
            false
        ),
        ChipKeyAction::FocusChip(TabId::new("b"))
    );
    assert_eq!(
        chip_key_action("Enter", &tabs, &a, true, false, false, false, false, false),
        ChipKeyAction::SelectTab
    );
    assert_eq!(
        chip_key_action("Enter", &tabs, &a, false, false, false, false, false, false),
        ChipKeyAction::Ignore
    );
    assert_eq!(
        chip_key_action(
            "ArrowRight",
            &tabs,
            &a,
            true,
            true,
            false,
            false,
            false,
            false
        ),
        ChipKeyAction::Ignore
    );
    assert_eq!(
        chip_key_action("x", &tabs, &a, true, false, false, false, false, false),
        ChipKeyAction::Ignore
    );
    assert!(strip_window_drag_claimed(0));
    assert!(!strip_window_drag_claimed(1));
    assert!(pane_click_focuses(&PaneId::new("other"), &PaneId::new("p")));
    assert!(!pane_click_focuses(&PaneId::new("p"), &PaneId::new("p")));
    assert!(split_control_hidden(true, Some(SplitBlock::Budget)));
    assert!(!split_control_hidden(true, None));
    assert!(!split_control_hidden(false, Some(SplitBlock::Width)));
}

#[test]
fn strip_scroll_rules_keep_the_active_chip_clear_of_the_fade() {
    assert_eq!(hidden_sides(0.0, 100.0, 100.0), None);
    assert_eq!(hidden_sides(1.0, 100.0, 200.0), Some(HiddenSides::End));
    assert_eq!(hidden_sides(2.0, 100.0, 102.0), Some(HiddenSides::Start));
    assert_eq!(hidden_sides(2.0, 100.0, 200.0), Some(HiddenSides::StartEnd));
    assert_eq!(HiddenSides::StartEnd.as_attribute(), "start end");

    let box_rect = Rect {
        x: 100.0,
        y: 0.0,
        width: 200.0,
        height: 30.0,
    };
    let hidden_left = Rect {
        x: 60.0,
        y: 0.0,
        width: 80.0,
        height: 28.0,
    };
    assert_eq!(active_chip_scroll_delta(&box_rect, &hidden_left), -64.0);
    let hidden_right = Rect {
        x: 260.0,
        y: 0.0,
        width: 80.0,
        height: 28.0,
    };
    assert_eq!(active_chip_scroll_delta(&box_rect, &hidden_right), 64.0);
    let visible = Rect {
        x: 120.0,
        y: 0.0,
        width: 80.0,
        height: 28.0,
    };
    assert_eq!(active_chip_scroll_delta(&box_rect, &visible), 0.0);
    assert_eq!(
        active_chip_scroll_left(&box_rect, &hidden_right, 20.0, true, None),
        ActiveChipScroll {
            initial_jump: None,
            final_left: 84.0,
            jump_final: true,
        }
    );
    assert_eq!(
        active_chip_scroll_left(&box_rect, &hidden_right, 20.0, true, Some(50.0)),
        ActiveChipScroll {
            initial_jump: Some(50.0),
            final_left: 114.0,
            jump_final: false,
        }
    );
    assert_eq!(
        active_chip_scroll_left(&box_rect, &visible, 20.0, true, None),
        ActiveChipScroll {
            initial_jump: None,
            final_left: 20.0,
            jump_final: false,
        }
    );
}
