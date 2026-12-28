use std::fs;
use std::path::Path;

use super::*;

fn package(root: &Path, name: &str, version: &str, client: Option<&str>, host: &str) {
    let dir = root.join("node_modules").join(name);
    fs::create_dir_all(dir.join("lib")).unwrap();
    let exports = if client.is_some() {
        r#","exports":{"./client":"./lib/client.js"}"#
    } else {
        ""
    };
    fs::write(
        dir.join("package.json"),
        format!(r#"{{"name":"{name}","version":"{version}"{exports}}}"#),
    )
    .unwrap();
    if let Some(client) = client {
        fs::write(dir.join("lib/client.js"), client).unwrap();
    }
    fs::write(dir.join("lib/index.js"), host).unwrap();
}

fn classify_source(client: &str) -> PluginTier {
    let root = tempfile::tempdir().unwrap();
    package(root.path(), "subject", "1.0.0", Some(client), "");
    classify_package(&root.path().join("node_modules/subject"))
}

const COMPOSER_EXPAND: &str = r#"
function ensureStyle() {
  if (document.querySelector("style[data-plugin-css=\"dsh-composer-expand/button.css\"]") === null) {
    const tag = document.createElement("style");
    document.head.appendChild(tag);
  }
}
function apply(on) {
  document.querySelectorAll("[data-conversation-scroll].dsh-composer-expand-on").forEach(function (root) {});
  const root = document.querySelector("[data-conversation-scroll]");
  document.querySelectorAll("[data-composer-seat]").forEach(function (seat) {
    if (seat.querySelector("[role=\"listbox\"]")) return;
  });
}
const observer = new MutationObserver(function () { apply(true) });
function Button() { return h("button", { onClick: () => apply(true), label: "(" }, "Expand") }
export function apply_(ctx) {
  ensureStyle();
  ctx.slots.inject("conversation.input.right", function () {
    return ctx.slots.register({ key: "dsh-composer-expand", order: 10 }, Button);
  });
}
"#;

#[test]
fn a_slot_that_only_touches_the_provided_composer_anchors_routes_natively() {
    let routes = classify_source(COMPOSER_EXPAND);
    assert_eq!(routes.slot_routes.len(), 1);
    assert_eq!(routes.slot_routes[0].slot, "conversation.input.right");
    assert_eq!(routes.slot_routes[0].route, Route::NativeJsc);
    assert_eq!(routes.page_route, None);
    assert_eq!(
        (routes.tier, routes.bucket.as_str(), routes.layer),
        (Tier::Tier1Jsc, "C", Layer::None)
    );
    assert_eq!(routes.slots, ["conversation.input.right"]);
    assert_eq!(
        routes.slot_tiers.get("conversation.input.right"),
        Some(&SlotTier::Tier1Jsc)
    );
    let seat = &routes.slot_routes[0];
    assert_eq!(
        (seat.containment, seat.visibility),
        (Containment::Composer, MountVisibility::OpeningScreen)
    );
    assert!(routes.mutated_regions.is_empty());
    assert!(
        routes
            .dom_anchors
            .contains(&"[data-conversation-scroll]".to_owned())
    );
}

#[test]
fn indirect_injection_helpers_still_publish_the_slot_route() {
    let routes = classify_source(
        r#"
function Button() { return h("button", null, "Map") }
export function apply(ctx) {
  const registerSafely = (slot, factory) => ctx.slots.inject(slot, factory);
  registerSafely("sidebar.footer.action", () => ctx.slots.register({
    name: "sidebar.footer.action",
    id: "talk-map",
  }, Button));
}
"#,
    );
    assert_eq!(routes.slot_routes.len(), 1);
    assert_eq!(routes.slot_routes[0].slot, "sidebar.footer.action");
    assert_eq!(routes.slots, ["sidebar.footer.action"]);
    assert!(routes.slot_tiers.contains_key("sidebar.footer.action"));
}

#[test]
fn page_patching_outside_slots_routes_the_page_to_the_web_client() {
    let routes = classify_source(
        r#"
function Settings() { return jsx("div", { children: "Phrases" }) }
function patch() {
  const bar = document.querySelector('[data-slot="conversation.composer.bar"]');
  if (bar) bar.textContent = "Deep diving";
}
export function apply(ctx) {
  new MutationObserver(patch).observe(document.body, { subtree: true });
  ctx.slots.inject("settings.section", () => ctx.slots.register({ key: "rotator" }, Settings));
}
"#,
    );
    assert_eq!(routes.slot_routes[0].slot, "settings.section");
    assert_eq!(routes.slot_routes[0].route, Route::NativeJsc);
    assert_eq!(
        (
            routes.slot_routes[0].containment,
            routes.slot_routes[0].visibility
        ),
        (Containment::Settings, MountVisibility::SurfaceOpen)
    );
    assert_eq!(
        routes.slot_tiers.get("settings.section"),
        Some(&SlotTier::Tier1Jsc)
    );
    assert_eq!(routes.page_route, Some(Route::Webview));
    assert_eq!(routes.page_signals, vec![Signal::HostDom]);
    assert_eq!(
        routes.dom_anchors,
        [r#"[data-slot="conversation.composer.bar"]"#]
    );
    assert_eq!(routes.mutated_regions, [ShellRegion::Composer]);
    assert!(!routes.fake_d_candidate);
    assert_eq!(
        (routes.tier, routes.layer),
        (Tier::Tier2Web, Layer::Overlay)
    );
}

#[test]
fn additive_slot_anchor_injection_is_a_fake_d_jsc_candidate() {
    let routes = classify_source(
        r#"
function rotate() {
  const bar = document.querySelector('[data-slot="conversation.composer.bar"]');
  if (!bar) return;
  const span = document.createElement('span');
  span.textContent = 'Deep diving';
  bar.appendChild(span);
}
export function apply(ctx) {
  new MutationObserver(rotate).observe(document.body, { subtree: true });
}
"#,
    );
    assert_eq!(routes.page_route, Some(Route::Webview));
    assert_eq!(routes.mutated_regions, []);
    assert!(routes.fake_d_candidate);
    assert_eq!(routes.jsc_shims, [JscShim::SlotAnchorInjection]);
    assert_eq!(
        (routes.tier, routes.layer),
        (Tier::Tier2Web, Layer::Overlay)
    );
}

#[test]
fn sidebar_rewrite_and_css_restyle_capture_state2_regions() {
    let routes = classify_source(
        r#"
const css = `[data-slot="sidebar"] .session-row { transform: translateX(4px); }`;
function rewrite() {
  const sidebar = document.querySelector('[data-slot="sidebar"]');
  if (sidebar) sidebar.replaceChildren();
}
export function apply(ctx) { rewrite() }
"#,
    );
    assert_eq!(routes.mutated_regions, [ShellRegion::Sidebar]);
    assert!(!routes.fake_d_candidate);
}

#[test]
fn a_negative_z_webgl_backdrop_can_be_underlay_only() {
    let routes = classify_source(
        r#"
function mount() {
  const canvas = document.createElement('canvas');
  canvas.getContext('webgl');
  canvas.style.zIndex = '-1';
  document.body.appendChild(canvas);
}
export function apply(ctx) { mount() }
"#,
    );
    assert_eq!(
        (routes.tier, routes.layer),
        (Tier::Tier2Web, Layer::Underlay)
    );
}

#[test]
fn a_slot_whose_entry_draws_on_webgl_routes_that_slot_to_the_web_client() {
    let routes = classify_source(
        r#"
const Clean = () => jsx("span", {});
function Pet() {
  const canvas = document.createElement("canvas");
  canvas.getContext("webgl2");
  return jsx("div", {});
}
export function apply(ctx) {
  ctx.slots.inject("sidebar.footer.action", () => ctx.slots.register({ label: ")" }, Clean));
  ctx.slots.inject("shell.overlay", () => ctx.slots.register({}, Pet));
}
"#,
    );
    let slot = |name: &str| {
        routes
            .slot_routes
            .iter()
            .find(|slot| slot.slot == name)
            .unwrap()
    };
    assert_eq!(slot("sidebar.footer.action").route, Route::NativeJsc);
    assert_eq!(slot("shell.overlay").route, Route::Webview);
    assert_eq!(
        slot("shell.overlay").signals,
        vec![Signal::Canvas, Signal::Webgl]
    );
    assert_eq!(routes.page_route, None);
}

#[test]
fn a_named_registration_declares_a_slot_and_overlays_on_the_body_need_the_page() {
    let routes = classify_source(
        r#"
function Panel() { return createPortal(jsx("div", {}), document.body) }
export function apply(ctx) {
  ctx.slots.register({ name: "my-plugin.panel", kind: "list" });
  ctx.slots.inject("sidebar.panellist", () => ctx.slots.register({ key: "p" }, Panel));
}
"#,
    );
    assert!(
        routes
            .slot_routes
            .iter()
            .any(|slot| slot.slot == "my-plugin.panel" && slot.declared)
    );
    assert_eq!(routes.slots, ["sidebar.panellist"]);
    let panel = routes
        .slot_routes
        .iter()
        .find(|slot| slot.slot == "sidebar.panellist")
        .unwrap();
    assert_eq!(
        (panel.route, panel.signals.as_slice()),
        (Route::Webview, [Signal::BodyMount].as_slice())
    );
}

#[test]
fn an_element_the_plugin_creates_is_not_host_dom() {
    let routes = classify_source(
        r#"
function mount() {
  if (document.getElementById("whale-pet-root")) return;
  const root = document.createElement("div");
  root.id = "whale-pet-root";
}
export function apply(ctx) { mount() }
"#,
    );
    assert_eq!(routes.page_route, None);
}

#[test]
fn refresh_classifies_new_packages_once_and_drops_removed_ones() {
    let root = tempfile::tempdir().unwrap();
    let profile = root.path();
    fs::write(
        profile.join("package.json"),
        r#"{"dependencies":{"dsh-composer-expand":"1","dsh-whale-widget-bowl":"1","@deepseek-ai/dsh-bundle-base":"1"}}"#,
    )
    .unwrap();
    package(
        profile,
        "dsh-composer-expand",
        "0.4.0",
        Some(COMPOSER_EXPAND),
        "",
    );
    package(
        profile,
        "dsh-whale-widget-bowl",
        "1.2.0",
        None,
        r#"
root.on('webserver/index-inject', (table) => {});
export function apply(ctx) {
  ctx.commands.register({ name: 'whale.next', description: 'Next whale', handler: () => {} });
  ctx.tools.register(defineTool({ name: 'whale_feed', description: 'Feed', parameters: {}, execute: () => ({}) }));
  ctx.llm.registerAdapter(['whale', 'ocean'], {});
}
"#,
    );
    let all = |_: &str| true;
    let index = refresh(profile, &all, &[]).unwrap();
    assert_eq!(
        index.plugins.keys().collect::<Vec<_>>(),
        ["dsh-composer-expand", "dsh-whale-widget-bowl"]
    );
    let bowl = &index.plugins["dsh-whale-widget-bowl"];
    assert!(bowl.has_index_inject && bowl.needs_node_at_boot);
    assert_eq!((bowl.tier, bowl.layer), (Tier::Tier2Web, Layer::Overlay));
    assert_eq!(bowl.commands, ["whale.next"]);
    assert_eq!(bowl.tools, ["whale_feed"]);
    assert_eq!(bowl.model_providers, ["ocean", "whale"]);
    assert!(index.summary.has_any_tier2_overlay && index.summary.boot_node_eagerly);
    assert_eq!(
        index.indexes.command_id["whale.next"],
        ["dsh-whale-widget-bowl"]
    );
    assert_eq!(
        index.indexes.tool_name["whale_feed"],
        ["dsh-whale-widget-bowl"]
    );
    assert_eq!(
        index.indexes.model_provider["whale"],
        ["dsh-whale-widget-bowl"]
    );
    assert_eq!(
        index.indexes.slot_id["conversation.input.right"],
        ["dsh-composer-expand"]
    );
    let opening = &index.indexes.surface_visibility["opening_screen"];
    assert!(opening.contains(&"dsh-composer-expand".to_owned()));
    assert!(opening.contains(&"dsh-whale-widget-bowl".to_owned()));
    assert_eq!(read(profile).unwrap(), Some(index.clone()));
    let json = fs::read_to_string(profile.join(INDEX_FILE)).unwrap();
    assert!(json.contains(r#""tier1_jsc""#));
    assert!(json.contains(r#""slot_tiers""#));
    assert!(json.contains(r#""surface_visibility""#));
    let binary = read_binary(profile).unwrap().expect("zero-copy index");
    let archived = access_archived(binary.as_slice()).expect("valid zero-copy index");
    assert_eq!(archived.plugins.len(), 2);

    let modified = fs::metadata(profile.join(INDEX_FILE))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(refresh(profile, &all, &[]).unwrap(), index);
    assert_eq!(
        fs::metadata(profile.join(INDEX_FILE))
            .unwrap()
            .modified()
            .unwrap(),
        modified
    );

    let only_expand = |name: &str| name == "dsh-composer-expand";
    let disabled = refresh(profile, &only_expand, &[]).unwrap();
    assert!(!disabled.plugins["dsh-whale-widget-bowl"].enabled);
    assert!(!disabled.summary.has_any_tier2_overlay);
    assert!(!disabled.indexes.command_id.contains_key("whale.next"));

    fs::write(
        profile.join("package.json"),
        r#"{"dependencies":{"dsh-composer-expand":"1"}}"#,
    )
    .unwrap();
    assert_eq!(refresh(profile, &all, &[]).unwrap().plugins.len(), 1);
}

#[test]
fn an_unreadable_client_entry_is_recorded_as_a_failure() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("broken");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("package.json"), "{not json").unwrap();
    assert!(classify_package(&dir).failure.is_some());
}

#[test]
fn oracle_factory_surfaces_have_launch_visibility_metadata() {
    for (slot, containment, visibility) in [
        (
            "conversation.approval.card",
            Containment::Conversation,
            MountVisibility::ViewportVisible,
        ),
        (
            "conversation.chat.user.content",
            Containment::Conversation,
            MountVisibility::ViewportVisible,
        ),
        (
            "conversation.content",
            Containment::Conversation,
            MountVisibility::RegionVisible,
        ),
        (
            "conversation.user.text",
            Containment::Conversation,
            MountVisibility::ViewportVisible,
        ),
        (
            "settings.section.view",
            Containment::Settings,
            MountVisibility::SurfaceOpen,
        ),
        (
            "workspace.picker",
            Containment::Unknown,
            MountVisibility::OnDemand,
        ),
    ] {
        let containment_of_slot = containment_of(slot);
        assert_eq!(
            (containment_of_slot, visibility_of(slot, containment_of_slot)),
            (containment, visibility),
            "{slot}"
        );
    }
}

#[test]
fn zero_copy_index_validates_500_plugins() {
    let template = classify_source(COMPOSER_EXPAND);
    let plugins: BTreeMap<String, PluginTier> = (0..500)
        .map(|number| (format!("dsh-market-plugin-{number:04}"), template.clone()))
        .collect();
    let summary = Summary::of(&plugins);
    let indexes = TierIndexes::of(&plugins);
    let index = TierIndex {
        schema_version: SCHEMA_VERSION,
        generated_at: "2026-12-07T00:00:00Z".into(),
        cordis_lock_hash: "synthetic".into(),
        plugins,
        indexes,
        summary,
    };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&index).expect("serialize");
    let mut best = u128::MAX;
    for _ in 0..100 {
        let started = std::time::Instant::now();
        let archived = std::hint::black_box(
            access_archived(std::hint::black_box(bytes.as_slice())).expect("validate"),
        );
        best = best.min(started.elapsed().as_nanos());
        assert_eq!(archived.plugins.len(), 500);
    }
    eprintln!(
        "zero-copy validation of 500 plugins: {} µs best ({} bytes)",
        best as f64 / 1000.0,
        bytes.len()
    );
    if !cfg!(debug_assertions) {
        assert!(
            best < 500_000,
            "zero-copy index must validate in under 0.5 ms"
        );
    }
}

#[test]
fn root_tokens_and_font_faces_are_hoisted() {
    let routes = classify_source(
        r#"const css = `:root { --dsh-accent: #4d6bfe; --unrelated: 1px } @font-face { font-family: "Whale Sans"; src: url(x) }`;"#,
    );
    assert_eq!(
        routes
            .tier0_tokens
            .css_vars
            .get("--dsh-accent")
            .map(String::as_str),
        Some("#4d6bfe")
    );
    assert!(!routes.tier0_tokens.css_vars.contains_key("--unrelated"));
    assert_eq!(routes.tier0_tokens.fonts, ["Whale Sans"]);
}

#[test]
fn a_listener_for_approvals_is_noted() {
    assert!(classify_host("export function apply(ctx) { ctx.on('approval/request', (request, next) => next()) }").answers_approvals);
    assert!(!classify_host("export function apply(ctx) { ctx.on('approval/decided', () => {}) }").answers_approvals);
}

fn classify_host(host: &str) -> PluginTier {
    let root = tempfile::tempdir().unwrap();
    package(root.path(), "subject", "1.0.0", None, host);
    classify_package(&root.path().join("node_modules/subject"))
}

#[test]
fn a_purely_reactive_host_is_only_a_lazy_candidate() {
    let plugin = classify_host(
        "export function apply(ctx) { ctx.tools.register({ name: 'gh_connect', execute: () => ({}) }) }",
    );
    assert_eq!(plugin.load_mode, LoadMode::LazyCandidate, "{:?}", plugin.boot_evidence);
    assert!(plugin.boot_evidence.is_empty());
}

#[test]
fn hooks_timers_and_providers_keep_a_host_eager() {
    for (host, evidence) in [
        ("export function apply(c){c.on('agent/pre-step',()=>{});c.tools.register({name:'x'})}", BootEvidence::EventHook),
        ("export function apply(c){setInterval(()=>{},1000);c.tools.register({name:'x'})}", BootEvidence::Timer),
        ("export function apply(c){c.provide('sync');c.tools.register({name:'x'})}", BootEvidence::ServiceProvider),
        ("export function apply(c){c.sessions.registerMessageProjection(()=>{});c.tools.register({name:'x'})}", BootEvidence::Interceptor),
        ("export function apply(c){import(c.config.path);c.tools.register({name:'x'})}", BootEvidence::Opaque),
        ("export function apply(c){console.log(c.config)}", BootEvidence::NoEntryPoint),
    ] {
        let plugin = classify_host(host);
        assert_eq!(plugin.load_mode, LoadMode::Eager, "{host}");
        assert!(plugin.boot_evidence.contains(&evidence), "{host}: {:?}", plugin.boot_evidence);
    }
}

#[test]
fn client_code_is_not_boot_evidence() {
    let root = tempfile::tempdir().unwrap();
    package(
        root.path(),
        "subject",
        "1.0.0",
        Some("export function apply(c){setInterval(()=>{},16);c.on('ui/tick',()=>{})}"),
        "export function apply(c){c.tools.register({ name: 'only_tool' })}",
    );
    let plugin = classify_package(&root.path().join("node_modules/subject"));
    assert_eq!(plugin.load_mode, LoadMode::LazyCandidate, "{:?}", plugin.boot_evidence);
}

#[test]
fn overrides_force_eager_and_survive_refresh() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("package.json"), r#"{"dependencies":{"subject":"1.0.0"}}"#).unwrap();
    let host = "export function apply(c){c.tools.register({ name: 'only_tool' })}";
    package(root.path(), "subject", "1.0.0", None, host);
    let index = refresh(root.path(), &|_| true, &[]).unwrap();
    assert_eq!(index.plugins["subject"].load_mode, LoadMode::LazyCandidate);
    let mut stored = read(root.path()).unwrap().unwrap();
    stored.plugins.get_mut("subject").unwrap().promoted_eager = true;
    fs::write(root.path().join(INDEX_FILE), serde_json::to_string(&stored).unwrap()).unwrap();
    // A new version reclassifies, yet the runtime promotion stays.
    package(root.path(), "subject", "1.0.1", None, host);
    let index = refresh(root.path(), &|_| true, &[]).unwrap();
    assert!(index.plugins["subject"].promoted_eager);
    assert_eq!(index.plugins["subject"].effective_load_mode(), LoadMode::Eager);
}

#[test]
fn an_empty_apply_with_nothing_else_is_host_inert() {
    for host in [
        "export function apply(ctx) {}",
        "// settings live in the client\nexport const name = 'maze';\nexport function apply(_ctx) { /* nothing */ }\n",
        "\"use strict\";\nObject.defineProperty(exports, \"__esModule\", { value: true });\nexports.apply = void 0;\nfunction apply(ctx) { }\nexports.apply = apply;\n",
        "export const apply = (ctx) => {};",
    ] {
        let plugin = classify_host(host);
        assert_eq!(plugin.load_mode, LoadMode::HostInert, "{host}: {:?}", plugin.boot_evidence);
    }
}

#[test]
fn anything_beyond_an_empty_apply_is_not_inert() {
    for host in [
        // module-level side effects beside an empty apply
        "setInterval(() => {}, 1000);\nexport function apply(ctx) {}",
        "import './register.js';\nexport function apply(ctx) {}",
        "import fs from 'node:fs';\nexport function apply(ctx) {}",
        "const x = require('./boot');\nexports.apply = function apply() {};",
        "globalThis.hooked = true; export function apply(ctx) {}",
        // services, schemas and other plugin forms
        "export const inject = ['database'];\nexport function apply(ctx) {}",
        "export const Config = {};\nexport function apply(ctx) {}",
        "export default class Plugin { constructor(ctx) { ctx.on('agent/pre-step', () => {}) } }",
        "export default { apply(ctx) {} }",
        "export function apply(ctx) { ctx.on('agent/pre-step', () => {}) }",
        // a comment marker inside a string must not hide code
        "export const name = 'a//b'; setInterval(() => {}, 1);\nexport function apply(ctx) {}",
        "export const name = 'a/*'; setTimeout(go); /* */ export function apply(ctx) {}",
        // templates and missing apply
        "export const name = `x${go()}`;\nexport function apply(ctx) {}",
        "export const name = 'only-a-name';",
        "",
    ] {
        let plugin = classify_host(host);
        assert_ne!(plugin.load_mode, LoadMode::HostInert, "{host}");
    }
}

#[test]
fn a_package_without_a_host_half_is_client_only() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("node_modules/subject");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(dir.join("package.json"), r#"{"name":"subject","version":"1.0.0"}"#).unwrap();
    fs::write(dir.join("lib/client.js"), "export function apply(c){}").unwrap();
    let plugin = classify_package(&dir);
    assert_eq!(plugin.load_mode, LoadMode::ClientOnly);
    assert!(!plugin.needs_node_at_boot);
}

#[test]
fn a_declared_but_unbuilt_host_entry_stays_eager() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("node_modules/subject");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("package.json"),
        r#"{"name":"subject","version":"1.0.0","main":"dist/index.js"}"#,
    )
    .unwrap();
    fs::write(dir.join("lib/client.js"), "export function apply(c){}").unwrap();
    let plugin = classify_package(&dir);
    assert_eq!(plugin.load_mode, LoadMode::Eager);
    assert_eq!(plugin.boot_evidence, [BootEvidence::MissingHostEntry]);
}

fn host_package(files: &[(&str, &str)]) -> PluginTier {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("node_modules/subject");
    for (path, text) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::write(dir.join("package.json"), r#"{"name":"subject","version":"1.0.0","main":"lib/index.js"}"#).unwrap();
    classify_package(&dir)
}

const REACTIVE: &str = "export function apply(c){c.tools.register({name:'x'})}";

#[test]
fn code_the_entry_never_loads_is_not_boot_evidence() {
    let plugin = host_package(&[
        ("lib/index.js", REACTIVE),
        ("scripts/dev.js", "setInterval(() => {}, 10); process.on('exit', () => {})"),
        ("test/fixture.js", "globalThis.x = 1"),
    ]);
    assert_eq!(plugin.load_mode, LoadMode::LazyCandidate, "{:?}", plugin.boot_evidence);
}

#[test]
fn imported_code_is_followed_to_any_depth() {
    for (entry, path) in [
        ("import './boot.js';", "lib/boot.js"),
        ("export * from './a/b/c/d/e';", "lib/a/b/c/d/e/index.js"),
        ("const boot = require('../shared/boot');", "shared/boot.js"),
        ("const load = () => import('./later.mjs');", "lib/later.mjs"),
        ("const script = './child.js';", "lib/child.js"),
    ] {
        let plugin = host_package(&[
            ("lib/index.js", &format!("{entry}\n{REACTIVE}")),
            (path, "setInterval(() => {}, 1000)"),
        ]);
        assert_eq!(plugin.load_mode, LoadMode::Eager, "{entry}");
        assert!(plugin.boot_evidence.contains(&BootEvidence::Timer), "{entry}: {:?}", plugin.boot_evidence);
    }
}

#[test]
fn an_import_graph_it_cannot_follow_counts_every_file() {
    for entry in [
        "import './missing.js';",
        "import x from '#internal';",
        "import { Worker } from 'node:worker_threads'; new Worker(new URL(name, import.meta.url));",
        "import addon from './addon.node';",
    ] {
        let plugin = host_package(&[
            ("lib/index.js", &format!("{entry}\n{REACTIVE}")),
            ("lib/addon.node", "binary"),
            ("lib/worker/run.js", "setInterval(() => {}, 1000)"),
        ]);
        assert_eq!(plugin.load_mode, LoadMode::Eager, "{entry}: {:?}", plugin.boot_evidence);
    }
}

#[test]
fn a_bare_side_effect_import_keeps_a_host_eager() {
    let plugin = host_package(&[("lib/index.js", &format!("import 'reflect-metadata';\n{REACTIVE}"))]);
    assert!(plugin.boot_evidence.contains(&BootEvidence::SideEffectImport), "{:?}", plugin.boot_evidence);
    let plugin = host_package(&[("lib/index.js", &format!("import {{ z }} from 'zod';\n{REACTIVE}"))]);
    assert_eq!(plugin.load_mode, LoadMode::LazyCandidate, "{:?}", plugin.boot_evidence);
}

#[test]
fn client_halves_get_their_own_load_mode() {
    assert_eq!(classify_host(REACTIVE).client_load_mode, ClientLoadMode::None);
    let inert = classify_source("export function apply(ctx) {}");
    assert_eq!(inert.client_load_mode, ClientLoadMode::Inert, "{:?}", inert.client_evidence);
    let settings = classify_source(
        r#"export function apply(ctx) {
  ctx.slots.inject("settings.section", () => ctx.slots.register({ key: "rotator" }, Settings));
}"#,
    );
    assert_eq!(settings.client_load_mode, ClientLoadMode::DeferredCandidate, "{:?}", settings.client_evidence);
    for (client, evidence) in [
        (
            r#"export function apply(ctx) {
  window.addEventListener("keydown", onKey);
  ctx.slots.inject("settings.section", () => ctx.slots.register({ key: "r" }, Settings));
}"#,
            ClientEvidence::BootHook,
        ),
        (
            r#"export function apply(ctx) {
  ctx.provide("palette");
  ctx.slots.inject("settings.section", () => ctx.slots.register({ key: "r" }, Settings));
}"#,
            ClientEvidence::ServiceProvider,
        ),
        ("export function apply(ctx) { ctx.commands.register('x.y', run) }", ClientEvidence::UnplacedContribution),
        ("import './polyfill.js'; export function apply(ctx) {}", ClientEvidence::UnplacedContribution),
    ] {
        let plugin = classify_source(client);
        assert_eq!(plugin.client_load_mode, ClientLoadMode::Eager, "{client}");
        assert!(plugin.client_evidence.contains(&evidence), "{client}: {:?}", plugin.client_evidence);
    }
}

#[test]
fn a_client_half_that_does_not_say_where_it_draws_runs_from_the_start() {
    let unplaced = classify_source("import places from './places.js'; export function apply(ctx) { places(ctx) }");
    assert!(unplaced.client_evidence.contains(&ClientEvidence::UnplacedContribution));
    let settings = classify_source(
        r#"export function apply(ctx) {
  ctx.slots.inject("settings.section", () => ctx.slots.register({ key: "r" }, Settings));
}"#,
    );
    let opening = |name: &str, plugin: &PluginTier| {
        let indexes = TierIndexes::of(&[(name.to_owned(), plugin.clone())].into());
        indexes.surface_visibility.contains_key("opening_screen")
    };
    assert!(opening("dsh-somewhere", &unplaced));
    assert!(!opening("dsh-settings", &settings));
    assert!(!opening("@deepseek-ai/dsh-bundled", &unplaced), "the native window's own business");
    assert!(!opening("dsh-off", &PluginTier { enabled: false, ..unplaced.clone() }));
}

#[test]
fn a_single_module_is_proven_inert_with_its_name() {
    let root = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let path = root.path().join(name);
        fs::write(&path, text).unwrap();
        path
    };
    assert_eq!(
        inert_host_module(&write("a.js", "export const name = 'maze';\nexport function apply() {}")),
        Some(Some("maze".into()))
    );
    assert_eq!(inert_host_module(&write("b.mjs", "export function apply() {}")), Some(None));
    assert_eq!(inert_host_module(&write("c.js", "setInterval(go, 1); export function apply() {}")), None);
    assert_eq!(inert_host_module(&write("d.mjs", "exports.apply = function apply() {};")), None);
    assert_eq!(inert_host_module(&write("e.json", "{}")), None);
    let cjs = "exports.apply = void 0;\nfunction apply() {}\nexports.apply = apply;\n";
    assert_eq!(inert_host_module(&write("f.js", cjs)), Some(None));
    write("package.json", r#"{"type":"module"}"#);
    assert_eq!(inert_host_module(&write("g.js", cjs)), None, "CommonJS in an ES module package fails to import");
    assert_eq!(inert_host_module(&write("h.js", "export function apply() {}")), Some(None));
}

#[test]
fn a_lazy_candidate_digest_tracks_every_reachable_file() {
    let tools = "import { schema } from './schema.js';\nexport const inject = ['tools'];\nexport function apply(c){c.tools.register({ name: 'only_tool', parameters: schema })}";
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("node_modules/subject");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(dir.join("package.json"), r#"{"name":"subject","version":"1.0.0","main":"lib/index.js"}"#).unwrap();
    fs::write(dir.join("lib/index.js"), tools).unwrap();
    fs::write(dir.join("lib/schema.js"), "export const schema = { type: 'object' };").unwrap();
    let entry = dir.join("lib/index.js");
    let first = lazy_candidate_digest(&entry).expect("a lazy candidate");
    fs::write(dir.join("lib/schema.js"), "export const schema = { type: 'object', required: [] };").unwrap();
    assert_ne!(lazy_candidate_digest(&entry).unwrap(), first, "an imported file changed");
    fs::write(dir.join("lib/schema.js"), "setInterval(() => {}, 5); export const schema = {};").unwrap();
    assert_eq!(lazy_candidate_digest(&entry), None, "a timer makes it eager");
}

#[test]
fn contributions_the_lazy_loader_cannot_stand_in_for_keep_a_host_eager() {
    for host in [
        "export function apply(ctx) { ctx.systemPrompt.section({ name: 'x', text: 'y' }) }",
        "export function apply(ctx) { ctx.inject(['connection'], (h) => h.connection?.fetch?.register({ path: '/x' })) }",
        "export function apply(ctx) { registerRoute({ kind: 'prefix', path: '/media' }) }",
        "export function apply(ctx) { ctx.skills.registerProvider(() => ({})) }",
        "export function apply(ctx) { ctx.tools.restrict({ deny: ['bash'] }) }",
        "export function apply(ctx) { ctx.llm.registerAdapter(['fake'], {}) }",
        "export const inject = ['agentPresets']; export function apply(ctx) { ctx.agentPresets.add({}) }",
    ] {
        let plugin = classify_host(host);
        assert_eq!(plugin.load_mode, LoadMode::Eager, "{host}");
        assert!(plugin.boot_evidence.contains(&BootEvidence::UncoveredSurface), "{host}: {:?}", plugin.boot_evidence);
    }
    let tools_only = classify_host(
        "export function apply(ctx) { ctx.tools.register({ name: 'gh_connect', execute: () => ({}) }) }",
    );
    assert_eq!(tools_only.load_mode, LoadMode::LazyCandidate, "{:?}", tools_only.boot_evidence);
}

#[test]
fn a_client_half_that_overrides_theme_tokens_stays_eager() {
    let plugin = classify_source(
        r##"export function apply(ctx) {
  ctx.get("theme").overrideTokens("preset", { accent: "#000" });
  ctx.slots.inject("settings.general.item", () => ctx.slots.register({ id: "p" }, Row));
}"##,
    );
    assert_eq!(plugin.client_load_mode, ClientLoadMode::Eager, "{:?}", plugin.client_evidence);
    assert!(plugin.client_evidence.contains(&ClientEvidence::ThemeOverride));
}

#[test]
fn a_plugins_own_class_names_do_not_claim_shell_regions() {
    use super::scan::stylesheet_mutations;
    // Scoped by the plugin's CSS-module classes: nothing of the shell changes.
    for css in [
        ".x1_textarea{border:1px solid red}",
        ".x1_textarea:focus{outline:none}",
        "button.x1_nameBtn[aria-expanded]{cursor:pointer}",
        ".x1_block *,.x1_block :before{box-sizing:border-box}",
        ".x1_gridSpan>*{flex:1}",
        ".x1_checkbox input{width:15px}",
        ".x1_chatBubble{color:red}",
    ] {
        assert!(stylesheet_mutations(css).is_empty(), "{css}");
    }
    // Bare element rules and shell hooks still count.
    assert_eq!(stylesheet_mutations("button{color:red}").len(), 5);
    assert_eq!(stylesheet_mutations(".x1_a{color:red}, input{color:red}").len(), 5);
    assert_eq!(stylesheet_mutations("textarea.x1_a{color:red}"), [ShellRegion::Composer].into());
    assert_eq!(stylesheet_mutations(r#"[data-slot="sidebar"] .row{color:red}"#), [ShellRegion::Sidebar].into());
    assert_eq!(stylesheet_mutations(r#"[data-slot="conversation.composer.bar"]{color:red}"#), [ShellRegion::Composer].into());
    assert_eq!(stylesheet_mutations("#root .x1_a{color:red}").len(), 5);
}


#[test]
fn quotes_in_regular_expressions_and_templates_hide_no_registration() {
    let register = "e.slots.inject(`tool.call.toolview`,()=>e.slots.register({name:`tool.call.toolview`,key:`show`},V));";
    for before in [
        "let a=/[`'\"]/g.test(t);",
        "let a=t.replace(/[/`]/g,``);",
        "function f(t){return/`/.exec(t)}",
        "let a=`<b ${x?`c=\"${y}\"`:``}>it's`;",
        "let a=`\\``,b=`${{a:`'`}.a}`;",
        "let a=b/2,c=d[0]/e(1)/3;",
        "let a=n.in/2,b='/';",
    ] {
        let plugin = classify_source(&format!("{before}{register}"));
        assert_eq!(plugin.slots, ["tool.call.toolview"], "{before}");
    }
    let plugin = classify_source("let a=`e.slots.inject('sidebar.footer',f)`,b=/slots.inject('x',f)/;");
    assert!(plugin.slots.is_empty(), "text about a registration is none");
    // The expression in a template is code.
    let plugin = classify_source(&format!("let a=`${{document.querySelector('.x').id}}`;{register}"));
    assert_eq!(plugin.page_signals, [Signal::HostDom]);
}

#[test]
fn a_client_that_looks_for_code_blocks_is_marked() {
    let routes = classify_source(
        r#"
const at = ".md-code-block, .code-block";
export function apply(ctx) { new MutationObserver(() => document.querySelectorAll(at)).observe(document.body, {}) }
"#,
    );
    assert_eq!(routes.dom_anchors, [CODE_BLOCK_ANCHOR]);
    assert_eq!(routes.page_signals, vec![Signal::HostDom]);
    assert!(!classify_source(COMPOSER_EXPAND).dom_anchors.iter().any(|anchor| anchor == CODE_BLOCK_ANCHOR));
}
