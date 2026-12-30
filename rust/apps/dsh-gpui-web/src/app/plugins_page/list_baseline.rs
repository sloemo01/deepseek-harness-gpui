//! GPUI Installed list with synthetic reducer replies, no Host or slot bridge.

use super::*;
use crate::stack_segment::measurement::{current, measured};
use dsh_client_ui_plugin_manager::units::{
    u151a::{
        DetailInput, INSTALLED_TAB, MineInput,
        detail_plan::DetailState,
        mine_model::GroupId,
        page_view::InstalledCardProbe,
    },
    u153b::{
        protocol::{Bundle, BundleRow},
        state::Status,
    },
};
use gpui::{
    AppContext as _, ScrollDelta, ScrollHandle, ScrollWheelEvent, TestAppContext, TouchPhase,
    VisualTestContext, point, size,
};
use std::{cell::RefCell, collections::BTreeSet, mem};

const PREFIX: &str = "fixture-plugin-";
const STEP: f32 = -32.0;
const STEPS: usize = 4;
/// Low enough that even 16 rows scroll in the left column.
const HEIGHT: f32 = 500.0;

fn bundle(index: usize) -> Bundle<BundleRow> {
    Bundle {
        name: format!("{PREFIX}{index:04}"),
        official: false,
        availability: Availability::Profile,
        install_target: None,
        version: Some("1.0.0".into()),
        description: Some("Synthetic package for the Installed list".into()),
        meta: None,
        installed: true,
        listed_by_default: None,
        source: None,
        optional: false,
        removable: true,
        update: None,
        enabled: false,
        read_only_reason: None,
        error: None,
        rows: Vec::new(),
    }
}

fn loaded_manager(rows: usize) -> Manager {
    let mut manager = Manager::new(None, || RequestId("fixture".into()), str::cmp);
    let effects = manager.act(Action::Load, 0);
    let [Effect::ReadInventory(ticket)] = effects.as_slice() else {
        panic!("unexpected fixture effects: {effects:?}");
    };
    assert_eq!(
        manager.receive(Event::Inventory(*ticket, Ok(true)), 1),
        [Effect::ReadPackages(*ticket)]
    );
    let response = Event::Packages(*ticket, Ok(((0..rows).map(bundle).collect(), Vec::new())));
    assert!(manager.receive(response, 2).is_empty());
    assert_eq!(manager.snapshot().status, Status::Ready);
    assert_eq!(manager.snapshot().packages.len(), rows);
    manager
}

struct Installed {
    manager: Manager,
    navigation: Navigation,
    scroll: ScrollHandle,
    column_scroll: ScrollHandle,
    scrollbar: Scrollbar,
    tabs: [Tab; 1],
    dispatch: Dispatch,
}

impl Installed {
    fn new(rows: usize, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        Self {
            manager: loaded_manager(rows),
            navigation: Navigation::default(),
            scroll: ScrollHandle::new(),
            column_scroll: ScrollHandle::new(),
            scrollbar: Scrollbar::default(),
            // Keep the native wide, tabbed header without mounting another page.
            tabs: [Tab {
                id: "fixture-other".into(),
                label: "Other".into(),
            }],
            dispatch: Rc::new(move |gesture, _, cx| {
                assert_eq!(gesture, PageGesture::Manager(Action::ToggleAddMenu));
                weak.update(cx, |view, cx| {
                    assert!(view.manager.act(Action::ToggleAddMenu, 3).is_empty());
                    cx.notify();
                })
                .unwrap();
            }),
        }
    }
}

impl Render for Installed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let scrollbar = self
            .scrollbar
            .always(
                &self.column_scroll,
                theme.scrollbar_thumb(Elevation::L1, false),
                theme.scrollbar_thumb(Elevation::L1, true),
            )
            .right(px(2.0))
            .into_any_element();
        let viewport = window.viewport_size();
        render_plugin_manager_page(
            PageInput {
                snapshot: self.manager.snapshot(),
                navigation: &self.navigation,
                ledger: &ConfigLedger::default(),
                tabs: &self.tabs,
                locale: Locale::En,
                animate_loading: true,
                viewport_width: viewport.width.into(),
                viewport_height: viewport.height.into(),
                install_spec_focused: false,
                scroll: self.scroll.clone(),
                body_scrollbar: None,
                mine: MineInput {
                    scroll: self.column_scroll.clone(),
                    scrollbar: Some(scrollbar),
                    expanded: [GroupId::Installed].into(),
                    ..MineInput::default()
                },
                slots: SlotContent::default(),
                row_filters: &HashMap::new(),
                version_disclosures: &HashMap::new(),
                install_guide_open: false,
                install_spec_editor: None,
                install_registry_editor: None,
                row_filter_editors: &HashMap::new(),
                activated: None,
                detail: Default::default(),
            },
            self.dispatch.clone(),
            cx,
        )
    }
}

#[derive(Default)]
struct Shell {
    page: Option<Entity<Installed>>,
    shown: bool,
    probe: bool,
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        gpui::div()
            .size_full()
            .bg(theme.palette.alias_bg_base)
            .font_family(theme.typography.text_family.clone())
            .children(self.page.as_ref().filter(|_| self.shown).cloned())
            .when(self.probe, |shell| {
                // Count after the cards without taking the window's finish
                // hook, which the deferred Add surface uses for its motion.
                shell.child(gpui::canvas(|_, _, _| (), |_, (), _, _| finish_sample()).absolute())
            })
    }
}

#[derive(Debug, Default)]
struct Picture {
    page_builds: usize,
    built: usize,
    paint_visits: usize,
    paint_outside_clip: usize,
    paint_in_clip: usize,
    built_outside_clip: usize,
    first_in_clip: Option<usize>,
    last_in_clip: Option<usize>,
}

#[derive(Default)]
struct Sample {
    current: Picture,
    built: BTreeSet<usize>,
    outside: BTreeSet<usize>,
    inside: BTreeSet<usize>,
    pictures: Vec<Picture>,
}

thread_local! {
    static SAMPLE: RefCell<Option<Sample>> = const { RefCell::new(None) };
}

fn record(f: impl FnOnce(&mut Sample)) {
    SAMPLE.with_borrow_mut(|sample| {
        if let Some(sample) = sample {
            f(sample);
        }
    });
}

fn index(name: &str) -> usize {
    name.strip_prefix(PREFIX).unwrap().parse().unwrap()
}

fn init_probe(cx: &mut Context<Shell>) {
    cx.set_global(InstalledCardProbe {
        page_built: || record(|sample| sample.current.page_builds += 1),
        card_built: |name| {
            record(|sample| {
                sample.current.built += 1;
                sample.built.insert(index(name));
            })
        },
        card_painted: |name, in_clip| {
            record(|sample| {
                sample.current.paint_visits += 1;
                if in_clip {
                    sample.current.paint_in_clip += 1;
                    sample.inside.insert(index(name));
                } else {
                    sample.current.paint_outside_clip += 1;
                    sample.outside.insert(index(name));
                }
            })
        },
    });
}

fn finish_sample() {
    record(|sample| {
        let mut picture = mem::take(&mut sample.current);
        picture.first_in_clip = sample.inside.first().copied();
        picture.last_in_clip = sample.inside.last().copied();
        picture.built_outside_clip = sample
            .outside
            .difference(&sample.inside)
            .filter(|&index| sample.built.contains(index))
            .count();
        sample.built.clear();
        sample.inside.clear();
        sample.outside.clear();
        sample.pictures.push(picture);
    });
}

fn wheel(cx: &mut VisualTestContext, scroll: &ScrollHandle, dy: f32, touch_phase: TouchPhase) {
    let bounds = scroll.bounds();
    cx.simulate_event(ScrollWheelEvent {
        position: point(bounds.left() + px(8.0), bounds.center().y),
        delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
        touch_phase,
        wheel: true,
        ..Default::default()
    });
}

fn baseline(rows: usize, probe: bool) {
    let mut app = TestAppContext::single();
    app.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, Locale::En));
    let (shell, cx) = app.add_window_view(|_, cx| {
        if probe {
            init_probe(cx);
        }
        Shell {
            probe,
            ..Shell::default()
        }
    });
    cx.simulate_resize(size(px(1280.0), px(HEIGHT)));
    cx.run_until_parked();

    let start = gpui::Instant::now();
    // GPUI's test app draws dirty windows when it flushes effects. An idle
    // sample can therefore contain no pictures; do not request a draw here.
    let sample =
        |label, ms, cx: &mut VisualTestContext, action: &mut dyn FnMut(&mut VisualTestContext)| {
            SAMPLE.with_borrow_mut(|sample| *sample = probe.then(Sample::default));
            gpui::at_test_frame(start + Duration::from_millis(ms), || {
                action(cx);
                cx.run_until_parked();
            });
            let pictures =
                SAMPLE.with_borrow_mut(|sample| sample.take().map(|sample| sample.pictures));
            if let Some(pictures) = &pictures {
                eprintln!("Plugins Installed {rows}: {label}: {pictures:?}");
            }
            pictures.unwrap_or_default()
        };
    let mut bytes = [(0, 0); 5];
    let mut scene = || {
        let mut checkpoint = |ix| {
            if !probe {
                let usage = current();
                bytes[ix] = (usage.retained, usage.peak);
            }
        };
        let mut page = None;
        let open = sample("open", 16, cx, &mut |cx| {
            page = Some(shell.update(cx, |shell, cx| {
                let page = cx.new(|cx| Installed::new(rows, cx));
                shell.page = Some(page.clone());
                shell.shown = true;
                cx.notify();
                page
            }));
        });
        checkpoint(0);
        let page = page.unwrap();
        let scroll = page.read_with(cx, |page, _| {
            assert_eq!(page.navigation.tab, INSTALLED_TAB);
            assert!(matches!(page.navigation.view, View::List));
            page.column_scroll.clone()
        });
        assert_eq!(scroll.offset().y, px(0.0));
        assert!(scroll.max_offset().height > px(-STEP * STEPS as f32));
        if probe {
            assert!(open.iter().any(|picture| picture.first_in_clip == Some(0)
                && picture.last_in_clip.is_some_and(|last| last < rows - 1)));
        }

        for ix in 0..STEPS {
            let moved = sample("wheel -32px", 32 + 16 * ix as u64, cx, &mut |cx| {
                let phase = if ix == 0 {
                    TouchPhase::Started
                } else {
                    TouchPhase::Moved
                };
                wheel(cx, &scroll, STEP, phase);
            });
            assert_eq!(scroll.offset().y, px(STEP * (ix + 1) as f32));
            if probe {
                assert!(moved.iter().any(|picture| picture.paint_in_clip > 0));
            }
        }
        checkpoint(1);

        let distance = f32::from(scroll.max_offset().height) + 32.0;
        let bottom = sample("bottom", 96, cx, &mut |cx| {
            wheel(cx, &scroll, -distance, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, -scroll.max_offset().height);
        checkpoint(2);
        sample("wheel at bottom", 112, cx, &mut |cx| {
            wheel(cx, &scroll, STEP, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, -scroll.max_offset().height);
        let top = sample("top", 128, cx, &mut |cx| {
            wheel(cx, &scroll, distance, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, px(0.0));
        checkpoint(3);
        sample("wheel at top", 144, cx, &mut |cx| {
            wheel(cx, &scroll, -STEP, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, px(0.0));

        for ms in [600, 616, 632] {
            sample("idle frame callbacks", ms, cx, &mut |cx| {
                cx.simulate_frame()
            });
        }
        if probe {
            assert!(
                bottom
                    .iter()
                    .any(|picture| picture.last_in_clip == Some(rows - 1))
            );
            assert!(top.iter().any(|picture| picture.first_in_clip == Some(0)));
            let packages = page.read_with(cx, |page, _| page.manager.snapshot().packages.clone());
            let more = cx.debug_bounds("plugin-installed-add-disclosure").unwrap();
            let adjacent = sample("Add menu disclosure click", 648, cx, &mut |cx| {
                cx.simulate_click(more.center(), gpui::Modifiers::default());
            });
            assert!(!adjacent.is_empty());
            page.read_with(cx, |page, _| {
                let snapshot = page.manager.snapshot();
                assert!(snapshot.add_menu_open && !snapshot.install.open);
                assert_eq!(snapshot.packages, packages);
            });
        }

        let closed = sample(
            "closed (page retained, requested teardown picture)",
            664,
            cx,
            &mut |cx| {
                shell.update(cx, |shell, cx| {
                    shell.shown = false;
                    cx.notify();
                });
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear();
                });
            },
        );
        checkpoint(4);
        assert!(!probe || !closed.is_empty());
        assert!(
            closed
                .iter()
                .all(|picture| picture.built == 0 && picture.paint_visits == 0)
        );
    };
    if probe {
        scene();
    } else {
        measured(scene);
        eprintln!(
            "Plugins Installed {rows}: probe-free (retained, cumulative peak) bytes \
            open/wheel/bottom/top/closed-retained {bytes:?}"
        );
    }
    app.quit();
}

/// One installed plugin's page, with what its buttons sent.
struct Opened {
    manager: Manager,
    detail: DetailState,
    sent: Rc<RefCell<Vec<PageGesture>>>,
}

impl Render for Opened {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let page = cx.weak_entity();
        let sent = self.sent.clone();
        let navigation = Navigation {
            view: View::Package {
                name: format!("{PREFIX}0000"),
                origin: Default::default(),
            },
            ..Navigation::default()
        };
        render_plugin_manager_page(
            PageInput {
                snapshot: self.manager.snapshot(),
                navigation: &navigation,
                ledger: &ConfigLedger::default(),
                tabs: &[],
                locale: Locale::En,
                animate_loading: false,
                viewport_width: viewport.width.into(),
                viewport_height: viewport.height.into(),
                install_spec_focused: false,
                scroll: Default::default(),
                body_scrollbar: None,
                mine: MineInput::default(),
                slots: SlotContent::default(),
                row_filters: &HashMap::new(),
                version_disclosures: &HashMap::new(),
                install_guide_open: false,
                install_spec_editor: None,
                install_registry_editor: None,
                row_filter_editors: &HashMap::new(),
                activated: None,
                detail: DetailInput {
                    state: self.detail.clone(),
                    on: Rc::new(move |gesture, _, cx| {
                        let _ = page.update(cx, |page, cx| {
                            page.detail.apply(gesture);
                            cx.notify();
                        });
                    }),
                },
            },
            Rc::new(move |gesture, _, _| sent.borrow_mut().push(gesture)),
            cx,
        )
    }
}

#[test]
fn a_plugin_page_keeps_uninstall_in_its_menu_and_moves_the_facts_into_a_tab() {
    let mut app = TestAppContext::single();
    app.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, Locale::En));
    let sent = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view({
        let sent = sent.clone();
        move |_, _| Opened {
            manager: loaded_manager(1),
            detail: DetailState::default(),
            sent,
        }
    });
    cx.simulate_resize(size(px(1280.0), px(900.0)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("plugin-detail-enable").is_some());
    assert!(cx.debug_bounds("plugin-detail-information").is_some());
    assert!(cx.debug_bounds("plugin-detail-tab-information").is_none());
    assert!(cx.debug_bounds("plugin-detail-uninstall").is_none());
    let more = cx.debug_bounds("plugin-detail-more").expect("the menu button");
    cx.simulate_click(more.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    let uninstall = cx.debug_bounds("plugin-detail-uninstall").expect("the menu");
    cx.simulate_click(uninstall.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    let name = format!("{PREFIX}0000");
    assert!(sent.borrow().contains(&PageGesture::Manager(Action::Uninstall(name))));

    cx.simulate_resize(size(px(390.0), px(900.0)));
    cx.run_until_parked();
    cx.redraw_debug_bounds();
    assert!(cx.debug_bounds("plugin-detail-information").is_none());
    let tab = cx.debug_bounds("plugin-detail-tab-information").expect("the third tab");
    cx.simulate_click(tab.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("plugin-detail-information").is_some());
    app.quit();
}

/// The column draws the rows near the view, not all of them.
#[test]
fn installed_list_builds_only_rows_near_the_view() {
    let mut app = TestAppContext::single();
    app.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, Locale::En));
    let (shell, cx) = app.add_window_view(|_, cx| {
        init_probe(cx);
        Shell { probe: true, ..Shell::default() }
    });
    cx.simulate_resize(size(px(1280.0), px(HEIGHT)));
    cx.run_until_parked();
    SAMPLE.with_borrow_mut(|sample| *sample = Some(Sample::default()));
    shell.update(cx, |shell, cx| {
        shell.page = Some(cx.new(|cx| Installed::new(300, cx)));
        shell.shown = true;
        cx.notify();
    });
    cx.run_until_parked();
    let pictures = SAMPLE.with_borrow_mut(|sample| sample.take().unwrap().pictures);
    // 500px of window and 200px beyond it hold under 25 rows of 36px.
    assert!(pictures.iter().all(|picture| picture.built <= 25), "{pictures:?}");
    assert!(pictures.iter().any(|picture| picture.built > 0), "{pictures:?}");
    assert!(cx.debug_bounds("plugin-mine-row-fixture-plugin-0000").is_some());
    assert!(cx.debug_bounds("plugin-mine-row-fixture-plugin-0299").is_none());
    app.quit();
}

#[test]
fn plugins_installed_baseline_16() {
    baseline(16, true);
    baseline(16, false);
}

#[test]
#[ignore = "heavy Installed list paint and allocation sample; run explicitly"]
fn plugins_installed_baseline_300() {
    baseline(300, true);
    baseline(300, false);
}
