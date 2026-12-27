use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::super::{Summary, TierIndexes, access_archived, classify_package};
use super::*;

const NATIVE: Level = Level::Native;
const ORIGINAL: Level = Level::Original;

fn write(dir: &Path, manifest: &str, files: &[(&str, &str)]) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("package.json"), manifest).unwrap();
    for (name, text) in files {
        fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
        fs::write(dir.join(name), text).unwrap();
    }
}

const CLIENT: &str = r#"{"name":"subject","exports":{".":"./lib/index.js","./client":"./lib/client.js"},"dsh":{"client":{"platform":"web"}}}"#;

fn package(files: &[(&str, &str)]) -> PluginTier {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), CLIENT, files);
    classify_package(root.path())
}

/// The plugin whose client applies `body`, with `outside` beside it.
fn client(outside: &str, body: &str) -> PluginTier {
    package(&[
        ("lib/index.js", ""),
        ("lib/client.js", &format!("{outside}\nexport function apply(ctx) {{\n{body}\n}}")),
    ])
}

fn slot(name: &str) -> String {
    format!(r#"ctx.slots.inject("{name}", () => ctx.slots.register({{ key: "mine" }}, Mine));"#)
}

fn index(plugins: Vec<(&str, PluginTier)>) -> TierIndex {
    let plugins: BTreeMap<String, PluginTier> =
        plugins.into_iter().map(|(name, plugin)| (name.to_owned(), plugin)).collect();
    TierIndex {
        schema_version: super::super::SCHEMA_VERSION,
        generated_at: String::new(),
        cordis_lock_hash: String::new(),
        indexes: TierIndexes::of(&plugins),
        summary: Summary::of(&plugins),
        plugins,
    }
}

/// The guess, which must be the same from the archived index.
#[track_caller]
fn guess(plugin: PluginTier) -> (Level, Vec<Reason>) {
    let built = guessed_level(&plugin);
    let index = index(vec![("subject", plugin)]);
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&index).unwrap();
    let archived = access_archived(&bytes).unwrap();
    assert_eq!(guessed_level(archived.plugins.get("subject").unwrap()), built);
    built
}

#[track_caller]
fn expect(plugin: PluginTier, level: Level, reasons: &[Reason]) {
    let page = plugin.page_use.clone();
    assert_eq!(guess(plugin), (level, reasons.to_vec()), "{page:?}");
}

#[test]
fn a_plugin_without_a_client_or_with_an_empty_one_shows_nothing() {
    let root = tempfile::tempdir().unwrap();
    // A file named like a client is not one, and nothing loads the stylesheet.
    write(
        root.path(),
        r#"{"name":"backend","main":"./lib/index.js"}"#,
        &[
            ("lib/index.js", "export function apply(ctx) { ctx.tools.register({ name: 'x' }) }"),
            ("lib/client.js", "document.querySelector('[data-slot=\"sidebar\"]').remove()"),
            ("site.css", "body{font-size:20px} [data-slot=\"sidebar\"]{display:none}"),
        ],
    );
    expect(classify_package(root.path()), Level::Nothing, &[Reason::NothingOnScreen]);
    expect(
        package(&[("lib/client.js", "export function apply(ctx) {}")]),
        Level::Nothing,
        &[Reason::NothingOnScreen],
    );
}

#[test]
fn every_place_the_native_window_draws_stays_native() {
    for name in COPIED_SLOTS.iter().chain(&PLACED_SLOTS).filter(|name| **name != "main") {
        let (level, reasons) = guess(client("", &slot(name)));
        assert_eq!((level, &reasons[..]), (NATIVE, &[Reason::DrawsIn(place(name))][..]), "{name}");
    }
}

#[test]
fn the_places_native_draws_are_those_of_the_page_bridge() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let bridge = fs::read_to_string(root.join("apps/web/src/gpui-bridge-surfaces.ts")).unwrap();
    let from = bridge.find("MAPPED_SLOTS").unwrap();
    let list = &bridge[from..from + bridge[from..].find("\n}").unwrap()];
    let mut mapped: Vec<&str> = list
        .lines()
        .filter_map(|line| line.trim().strip_prefix('\'')?.split_once('\'').map(|(name, _)| name))
        .collect();
    mapped.sort_unstable();
    assert_eq!(mapped, COPIED_SLOTS);

    let views = root.join("rust/apps/dsh-gpui-web/src/platform/plugin_tool_views.js");
    let views = fs::read_to_string(views).unwrap();
    for name in PLACED_SLOTS.iter().filter(|name| **name != "settings.section") {
        assert!(views.contains(&format!("'{name}'")), "{name}");
    }
}

#[test]
fn a_place_native_lacks_needs_the_original() {
    for (name, place) in [
        ("sidebar", Place::Sidebar),
        ("sidebar.session.row.trailing", Place::Sidebar),
        ("rightbar", Place::RightPanel),
        ("root", Place::Window),
        ("shell.leading", Place::Window),
        ("main.conversation", Place::OwnPage),
        ("conversation.chat.node", Place::Replies),
        ("conversation.session.header.corner", Place::Header),
        ("conversation.composer.bar", Place::MessageBox),
        ("conversation.hero.brand.mark", Place::StartScreen),
        ("contextMenu.content", Place::Menus),
        ("settings.general.group.data.item", Place::Settings),
        // The highest place counts.
    ] {
        let both = slot("sidebar.footer.action") + &slot(name);
        expect(client("", &both), ORIGINAL, &[Reason::DrawsOnlyInOriginal(place)]);
    }
    expect(client("", &slot("someone.elses")), ORIGINAL, &[Reason::CannotTell]);
}

#[test]
fn a_page_of_its_own_needs_its_sidebar_entry() {
    expect(client("", &slot("main")), ORIGINAL, &[Reason::DrawsOnlyInOriginal(Place::OwnPage)]);
    expect(
        client("", &(slot("main") + &slot("sidebar.panellist"))),
        NATIVE,
        &[Reason::DrawsIn(Place::Sidebar), Reason::DrawsIn(Place::OwnPage)],
    );
}

#[test]
fn a_lost_icon_is_not_worth_the_original() {
    let both = slot("settings.section") + &slot("settings.section.icon");
    expect(client("", &both), NATIVE, &[Reason::DrawsIn(Place::Settings)]);
    expect(client("", &slot("settings.plugin.item")), NATIVE, &[Reason::AddsNothingVisible]);
}

#[test]
fn slots_are_read_however_the_client_spells_them() {
    for body in [
        r#"ctx.get("slots").inject("sidebar", () => ctx.get("slots").register({ key: "m" }, Mine))"#,
        r#"ctx.slots?.inject("sidebar", () => ctx.slots.register({ key: "m" }, Mine))"#,
        r#"const s = ctx.slots; s.inject("sidebar", () => s.register({ key: "m" }, Mine))"#,
        r#"const PLACE = "sidebar"; ctx.slots.inject(PLACE, () => ctx.slots.register({ key: "m" }, Mine))"#,
        r#"const PLACE = "sidebar"; ctx.slots.register({ name: PLACE, key: "m" }, Mine)"#,
    ] {
        expect(client("", body), ORIGINAL, &[Reason::DrawsOnlyInOriginal(Place::Sidebar)]);
    }
    let unread = r#"for (const place of ctx.places) ctx.slots.inject(place, () => ctx.slots.register({ key: "m" }, Mine));"#;
    expect(client("", unread), ORIGINAL, &[Reason::CannotTell]);
    // A second, readable injection does not explain the first.
    expect(client("", &(slot("settings.section") + unread)), ORIGINAL, &[Reason::CannotTell]);
    // A helper is explained by the names its registrations carry.
    let helper = r#"const add = (place, make) => ctx.slots.inject(place, make);
add("sidebar.footer.action", () => ctx.slots.register({ name: "sidebar.footer.action", id: "m" }, Mine));"#;
    expect(client("", helper), NATIVE, &[Reason::DrawsIn(Place::Sidebar)]);
}

#[test]
fn a_helper_is_read_by_the_slots_it_is_called_with() {
    let define = "const spot = (name, id) => { const View = () => null; ctx.slots.inject(name, () => ctx.slots.register({ name, id, order: 5 }, View)) };\n";
    let head = r#"spot("conversation.session.header.actions", "a");"#;
    let both = format!("{define}{head} const SIDE = 'sidebar.footer.action'; spot(SIDE, 'b');");
    expect(client("", &both), NATIVE, &[Reason::DrawsIn(Place::Sidebar), Reason::DrawsIn(Place::Header)]);
    let function = both.replace("const spot = (name, id) => {", "function spot(name, id) {");
    expect(client("", &function), NATIVE, &[Reason::DrawsIn(Place::Sidebar), Reason::DrawsIn(Place::Header)]);
    let elsewhere = format!(r#"{define}{head} spot("sidebar", "b");"#);
    expect(client("", &elsewhere), ORIGINAL, &[Reason::DrawsOnlyInOriginal(Place::Sidebar)]);

    // One call out of sight is enough to know nothing.
    for unread in [
        "spot(pick(), 'b');",
        "spot(`conversation.${kind}`, 'b');",
        "spot('conversation.' + kind, 'b');",
        "spot(...more);",
        "more.forEach(spot);",
        "exports.spot = spot;",
    ] {
        expect(client("", &format!("{define}{head} {unread}")), ORIGINAL, &[Reason::CannotTell]);
    }
    expect(client("", define), ORIGINAL, &[Reason::CannotTell]);
    // Not the helper's name any more.
    for changed in ["name = pick();", "for (const name of places)", "places.forEach(name =>", "places.forEach((name, i) =>"] {
        let helper = format!("const spot = (name, id) => {{ {changed} ctx.slots.inject(name, () => ctx.slots.register({{ key: id }}, Mine)) }};\n{head}");
        let helper = if changed.ends_with("=>") { helper.replacen(" };", ") };", 1) } else { helper };
        expect(client("", &helper), ORIGINAL, &[Reason::CannotTell]);
    }
}

#[test]
fn slots_inside_its_own_entry_count_only_where_native_cannot_copy_it() {
    let nested = |name: &str| {
        format!(
            r#"ctx.slots.inject("{name}", () => ctx.slots.register({{ key: "m", children: {{ "mine.row": {{ kind: "list" }} }} }}, Mine));
ctx.slots.inject("mine.row", () => ctx.slots.register({{ key: "a" }}, Row));"#
        )
    };
    expect(client("", &nested("plugins.bundle.config")), ORIGINAL, &[Reason::OpensOwnPlaces]);
    expect(client("", &nested("settings.section")), NATIVE, &[Reason::DrawsIn(Place::Settings)]);
}

#[test]
fn what_native_provides_does_not_need_the_original() {
    let tool = slot("tool.call.toolview");
    for (outside, reasons) in [
        // Code blocks, also when a bundler keeps the selector elsewhere.
        (
            r#"const at = ".md-code-block, .code-block";
new MutationObserver(() => document.querySelectorAll(at)).observe(document.body, { childList: true, subtree: true });"#,
            vec![Reason::DrawsIn(Place::Replies), Reason::ChangesCodeBlocks],
        ),
        (
            r#"const kit = { at: ".md-code-block" }; document.querySelectorAll(kit.at);"#,
            vec![Reason::DrawsIn(Place::Replies), Reason::ChangesCodeBlocks],
        ),
        // Theme tokens and a wallpaper on the page root.
        (
            r#"const css = ":root{--dsw-alias-bg-base:#123} [data-theme=dark]{--dsw-alias-bg-base:#000} body{background:url(/w.png);margin:0}";"#,
            vec![Reason::DrawsIn(Place::Replies), Reason::ChangesColors],
        ),
        (
            r#"for (const [k, v] of tokens) document.documentElement.style.setProperty(k, v);
document.body.style.backgroundImage = "url(/w.png)"; document.body.style.userSelect = "none";"#,
            vec![Reason::DrawsIn(Place::Replies), Reason::ChangesColors],
        ),
        (
            "ctx.theme.overrideTokens({});",
            vec![Reason::DrawsIn(Place::Replies), Reason::ChangesColors],
        ),
        // Its own styles, elements, copy helper and theme watcher.
        (
            r#"const css = ".mine-row{color:red} .mine-row button{color:red} .x1_row:hover{color:red} @keyframes mine{from{top:0}50%{top:1px}to{top:2px}} *{box-sizing:border-box}";
const at = "x1_row";
if (!document.getElementById("mine-style")) { const tag = document.createElement("style"); tag.id = "mine-style"; document.head.appendChild(tag); }
const mine = { className: "mine-row", "data-mine-id": 1 };
document.querySelector(".mine-row"); document.querySelectorAll(`[data-mine-id="${id}"]`); document.querySelector('meta[name="theme-color"]');
document.body.appendChild(area); area.select(); document.execCommand("copy"); area.remove();
new MutationObserver(paint).observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
new ResizeObserver(paint).observe(document.body);
window.addEventListener("resize", paint);
root.closest(".mine-row"); root.querySelector("input"); root.closest("textarea, [contenteditable]");
document.getElementById(`${kind}-row`); document.getElementById(event.key);
const scoped = ".mine-row [data-tone]{color:red} .mine-row>div:not([data-variant=compact]) h1{color:red} .AbCd12_one{top:0} .AbCd12_two{top:0}"; const names = { one: "AbCd12_one" };
const code = "a?b[`x`](c)={t:`z`}; :{div:n}";
loader.import(state); const kit = { async import(at, picks) { return at } };
const ok = (() => { try { new Function(""); return true } catch { return false } })();
const all = new Function("return this")(); t.callback = new Function("return " + t.callback)();
Array.prototype.at = Array.prototype.at || at; Promise.prototype.finally = done;
const icon = document.createElement("link"); icon.rel = "icon"; document.head.appendChild(icon);"#,
            vec![Reason::DrawsIn(Place::Replies)],
        ),
        // A frame's document and a shadow root style only themselves.
        (
            "const frame = `<!doctype html><style>body{font:12px x} button{color:red}</style>`; const shadow = `:host{color:red} button{color:red}`;",
            vec![Reason::DrawsIn(Place::Replies)],
        ),
        // Drawing on a canvas or in a frame inside its own place.
        (
            r#"function Mine() { return h("div", null, h("canvas"), h("iframe"), h("video")) }"#,
            vec![Reason::DrawsIn(Place::Replies)],
        ),
    ] {
        expect(client(outside, &tool), NATIVE, &reasons);
    }
}

#[test]
fn every_way_of_working_on_the_page_needs_the_original() {
    let settings = slot("settings.section");
    for (outside, reason) in [
        (r#"document.querySelector('[data-slot="sidebar"]').remove()"#, Reason::Changes(ShellRegion::Sidebar)),
        (r#"document.body.querySelector('[data-slot="sidebar.right"]')"#, Reason::Changes(ShellRegion::Rightbar)),
        (r#"root.ownerDocument.querySelector('[data-slot="conversation.session.header"]')"#, Reason::Changes(ShellRegion::Header)),
        (r#"event.target.closest('[data-slot="conversation.chat"]')"#, Reason::Changes(ShellRegion::Conversation)),
        (r#"document.querySelector("textarea")"#, Reason::Changes(ShellRegion::Composer)),
        (r#"document.querySelector('[class*="sidebar"]'); const own = "my-sidebar-row";"#, Reason::Changes(ShellRegion::Sidebar)),
        (r#"const css = "[data-slot=\"sidebar\"] nav{width:9px}""#, Reason::Changes(ShellRegion::Sidebar)),
        (r#"const css = ".mine-on [data-slot=\"sidebar\"]{width:9px}""#, Reason::Changes(ShellRegion::Sidebar)),
        (
            r#"row.dataset.mineRow = ''; const css = "nav:has([data-slot=\"sidebar.panellist\"]) button:not(:has([data-mine-row])){display:none}""#,
            Reason::Changes(ShellRegion::Sidebar),
        ),
        (r#"document.querySelector(".EvIC1a_status")"#, Reason::ChangesPage),
        (r#"document.querySelector(".panel"); const label = "Open the panel";"#, Reason::ChangesPage),
        (r#"document.querySelectorAll("[role=dialog]")"#, Reason::ChangesPage),
        ("document.elementFromPoint(1, 2)", Reason::ChangesPage),
        ("document.querySelector(find(kind))", Reason::CannotTell),
        ("document.querySelector(`.${kind}`)", Reason::CannotTell),
        (r#"document.querySelector("." + kind)"#, Reason::CannotTell),
        (r#"document.getElementById("root")"#, Reason::ChangesPage),
        (r#"document.querySelector("[contenteditable]")"#, Reason::Changes(ShellRegion::Composer)),
        (r#"const css = "button{border-radius:0}""#, Reason::RestylesPage),
        (r#"const css = "::-webkit-scrollbar{width:4px}""#, Reason::RestylesPage),
        (r#"const css = "body{font-family:Comic Sans MS}""#, Reason::RestylesPage),
        (r#"const css = "body::before{content:'';background:url(/w.png)}""#, Reason::RestylesPage),
        (r#"const css = "body{background:linear-gradient(red,blue)}""#, Reason::RestylesPage),
        (r#"const css = ".EvIC1a_status{color:red}""#, Reason::RestylesPage),
        (r#"document.documentElement.classList.add("mine-on"); const css = ".mine-on button{color:red}""#, Reason::RestylesPage),
        (r#"document.documentElement.style.filter = "invert(1)""#, Reason::RestylesPage),
        ("new MutationObserver(all).observe(document.body, { childList: true, subtree: true })", Reason::WatchesPage),
        ("const page = document.body; new MutationObserver(all).observe(page, { childList: true })", Reason::WatchesPage),
        (r#"document.addEventListener("paste", take)"#, Reason::ReadsInput),
        (r#"window.addEventListener("drop", take)"#, Reason::ReadsInput),
        ("ctx.inputTriggers.register({ char: '@' })", Reason::AddsShortcutsOrMenus),
        ("ctx.shortcuts.register({ id: 'x' })", Reason::AddsShortcutsOrMenus),
        ("const triggers = ctx.get('inputTriggers'); triggers.registerSource({ trigger: '/' })", Reason::AddsShortcutsOrMenus),
        ("ctx.inject(['inputTriggers'], (scope) => add(scope))", Reason::AddsShortcutsOrMenus),
        ("export const inject = ['slots', 'contextMenus']", Reason::AddsShortcutsOrMenus),
        ("ctx.fileActions.register({ id: 'x' })", Reason::UsesPageServices),
        ("const jobs = ctx?.get('jobs')", Reason::UsesPageServices),
        ("export const inject = ['client', 'pluginNavigation']", Reason::UsesPageServices),
        ("export const inject = { required: ['client'], optional: ['commandUi'] }", Reason::UsesPageServices),
        ("ctx.inject(['modelDirectories'], start)", Reason::UsesPageServices),
        ("window.fetch = wrap(window.fetch)", Reason::PatchesBrowser),
        ("Element.prototype.remove = keep", Reason::PatchesBrowser),
        ("eval(text)", Reason::CannotTell),
        (r#"new Function("a", "return " + text)"#, Reason::CannotTell),
        (
            r#"const skin = document.createElement("link"); skin.rel = "stylesheet"; skin.href = "/skin.css"; document.head.appendChild(skin);"#,
            Reason::CannotTell,
        ),
        (
            r#"const more = document.createElement("script"); more.src = at; document.head.appendChild(more);"#,
            Reason::CannotTell,
        ),
        ("import(address)", Reason::CannotTell),
    ] {
        let (level, reasons) = guess(client(outside, &settings));
        assert_eq!((level, &reasons[..]), (ORIGINAL, &[reason][..]), "{outside}");
    }
}

#[test]
fn common_words_are_no_service_of_the_page() {
    for own in [
        "const { jobs, timer } = state; jobs.push(timer)",
        "list.get('jobs')",
        "// jobs\nexport const inject = ['client']; const names = ['timer']",
    ] {
        let settings = r#"ctx.slots.inject("settings.section", { id: "a" })"#;
        assert_eq!(guess(client(own, settings)).0, NATIVE, "{own}");
    }
}

#[test]
fn elements_on_the_body_show_over_the_native_window() {
    for own in [
        "document.body.appendChild(pet)",
        "function Pop() { return createPortal(h(Mine), document.body) }",
        "function Pop() { const to = document.body; return createPortal(h(Mine), to) }",
    ] {
        expect(client(own, ""), NATIVE, &[Reason::CoversPage]);
    }
}

#[test]
fn a_client_that_says_nothing_of_itself_needs_the_original() {
    expect(client("", "start(ctx)"), ORIGINAL, &[Reason::CannotTell]);
    // Declared, but not in the package.
    expect(package(&[("lib/index.js", "")]), ORIGINAL, &[Reason::CannotTell]);
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path()).unwrap();
    expect(classify_package(root.path()), ORIGINAL, &[Reason::CannotTell]);
    let settings = format!("export function apply(ctx) {{ {} }}", slot("settings.section"));
    expect(
        package(&[
            ("lib/client.js", &settings),
            ("lib/index.js", "export function apply(ctx) { ctx.on('webserver/index-inject', add) }"),
        ]),
        ORIGINAL,
        &[Reason::ChangesStartPage],
    );
}

#[test]
fn code_beside_the_client_entry_counts() {
    let settings = format!("export function apply(ctx) {{ {} }}", slot("settings.section"));
    expect(
        package(&[("lib/client.js", &settings), ("lib/client.pet.js", "document.body.appendChild(pet); window.fetch = mine")]),
        ORIGINAL,
        &[Reason::PatchesBrowser],
    );
    let root = tempfile::tempdir().unwrap();
    let modules = root.path().join("node_modules");
    write(
        &modules.join("bundle"),
        r#"{"name":"bundle","dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}"#,
        &[("cordis.patch.yml", "- id: a\n  insert:\n    - id: b\n      name: '@some/part'\n    - name: \"@deepseek-ai/dsh-x\"\n")],
    );
    write(
        &modules.join("@some/part"),
        CLIENT,
        &[("lib/client.js", &format!("export function apply(ctx) {{ {} }}", slot("sidebar")))],
    );
    expect(
        classify_package(&modules.join("bundle")),
        ORIGINAL,
        &[Reason::DrawsOnlyInOriginal(Place::Sidebar)],
    );
}

/// The plugins whose level was seen, as small clients built like them.
#[test]
fn the_five_plugins_that_were_seen_get_their_level() {
    let expand = client(
        r#"const css = "[data-conversation-scroll].dsh-composer-expand-on [data-composer-seat]{height:70vh} .dsh-composer-expand-on [data-composer-input]{max-height:none}";
if (document.querySelector("style[data-plugin-css=\"dsh-composer-expand/button.css\"]") === null) document.head.appendChild(document.createElement("style"));
function set(on) {
  document.querySelectorAll("[data-conversation-scroll].dsh-composer-expand-on").forEach(clear);
  const root = document.querySelector("[data-conversation-scroll]");
  root.classList.toggle("dsh-composer-expand-on", on);
  document.querySelectorAll("[data-composer-seat]").forEach(seat => seat.querySelector("[role=listbox]"));
}
new MutationObserver(() => set(true)).observe(document.body, { childList: true, subtree: true });"#,
        &slot("conversation.input.right"),
    );
    assert!(expand.mutated_regions.contains(&ShellRegion::Composer), "its rules do name the message box");
    let rotator = client(
        r#"const bar = document.querySelector('[data-slot="conversation.composer.bar"]'); bar.textContent = "Diving";
new MutationObserver(patch).observe(document.body, { subtree: true, childList: true }); document.body.appendChild(comments);"#,
        &slot("settings.section"),
    );
    let better = client(
        "createPortal(menu, document.body); document.querySelector('#root');",
        &["sidebar.right.pane.tab", "conversation.session.header.utilities", "settings.section"].map(slot).concat(),
    );
    let fold = client(
        r#"document.querySelectorAll('[data-slot="sidebar.panellist"]').forEach(list => list.prepend(chevron));"#,
        "watch()",
    );
    let codex = client(
        r#"const css = "[data-slot=\"sidebar\"]{width:240px}";"#,
        &["sidebar.workspaces", "conversation.input.dock"].map(slot).concat(),
    );
    for (name, plugin, guessed, level) in [
        ("dsh-composer-expand", expand, NATIVE, NATIVE),
        ("dsh-status-rotator", rotator, ORIGINAL, ORIGINAL),
        ("dsh-better-sidebar", better, ORIGINAL, NATIVE),
        ("dsh-sidebar-fold", fold, ORIGINAL, ORIGINAL),
        ("@michengai/dsh-codex-ui", codex, ORIGINAL, ORIGINAL),
    ] {
        assert_eq!(guessed_level(&plugin).0, guessed, "{name}: {:?}", plugin.page_use);
        assert_eq!(required_level(name, &plugin, PluginChoice::Automatic).level, level, "{name}");
    }
}

#[test]
fn overrides_are_sorted_and_say_why() {
    assert!(OVERRIDES.is_sorted_by_key(|known| known.package));
    assert!(OVERRIDES.iter().all(|known| known.why.contains(char::is_numeric)), "each names the version seen");
    let nothing = package(&[("lib/client.js", "export function apply(ctx) {}")]);
    for known in OVERRIDES {
        let decision = required_level(known.package, &nothing, PluginChoice::Automatic);
        assert_eq!(decision.reasons, [Reason::Tried(known.why)]);
        assert_eq!((decision.level, decision.decided_by), (known.level, DecidedBy::Override));
    }
}

#[test]
fn the_users_choice_comes_before_the_guess() {
    use PluginChoice::{AlwaysNative, AlwaysOriginal, Automatic};
    let nothing = package(&[("lib/client.js", "export function apply(ctx) {}")]);
    let native = client("", &slot("settings.section"));
    let original = client("", &slot("sidebar"));
    for (name, plugin, choice, level) in [
        ("a", &nothing, Automatic, Level::Nothing),
        ("a", &nothing, AlwaysOriginal, Level::Nothing),
        ("a", &nothing, AlwaysNative, Level::Nothing),
        ("a", &native, Automatic, NATIVE),
        ("a", &native, AlwaysOriginal, ORIGINAL),
        ("a", &native, AlwaysNative, NATIVE),
        ("a", &original, Automatic, ORIGINAL),
        ("a", &original, AlwaysOriginal, ORIGINAL),
        ("a", &original, AlwaysNative, NATIVE),
        ("dsh-better-sidebar", &original, Automatic, NATIVE),
        ("dsh-better-sidebar", &original, AlwaysOriginal, ORIGINAL),
        ("dsh-better-sidebar", &original, AlwaysNative, NATIVE),
    ] {
        let decision = required_level(name, plugin, choice);
        assert_eq!(decision.level, level, "{name} {choice:?}");
        assert!(!decision.reasons.is_empty());
    }
    assert_eq!(required_level("a", &native, AlwaysOriginal).decided_by, DecidedBy::User);
    assert_eq!(serde_json::to_string(&AlwaysNative).unwrap(), r#""always-native""#);
}

#[test]
fn a_profile_needs_what_its_most_demanding_plugin_needs() {
    let native = || client("", &slot("settings.section"));
    let original = || client("", &slot("sidebar"));
    let mut off = original();
    off.enabled = false;
    let profile = |plugins: Vec<(&str, PluginTier)>, choice: &dyn Fn(&str) -> PluginChoice| {
        let index = index(plugins);
        let built = profile_level(&index, choice);
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&index).unwrap();
        assert_eq!(profile_level(access_archived(&bytes).unwrap(), choice), built);
        (built.level, built.plugins.into_iter().map(|(name, _)| name).collect::<Vec<_>>())
    };
    let automatic = |_: &str| PluginChoice::Automatic;
    assert_eq!(profile(vec![], &automatic), (Level::Nothing, vec![]));
    assert_eq!(profile(vec![("a", native()), ("off", off)], &automatic), (NATIVE, vec!["a".into()]));
    let all = || vec![("a", native()), ("b", original()), ("c", original())];
    assert_eq!(profile(all(), &automatic), (ORIGINAL, vec!["b".into(), "c".into()]));
    let without_b = |name: &str| if name == "b" { PluginChoice::AlwaysNative } else { PluginChoice::Automatic };
    assert_eq!(profile(all(), &without_b), (ORIGINAL, vec!["c".into()]));
    let none = |_: &str| PluginChoice::AlwaysNative;
    assert_eq!(profile(all(), &none), (NATIVE, vec!["a".into(), "b".into(), "c".into()]));
}

#[test]
fn every_reason_has_words_and_a_key() {
    for reason in [
        Reason::Changes(ShellRegion::Sidebar),
        Reason::DrawsIn(Place::BelowMessageBox),
        Reason::Tried("seen"),
    ] {
        assert!(!reason.key().is_empty() && !reason.text().is_empty());
    }
    assert_eq!(Reason::Changes(ShellRegion::Sidebar).text(), "changes the sidebar");
}

#[test]
fn an_index_of_an_older_schema_is_written_anew() {
    use super::super::{BINARY_FILE, INDEX_FILE, SCHEMA_VERSION, read, refresh};
    let root = tempfile::tempdir().unwrap();
    write(root.path(), r#"{"dependencies":{"subject":"1"}}"#, &[]);
    let settings = format!("export function apply(ctx) {{ {} }}", slot("settings.section"));
    write(&root.path().join("node_modules/subject"), CLIENT, &[("lib/client.js", &settings)]);
    let current = refresh(root.path(), &|_| true, &[]).unwrap();
    // The same packages, as a release before `page_use` stored them.
    let mut old = serde_json::to_value(&current).unwrap();
    old["schema_version"] = 5.into();
    old["plugins"]["subject"].as_object_mut().unwrap().remove("page_use");
    fs::write(root.path().join(INDEX_FILE), old.to_string()).unwrap();
    assert!(read(root.path()).unwrap().is_none());

    let anew = refresh(root.path(), &|_| true, &[]).unwrap();
    assert_eq!(anew.schema_version, SCHEMA_VERSION);
    let bytes = fs::read(root.path().join(BINARY_FILE)).unwrap();
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    aligned.extend_from_slice(&bytes);
    let decision = profile_level(access_archived(&aligned).unwrap(), &|_| PluginChoice::Automatic);
    assert_eq!(decision.level, NATIVE);
}
