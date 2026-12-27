//! Where the files lie that the person gives the page that owns the window.
//! WebKit keeps that from a page, and the original's desktop shell tells it
//! (`__DSH_HOST_PATHS__`).
//!
//! The page gets the list of a drop, a file panel or a paste right before
//! WebKit gives it the files, and `plugin_page.js` finds a `File` in it. The
//! page cannot ask for a path: it hears of what the person gave it, no more.

use std::path::PathBuf;
use std::time::SystemTime;

use super::*;

/// Most files of one list. The page keeps no more of all lists together.
const MOST: usize = 1024;

/// A drop on `view` that WebKit is about to give its page. What the page itself
/// lets the person drag is not the person's file.
pub(in super::super) unsafe fn dropped(view: &Object, info: id) {
    unsafe {
        let source: id = msg_send![info, draggingSource];
        if source == nil && hears(view) {
            tell(view, &files(msg_send![info, draggingPasteboard]));
        }
    }
}

/// What the person chose in a panel that `view` asked for.
pub(super) unsafe fn chosen(view: &Object, paths: &[PathBuf]) {
    unsafe {
        if hears(view) {
            tell(view, paths);
        }
    }
}

pub(super) fn watch_paste(decl: &mut ClassDecl) {
    unsafe { decl.add_method(sel!(paste:), paste as extern "C" fn(&Object, Sel, id)) };
}

/// Cmd+V and the Edit menu. A script of the page cannot bring this about.
extern "C" fn paste(this: &Object, _: Sel, sender: id) {
    unsafe {
        if hears(this) {
            tell(this, &files(msg_send![class!(NSPasteboard), generalPasteboard]));
        }
        let _: () = msg_send![super(this, web_view_class()), paste: sender];
    }
}

/// Whether the page of `view` may hear of paths: the Host's own, while it owns
/// the window.
unsafe fn hears(view: &Object) -> bool {
    unsafe { page_state(view).zip(url(msg_send![view, URL])) }.is_some_and(|(state, shown)| may_hear(state, &shown))
}

fn may_hear(state: &Delegate, shown: &str) -> bool {
    state.desk.as_ref().is_some_and(Desk::owns)
        && state.bridge.as_ref().is_some_and(|bridge| accepts_bridge_message(shown, true, &state.host, &bridge.path))
}

/// The files of `board`, from where WebKit takes them.
unsafe fn files(board: id) -> Vec<PathBuf> {
    unsafe {
        let is = |value: id, class: &Class| -> bool {
            let is: BOOL = if value == nil { NO } else { msg_send![value, isKindOfClass: class] };
            is == YES
        };
        let list: id = if board == nil { nil } else { msg_send![board, propertyListForType: ns_string("NSFilenamesPboardType")] };
        if !is(list, class!(NSArray)) {
            return Vec::new();
        }
        let count: usize = msg_send![list, count];
        (0..count.min(MOST))
            .map(|at| msg_send![list, objectAtIndex: at])
            .filter(|path| is(*path, class!(NSString)))
            .filter_map(|path| string(path).map(PathBuf::from))
            .collect()
    }
}

/// What the page knows a `File` by, for each of `paths` that is there.
fn list(paths: &[PathBuf]) -> Vec<serde_json::Value> {
    let row = |path: &PathBuf| {
        let found = std::fs::metadata(path).ok()?;
        let modified = match found.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(since) => since.as_millis() as i64,
            Err(before) => -(before.duration().as_millis() as i64),
        };
        Some(serde_json::json!({
            "path": path.to_str()?, "name": path.file_name()?.to_str()?,
            "size": found.len(), "modified": modified, "directory": found.is_dir(),
        }))
    };
    paths.iter().take(MOST).filter_map(row).collect()
}

/// WebKit does what it is asked in turn, so the page has this before the files.
unsafe fn tell(view: &Object, paths: &[PathBuf]) {
    let list = list(paths);
    if list.is_empty() {
        return;
    }
    let script = format!("window.__dshHostFiles?.({})", serde_json::Value::Array(list));
    let done = ConcreteBlock::new(|_: id, _: id| {}).copy();
    unsafe { evaluate(view as *const Object as id, ns_string(&script), &done) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "http://127.0.0.1:39847";
    const PAGE: &str = "/gpui/plugin-runtime.html";

    fn page(owns: fn() -> bool, requests: async_channel::Sender<Request>) -> Delegate {
        Delegate {
            microphone: false,
            events: async_channel::unbounded().0,
            host: Url::parse(HOST).unwrap(),
            policy: NavigationPolicy::HostLocked,
            navigation: nil,
            missed: Default::default(),
            bridge: Some(ScriptBridge { path: PAGE.to_owned(), sender: async_channel::unbounded().0, shell: None }),
            file_root: None,
            desk: Some(Desk::new(Shell { owns, serves: owns, requests })),
        }
    }

    #[test]
    fn only_the_host_s_page_that_owns_the_window_hears_of_paths() {
        let requests = || async_channel::unbounded().0;
        let owner = page(|| true, requests());
        assert!(may_hear(&owner, &format!("{HOST}{PAGE}?client=full")));
        for other in [HOST, "http://127.0.0.1:39848/gpui/plugin-runtime.html", "https://example.com/gpui/plugin-runtime.html", "about:blank", ""] {
            assert!(!may_hear(&owner, other), "{other}");
        }
        let own = format!("{HOST}{PAGE}");
        assert!(!may_hear(&page(|| false, requests()), &own), "behind the native window");
        assert!(!may_hear(&Delegate { desk: None, ..page(|| true, requests()) }, &own), "a tab, or the slim page");
        assert!(!may_hear(&Delegate { bridge: None, ..page(|| true, requests()) }, &own));
    }

    #[test]
    fn a_list_is_short_and_names_what_is_there() {
        let folder = std::env::temp_dir();
        let gone = folder.join("dsh-no-such-file");
        assert!(list(&[gone.clone(), "/".into()]).is_empty());
        let rows = list(&[gone, folder.clone()]);
        assert_eq!((rows.len(), &rows[0]["directory"]), (1, &serde_json::json!(true)));
        assert_eq!(list(&vec![folder; MOST + 1]).len(), MOST);
    }

    /// A page is made on the main thread alone, which the tests do not have. A
    /// second run of this program gives it up before they start.
    const TRIAL: &str = "DSH_PATHS_TRIAL";

    #[used]
    #[unsafe(link_section = "__DATA,__mod_init_func")]
    static BEFORE_TESTS: extern "C" fn() = before_tests;

    extern "C" fn before_tests() {
        if let Some(folder) = std::env::var_os(TRIAL) {
            let passed = std::panic::catch_unwind(|| unsafe { trial(&PathBuf::from(folder)) });
            std::process::exit(if passed.is_ok() { 0 } else { 101 });
        }
    }

    #[test]
    fn the_page_knows_where_the_files_lie_that_the_person_gave_it() {
        let folder = std::env::temp_dir().join(format!("dsh-paths-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .env(TRIAL, &folder)
            .env("HOME", &folder)
            .env("CFFIXED_USER_HOME", &folder)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(ran.status.success(), "{}\n{}", ran.status, String::from_utf8_lossy(&ran.stderr));
    }

    /// Lets the page work until `done`.
    unsafe fn wait(what: &str, mut done: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !done() {
            assert!(std::time::Instant::now() < end, "no {what}");
            unsafe {
                let turns: id = msg_send![class!(NSRunLoop), mainRunLoop];
                let soon: id = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.01f64];
                let _: BOOL = msg_send![turns, runMode: ns_string("kCFRunLoopDefaultMode") beforeDate: soon];
            }
        }
    }

    /// Runs `script`, as an act of the person, and returns its text.
    unsafe fn ask(view: id, script: &str) -> String {
        let answer = std::rc::Rc::new(RefCell::new(None));
        let told = answer.clone();
        let done = ConcreteBlock::new(move |value: id, error: id| {
            let text = unsafe { string(if error == nil { value } else { msg_send![error, description] }) };
            told.replace(Some(text.unwrap_or_default()));
        })
        .copy();
        unsafe {
            let _: () = msg_send![view, evaluateJavaScript: ns_string(&format!("String({script})")) completionHandler: &*done];
            wait(script, || answer.borrow().is_some());
        }
        answer.take().unwrap()
    }

    /// What the page heard since the last question: the event, and the path of
    /// each file at that moment.
    unsafe fn heard(view: id) -> serde_json::Value {
        unsafe {
            wait("event in the page", || ask(view, "heard.length") != "0");
            serde_json::from_str(&ask(view, "JSON.stringify(heard.splice(0))")).unwrap()
        }
    }

    unsafe fn board(paths: &[PathBuf]) -> StrongPtr {
        unsafe {
            let board: id = msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
            let list: id = msg_send![class!(NSMutableArray), array];
            for path in paths {
                let url: id = msg_send![class!(NSURL), fileURLWithPath: ns_string(path.to_str().unwrap())];
                let _: () = msg_send![list, addObject: url];
            }
            let _: BOOL = msg_send![board, writeObjects: list];
            StrongPtr::retain(board)
        }
    }

    /// A drag as AppKit tells a view of it, from `source` over the page's middle.
    fn drag_class() -> &'static Class {
        extern "C" fn board(this: &Object, _: Sel) -> id {
            unsafe { *this.get_ivar("board") }
        }
        extern "C" fn source(this: &Object, _: Sel) -> id {
            unsafe { *this.get_ivar("source") }
        }
        extern "C" fn window(this: &Object, _: Sel) -> id {
            unsafe { *this.get_ivar("window") }
        }
        extern "C" fn at(_: &Object, _: Sel) -> NSPoint {
            NSPoint::new(100., 100.)
        }
        extern "C" fn copies(_: &Object, _: Sel) -> usize {
            1
        }
        extern "C" fn number(_: &Object, _: Sel) -> isize {
            1
        }
        extern "C" fn take(_: &Object, _: Sel, _: isize) {}
        extern "C" fn items(_: &Object, _: Sel, _: usize, _: id, _: id, _: id, _: *const c_void) {}
        let mut decl = ClassDecl::new("DSHTestDrag", class!(NSObject)).unwrap();
        for part in ["board", "source", "window"] {
            decl.add_ivar::<id>(part);
        }
        unsafe {
            decl.add_method(sel!(draggingPasteboard), board as extern "C" fn(&Object, Sel) -> id);
            decl.add_method(sel!(draggingSource), source as extern "C" fn(&Object, Sel) -> id);
            decl.add_method(sel!(draggingDestinationWindow), window as extern "C" fn(&Object, Sel) -> id);
            decl.add_method(sel!(draggingLocation), at as extern "C" fn(&Object, Sel) -> NSPoint);
            decl.add_method(sel!(draggingSourceOperationMask), copies as extern "C" fn(&Object, Sel) -> usize);
            for selector in [sel!(draggingSequenceNumber), sel!(numberOfValidItemsForDrop), sel!(draggingFormation)] {
                decl.add_method(selector, number as extern "C" fn(&Object, Sel) -> isize);
            }
            for selector in [sel!(setNumberOfValidItemsForDrop:), sel!(setDraggingFormation:)] {
                decl.add_method(selector, take as extern "C" fn(&Object, Sel, isize));
            }
            decl.add_method(
                sel!(enumerateDraggingItemsWithOptions:forView:classes:searchOptions:usingBlock:),
                items as extern "C" fn(&Object, Sel, usize, id, id, id, *const c_void),
            );
        }
        decl.register()
    }

    /// Drops `paths` on the page, and returns what it heard.
    unsafe fn drop_on(view: id, class: &Class, source: id, paths: &[PathBuf]) -> serde_json::Value {
        unsafe {
            let board = board(paths);
            let window: id = msg_send![view, window];
            let info = StrongPtr::new(msg_send![class, new]);
            (**info).set_ivar("board", *board);
            (**info).set_ivar("source", source);
            (**info).set_ivar("window", window);
            let _: usize = msg_send![view, draggingEntered: *info];
            wait("place for the drop", || {
                let does: usize = msg_send![view, draggingUpdated: *info];
                does != 0
            });
            let _: BOOL = msg_send![view, prepareForDragOperation: *info];
            let taken: BOOL = msg_send![view, performDragOperation: *info];
            assert_eq!(taken, YES);
            let _: () = msg_send![view, concludeDragOperation: *info];
            // The page reads the files when it hears of them.
            let heard = heard(view);
            let _: () = msg_send![*board, releaseGlobally];
            heard
        }
    }

    /// Stands in for the person's clipboard, which the trial never touches.
    static CLIPBOARD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static NAMED: OnceLock<objc::runtime::Imp> = OnceLock::new();

    extern "C" fn clipboard(_: &Object, _: Sel) -> id {
        CLIPBOARD.load(std::sync::atomic::Ordering::Relaxed) as id
    }

    extern "C" fn named_board(class: &Object, selector: Sel, name: id) -> id {
        // NSPasteboardNameGeneral, which WebKit asks for.
        if unsafe { string(name) }.as_deref() == Some("Apple CFPasteboard general") {
            return clipboard(class, selector);
        }
        let named: extern "C" fn(&Object, Sel, id) -> id = unsafe { std::mem::transmute(*NAMED.get().unwrap()) };
        named(class, selector, name)
    }

    unsafe fn paste_into(view: id, paths: &[PathBuf]) -> serde_json::Value {
        use objc::runtime::{Imp, Method, method_setImplementation};
        unsafe {
            let board = board(paths);
            CLIPBOARD.store(*board as usize, std::sync::atomic::Ordering::Relaxed);
            let of = |selector: Sel| {
                let method = class!(NSPasteboard).metaclass().instance_method(selector).unwrap();
                (method as *const Method).cast_mut()
            };
            let stand_in: extern "C" fn(&Object, Sel) -> id = clipboard;
            method_setImplementation(of(sel!(generalPasteboard)), std::mem::transmute::<_, Imp>(stand_in));
            let stand_in: extern "C" fn(&Object, Sel, id) -> id = named_board;
            NAMED.get_or_init(|| method_setImplementation(of(sel!(pasteboardWithName:)), std::mem::transmute::<_, Imp>(stand_in)));
            let general: id = msg_send![class!(NSPasteboard), generalPasteboard];
            let named: id = msg_send![class!(NSPasteboard), pasteboardWithName: ns_string("Apple CFPasteboard general")];
            assert!(general == *board && named == *board, "never the person's own clipboard");
            let window: id = msg_send![view, window];
            let _: BOOL = msg_send![window, makeFirstResponder: view];
            let nobody: id = nil;
            let _: () = msg_send![view, paste: nobody];
            let heard = heard(view);
            let _: () = msg_send![*board, releaseGlobally];
            heard
        }
    }

    unsafe fn trial(home: &PathBuf) {
        let make = |name: &str, text: Option<&str>| {
            let path = home.join(name);
            std::fs::create_dir_all(if text.is_some() { path.parent().unwrap() } else { &path }).unwrap();
            if let Some(text) = text {
                std::fs::write(&path, text).unwrap();
            }
            path
        };
        let old = |path: &PathBuf| {
            let at = SystemTime::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 999_999_999);
            std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
        };
        let words = make("a b.txt", Some("words"));
        old(&words);
        // AppKit spells the names of a drag this way, whatever the disk does.
        let accent = make("e\u{301}.txt", Some("x"));
        let empty = make("empty", Some(""));
        let link = home.join("link.txt");
        std::os::unix::fs::symlink(&words, &link).unwrap();
        let folder = make("Ordner U\u{308}", None);
        let package = home.join("Pack.app");
        make("Pack.app/Contents/x", Some("z"));
        let twins = [make("one/same.txt", Some("same")), make("two/same.txt", Some("same"))];
        twins.iter().for_each(old);
        let staged = make("staged.txt", Some("the page's own"));

        unsafe {
            ensure_framework();
            let application: id = msg_send![class!(NSApplication), sharedApplication];
            // NSApplicationActivationPolicyProhibited: nothing comes to the screen.
            let _: BOOL = msg_send![application, setActivationPolicy: 2isize];
            let configuration = StrongPtr::new(msg_send![class!(WKWebViewConfiguration), new]);
            let store: id = msg_send![class!(WKWebsiteDataStore), nonPersistentDataStore];
            let _: () = msg_send![*configuration, setWebsiteDataStore: store];
            let controller: id = msg_send![*configuration, userContentController];
            const START: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../apps/dsh-gpui-web/src/platform/plugin_page.js"));
            let start: id = msg_send![class!(WKUserScript), alloc];
            let start: id = msg_send![start, initWithSource: ns_string(&format!("({START})(undefined,true,true)")) injectionTime: 0isize forMainFrameOnly: YES];
            let _: () = msg_send![controller, addUserScript: start];

            let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(400., 300.));
            let window: id = msg_send![class!(NSWindow), alloc];
            // Never ordered to the screen.
            let window: id = msg_send![window, initWithContentRect: frame styleMask: 0usize backing: 2usize defer: YES];
            let view: id = msg_send![view_class(), alloc];
            let view: id = msg_send![view, initWithFrame: frame configuration: *configuration];
            let (requests, asked) = async_channel::unbounded();
            let delegate: id = msg_send![delegate_class(), new];
            (*delegate).set_ivar("state", Box::into_raw(Box::new(page(|| true, requests))).cast::<c_void>());
            let _: () = msg_send![view, setNavigationDelegate: delegate];
            let _: () = msg_send![view, setUIDelegate: delegate];
            let content: id = msg_send![window, contentView];
            let _: () = msg_send![content, addSubview: view];
            let html = "<body style='height:300px'><script>
                const heard = []
                const tell = (kind, files) => { heard.push([kind, ...[...files].map(__DSH_HOST_PATHS__.pathFor)]) }
                document.addEventListener('dragover', event => event.preventDefault())
                document.addEventListener('drop', (event) => { event.preventDefault(); tell('drop', event.dataTransfer.files) })
                document.addEventListener('paste', (event) => { event.preventDefault(); tell('paste', event.clipboardData.files) })
                // Nothing refers to the field, as with many a plugin's.
                const choose = (kind) => {
                  const field = Object.assign(document.createElement('input'), { type: 'file', multiple: true, ...kind })
                  field.addEventListener('change', () => tell('change', field.files))
                  field.click()
                }
                </script>";
            let base: id = msg_send![class!(NSURL), URLWithString: ns_string(&format!("{HOST}{PAGE}"))];
            let _: id = msg_send![view, loadHTMLString: ns_string(html) baseURL: base];
            wait("page", || ask(view, "typeof choose") == "function");

            let drag = drag_class();
            let own = drop_on(view, drag, view, std::slice::from_ref(&staged));
            assert_eq!(own, serde_json::json!([["drop", ""]]), "what the page itself let the person drag");

            let given = [words, accent, empty, link, folder, package];
            for _ in 0..5 {
                let dropped = drop_on(view, drag, nil, &given);
                assert_eq!(dropped, serde_json::json!([["drop", given[0], given[1], given[2], given[3], given[4], given[5]]]));
            }
            let copied = [make("copied/words.txt", Some("copied")), make("copied/folder", None)];
            assert_eq!(paste_into(view, &copied), serde_json::json!([["paste", copied[0], copied[1]]]));
            let same = drop_on(view, drag, nil, &twins);
            assert_eq!(same, serde_json::json!([["drop", "", ""]]), "two that look the same");
            assert_eq!(ask(view, "__DSH_HOST_PATHS__.pathFor(new File(['x'], 'other.txt'))"), "");

            let choose = |kind: &str, paths: &[PathBuf]| {
                ask(view, &format!("choose({kind})"));
                wait("file panel", || !asked.is_empty());
                let Ok(Request::Pick { reply, .. }) = asked.try_recv() else { panic!("another request") };
                reply.answer(paths);
                heard(view)
            };
            let late = make("late/chosen.txt", Some("chosen"));
            for _ in 0..10 {
                assert_eq!(choose("{}", std::slice::from_ref(&late)), serde_json::json!([["change", late]]));
            }
            let project = home.join("late/project");
            let source = make("late/project/src/main.rs", Some("fn main() {}"));
            assert_eq!(choose("{ webkitdirectory: true }", &[project]), serde_json::json!([["change", source]]));
        }
    }
}
