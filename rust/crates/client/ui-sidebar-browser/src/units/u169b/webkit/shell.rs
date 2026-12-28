//! What the application does for a page that owns its window, as the original's
//! desktop shell does for that page. Every other web view goes without.

use super::*;

mod dialogs;
pub(super) mod drags;
mod files;
mod links;
mod menu;
pub(super) mod paths;
mod picker;

pub use dialogs::{Dialog, DialogWords};
pub use drags::discard_dragged_files;
pub use files::{PickReply, SaveReply};
pub use picker::{PickerWords, choose_files};

/// The application's side of a page that can own the window.
pub struct Shell {
    /// Whether the page owns the window now. Until it does, the window under it
    /// keeps what is its own.
    pub owns: fn() -> bool,
    /// Whether the page may ask for anything now. A plugin's page beside the
    /// window may too: its links, questions, file fields and downloads are not
    /// the window's.
    pub serves: fn() -> bool,
    pub requests: async_channel::Sender<Request>,
}

/// What a page asks of the application.
pub enum Request {
    /// Open an address outside the application.
    Open(String),
    /// Let the person choose files, or folders.
    Pick {
        multiple: bool,
        folders: bool,
        /// Endings of the files the field takes. None: any file.
        endings: Vec<String>,
        reply: PickReply,
    },
    /// Let the person choose where a file called `name` goes.
    Save { name: String, reply: SaveReply },
    /// Put a question of the page to the person.
    Ask(Dialog),
    /// Something for the log: what the page asked for and did not get.
    Note(String),
}

/// Most notes one page writes, so that a plugin cannot fill the log.
const NOTES: u16 = 100;

/// [`Shell`] with what it remembers of the page.
pub(super) struct Desk {
    shell: Shell,
    act: Cell<links::Act>,
    tab: RefCell<Option<links::Tab>>,
    notes: Cell<u16>,
    dialog: RefCell<Option<dialogs::Open>>,
    asked: Cell<dialogs::Asked>,
    drags: drags::Drags,
}

impl Desk {
    pub(super) fn new(shell: Shell) -> Self {
        Self {
            shell,
            act: Cell::default(),
            tab: RefCell::default(),
            notes: Cell::default(),
            dialog: RefCell::default(),
            asked: Cell::default(),
            drags: drags::Drags::default(),
        }
    }

    pub(super) fn owns(&self) -> bool {
        (self.shell.owns)()
    }

    fn serves(&self) -> bool {
        (self.shell.serves)()
    }

    fn ask(&self, request: Request) {
        let _ = self.shell.requests.try_send(request);
    }

    fn note(&self, text: String) {
        if self.notes.get() < NOTES {
            self.notes.set(self.notes.get() + 1);
            self.ask(Request::Note(text));
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.dismiss();
    }
}

/// What the application knows of the page `view` shows.
unsafe fn page_state(view: &Object) -> Option<&Delegate> {
    unsafe {
        let delegate: id = msg_send![view, UIDelegate];
        if delegate == nil { None } else { delegate_ref(&*delegate) }
    }
}

/// The desk of the page `view` shows.
unsafe fn desk(view: &Object) -> Option<&Desk> {
    unsafe { page_state(view) }?.desk.as_ref()
}

/// Whether `view` shows a page that owns its window.
pub(super) fn owns(view: &Object) -> bool {
    unsafe { desk(view) }.is_some_and(Desk::owns)
}

/// Who gets a drag over a web view.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Drag {
    Page,
    Window,
}

/// A drag that began in the application is the page's own. One from another
/// application goes to the window, unless the page owns that.
pub(super) fn drag(from_outside: bool, page_owns_window: bool) -> Drag {
    if from_outside && !page_owns_window { Drag::Window } else { Drag::Page }
}

/// The web view of a page with a desk.
pub(super) fn view_class() -> &'static Class {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    CLASS.get_or_init(|| {
        let mut decl = ClassDecl::new("DSHPageWebView", web_view_class()).unwrap();
        links::watch_input(&mut decl);
        menu::add(&mut decl);
        paths::watch_paste(&mut decl);
        decl.register()
    })
}

/// Whose web view is asked for the keyboard's editing keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Showing {
    /// The page that owns the window.
    Owner,
    /// A Browser tab or a preview of a local file.
    Document,
    /// Anything else, such as the hidden plugin page and its surfaces.
    Other,
}

fn showing(view: &Object) -> Showing {
    if owns(view) {
        return Showing::Owner;
    }
    match unsafe { page_state(view) }.map(|state| state.policy) {
        Some(NavigationPolicy::Guest | NavigationPolicy::LocalFile) => Showing::Document,
        Some(NavigationPolicy::HostLocked) | None => Showing::Other,
    }
}

/// Which web views get Cmd+C and its like, from the keys and from the Edit menu.
fn edits_itself(showing: Showing) -> bool {
    showing != Showing::Other
}

/// Whether a click on what the window draws leaves the keyboard in the page.
/// Around the page that owns the window lie only its title strip and controls.
fn keeps_keyboard(showing: Showing) -> bool {
    showing == Showing::Owner
}

/// What the window asks a view that has the keyboard.
pub(super) unsafe fn answer_for_keys(decl: &mut ClassDecl) {
    unsafe {
        decl.add_method(sel!(dshTakesEditingKeys), takes_editing_keys as extern "C" fn(&Object, Sel) -> BOOL);
        decl.add_method(sel!(dshKeepsKeyboard), stays_focused as extern "C" fn(&Object, Sel) -> BOOL);
    }
}

/// Asked by the window before its own shortcuts, while this view has the
/// keyboard: Cmd+C and its like are then for what is selected in the page.
extern "C" fn takes_editing_keys(this: &Object, _: Sel) -> BOOL {
    if edits_itself(showing(this)) { YES } else { NO }
}

/// Asked by the window when the person clicks beside this view, while this view
/// has the keyboard.
extern "C" fn stays_focused(this: &Object, _: Sel) -> BOOL {
    if keeps_keyboard(showing(this)) { YES } else { NO }
}

/// Whether an entry of the menu bar is one of the Edit menu's. GPUI sends undo
/// and redo by the same selector as every entry of its own, so the key tells.
fn edits(selector: &str, key: &str) -> bool {
    match selector {
        "cut:" | "copy:" | "paste:" | "selectAll:" => true,
        "handleGPUIMenuItem:" => key.eq_ignore_ascii_case("z"),
        _ => false,
    }
}

/// The Edit menu is there for the web views that edit themselves. Every other
/// one refuses its entries, and the keys go on as if there were none.
pub(super) unsafe fn watch_edit_menu(decl: &mut ClassDecl) {
    unsafe {
        for selector in [sel!(validateMenuItem:), sel!(validateUserInterfaceItem:)] {
            decl.add_method(selector, validate as extern "C" fn(&Object, Sel, id) -> BOOL);
        }
        decl.add_method(sel!(handleGPUIMenuItem:), pass_menu_item as extern "C" fn(&Object, Sel, id));
    }
}

extern "C" fn validate(this: &Object, _: Sel, item: id) -> BOOL {
    unsafe {
        let action: Sel = msg_send![item, action];
        let in_menu: BOOL = msg_send![item, isKindOfClass: class!(NSMenuItem)];
        let key = if in_menu == YES { string(msg_send![item, keyEquivalent]).unwrap_or_default() } else { String::new() };
        if in_menu == YES && edits(action.name(), &key) && !edits_itself(showing(this)) {
            return NO;
        }
        if action == sel!(handleGPUIMenuItem:) {
            return msg_send![application_delegate(), validateMenuItem: item];
        }
        msg_send![super(this, class!(WKWebView)), validateUserInterfaceItem: item]
    }
}

/// AppKit asks whoever answers an entry whether it may be chosen, so this view
/// answers GPUI's in place of the application.
extern "C" fn pass_menu_item(_: &Object, _: Sel, item: id) {
    unsafe {
        let _: () = msg_send![application_delegate(), handleGPUIMenuItem: item];
    }
}

unsafe fn application_delegate() -> id {
    unsafe {
        let application: id = msg_send![class!(NSApplication), sharedApplication];
        msg_send![application, delegate]
    }
}

/// The navigation and interface delegate of a page with a desk.
pub(super) fn delegate_class() -> &'static Class {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    CLASS.get_or_init(|| {
        let mut decl = ClassDecl::new("DSHPageWebKitDelegate", super::delegate_class()).unwrap();
        links::add(&mut decl);
        files::add(&mut decl);
        dialogs::add(&mut decl);
        drags::add(&mut decl);
        decl.register()
    })
}

/// Run `source` without lending the page a click: WebKit takes a script the
/// application runs for an act of the person, and a plugin can get between.
pub(super) unsafe fn evaluate(view: id, source: id, completion: &Block<(id, id), ()>) {
    unsafe {
        if links::tells_acts(view) {
            let _: () = msg_send![view, _evaluateJavaScriptWithoutUserGesture: source completionHandler: completion];
        } else {
            let _: () = msg_send![view, evaluateJavaScript: source completionHandler: completion];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_page_that_owns_the_window_gets_files_from_finder() {
        assert_eq!(drag(true, true), Drag::Page);
        assert_eq!(drag(true, false), Drag::Window);
        assert_eq!(drag(false, true), Drag::Page);
        assert_eq!(drag(false, false), Drag::Page);
    }

    #[test]
    fn only_the_edit_menu_is_kept_from_other_web_views() {
        for selector in ["cut:", "copy:", "paste:", "selectAll:"] {
            assert!(edits(selector, ""), "{selector}");
        }
        for key in ["z", "Z"] {
            assert!(edits("handleGPUIMenuItem:", key), "undo and redo");
        }
        for key in ["", "q", "h", "m"] {
            assert!(!edits("handleGPUIMenuItem:", key), "{key}");
        }
        assert!(!edits("toggleContinuousSpellChecking:", ""));
    }

    #[test]
    fn a_click_beside_a_tab_takes_the_keyboard_from_it() {
        for (showing, edits, keeps) in [
            (Showing::Owner, true, true),
            (Showing::Document, true, false),
            (Showing::Other, false, false),
        ] {
            assert_eq!((edits_itself(showing), keeps_keyboard(showing)), (edits, keeps), "{showing:?}");
        }
    }

    #[test]
    fn a_page_beside_the_window_is_served_without_owning_it() {
        let (requests, _asked) = async_channel::unbounded();
        let desk = Desk::new(Shell { owns: || false, serves: || true, requests });
        assert!(desk.serves(), "its links, questions and files");
        assert!(!desk.owns(), "drags and edit keys stay the window's");
    }

    #[test]
    fn a_page_cannot_fill_the_log() {
        let (requests, asked) = async_channel::unbounded();
        let desk = Desk::new(Shell { owns: || true, serves: || true, requests });
        for _ in 0..3 * NOTES {
            desk.note("x".to_owned());
        }
        assert_eq!(asked.len(), usize::from(NOTES));
        desk.ask(Request::Open("https://example.com/".to_owned()));
        assert_eq!(asked.len(), usize::from(NOTES) + 1);
    }
}
