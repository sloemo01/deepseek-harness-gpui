//! The pages of the Browser tab in the original's page, which owns the window:
//! web views over the tags that `plugin_guests.js` stands in for.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use dsh_client_ui_sidebar_browser::units::u169b::frame::BrowserLoadError;
use dsh_client_ui_sidebar_browser::units::u169b::webkit::{Event, WebKit};
use gpui::{Bounds, Pixels, Styled as _, point, px, size};

use super::{EvalKind, RUNTIME, evaluate};

/// A rectangle as the page measures it: left, top, width and height.
type Area = (f32, f32, f32, f32);

struct Guest {
    /// The page's own name for the view.
    lease: String,
    view: WebKit,
    /// Where its tag is; none while the page does not show it.
    at: Option<Bounds<Pixels>>,
    /// What the page draws over it, each with the radius of its corners.
    covers: Vec<(Bounds<Pixels>, f32)>,
    /// The page wants the pointer for itself, as while a side is resized.
    passive: bool,
    loading: bool,
}

/// Most views at once: a page can ask for any number of them.
const MOST: usize = 32;

thread_local! {
    static GUESTS: RefCell<Vec<Guest>> = const { RefCell::new(Vec::new()) };
    /// The page's own shortcuts, which a site does not get.
    static KEYS: RefCell<HashSet<String>> = RefCell::default();
    static KEYS_HEARD: Cell<bool> = const { Cell::new(false) };
}

fn bounds((left, top, width, height): Area) -> Bounds<Pixels> {
    Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
}

fn with<R>(lease: &str, act: impl FnOnce(&mut Guest) -> R) -> Option<R> {
    GUESTS.with_borrow_mut(|guests| guests.iter_mut().find(|guest| guest.lease == lease).map(act))
}

/// Tell the page's tag `lease` what its view reports.
fn tell(lease: &str, news: &serde_json::Value) {
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            evaluate(runtime, EvalKind::Ignore, format!("window.__dshGuest?.({},{news})", serde_json::json!(lease)));
        }
    });
}

/// The browser's name of the key `key` of a keystroke.
fn key_code(key: &str) -> Option<String> {
    let mut letters = key.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        if letter.is_ascii_alphabetic() {
            return Some(format!("Key{}", letter.to_ascii_uppercase()));
        }
        if letter.is_ascii_digit() {
            return Some(format!("Digit{letter}"));
        }
    }
    let code = match key {
        "," | "<" => "Comma",
        "." | ">" => "Period",
        "/" | "?" => "Slash",
        ";" | ":" => "Semicolon",
        "'" | "\"" => "Quote",
        "[" | "{" => "BracketLeft",
        "]" | "}" => "BracketRight",
        "\\" | "|" => "Backslash",
        "-" | "_" => "Minus",
        "=" | "+" => "Equal",
        "`" | "~" => "Backquote",
        "enter" => "Enter",
        "escape" => "Escape",
        "tab" => "Tab",
        "space" => "Space",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        _ => return None,
    };
    Some(code.to_owned())
}

/// A keystroke as the page names its shortcuts: the held modifiers, the key,
/// and both in one word.
fn chord(keystroke: &gpui::Keystroke) -> Option<(Vec<&'static str>, String, String)> {
    let held = keystroke.modifiers;
    let held: Vec<_> = [(held.alt, "alt"), (held.control, "control"), (held.platform, "meta"), (held.shift, "shift")]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect();
    let code = key_code(&keystroke.key)?;
    // Capitals come first in the page's order as well.
    let word = std::iter::once(code.as_str()).chain(held.iter().copied()).collect::<Vec<_>>().join("+");
    Some((held, code, word))
}

pub(super) fn keep_keys(keys: Vec<String>) {
    KEYS.set(keys.into_iter().collect());
}

/// Give the page its shortcuts while a site has the keyboard.
fn hear_keys(cx: &mut gpui::App) {
    if KEYS_HEARD.replace(true) {
        return;
    }
    cx.intercept_keystrokes(|event, _, cx| {
        let Some(lease) = GUESTS.with_borrow(|guests| guests.iter().find(|guest| guest.view.has_keyboard()).map(|guest| guest.lease.clone())) else {
            return;
        };
        let Some((held, code, _)) = chord(&event.keystroke).filter(|(.., word)| KEYS.with_borrow(|keys| keys.contains(word))) else {
            return;
        };
        cx.stop_propagation();
        RUNTIME.with_borrow(|slot| {
            if let Some(runtime) = slot.as_ref() {
                evaluate(runtime, EvalKind::Ignore, format!("window.__dshGuestKey?.({},{},{})", serde_json::json!(lease), serde_json::json!(code), serde_json::json!(held)));
            }
        });
    })
    .detach();
}

pub(super) fn open(lease: String, workspace: &str, cx: &mut gpui::App) {
    let host = crate::transport::host_origin().and_then(|host| url::Url::parse(host).ok());
    let Some(host) = host.filter(|_| GUESTS.with_borrow(Vec::len) < MOST) else {
        tell(&lease, &serde_json::json!({ "gone": true }));
        return;
    };
    hear_keys(cx);
    let (sender, events) = async_channel::unbounded();
    // Tabs of one workspace share their sign-ins, as in the original.
    let view = WebKit::new(host, &format!("page-browser-{workspace}"), sender, cx);
    let guest = Guest { lease: lease.clone(), view, at: None, covers: Vec::new(), passive: false, loading: false };
    GUESTS.with_borrow_mut(|guests| guests.push(guest));
    cx.spawn(async move |cx| {
        while let Ok(event) = events.recv().await {
            if cx.update(|_| heard(&lease, event)).is_err() {
                break;
            }
        }
    })
    .detach();
}

fn heard(lease: &str, event: Event) {
    let news = with(lease, |guest| match event {
        Event::PolicyInstalled(installed) => {
            guest.view.install_policy(installed);
            (!installed).then(|| serde_json::json!({ "gone": true }))
        }
        Event::Crashed => Some(serde_json::json!({ "gone": true })),
        Event::Popup(address) => Some(serde_json::json!({ "popup": address })),
        Event::Changed { loading, error } => {
            guest.loading = loading;
            Some(facts(guest, error))
        }
        // While a page loads, what comes of it says the rest.
        Event::Moved => (!guest.view.is_loading()).then(|| {
            let mut news = facts(guest, None);
            news["moved"] = true.into();
            news
        }),
        Event::Script { .. } | Event::Annotate { .. } => None,
    });
    if let Some(news) = news.flatten() {
        tell(lease, &news);
    }
}

fn facts(guest: &Guest, error: Option<BrowserLoadError>) -> serde_json::Value {
    let state = guest.view.state(guest.loading, None);
    let (url, title) = state.target.map(|target| (target.url, target.title)).unwrap_or_default();
    let mut facts = serde_json::json!({
        "url": url,
        "title": title,
        "back": state.can_go_back,
        "forward": state.can_go_forward,
        "loading": guest.loading,
    });
    if let Some(error) = error {
        facts["error"] = serde_json::json!({ "code": error.code, "description": error.description });
    }
    facts
}

pub(super) fn go(lease: &str, address: &str) {
    if with(lease, |guest| guest.view.load(address)) == Some(false) {
        let refused = BrowserLoadError { code: Some(-20), description: Some("ERR_BLOCKED_BY_CLIENT".to_owned()) };
        if let Some(news) = with(lease, |guest| {
            guest.loading = false;
            facts(guest, Some(refused))
        }) {
            tell(lease, &news);
        }
    }
}

pub(super) fn act(lease: &str, what: &str) {
    with(lease, |guest| match what {
        "back" => guest.view.back(),
        "forward" => guest.view.forward(),
        "reload" => guest.view.reload(),
        _ => {}
    });
}

pub(super) fn place(lease: &str, at: Option<Area>, covers: &[(f32, f32, f32, f32, f32)], passive: bool) {
    with(lease, |guest| {
        guest.at = at.map(bounds);
        guest.covers = covers.iter().map(|&(left, top, width, height, radius)| (bounds((left, top, width, height)), radius)).collect();
        guest.passive = passive;
    });
}

pub(super) fn close(lease: &str) {
    let gone = GUESTS.with_borrow_mut(|guests| {
        let at = guests.iter().position(|guest| guest.lease == lease)?;
        Some(guests.swap_remove(at))
    });
    drop(gone);
}

/// The page is gone, and its tags with it.
pub(super) fn close_all() {
    drop(GUESTS.take());
}

/// Shows the views where their tags are. Painted after the page itself, which
/// they lie over.
pub(crate) fn guests() -> impl gpui::IntoElement {
    gpui::canvas(
        |bounds, window, _| window.insert_native_hitbox(bounds),
        |_, hitbox, window, cx| {
            let shown = !cx.has_active_drag();
            // The window's own menus and hints over the page.
            let over: Vec<_> = window.occlusions_above(&hitbox).into_iter().chain(window.tooltip_bounds()).map(|cover| (cover, 0.0)).collect();
            GUESTS.with_borrow_mut(|guests| {
                for guest in guests {
                    let Some(at) = guest.at.filter(|_| shown) else {
                        guest.view.hide();
                        continue;
                    };
                    guest.view.present(at, window);
                    guest.view.cut_out(at, &[guest.covers.as_slice(), &over].concat());
                    let (width, height) = (f64::from(f32::from(at.size.width)), f64::from(f32::from(at.size.height)));
                    let input: &[_] = if guest.passive { &[] } else { &[(0.0, 0.0, width, height)] };
                    guest.view.restrict_input(height, input);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// The window shows something else: no view stays over it.
pub(crate) fn hide_guests() {
    GUESTS.with_borrow_mut(|guests| {
        for guest in guests {
            guest.view.hide();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keystroke_reads_as_the_page_names_it() {
        let word = |keys: &str| chord(&gpui::Keystroke::parse(keys).unwrap()).map(|(.., word)| word);
        assert_eq!(word("cmd-alt-n").as_deref(), Some("KeyN+alt+meta"));
        assert_eq!(word("cmd-shift-o").as_deref(), Some("KeyO+meta+shift"));
        assert_eq!(word("cmd-alt-,").as_deref(), Some("Comma+alt+meta"));
        assert_eq!(word("ctrl-1").as_deref(), Some("Digit1+control"));
        assert_eq!(word("f13"), None);
    }
}
