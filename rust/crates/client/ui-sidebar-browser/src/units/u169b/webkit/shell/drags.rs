//! Files the person drags out of the page that owns the window, as the
//! original's desktop shell gives them (`dshDesktop.fileDrag`).
//!
//! The page hands over a file's bytes and gets a handle; it never names a path,
//! so nothing it could not read already leaves the application. An address of a
//! file the Host has is answered with nothing, and the page then sends the
//! bytes: this Host does not say yet which file an address means.

use std::collections::HashMap;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use super::*;

const CHANNEL: &str = "dshFileDrag";
/// Most bytes of all files that wait or were just given away.
const MOST: u64 = 64 * 1024 * 1024;
/// How long a file stays after its drag: what takes it may read it later.
const KEPT: Duration = Duration::from_secs(60);

/// The folders of files made for a drag, and their sizes. One file each.
static STAGED: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

fn staged() -> std::sync::MutexGuard<'static, Vec<(PathBuf, u64)>> {
    STAGED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Remove what drags left. For the end of the application.
pub fn discard_dragged_files() {
    for (folder, _) in staged().drain(..) {
        let _ = std::fs::remove_dir_all(folder);
    }
}

fn discard(file: &Path) {
    let Some(folder) = file.parent() else { return };
    let mut staged = staged();
    if let Some(at) = staged.iter().position(|(staged, _)| staged == folder) {
        staged.remove(at);
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// A new file called `name` with `bytes`, in a folder only this person reads.
fn stage(id: &str, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let folder = std::env::temp_dir().join(format!("dsh-file-drag-{id}"));
    let size = bytes.len() as u64;
    {
        let mut staged = staged();
        if staged.iter().map(|(_, size)| size).sum::<u64>() + size > MOST {
            return Err(std::io::Error::other("too many bytes wait for a drag"));
        }
        std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
        staged.push((folder.clone(), size));
    }
    let file = folder.join(name);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut open| open.write_all(bytes));
    if written.is_err() {
        discard(&file);
    }
    written.map(|()| file)
}

/// A name for a file, safe on every system. The page has already given it the
/// ending of its kind; `ending` goes before the one it has.
fn file_name(name: &str, ending: &str) -> String {
    let safe: String = name
        .chars()
        .map(|letter| if letter.is_control() || "<>:\"/\\|?*".contains(letter) { '_' } else { letter })
        .collect();
    let mut name = safe.trim_matches(['.', ' ']).to_owned();
    if name.is_empty() {
        name = "file".to_owned();
    }
    let ending: String = ending.chars().filter(|letter| letter.is_ascii_alphanumeric() || "_-".contains(*letter)).collect();
    if !ending.is_empty() {
        let stem = name.rfind('.').unwrap_or(name.len());
        name.truncate(stem);
        name = format!("{name}.{ending}");
    }
    // Longest name of a file, in bytes, with its ending kept.
    let (stem, tail) = name.split_at(name.rfind('.').unwrap_or(name.len()));
    let tail = &tail[..tail.floor_char_boundary(32)];
    let stem = &stem[..stem.floor_char_boundary(255 - tail.len())];
    format!("{stem}{tail}")
}

/// What of a page's drags is under way.
#[derive(Default)]
pub(super) struct Drags {
    /// Files made, by handle.
    files: RefCell<HashMap<String, PathBuf>>,
    /// The left mouse press in the page, while it is held. It starts one drag.
    press: RefCell<Option<StrongPtr>>,
}

impl Drags {
    pub(super) unsafe fn pressed(&self, event: id) {
        self.press.replace(Some(unsafe { StrongPtr::retain(event) }));
    }

    pub(super) fn released(&self) {
        self.press.take();
    }

    /// The press a drag may start from. `held` is the mouse itself, asked now.
    fn take_press(&self, held: bool) -> Option<StrongPtr> {
        self.press.take().filter(|_| held)
    }

    fn release(&self, handle: &str) {
        if let Some(file) = self.files.borrow_mut().remove(handle) {
            discard(&file);
        }
    }
}

impl Drop for Drags {
    fn drop(&mut self) {
        for file in self.files.take().into_values() {
            discard(&file);
        }
    }
}

/// Lends the page its side of the bridge. `controller` belongs to the page's
/// configuration, `delegate` answers.
pub(in super::super) unsafe fn install(controller: id, delegate: id) {
    unsafe {
        let world: id = msg_send![class!(WKContentWorld), pageWorld];
        let _: () = msg_send![controller, addScriptMessageHandlerWithReply: delegate contentWorld: world name: ns_string(CHANNEL)];
        let user: id = msg_send![class!(WKUserScript), alloc];
        // WKUserScriptInjectionTimeAtDocumentStart
        let user: id = msg_send![user, initWithSource: ns_string(include_str!("file_drag.js")) injectionTime: 0isize forMainFrameOnly: YES];
        let _: () = msg_send![controller, addUserScript: user];
        let _: () = msg_send![user, release];
    }
}

pub(in super::super) unsafe fn uninstall(controller: id) {
    unsafe {
        let world: id = msg_send![class!(WKContentWorld), pageWorld];
        let _: () = msg_send![controller, removeScriptMessageHandlerForName: ns_string(CHANNEL) contentWorld: world];
    }
}

pub(super) fn add(decl: &mut ClassDecl) {
    if let Some(protocol) = Protocol::get("WKScriptMessageHandlerWithReply") {
        decl.add_protocol(protocol);
    }
    unsafe {
        decl.add_method(
            sel!(userContentController:didReceiveScriptMessage:replyHandler:),
            message as extern "C" fn(&Object, Sel, id, id, *const c_void),
        );
    }
}

/// What the page hears back.
enum Reply {
    Nothing,
    Handle(String),
    Started(bool),
    Refused(&'static str),
}

extern "C" fn message(this: &Object, _: Sel, _: id, message: id, reply: *const c_void) {
    unsafe {
        let answer = delegate_ref(this)
            .and_then(|state| Some((state, state.desk.as_ref()?)))
            .filter(|(state, desk)| desk.owns() && from_page(state, message))
            .map_or(Reply::Refused("not the application's page"), |(_, desk)| answer(desk, msg_send![message, webView], msg_send![message, body]));
        let nothing: id = nil;
        let (value, error): (id, id) = match answer {
            Reply::Nothing => (msg_send![class!(NSNull), null], nothing),
            Reply::Handle(handle) => (ns_string(&handle), nothing),
            Reply::Started(started) => (msg_send![class!(NSNumber), numberWithBool: if started { YES } else { NO }], nothing),
            Reply::Refused(why) => (nothing, ns_string(why)),
        };
        (*(reply.cast::<Block<(id, id), ()>>())).call((value, error));
    }
}

/// Whether `message` comes from the page itself, not from a frame in it.
unsafe fn from_page(state: &Delegate, message: id) -> bool {
    unsafe {
        let frame: id = msg_send![message, frameInfo];
        let main: BOOL = msg_send![frame, isMainFrame];
        let request: id = msg_send![frame, request];
        let source = url(msg_send![request, URL]);
        state.bridge.as_ref().zip(source).is_some_and(|(bridge, source)| {
            accepts_bridge_message(&source, main == YES, &state.host, &bridge.path)
        })
    }
}

unsafe fn answer(desk: &Desk, view: id, body: id) -> Reply {
    unsafe {
        let fields: BOOL = msg_send![body, isKindOfClass: class!(NSDictionary)];
        let field = |name: &str| -> id {
            if fields != YES {
                return nil;
            }
            let value: id = msg_send![body, objectForKey: ns_string(name)];
            if value == nil {
                return nil;
            }
            let text: BOOL = msg_send![value, isKindOfClass: class!(NSString)];
            if text == YES { value } else { nil }
        };
        let handle = string(field("handle")).unwrap_or_default();
        match string(field("verb")).as_deref() {
            Some("prepare") => prepare(desk, field("bytes"), &string(field("name")).unwrap_or_default(), &string(field("ending")).unwrap_or_default()),
            Some("start") => Reply::Started(start(desk, view, &handle)),
            Some("release") => {
                desk.drags.release(&handle);
                Reply::Nothing
            }
            _ => Reply::Refused("Invalid file drag request"),
        }
    }
}

unsafe fn prepare(desk: &Desk, bytes: id, name: &str, ending: &str) -> Reply {
    unsafe {
        if bytes == nil {
            return Reply::Refused("Invalid file drag request");
        }
        let letters: usize = msg_send![bytes, length];
        if letters as u64 / 4 * 3 > MOST + 3 {
            return Reply::Refused("File drag temporary storage unavailable");
        }
        let data: id = msg_send![class!(NSData), alloc];
        let data = StrongPtr::new(msg_send![data, initWithBase64EncodedString: bytes options: 0usize]);
        if data.is_null() {
            return Reply::Refused("Invalid file drag request");
        }
        let start: *const u8 = msg_send![*data, bytes];
        let length: usize = msg_send![*data, length];
        let bytes = if length == 0 { &[] } else { std::slice::from_raw_parts(start, length) };
        let unique: id = msg_send![class!(NSUUID), UUID];
        let handle = string(msg_send![unique, UUIDString]).unwrap_or_default();
        match stage(&handle, &file_name(name, ending), bytes) {
            Ok(file) => {
                desk.drags.files.borrow_mut().insert(handle.clone(), file);
                Reply::Handle(handle)
            }
            Err(error) => {
                desk.note(format!("a file could not be made for a drag: {error}"));
                Reply::Refused("File drag temporary storage unavailable")
            }
        }
    }
}

/// Starts the system's drag of the file `handle` names. Only the person's press,
/// still held, starts one, and it starts no second one.
unsafe fn start(desk: &Desk, view: id, handle: &str) -> bool {
    unsafe {
        let Some(file) = desk.drags.files.borrow_mut().remove(handle) else { return false };
        let buttons: usize = msg_send![class!(NSEvent), pressedMouseButtons];
        let press = desk.drags.take_press(buttons & 1 == 1);
        let press = press.filter(|_| view != nil);
        let whole = std::fs::symlink_metadata(&file).is_ok_and(|found| found.is_file());
        let (Some(press), true) = (press, whole) else {
            discard(&file);
            return false;
        };
        let path = ns_string(&file.to_string_lossy());
        let address: id = msg_send![class!(NSURL), fileURLWithPath: path];
        let item: id = msg_send![class!(NSDraggingItem), alloc];
        let item = StrongPtr::new(msg_send![item, initWithPasteboardWriter: address]);
        let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let icon: id = msg_send![workspace, iconForFile: path];
        let at: NSPoint = msg_send![*press, locationInWindow];
        let nowhere: id = nil;
        let at: NSPoint = msg_send![view, convertPoint: at fromView: nowhere];
        let frame = NSRect::new(NSPoint::new(at.x - 16., at.y - 16.), NSSize::new(32., 32.));
        let _: () = msg_send![*item, setDraggingFrame: frame contents: icon];
        let source = StrongPtr::new(msg_send![source_class(), new]);
        (**source).set_ivar("drag", Box::into_raw(Box::new(Drag { file, view: StrongPtr::retain(view) })).cast::<c_void>());
        let items: id = msg_send![class!(NSArray), arrayWithObject: *item];
        // The session keeps its source.
        let session: id = msg_send![view, beginDraggingSessionWithItems: items event: *press source: *source];
        session != nil
    }
}

/// A drag the system carries out.
struct Drag {
    /// Removed with the drag, unless something took it.
    file: PathBuf,
    view: StrongPtr,
}

impl Drop for Drag {
    fn drop(&mut self) {
        discard(&self.file);
    }
}

fn source_class() -> &'static Class {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    CLASS.get_or_init(|| unsafe {
        let mut decl = ClassDecl::new("DSHFileDragSource", class!(NSObject)).unwrap();
        decl.add_ivar::<*mut c_void>("drag");
        if let Some(protocol) = Protocol::get("NSDraggingSource") {
            decl.add_protocol(protocol);
        }
        decl.add_method(
            sel!(draggingSession:sourceOperationMaskForDraggingContext:),
            operations as extern "C" fn(&Object, Sel, id, isize) -> usize,
        );
        decl.add_method(
            sel!(ignoreModifierKeysForDraggingSession:),
            ignores_modifiers as extern "C" fn(&Object, Sel, id) -> BOOL,
        );
        decl.add_method(
            sel!(draggingSession:endedAtPoint:operation:),
            ended as extern "C" fn(&mut Object, Sel, id, NSPoint, usize),
        );
        decl.add_method(sel!(dealloc), drop_source as extern "C" fn(&mut Object, Sel));
        decl.register()
    })
}

/// A copy, everywhere: the file is a copy itself.
extern "C" fn operations(_: &Object, _: Sel, _: id, _: isize) -> usize {
    1
}

extern "C" fn ignores_modifiers(_: &Object, _: Sel, _: id) -> BOOL {
    YES
}

unsafe fn take_drag(this: &mut Object) -> Option<Box<Drag>> {
    unsafe {
        let drag = std::mem::replace(this.get_mut_ivar::<*mut c_void>("drag"), std::ptr::null_mut());
        (!drag.is_null()).then(|| Box::from_raw(drag.cast()))
    }
}

extern "C" fn ended(this: &mut Object, _: Sel, _: id, at: NSPoint, operation: usize) {
    unsafe {
        let Some(mut drag) = take_drag(this) else { return };
        // The page saw the press but not its end, which the drag took.
        let window: id = msg_send![*drag.view, window];
        if window != nil {
            let point: NSPoint = msg_send![window, convertPointFromScreen: at];
            let number: isize = msg_send![window, windowNumber];
            let process: id = msg_send![class!(NSProcessInfo), processInfo];
            let time: f64 = msg_send![process, systemUptime];
            let context: id = nil;
            // NSEventTypeLeftMouseUp
            let up: id = msg_send![class!(NSEvent), mouseEventWithType: 2usize location: point modifierFlags: 0usize timestamp: time windowNumber: number context: context eventNumber: 0isize clickCount: 1isize pressure: 0f32];
            let _: () = msg_send![*drag.view, mouseUp: up];
        }
        if operation != 0 {
            let file = std::mem::take(&mut drag.file);
            std::thread::spawn(move || {
                std::thread::sleep(KEPT);
                discard(&file);
            });
        }
    }
}

extern "C" fn drop_source(this: &mut Object, _: Sel) {
    unsafe {
        drop(take_drag(this));
        let _: () = msg_send![super(this, class!(NSObject)), dealloc];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_never_leaves_its_folder() {
        for (name, ending, safe) in [
            ("report.pdf", "", "report.pdf"),
            ("../../.ssh/authorized_keys", "", "_.._.ssh_authorized_keys"),
            ("/etc/hosts", "", "_etc_hosts"),
            ("..", "", "file"),
            ("", "", "file"),
            ("a\0b\n.txt", "", "a_b_.txt"),
            ("chart.png", ".svg", "chart.svg"),
            ("chart", "../sh", "chart.sh"),
        ] {
            assert_eq!(file_name(name, ending), safe, "{name:?} {ending:?}");
        }
        let long = file_name(&format!("{}.png", "字".repeat(200)), "");
        assert!(long.len() <= 255 && long.ends_with("字.png"), "{long}");
    }

    #[test]
    fn a_drag_s_file_is_private_and_goes_with_the_page() {
        let drags = Drags::default();
        let handle = format!("test-{}", std::process::id());
        let file = stage(&handle, "a.txt", b"words").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"words");
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&file), mode(file.parent().unwrap())), (0o600, 0o700));
        assert!(stage(&handle, "b.txt", b"").is_err(), "a folder is never used twice");
        assert!(stage("too-much", "c", &vec![0; MOST as usize]).is_err());
        assert!(!std::env::temp_dir().join("dsh-file-drag-too-much").exists());
        drags.files.borrow_mut().insert(handle, file.clone());
        drop(drags);
        assert!(!file.parent().unwrap().exists());
        assert!(staged().is_empty(), "its bytes are free again");
    }

    #[test]
    fn one_held_press_starts_one_drag() {
        let drags = Drags::default();
        let press = || unsafe {
            let event: id = msg_send![class!(NSObject), new];
            drags.pressed(event);
            let _: () = msg_send![event, release];
        };
        assert!(drags.take_press(true).is_none(), "a script alone");
        press();
        assert!(drags.take_press(true).is_some());
        assert!(drags.take_press(true).is_none(), "a second drag of one press");
        press();
        assert!(drags.take_press(false).is_none(), "the button is up already");
        press();
        drags.released();
        assert!(drags.take_press(true).is_none());
    }
}
