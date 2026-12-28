//! Pictures dragged from a web page or another app, which come without a file:
//! as a promise to write one, as image data, or as the page's own address of
//! the picture.

use super::{NSStringExt, ns_string};
use block::ConcreteBlock;
use cocoa::{
    appkit::{NSFilenamesPboardType, NSPasteboard},
    base::{id, nil},
    foundation::{NSArray, NSData, NSFastEnumeration, NSUInteger},
};
use objc::{class, msg_send, runtime::YES, sel, sel_impl};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

/// Image data in the order it is taken, with the ending of its file.
const DATA: [(&str, &str); 5] = [
    ("com.compuserve.gif", "gif"),
    ("public.png", "png"),
    ("public.jpeg", "jpg"),
    ("org.webmproject.webp", "webp"),
    ("public.tiff", "tiff"),
];
const HTML: &str = "public.html";
/// How long a dropped picture's file is kept.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// Everything a window accepts: files, and what may hold a picture.
pub(super) fn accepted_types() -> id {
    unsafe {
        let promises: id = msg_send![class!(NSFilePromiseReceiver), readableDraggedTypes];
        let mut types: Vec<id> = vec![NSFilenamesPboardType, ns_string(HTML)];
        types.extend(DATA.iter().map(|(kind, _)| ns_string(kind)));
        types.extend(promises.iter());
        NSArray::arrayWithObjects(nil, &types)
    }
}

/// Whether a picture could be read from `pasteboard`.
pub(super) fn any(pasteboard: id) -> bool {
    unsafe {
        !promise(pasteboard).is_null()
            || DATA.iter().any(|(kind, _)| has(pasteboard, kind))
            || address(pasteboard).is_some()
    }
}

/// Hand the pictures on `pasteboard` to `done` on the main thread, now or once
/// the other app has written them. Each is a file, or an address that starts
/// with `http` or `data:`.
pub(super) fn read(pasteboard: id, done: impl FnOnce(Vec<PathBuf>) + 'static) {
    let address = address(pasteboard);
    let promise = unsafe { promise(pasteboard) };
    let Some(directory) = directory() else {
        done(address.into_iter().collect());
        return;
    };
    if promise.is_null() {
        let found = unsafe { data(pasteboard) }.and_then(|(bytes, ending)| {
            let path = directory.join(format!("{}.{ending}", stem(address.as_deref())));
            std::fs::write(&path, bytes).ok()?;
            readable(path)
        });
        done(found.or(address).into_iter().collect());
        return;
    }
    let mut waiting = Some((done, address));
    let finish = move |path: Option<PathBuf>| {
        if let Some((done, address)) = waiting.take() {
            done(path.and_then(readable).or(address).into_iter().collect());
        }
    };
    let finish = std::sync::Arc::new(parking_lot::Mutex::new(MainThread(finish)));
    unsafe {
        let queue: id = msg_send![class!(NSOperationQueue), new];
        let target: id = msg_send![class!(NSURL), fileURLWithPath: ns_string(&directory.to_string_lossy())];
        let options: id = msg_send![class!(NSDictionary), dictionary];
        let reader = ConcreteBlock::new(move |url: id, error: id| {
            let path: Option<PathBuf> = error
                .is_null()
                .then(|| -> id { msg_send![url, path] })
                .filter(|path| !path.is_null())
                .map(|path| PathBuf::from(path.to_str()));
            let finish = finish.clone();
            super::on_main_thread(move || (finish.lock().0)(path));
        });
        let reader = reader.copy();
        let _: () = msg_send![promise,
            receivePromisedFilesAtDestination: target
            options: options
            operationQueue: queue
            reader: &*reader];
        let _: id = msg_send![queue, autorelease];
    }
}

/// A closure that is made, called and dropped on the main thread while another
/// thread passes it on.
struct MainThread<F>(F);
unsafe impl<F> Send for MainThread<F> {}

unsafe fn has(pasteboard: id, kind: &str) -> bool {
    unsafe {
        let wanted = NSArray::arrayWithObject(nil, ns_string(kind));
        let found: id = msg_send![pasteboard, availableTypeFromArray: wanted];
        !found.is_null()
    }
}

/// The receiver of a promised picture file, `nil` without one.
unsafe fn promise(pasteboard: id) -> id {
    unsafe {
        let classes = NSArray::arrayWithObject(nil, msg_send![class!(NSFilePromiseReceiver), self]);
        let options: id = msg_send![class!(NSDictionary), dictionary];
        let receivers: id = msg_send![pasteboard, readObjectsForClasses: classes options: options];
        if receivers.is_null() {
            return nil;
        }
        receivers
            .iter()
            .find(|receiver| {
                let types: id = msg_send![*receiver, fileTypes];
                !types.is_null() && types.iter().any(|kind| picture_type(kind.to_str()))
            })
            .unwrap_or(nil)
    }
}

/// Whether a type identifier, or in older apps a file ending, names a picture.
fn picture_type(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    DATA.iter().any(|(data, ending)| kind == *data || kind == *ending)
        || ["jpeg", "public.image", "public.heic", "public.avif", "public.webp", "org.webmproject.webp"]
            .contains(&kind.as_str())
}

unsafe fn data(pasteboard: id) -> Option<(Vec<u8>, &'static str)> {
    unsafe {
        DATA.iter().find_map(|(kind, ending)| {
            if !has(pasteboard, kind) {
                return None;
            }
            let data = pasteboard.dataForType(ns_string(kind));
            bytes(data).map(|bytes| (bytes, *ending))
        })
    }
}

unsafe fn bytes(data: id) -> Option<Vec<u8>> {
    unsafe {
        if data.is_null() || data.length() == 0 {
            return None;
        }
        let bytes = std::slice::from_raw_parts(data.bytes().cast::<u8>(), data.length() as usize);
        Some(bytes.to_vec())
    }
}

/// The address of the picture that the dragged piece of a page shows.
fn address(pasteboard: id) -> Option<PathBuf> {
    unsafe {
        if !has(pasteboard, HTML) {
            return None;
        }
        let html = pasteboard.stringForType(ns_string(HTML));
        if html.is_null() {
            return None;
        }
        crate::dragged_picture_address(html.to_str()).map(PathBuf::from)
    }
}

/// The name of the picture at `address`, without its ending.
fn stem(address: Option<&Path>) -> String {
    address
        .and_then(Path::to_str)
        .filter(|address| address.starts_with("http"))
        .and_then(|address| address.split(['?', '#']).next()?.rsplit('/').next())
        .map(|name| name.rsplit_once('.').map_or(name, |(stem, _)| stem))
        .map(|name| name.chars().filter(|c| c.is_alphanumeric() || "-_ ".contains(*c)).take(80).collect())
        .filter(|name: &String| !name.trim().is_empty())
        .unwrap_or_else(|| "image".to_owned())
}

/// `path`, or a PNG beside it when it holds a kind of picture only macOS reads.
fn readable(path: PathBuf) -> Option<PathBuf> {
    let ending = path.extension().and_then(|ending| ending.to_str()).map(str::to_ascii_lowercase);
    if matches!(ending.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp")) {
        return Some(path);
    }
    const PNG: NSUInteger = 4;
    let png = unsafe {
        let data: id = msg_send![class!(NSData), dataWithContentsOfFile: ns_string(&path.to_string_lossy())];
        if data.is_null() {
            return None;
        }
        let picture: id = msg_send![class!(NSBitmapImageRep), imageRepWithData: data];
        if picture.is_null() {
            return Some(path);
        }
        let options: id = msg_send![class!(NSDictionary), dictionary];
        let png: id = msg_send![picture, representationUsingType: PNG properties: options];
        bytes(png)?
    };
    let target = path.with_extension("png");
    std::fs::write(&target, png).ok()?;
    Some(target)
}

/// An empty directory for one drop. Those of earlier days are removed.
fn directory() -> Option<PathBuf> {
    static DROPS: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join("gpui-dropped-pictures");
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let age = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|modified| SystemTime::now().duration_since(modified).ok());
            if age.is_some_and(|age| age > KEPT) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    let drop = DROPS.fetch_add(1, Ordering::Relaxed);
    let directory = root.join(format!("{}-{drop}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    fn pasteboard(fill: impl Fn(id)) -> id {
        unsafe {
            let board: id = msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
            let _: NSUInteger = msg_send![board, clearContents];
            fill(board);
            board
        }
    }

    fn put(board: id, kind: &str, bytes: &[u8]) {
        unsafe {
            let data = NSData::dataWithBytes_length_(nil, bytes.as_ptr().cast(), bytes.len() as u64);
            let added = board.setData_forType(data, ns_string(kind));
            assert_eq!(added, YES);
        }
    }

    fn dropped(board: id) -> Vec<PathBuf> {
        let found = Rc::new(RefCell::new(None));
        let sink = found.clone();
        read(board, move |paths| *sink.borrow_mut() = Some(paths));
        found.take().expect("without a promise the answer comes at once")
    }

    #[test]
    fn image_data_becomes_a_file_named_like_the_picture() {
        let board = pasteboard(|board| {
            put(board, "public.png", b"png");
            put(board, HTML, br#"<img src="https://example.com/a/red%20fox.jpeg?w=2">"#);
        });
        assert!(any(board));
        let paths = dropped(board);
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].file_name().unwrap(), "red20fox.png");
        assert_eq!(std::fs::read(&paths[0]).unwrap(), b"png");
    }

    #[test]
    fn a_page_s_picture_without_data_gives_its_address() {
        let board = pasteboard(|board| put(board, HTML, br#"<p><img alt=x src='https://example.com/a.png'></p>"#));
        assert!(any(board));
        assert_eq!(dropped(board), [PathBuf::from("https://example.com/a.png")]);
        let text = pasteboard(|board| put(board, HTML, b"<b>words</b>"));
        assert!(!any(text));
    }
}
