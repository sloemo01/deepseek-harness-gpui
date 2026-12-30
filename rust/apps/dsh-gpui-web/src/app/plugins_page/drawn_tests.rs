//! The Plugins page as it is drawn, without a Host.

use std::time::Duration;

use super::*;
use serde_json::json;
use dsh_client_ui_plugin_manager::units::u153b::protocol::{Bundle, BundleRow, PluginEntry};
use gpui::VisualTestContext;

const MARKET: &str = "@deepseek-ai/dsh-client-ui-plugin-market";

/// A bundle with one row that runs.
fn bundle(name: &str, row_id: &str, module: &str) -> (Bundle<BundleRow>, PluginEntry) {
    let entry_id = EntryId(format!("include:{row_id}"));
    let row = BundleRow {
        entry_id: Some(entry_id.clone()),
        row_id: row_id.into(),
        module_name: module.into(),
        meta: None,
    };
    let bundle = Bundle {
        name: name.into(),
        official: true,
        availability: Availability::Profile,
        install_target: None,
        version: Some("1.0.0".into()),
        description: None,
        meta: None,
        installed: true,
        listed_by_default: None,
        source: None,
        optional: false,
        removable: false,
        update: None,
        enabled: true,
        read_only_reason: None,
        error: None,
        rows: vec![row],
    };
    let phase = Some(FiberPhase::Active);
    let entry = PluginEntry {
        entry_id,
        enabled: true,
        phase,
        diagnostic: None,
        read_only_reason: None,
    };
    (bundle, entry)
}

fn computer_use() -> (Bundle<BundleRow>, PluginEntry) {
    use crate::app::cua_authorize::{ITEM, ROW_MODULE};
    bundle("@deepseek-ai/dsh-web-app", ITEM, ROW_MODULE)
}

fn market() -> (Bundle<BundleRow>, PluginEntry) {
    bundle(
        "@deepseek-ai/dsh-experimental-plugin-market-bundle",
        "market",
        MARKET,
    )
}

fn connectors() -> (Bundle<BundleRow>, PluginEntry) {
    use crate::app::connectors::BUNDLE;
    bundle(BUNDLE, "connectors", BUNDLE)
}

/// The page with these bundles in its list.
fn opened(
    bundles: Vec<(Bundle<BundleRow>, PluginEntry)>,
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<crate::app::Hero>,
    Entity<PluginManagerSurface>,
    &mut VisualTestContext,
) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let (hero, cx) = cx.add_window_view(|window, cx| crate::app::Hero::new(window, cx));
    cx.update(|window, cx| {
        hero.update(cx, |hero, cx| {
            hero.open_plugins_at(PluginsTarget::List, window, cx)
        })
    });
    let page = hero.read_with(cx, |hero, _| {
        hero.pages.plugins().expect("the page").clone()
    });
    page.update(cx, |page, cx| {
        page.manager = Manager::new(None, || RequestId("1".into()), str::cmp);
        let started = page.manager.act(Action::Load, 0);
        let [Effect::ReadInventory(ticket)] = started.as_slice() else {
            panic!("{started:?}")
        };
        page.manager.receive(Event::Inventory(*ticket, Ok(true)), 1);
        page.manager
            .receive(Event::Packages(*ticket, Ok(bundles.into_iter().unzip())), 2);
        page.apply_settings_directory(&[], true, cx);
        page.update_discover_tab(cx);
        cx.notify();
    });
    cx.simulate_resize(gpui::size(px(1280.), px(821.)));
    cx.run_until_parked();
    (hero, page, cx)
}

fn at(name: &'static str, cx: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"))
}

#[gpui::test]
fn the_permissions_follow_the_picture(cx: &mut gpui::TestAppContext) {
    let (_, page, cx) = opened(vec![computer_use()], cx);
    page.update(cx, |page, cx| {
        page.show_item(crate::app::cua_authorize::ITEM, cx)
    });
    for (width, height) in [
        (700., 821.),
        (700., 1400.),
        (1280., 821.),
        (1280., 1400.),
        (1800., 821.),
    ] {
        cx.simulate_resize(gpui::size(px(width), px(height)));
        cx.run_until_parked();
        // The page is laid out by the width that the frame before measured.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let (text, picture) = (
            at("plugin-detail-identity", cx),
            at("plugin-detail-preview", cx),
        );
        let permissions = at("computer-use-permissions", cx);
        assert_eq!(
            permissions.top() - picture.bottom().max(text.bottom()),
            px(32.),
            "{width}: {picture:?} {permissions:?}"
        );
    }
}

/// Short pages leave the layout engine free to try the page at its content's size.
#[gpui::test]
fn the_bar_keeps_the_whole_width_on_every_page(cx: &mut gpui::TestAppContext) {
    let (_, page, cx) = opened(vec![computer_use(), market()], cx);
    page.update(cx, |page, cx| {
        let served = [agent_loop_card::NAMESPACE, shell_card::BASH_NS, web_search_card::WEB_SEARCH_NS]
            .map(|ns| json!({ "ns": ns, "revision": 1, "value": {}, "base": {}, "user": {} }));
        page.apply_settings_directory(&served, true, cx);
    });
    let pages = [
        None,
        Some(crate::app::cua_authorize::ITEM),
        Some(agent_loop_card::NAMESPACE),
        Some(shell_card::ENTRY_ID),
        Some(web_search_card::ENTRY_ID),
    ];
    for item in pages {
        if let Some(item) = item {
            page.update(cx, |page, cx| page.show_item(item, cx));
        }
        // In a narrow window a page has a way back in place of the bar.
        let narrow = item.is_none().then_some(700.);
        for width in narrow.into_iter().chain((0..12).map(|step| 1000. + 75. * step as f32)) {
            cx.simulate_resize(gpui::size(px(width), px(821.)));
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let (bar, list) = (at("plugin-page-bar", cx), at("plugin-mine-scroll", cx));
            assert!(bar.left() <= list.left(), "{item:?} {width}: {bar:?} {list:?}");
            assert_eq!(bar.right(), px(width), "{item:?} {width}: {bar:?}");
            assert!(bar.size.height <= px(53.), "{item:?} {width}: {bar:?}");
        }
    }
}

#[gpui::test]
fn the_built_in_titles_have_an_entry_and_a_page_with_their_model(cx: &mut gpui::TestAppContext) {
    let (_, page, cx) = opened(vec![computer_use()], cx);
    page.update(cx, |page, cx| {
        let served = json!({ "ns": "auxiliary-model-session-title", "revision": 0, "value": {} });
        page.apply_settings_directory(&[served], true, cx);
    });
    cx.run_until_parked();
    let listed = |page: &PluginManagerSurface| {
        page.ledger.items.iter().map(|item| item.id.clone()).collect::<Vec<_>>()
    };
    page.read_with(cx, |page, _| {
        assert_eq!(listed(page).last().map(String::as_str), Some(auxiliary::TITLES_ITEM));
    });
    page.update(cx, |page, cx| page.show_item(auxiliary::TITLES_ITEM, cx));
    cx.run_until_parked();
    at("builtin-titles-page", cx);
}

#[gpui::test]
fn the_scrollbar_of_the_list_stands_beside_the_rows(cx: &mut gpui::TestAppContext) {
    let (_, _, cx) = opened(vec![computer_use()], cx);
    for width in [700., 1280.] {
        cx.simulate_resize(gpui::size(px(width), px(821.)));
        cx.run_until_parked();
        let (row, list) = (
            at("plugin-mine-row-ui-cua", cx),
            at("plugin-mine-scroll", cx),
        );
        assert!(
            list.right() - row.right() >= px(10.),
            "{width}: {list:?} {row:?}"
        );
    }
}

#[gpui::test]
fn connectors_stand_in_the_list_and_have_no_tab(cx: &mut gpui::TestAppContext) {
    let (hero, page, cx) = opened(vec![market(), connectors()], cx);
    page.read_with(cx, |page, _| {
        let tabs: Vec<_> = page.tabs.iter().map(|tab| tab.id.as_str()).collect();
        assert_eq!(tabs, [DISCOVER_ID]);
        assert!(page.connectors_listed());
    });
    at("plugin-mine-row-connector:notion", cx);

    let package = crate::app::connectors::packages().remove(0);
    let key = crate::app::connectors::page_of(&package).unwrap();
    cx.update(|window, cx| hero.update(cx, |hero, cx| hero.open_connector(&package, window, cx)));
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert_eq!(page.navigation.tab, "installed");
        assert!(matches!(&page.navigation.view, View::TabPage { page, .. } if *page == key));
    });
    for width in [700., 1000., 1280., 1800.] {
        cx.simulate_resize(gpui::size(px(width), px(821.)));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let (column, actions) = (at("connector-page", cx), at("connector-page-actions", cx));
        let picture = at("connector-page-preview", cx);
        assert_eq!(picture.top() - actions.bottom(), px(24.), "{width}");
        assert_eq!(
            (picture.right(), picture.bottom()),
            (column.right(), column.bottom()),
            "{width}"
        );
    }
}

#[gpui::test]
fn the_line_glides_to_the_tab_and_the_page_comes_after_the_old_one(cx: &mut gpui::TestAppContext) {
    let (_, page, cx) = opened(vec![market(), computer_use()], cx);
    // By then the page itself has come in.
    let start = gpui::Instant::now() + Duration::from_secs(2);
    let mut draw = |ms: u64, cx: &mut VisualTestContext| {
        gpui::at_test_frame(start + Duration::from_millis(ms), || {
            page.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        });
    };
    draw(0, cx);
    let names = (
        at("plugin-tab-installed", cx),
        at("plugin-tab-discover", cx),
    );
    page.update(cx, |page, _| page.navigation.set_tab(DISCOVER_ID.into()));
    draw(10, cx);
    let leaving =
        |page: &PluginManagerSurface| page.tab_move.leaving().map(|page| page.tab.clone());
    assert_eq!(
        page.read_with(cx, |page, _| leaving(page)),
        Some("installed".into())
    );
    assert_eq!(
        page.read_with(cx, |page, _| page.navigation.tab.clone()),
        DISCOVER_ID
    );
    draw(120, cx);
    assert_eq!(page.read_with(cx, |page, _| leaving(page)), None);
    let halfway = page.read_with(cx, |page, _| page.tab_move.line.painted().unwrap());
    let (from, to) = (f32::from(names.0.left()), f32::from(names.1.left()));
    assert!(
        from < halfway.0 && halfway.0 < to,
        "{halfway:?} between {from} and {to}"
    );
    draw(500, cx);
    let end = page.read_with(cx, |page, _| page.tab_move.line.painted().unwrap());
    assert_eq!(end, (to, f32::from(names.1.size.width)));
    assert_eq!(
        (
            at("plugin-tab-installed", cx),
            at("plugin-tab-discover", cx)
        ),
        names,
        "no name moves"
    );
}

#[gpui::test]
fn the_version_information_is_a_tab_beside_the_settings(cx: &mut gpui::TestAppContext) {
    use dsh_client_ui_plugin_manager::units::u153b::navigation::{Origin, View};
    let mut voice = bundle("@deepseek-ai/voice", "voice", "voice");
    voice.0.optional = true;
    let (_, page, cx) = opened(vec![voice], cx);
    page.update(cx, |page, cx| {
        page.navigation.set_view(View::Package {
            name: "@deepseek-ai/voice".into(),
            origin: Origin::default(),
        });
        cx.notify();
    });
    cx.simulate_resize(gpui::size(px(1280.), px(1400.)));
    let mut draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.redraw_debug_bounds();
    };
    draw(cx);
    assert!(cx.debug_bounds("plugin-detail-information").is_none());
    let tab = at("plugin-detail-tab-information", cx);
    cx.simulate_click(tab.center(), gpui::Modifiers::default());
    draw(cx);
    assert!(cx.debug_bounds("plugin-detail-information").is_some());
    let settings = at("plugin-detail-tab-settings", cx);
    cx.simulate_click(settings.center(), gpui::Modifiers::default());
    draw(cx);
    assert!(cx.debug_bounds("plugin-detail-information").is_none());
}
