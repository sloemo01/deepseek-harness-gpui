//! Files the page takes from the person and files it gives back. The person
//! chooses each one in a panel, so neither needs a press of its own.

use std::path::{Path, PathBuf};

use block::RcBlock;
use objc::rc::WeakPtr;

use super::*;

/// WebKit's block for a panel's answer. WebKit stops the application when one
/// is never called, so letting go of it answers "nothing".
struct Reply(Option<RcBlock<(id,), ()>>);

impl Reply {
    unsafe fn new(block: *const c_void) -> Self {
        Self(Some(unsafe { RcBlock::copy(block.cast_mut().cast()) }))
    }

    fn call(&mut self, value: id) {
        if let Some(block) = self.0.take() {
            unsafe { block.call((value,)) };
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        self.call(nil);
    }
}

unsafe fn file_url(path: &Path) -> id {
    unsafe { msg_send![class!(NSURL), fileURLWithPath: ns_string(&path.to_string_lossy())] }
}

/// Where the chosen files go. Dropped, the page hears that none was chosen.
pub struct PickReply {
    reply: Reply,
    /// The view whose page asked.
    view: WeakPtr,
}

impl PickReply {
    pub fn answer(mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        unsafe {
            let urls: id = msg_send![class!(NSMutableArray), array];
            for path in paths {
                let _: () = msg_send![urls, addObject: file_url(path)];
            }
            let view = self.view.load();
            if !view.is_null() {
                paths::chosen(&**view, paths);
            }
            self.reply.call(urls);
        }
    }
}

/// Where a file may be saved. Dropped, nothing is saved.
pub struct SaveReply {
    reply: Reply,
    download: StrongPtr,
}

impl SaveReply {
    pub fn answer(mut self, path: &Path) {
        let Some(state) = (unsafe { download_state(&**self.download) }) else { return };
        // WebKit writes only to a new file, and a failure must not cost the old
        // one: the file is made beside its place and moved there when complete.
        let folder = unsafe {
            let manager: id = msg_send![class!(NSFileManager), defaultManager];
            // NSItemReplacementDirectory, NSUserDomainMask
            let folder: id = msg_send![manager, URLForDirectory: 99usize inDomain: 1usize appropriateForURL: file_url(path) create: YES error: nil];
            if folder == nil { None } else { string(msg_send![folder, path]) }
        };
        let (Some(folder), Some(name)) = (folder.map(PathBuf::from), path.file_name()) else {
            state.note("a file could not be saved: its folder cannot be written");
            return;
        };
        let part = folder.join(name);
        state.place.replace(Some(Place { folder, part: part.clone(), path: path.to_owned() }));
        self.reply.call(unsafe { file_url(&part) });
    }
}

impl Drop for SaveReply {
    fn drop(&mut self) {
        if self.reply.0.is_some()
            && let Some(state) = unsafe { download_state(&**self.download) }
        {
            state.declined.set(true);
        }
    }
}

/// Where a download goes: made at `part` in `folder`, then moved to `path`.
struct Place {
    folder: PathBuf,
    part: PathBuf,
    path: PathBuf,
}

impl Place {
    fn finish(self) -> std::io::Result<()> {
        let moved = std::fs::rename(&self.part, &self.path);
        self.discard();
        moved
    }

    fn discard(self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

struct Download {
    requests: async_channel::Sender<Request>,
    place: RefCell<Option<Place>>,
    /// The person, or a failure already told, ended it.
    declined: Cell<bool>,
}

impl Download {
    fn note(&self, text: &str) {
        let _ = self.requests.try_send(Request::Note(text.to_owned()));
    }
}

/// Whether a page's answer is a file to save instead of a page to show.
fn saves(own: bool, shown: bool, disposition: Option<&str>) -> bool {
    let attached = disposition.is_some_and(|value| {
        value.split(';').next().is_some_and(|kind| kind.trim().eq_ignore_ascii_case("attachment"))
    });
    own && (attached || !shown)
}

pub(super) fn add(decl: &mut ClassDecl) {
    unsafe {
        decl.add_method(
            sel!(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:),
            open_panel as extern "C" fn(&Object, Sel, id, id, id, *const c_void),
        );
        decl.add_method(
            sel!(webView:decidePolicyForNavigationResponse:decisionHandler:),
            response_policy as extern "C" fn(&Object, Sel, id, id, *const c_void),
        );
        for selector in [
            sel!(webView:navigationAction:didBecomeDownload:),
            sel!(webView:navigationResponse:didBecomeDownload:),
        ] {
            decl.add_method(selector, became_download as extern "C" fn(&Object, Sel, id, id, id));
        }
    }
}

extern "C" fn open_panel(this: &Object, _: Sel, view: id, parameters: id, _: id, reply: *const c_void) {
    unsafe {
        let reply = PickReply { reply: Reply::new(reply), view: WeakPtr::new(view) };
        let Some(desk) = delegate_ref(this).and_then(|state| state.desk.as_ref()).filter(|desk| desk.serves()) else { return };
        let multiple: BOOL = msg_send![parameters, allowsMultipleSelection];
        let folders: BOOL = msg_send![parameters, allowsDirectories];
        desk.ask(Request::Pick {
            multiple: multiple == YES,
            folders: folders == YES,
            endings: picker::accepted(parameters),
            reply,
        });
    }
}

extern "C" fn response_policy(this: &Object, _: Sel, _: id, answer: id, reply: *const c_void) {
    unsafe {
        let shown: BOOL = msg_send![answer, canShowMIMEType];
        let shown = shown == YES;
        let response: id = msg_send![answer, response];
        let has_headers: BOOL = msg_send![response, isKindOfClass: class!(NSHTTPURLResponse)];
        let disposition = if has_headers == YES {
            string(msg_send![response, valueForHTTPHeaderField: ns_string("Content-Disposition")])
        } else {
            None
        };
        let own = delegate_ref(this).is_some_and(|state| {
            state.desk.as_ref().is_some_and(Desk::serves)
                && url(msg_send![response, URL]).and_then(|url| Url::parse(&url).ok()).is_some_and(|url| same_origin(&url, &state.host))
        });
        // WKNavigationResponsePolicy: cancel 0, allow 1, download 2. The first
        // two are what WebKit does without this method.
        let policy = if saves(own, shown, disposition.as_deref()) { 2 } else { isize::from(shown) };
        (*(reply.cast::<Block<(isize,), ()>>())).call((policy,));
    }
}

extern "C" fn became_download(this: &Object, _: Sel, _: id, _: id, download: id) {
    unsafe {
        let Some(desk) = delegate_ref(this).and_then(|state| state.desk.as_ref()) else { return };
        let delegate: id = msg_send![download_class(), new];
        let state = Download { requests: desk.shell.requests.clone(), place: RefCell::default(), declined: Cell::new(false) };
        (*delegate).set_ivar("state", Box::into_raw(Box::new(state)).cast::<c_void>());
        let _: () = msg_send![download, setDelegate: delegate];
        // A download does not keep its delegate, and it can outlive the page.
        static KEY: u8 = 0;
        objc_setAssociatedObject(download, (&raw const KEY).cast(), delegate, 1);
        let _: () = msg_send![delegate, release];
    }
}

unsafe extern "C" {
    /// Policy 1 keeps a strong reference (OBJC_ASSOCIATION_RETAIN_NONATOMIC).
    fn objc_setAssociatedObject(object: id, key: *const c_void, value: id, policy: usize);
}

fn download_class() -> &'static Class {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    CLASS.get_or_init(|| unsafe {
        let mut decl = ClassDecl::new("DSHPageDownloadDelegate", class!(NSObject)).unwrap();
        decl.add_ivar::<*mut c_void>("state");
        decl.add_method(
            sel!(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:),
            decide_destination as extern "C" fn(&Object, Sel, id, id, id, *const c_void),
        );
        decl.add_method(sel!(downloadDidFinish:), download_finished as extern "C" fn(&Object, Sel, id));
        decl.add_method(
            sel!(download:didFailWithError:resumeData:),
            download_failed as extern "C" fn(&Object, Sel, id, id, id),
        );
        decl.add_method(sel!(dealloc), drop_download as extern "C" fn(&Object, Sel));
        decl.register()
    })
}

unsafe fn download_state(this: &Object) -> Option<&Download> {
    unsafe { (*this.get_ivar::<*mut c_void>("state")).cast::<Download>().as_ref() }
}

extern "C" fn decide_destination(this: &Object, _: Sel, _: id, response: id, name: id, reply: *const c_void) {
    unsafe {
        let reply = Reply::new(reply);
        let Some(state) = download_state(this) else { return };
        // The Host's words about an error are not the file asked for.
        let answered: BOOL = msg_send![response, isKindOfClass: class!(NSHTTPURLResponse)];
        let status: isize = if answered == YES { msg_send![response, statusCode] } else { 200 };
        if status >= 400 {
            state.note(&format!("a file could not be saved: the Host answered {status}"));
            state.declined.set(true);
            return;
        }
        let reply = SaveReply { reply, download: StrongPtr::retain(this as *const Object as id) };
        let name = string(name).filter(|name| !name.is_empty()).unwrap_or_else(|| "download".to_owned());
        let _ = state.requests.try_send(Request::Save { name, reply });
    }
}

extern "C" fn download_finished(this: &Object, _: Sel, _: id) {
    let Some(state) = (unsafe { download_state(this) }) else { return };
    if let Some(place) = state.place.take()
        && let Err(error) = place.finish()
    {
        state.note(&format!("a file could not be saved: {error}"));
    }
}

extern "C" fn download_failed(this: &Object, _: Sel, _: id, error: id, _: id) {
    unsafe {
        let Some(state) = download_state(this) else { return };
        if let Some(place) = state.place.take() {
            place.discard();
        }
        if !state.declined.get() {
            let why = string(msg_send![error, localizedDescription]).unwrap_or_default();
            state.note(&format!("a file could not be saved: {why}"));
        }
    }
}

extern "C" fn drop_download(this: &Object, _: Sel) {
    unsafe {
        let state: *mut c_void = *this.get_ivar("state");
        if !state.is_null() {
            drop(Box::from_raw(state.cast::<Download>()));
        }
        let _: () = msg_send![super(this, class!(NSObject)), dealloc];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block that counts its calls and how many values it got.
    fn counted() -> (Reply, std::rc::Rc<Cell<(u32, usize)>>) {
        let calls = std::rc::Rc::new(Cell::new((0, 0)));
        let seen = calls.clone();
        let block = ConcreteBlock::new(move |value: id| {
            let values: usize = if value == nil { 0 } else { unsafe { msg_send![value, count] } };
            seen.set((seen.get().0 + 1, values));
        })
        .copy();
        (unsafe { Reply::new((&raw const *block).cast()) }, calls)
    }

    #[test]
    fn a_picker_is_answered_exactly_once() {
        // The page is gone by then.
        let pick = |reply| PickReply { reply, view: unsafe { WeakPtr::new(nil) } };
        let (reply, calls) = counted();
        pick(reply).answer(&["/tmp/a b.txt".into(), "/tmp/c".into()]);
        assert_eq!(calls.get(), (1, 2));
        let (reply, calls) = counted();
        pick(reply).answer(&[]);
        assert_eq!(calls.get(), (1, 0), "a closed panel chooses nothing");
        let (reply, calls) = counted();
        drop(Request::Pick { multiple: true, folders: false, endings: Vec::new(), reply: pick(reply) });
        assert_eq!(calls.get(), (1, 0), "a request nobody takes is answered too");
    }

    #[test]
    fn what_the_page_cannot_show_is_saved_when_it_is_its_own() {
        assert!(saves(true, true, Some("attachment; filename=\"a.html\"")));
        assert!(saves(true, true, Some("Attachment")));
        assert!(saves(true, false, None));
        assert!(!saves(true, true, None));
        assert!(!saves(true, true, Some("inline; filename=attachment")));
        assert!(!saves(false, false, Some("attachment")), "another site's, or no longer on screen");
    }

    #[test]
    fn a_complete_download_takes_the_place_of_the_old_file() {
        let home = std::env::temp_dir().join(format!("dsh-page-save-{}", std::process::id()));
        let folder = home.join("part");
        std::fs::create_dir_all(&folder).unwrap();
        let path = home.join("a.txt");
        std::fs::write(&path, "old").unwrap();
        let place = || Place { folder: folder.clone(), part: folder.join("a.txt"), path: path.clone() };
        place().finish().unwrap_err();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old", "a failure leaves it");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "new").unwrap();
        place().finish().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!folder.exists());
        std::fs::remove_dir_all(&home).unwrap();
    }
}
