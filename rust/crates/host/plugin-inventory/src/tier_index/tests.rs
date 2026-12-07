use std::fs;
use std::path::Path;

use super::*;

fn package(root: &Path, name: &str, version: &str, client: Option<&str>, host: &str) {
    let dir = root.join("node_modules").join(name);
    fs::create_dir_all(dir.join("lib")).unwrap();
    let exports = if client.is_some() { r#","exports":{"./client":"./lib/client.js"}"# } else { "" };
    fs::write(dir.join("package.json"), format!(r#"{{"name":"{name}","version":"{version}"{exports}}}"#)).unwrap();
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
    assert_eq!((routes.tier, routes.bucket.as_str(), routes.layer), (Tier::Tier1Jsc, "C", Layer::None));
    assert_eq!(routes.slots, ["conversation.input.right"]);
    assert!(routes.dom_anchors.contains(&"[data-conversation-scroll]".to_owned()));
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
    assert_eq!(routes.page_route, Some(Route::Webview));
    assert_eq!(routes.page_signals, vec![Signal::HostDom]);
    assert_eq!(routes.dom_anchors, [r#"[data-slot="conversation.composer.bar"]"#]);
    assert_eq!((routes.tier, routes.layer), (Tier::Tier2Web, Layer::Overlay));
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
    let slot = |name: &str| routes.slot_routes.iter().find(|slot| slot.slot == name).unwrap();
    assert_eq!(slot("sidebar.footer.action").route, Route::NativeJsc);
    assert_eq!(slot("shell.overlay").route, Route::Webview);
    assert_eq!(slot("shell.overlay").signals, vec![Signal::Canvas, Signal::Webgl]);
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
    assert!(routes.slot_routes.iter().any(|slot| slot.slot == "my-plugin.panel" && slot.declared));
    assert_eq!(routes.slots, ["sidebar.panellist"]);
    let panel = routes.slot_routes.iter().find(|slot| slot.slot == "sidebar.panellist").unwrap();
    assert_eq!((panel.route, panel.signals.as_slice()), (Route::Webview, [Signal::BodyMount].as_slice()));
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
    package(profile, "dsh-composer-expand", "0.4.0", Some(COMPOSER_EXPAND), "");
    package(profile, "dsh-whale-widget-bowl", "1.2.0", None, "root.on('webserver/index-inject', (table) => {})");
    let all = |_: &str| true;
    let index = refresh(profile, &all).unwrap();
    assert_eq!(index.plugins.keys().collect::<Vec<_>>(), ["dsh-composer-expand", "dsh-whale-widget-bowl"]);
    let bowl = &index.plugins["dsh-whale-widget-bowl"];
    assert!(bowl.index_inject && bowl.needs_node_at_boot);
    assert_eq!((bowl.tier, bowl.layer), (Tier::Tier2Web, Layer::Overlay));
    assert!(index.summary.has_any_tier2_overlay && index.summary.boot_node_eagerly);
    assert_eq!(read(profile).unwrap(), Some(index.clone()));

    let modified = fs::metadata(profile.join(INDEX_FILE)).unwrap().modified().unwrap();
    assert_eq!(refresh(profile, &all).unwrap(), index);
    assert_eq!(fs::metadata(profile.join(INDEX_FILE)).unwrap().modified().unwrap(), modified);

    let only_expand = |name: &str| name == "dsh-composer-expand";
    let disabled = refresh(profile, &only_expand).unwrap();
    assert!(!disabled.plugins["dsh-whale-widget-bowl"].enabled);
    assert!(!disabled.summary.has_any_tier2_overlay);

    fs::write(profile.join("package.json"), r#"{"dependencies":{"dsh-composer-expand":"1"}}"#).unwrap();
    assert_eq!(refresh(profile, &all).unwrap().plugins.len(), 1);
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
fn root_tokens_and_font_faces_are_hoisted() {
    let routes = classify_source(
        r#"const css = `:root { --dsh-accent: #4d6bfe; --unrelated: 1px } @font-face { font-family: "Whale Sans"; src: url(x) }`;"#,
    );
    assert_eq!(routes.tier0_tokens.css_vars.get("--dsh-accent").map(String::as_str), Some("#4d6bfe"));
    assert!(!routes.tier0_tokens.css_vars.contains_key("--unrelated"));
    assert_eq!(routes.tier0_tokens.fonts, ["Whale Sans"]);
}
