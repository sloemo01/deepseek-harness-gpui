//! Addresses outside the application go to the browser, and only when the
//! person did something: a plugin must not open pages by itself.
//!
//! What WebKit says about a navigation (macOS 27, tried with scripts and with
//! posted events): `navigationType` is "link activated" for a script's
//! `link.click()` too, and "other" for every `window.open`. `buttonNumber` is 1
//! for a click on a link and 0 for anything a script opens, also inside a click.
//! Only the private `_isUserInitiated` follows a click or key press into
//! scripts, for one second. So the view keeps its own record of real presses.

use std::time::{Duration, Instant};

use super::*;

/// How long after a press a page may still open an address: a sign-in asks a
/// server for it first, and some plugins wait half a minute for the answer.
const ACT_LASTS: Duration = Duration::from_secs(60);
/// Most addresses one press opens: some sign-ins need a second one.
const ACT_OPENS: u8 = 3;
const EMPTY_TAB: &str = "about:blank";

/// The person's last press in the page, and the addresses it opened.
#[derive(Clone, Copy, Default)]
pub(super) struct Act {
    at: Option<Instant>,
    opened: u8,
}

impl Act {
    pub(super) fn at(self) -> Option<Instant> {
        self.at
    }

    fn press(&mut self, now: Instant) {
        *self = Self { at: Some(now), opened: 0 };
    }

    /// The end of a press, which is when a page hears of a click.
    fn release(&mut self, now: Instant) {
        if self.at.is_some() {
            self.at = Some(now);
        }
    }

    /// Whether an address may open at `now`. `initiated` is WebKit's word on
    /// it, which counts when the view saw no press: VoiceOver presses a link
    /// without one.
    fn take(&mut self, now: Instant, initiated: bool) -> bool {
        if self.at.is_some_and(|at| now.duration_since(at) <= ACT_LASTS) {
            let opens = self.opened < ACT_OPENS;
            self.opened += u8::from(opens);
            return opens;
        }
        if initiated {
            *self = Self { at: Some(now), opened: 1 };
        }
        initiated
    }
}

/// Where a navigation would show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Main,
    /// A new tab or window.
    New,
    /// A frame inside the page.
    Inner,
}

#[derive(Debug, PartialEq, Eq)]
enum Route {
    /// The rules of every page of the application apply.
    Page,
    Browser,
    Save,
    Refuse,
}

/// Whether `url` is for another program. The native window opens the same kinds.
fn outside(url: &Url, host: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto") && !same_origin(url, host)
}

/// Where `raw` goes. A page that asks for a new window gets the browser, also
/// for an address of the Host, such as a page a plugin serves there. `act` is
/// asked only when an address would leave the application, since the answer
/// uses the press up.
fn route(raw: &str, host: &Url, place: Place, download: bool, act: impl FnOnce() -> bool) -> Route {
    let Ok(url) = Url::parse(raw) else {
        return Route::Page;
    };
    if download && (same_origin(&url, host) || matches!(url.scheme(), "blob" | "data")) {
        return Route::Save;
    }
    let leaves = match place {
        Place::Inner => false,
        Place::Main => outside(&url, host),
        Place::New => outside(&url, host) || same_origin(&url, host),
    };
    if !leaves {
        return Route::Page;
    }
    if act() { Route::Browser } else { Route::Refuse }
}

/// What of an address may be logged: it can carry a key.
fn site(raw: &str) -> String {
    Url::parse(raw).map_or_else(
        |_| "an address".to_owned(),
        |url| match url.host_str() {
            Some(host) => format!("{}://{host}", url.scheme()),
            None => format!("a {}: address", url.scheme()),
        },
    )
}

/// Whether WebKit can tell what the person set off, and the application can run
/// scripts that do not count as that.
pub(super) unsafe fn tells_acts(view: id) -> bool {
    unsafe {
        let quiet: BOOL =
            msg_send![view, respondsToSelector: sel!(_evaluateJavaScriptWithoutUserGesture:completionHandler:)];
        let tells: BOOL =
            msg_send![class!(WKNavigationAction), instancesRespondToSelector: sel!(_isUserInitiated)];
        quiet == YES && tells == YES
    }
}

unsafe fn take_act(desk: &Desk, view: id, action: id) -> bool {
    let initiated = unsafe {
        tells_acts(view) && {
            let initiated: BOOL = msg_send![action, _isUserInitiated];
            initiated == YES
        }
    };
    let mut act = desk.act.get();
    let taken = act.take(Instant::now(), initiated);
    desk.act.set(act);
    taken
}

pub(super) fn watch_input(decl: &mut ClassDecl) {
    unsafe {
        decl.add_method(sel!(mouseDown:), press as extern "C" fn(&Object, Sel, id));
        decl.add_method(sel!(otherMouseDown:), press as extern "C" fn(&Object, Sel, id));
        decl.add_method(sel!(keyDown:), press as extern "C" fn(&Object, Sel, id));
        decl.add_method(sel!(mouseUp:), release as extern "C" fn(&Object, Sel, id));
        decl.add_method(sel!(otherMouseUp:), release as extern "C" fn(&Object, Sel, id));
    }
}

extern "C" fn press(this: &Object, selector: Sel, event: id) {
    unsafe {
        let key = selector == sel!(keyDown:);
        // A key held down is one press.
        let again = key && { let again: BOOL = msg_send![event, isARepeat]; again == YES };
        if !again && let Some(desk) = desk(this) {
            let mut act = desk.act.get();
            act.press(Instant::now());
            desk.act.set(act);
            if selector == sel!(mouseDown:) {
                desk.drags.pressed(event);
            }
        }
        if key {
            let _: () = msg_send![super(this, web_view_class()), keyDown: event];
        } else if selector == sel!(mouseDown:) {
            let _: () = msg_send![super(this, web_view_class()), mouseDown: event];
        } else {
            let _: () = msg_send![super(this, web_view_class()), otherMouseDown: event];
        }
    }
}

extern "C" fn release(this: &Object, selector: Sel, event: id) {
    unsafe {
        if let Some(desk) = desk(this) {
            let mut act = desk.act.get();
            act.release(Instant::now());
            desk.act.set(act);
            if selector == sel!(mouseUp:) {
                desk.drags.released();
            }
        }
        if selector == sel!(mouseUp:) {
            let _: () = msg_send![super(this, web_view_class()), mouseUp: event];
        } else {
            let _: () = msg_send![super(this, web_view_class()), otherMouseUp: event];
        }
    }
}

pub(super) fn add(decl: &mut ClassDecl) {
    unsafe {
        decl.add_method(
            sel!(webView:decidePolicyForNavigationAction:decisionHandler:),
            page_policy as extern "C" fn(&Object, Sel, id, id, *const c_void),
        );
        decl.add_method(
            sel!(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:),
            page_popup as extern "C" fn(&Object, Sel, id, id, id, id) -> id,
        );
        decl.add_method(sel!(dshCloseTab:), close_tab as extern "C" fn(&Object, Sel, id));
    }
}

extern "C" fn page_policy(this: &Object, selector: Sel, view: id, action: id, reply: *const c_void) {
    unsafe {
        let Some((state, desk)) = delegate_ref(this).and_then(|state| Some((state, state.desk.as_ref()?))) else { return };
        let frame: id = msg_send![action, targetFrame];
        let place = if frame == nil {
            Place::New
        } else {
            let main: BOOL = msg_send![frame, isMainFrame];
            if main == YES { Place::Main } else { Place::Inner }
        };
        let download: BOOL = msg_send![action, shouldPerformDownload];
        let address = fetched_address(action).filter(|_| desk.serves());
        let route = address.as_deref().map_or(Route::Page, |address| {
            route(address, &state.host, place, download == YES, || take_act(desk, view, action))
        });
        // WKNavigationActionPolicy: cancel 0, download 2.
        let answer = match (route, address) {
            (Route::Browser, Some(address)) => {
                desk.ask(Request::Open(address));
                0
            }
            (Route::Refuse, Some(address)) => {
                desk.note(format!("the page tried to open {} by itself", site(&address)));
                0
            }
            (Route::Save, _) => 2,
            _ => return policy(this, selector, view, action, reply),
        };
        (*(reply.cast::<Block<(isize,), ()>>())).call((answer,));
    }
}

extern "C" fn page_popup(this: &Object, selector: Sel, view: id, configuration: id, action: id, features: id) -> id {
    unsafe {
        let Some((state, desk)) = delegate_ref(this).and_then(|state| Some((state, state.desk.as_ref()?))) else { return nil };
        let Some(address) = fetched_address(action).filter(|_| desk.serves()) else {
            return popup(this, selector, view, configuration, action, features);
        };
        if address == EMPTY_TAB {
            if !take_act(desk, view, action) {
                desk.note("the page tried to open an empty tab by itself".to_owned());
                return nil;
            }
            let tab = Tab::open(this as *const Object as id, configuration, &state.host, desk.shell.requests.clone());
            let shown = tab.view;
            desk.tab.replace(Some(tab));
            return shown;
        }
        match route(&address, &state.host, Place::New, false, || take_act(desk, view, action)) {
            Route::Browser => desk.ask(Request::Open(address)),
            Route::Refuse => desk.note(format!("the page tried to open {} by itself", site(&address))),
            Route::Page | Route::Save => return popup(this, selector, view, configuration, action, features),
        }
        nil
    }
}

/// An empty tab the page opened to give it an address later, as the sign-in
/// does: it needs a window to hold on to, or it falls back to "copy link". No
/// one sees this view and it loads nothing; its address goes to the browser.
pub(super) struct Tab {
    view: id,
    delegate: id,
}

struct TabState {
    /// The page's delegate, which holds the tab.
    page: id,
    host: Url,
    requests: async_channel::Sender<Request>,
    opened: Instant,
    used: Cell<bool>,
}

/// What an address set on an empty tab does. The press that opened the tab
/// counts for one address.
fn tab_route(raw: &str, host: &Url, age: Duration, used: bool) -> Route {
    if used || age > ACT_LASTS {
        return Route::Refuse;
    }
    match Url::parse(raw) {
        Ok(url) if outside(&url, host) => Route::Browser,
        _ => Route::Refuse,
    }
}

impl Tab {
    unsafe fn open(page: id, configuration: id, host: &Url, requests: async_channel::Sender<Request>) -> Self {
        unsafe {
            // The page's own scripts and its line to the application stay out.
            let controller: id = msg_send![class!(WKUserContentController), new];
            let _: () = msg_send![configuration, setUserContentController: controller];
            let _: () = msg_send![controller, release];
            let view: id = msg_send![class!(WKWebView), alloc];
            let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(0., 0.));
            let view: id = msg_send![view, initWithFrame: frame configuration: configuration];
            let delegate: id = msg_send![tab_class(), new];
            let state = TabState { page, host: host.clone(), requests, opened: Instant::now(), used: Cell::new(false) };
            (*delegate).set_ivar("state", Box::into_raw(Box::new(state)).cast::<c_void>());
            let _: () = msg_send![view, setNavigationDelegate: delegate];
            let _: () = msg_send![view, setUIDelegate: delegate];
            Self { view, delegate }
        }
    }
}

impl Drop for Tab {
    fn drop(&mut self) {
        unsafe {
            let _: () = msg_send![self.view, setNavigationDelegate: nil];
            let _: () = msg_send![self.view, setUIDelegate: nil];
            let _: () = msg_send![self.view, release];
            let state: *mut c_void = *(*self.delegate).get_ivar("state");
            (*self.delegate).set_ivar::<*mut c_void>("state", std::ptr::null_mut());
            drop(Box::from_raw(state.cast::<TabState>()));
            let _: () = msg_send![self.delegate, release];
        }
    }
}

fn tab_class() -> &'static Class {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    CLASS.get_or_init(|| unsafe {
        let mut decl = ClassDecl::new("DSHPageTabDelegate", class!(NSObject)).unwrap();
        decl.add_ivar::<*mut c_void>("state");
        decl.add_method(
            sel!(webView:decidePolicyForNavigationAction:decisionHandler:),
            tab_policy as extern "C" fn(&Object, Sel, id, id, *const c_void),
        );
        decl.add_method(sel!(webViewDidClose:), tab_closed as extern "C" fn(&Object, Sel, id));
        decl.register()
    })
}

unsafe fn tab_state(this: &Object) -> Option<&TabState> {
    unsafe { (*this.get_ivar::<*mut c_void>("state")).cast::<TabState>().as_ref() }
}

extern "C" fn tab_policy(this: &Object, _: Sel, _: id, action: id, reply: *const c_void) {
    unsafe {
        let address = fetched_address(action);
        let empty = address.as_deref() == Some(EMPTY_TAB);
        (*(reply.cast::<Block<(isize,), ()>>())).call((isize::from(empty),));
        if empty {
            return;
        }
        let Some(tab) = tab_state(this) else { return };
        let address = address.unwrap_or_default();
        let request = match tab_route(&address, &tab.host, tab.opened.elapsed(), tab.used.replace(true)) {
            Route::Browser => Request::Open(address),
            _ => Request::Note(format!("an empty tab was given {}", site(&address))),
        };
        let _ = tab.requests.try_send(request);
        tab_closed(this, sel!(webViewDidClose:), nil);
    }
}

/// Let go of the tab once WebKit is done with it here.
extern "C" fn tab_closed(this: &Object, _: Sel, _: id) {
    unsafe {
        if let Some(tab) = tab_state(this) {
            let _: () = msg_send![tab.page, performSelector: sel!(dshCloseTab:) withObject: this afterDelay: 0.0f64];
        }
    }
}

/// `closed` is the tab's delegate: the page may have opened another tab since.
extern "C" fn close_tab(this: &Object, _: Sel, closed: id) {
    if let Some(desk) = unsafe { delegate_ref(this) }.and_then(|state| state.desk.as_ref()) {
        let tab = desk.tab.borrow_mut().take_if(|tab| tab.delegate == closed);
        drop(tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "http://127.0.0.1:39847";

    fn to(raw: &str, place: Place, download: bool, act: bool) -> Route {
        route(raw, &Url::parse(HOST).unwrap(), place, download, || act)
    }

    #[test]
    fn an_address_outside_opens_in_the_browser_after_a_press() {
        for raw in ["https://example.com/a?b=c", "http://localhost:5173/", "http://127.0.0.1:39848/", "mailto:a@example.com"] {
            for place in [Place::Main, Place::New] {
                assert_eq!(to(raw, place, false, true), Route::Browser, "{raw}");
                assert_eq!(to(raw, place, false, false), Route::Refuse, "{raw}");
            }
            assert_eq!(to(raw, Place::Inner, false, true), Route::Page, "a frame's own page opens nothing: {raw}");
        }
    }

    #[test]
    fn other_addresses_keep_the_rules_of_every_page() {
        let unasked = |raw: &str, place| route(raw, &Url::parse(HOST).unwrap(), place, false, || panic!("{raw} uses the press up"));
        for raw in ["about:blank", "file:///etc/hosts", "javascript:0", "dsh://x", "blob:http://127.0.0.1:39847/x", ""] {
            assert_eq!(unasked(raw, Place::Main), Route::Page, "{raw}");
            assert_eq!(unasked(raw, Place::New), Route::Page, "{raw}");
        }
        assert_eq!(unasked("http://127.0.0.1:39847/x", Place::Main), Route::Page);
    }

    #[test]
    fn a_new_window_for_a_page_of_the_host_opens_in_the_browser() {
        let raw = "http://127.0.0.1:39847/api/relay/panel";
        assert_eq!(to(raw, Place::New, false, true), Route::Browser);
        assert_eq!(to(raw, Place::New, false, false), Route::Refuse);
        assert_eq!(to(raw, Place::Inner, false, true), Route::Page);
    }

    #[test]
    fn only_what_the_page_has_itself_is_saved() {
        for raw in ["http://127.0.0.1:39847/export.zip", "blob:http://127.0.0.1:39847/x", "data:text/plain,x"] {
            assert_eq!(to(raw, Place::Main, true, false), Route::Save, "{raw}");
        }
        assert_eq!(to("https://example.com/a.zip", Place::Main, true, true), Route::Browser);
        assert_eq!(to("https://example.com/a.zip", Place::Main, true, false), Route::Refuse);
        assert_eq!(to("file:///etc/hosts", Place::Main, true, true), Route::Page);
    }

    #[test]
    fn a_press_opens_a_few_addresses_for_a_minute() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut act = Act::default();
        assert!(!act.take(at(0), false), "nobody pressed anything");
        act.press(at(0));
        assert!((0..ACT_OPENS).all(|_| act.take(at(60_000), false)));
        assert!(!act.take(at(60_000), false), "no more for this press");
        act.release(at(60_001));
        assert!(!act.take(at(60_002), true), "letting go is no second press");
        act.press(at(70_000));
        assert!(!act.take(at(130_001), false), "too late");
        act.press(at(200_000));
        act.release(at(270_000));
        assert!(act.take(at(270_001), false), "a click counts from its end");
    }

    #[test]
    fn webkit_s_word_counts_when_no_press_was_seen() {
        let start = Instant::now();
        let mut act = Act::default();
        assert!((0..ACT_OPENS).all(|_| act.take(start, true)));
        assert!(!act.take(start, true), "it opens no more than a press");
        act.release(start);
        assert!(!act.take(start, false));
    }

    #[test]
    fn an_empty_tab_passes_on_one_outside_address_in_time() {
        let host = Url::parse(HOST).unwrap();
        let soon = Duration::from_secs(3);
        assert_eq!(tab_route("https://example.com/sign-in?x", &host, soon, false), Route::Browser);
        assert_eq!(tab_route("https://example.com/", &host, soon, true), Route::Refuse);
        assert_eq!(tab_route("https://example.com/", &host, ACT_LASTS + soon, false), Route::Refuse);
        for raw in ["http://127.0.0.1:39847/", "javascript:0", "file:///etc/hosts", "data:text/html,x", ""] {
            assert_eq!(tab_route(raw, &host, soon, false), Route::Refuse, "{raw}");
        }
    }

    #[test]
    fn the_log_names_a_site_and_not_the_address() {
        assert_eq!(site("https://user:pass@example.com/a?token=x#y"), "https://example.com");
        assert_eq!(site("mailto:a@example.com"), "a mailto: address");
        assert_eq!(site("?token=x"), "an address");
    }
}
