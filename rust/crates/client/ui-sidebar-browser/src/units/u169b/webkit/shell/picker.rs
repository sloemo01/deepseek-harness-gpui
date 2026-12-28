//! The panel for a file field that names the files it takes.

use std::path::PathBuf;

use super::*;

/// What the panel's menu says.
pub struct PickerWords {
    pub asked: String,
    pub any: String,
}

/// The endings of the file names a field takes, from its `accept`. None: any
/// file. `types` and `listed` are its two kinds of entry, and `known` is every
/// ending of both, as WebKit tells them.
pub(super) fn endings(types: &[String], listed: &[String], known: Option<Vec<String>>) -> Vec<String> {
    if types.iter().any(|kind| kind == "*/*") || known.is_none() && !types.is_empty() {
        return Vec::new();
    }
    // macOS knows a file by its last ending alone: "gz" of "tar.gz".
    let mut endings: Vec<_> = known
        .as_deref()
        .unwrap_or(listed)
        .iter()
        .filter_map(|ending| ending.rsplit('.').next())
        .map(|ending| ending.trim().to_lowercase())
        .filter(|ending| !ending.is_empty() && !ending.contains('*'))
        .collect();
    endings.sort();
    endings.dedup();
    endings
}

/// The endings `parameters` of a file panel allow. The public ones say nothing
/// of it; Safari reads these.
pub(super) unsafe fn accepted(parameters: id) -> Vec<String> {
    unsafe {
        let list = |selector: Sel| -> Option<Vec<String>> {
            let there: BOOL = msg_send![parameters, respondsToSelector: selector];
            if there != YES {
                return None;
            }
            let list: id = msg_send![parameters, performSelector: selector];
            if list == nil {
                return None;
            }
            let count: usize = msg_send![list, count];
            Some((0..count).filter_map(|at| string(msg_send![list, objectAtIndex: at])).collect())
        };
        endings(
            &list(sel!(_acceptedMIMETypes)).unwrap_or_default(),
            &list(sel!(_acceptedFileExtensions)).unwrap_or_default(),
            list(sel!(_allowedFileExtensions)),
        )
    }
}

/// The types of files with these `endings`, as an array the panel takes.
unsafe fn content_types(endings: &[String]) -> StrongPtr {
    unsafe {
        let types: id = msg_send![class!(NSMutableArray), new];
        if let Some(kinds) = Class::get("UTType") {
            for ending in endings {
                let kind: id = msg_send![kinds, typeWithFilenameExtension: ns_string(ending)];
                if kind != nil {
                    let _: () = msg_send![types, addObject: kind];
                }
            }
        }
        StrongPtr::new(types)
    }
}

/// Shows a panel for files with one of `endings`, with a menu that lets the
/// person choose any file. The files chosen arrive once; none when it closes or
/// macOS gives no panel.
pub fn choose_files(multiple: bool, endings: &[String], words: &PickerWords) -> async_channel::Receiver<Vec<PathBuf>> {
    let (chosen, answer) = async_channel::bounded(1);
    unsafe {
        let panel: id = msg_send![class!(NSOpenPanel), openPanel];
        // A sandboxed process may be refused the panel.
        if panel == nil {
            let _ = chosen.try_send(Vec::new());
            return answer;
        }
        let _: () = msg_send![panel, setCanChooseFiles: YES];
        let _: () = msg_send![panel, setCanChooseDirectories: NO];
        let _: () = msg_send![panel, setAllowsMultipleSelection: if multiple { YES } else { NO }];
        let types = content_types(endings);
        let _: () = msg_send![panel, setAllowedContentTypes: *types];

        let menu: id = msg_send![class!(NSPopUpButton), alloc];
        let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(200., 25.));
        let menu = StrongPtr::new(msg_send![menu, initWithFrame: frame pullsDown: NO]);
        for title in [&words.asked, &words.any] {
            let _: () = msg_send![*menu, addItemWithTitle: ns_string(title)];
        }
        let _: () = msg_send![*menu, sizeToFit];
        // The menu and the panel do not keep it: the panel's answer does.
        let filter = StrongPtr::new(msg_send![filter_class(), new]);
        (**filter).set_ivar("panel", panel);
        (**filter).set_ivar("types", *types);
        let _: () = msg_send![*menu, setTarget: *filter];
        let _: () = msg_send![*menu, setAction: sel!(dshFilter:)];
        let _: () = msg_send![panel, setAccessoryView: *menu];
        let _: () = msg_send![panel, setAccessoryViewDisclosed: YES];

        let block = ConcreteBlock::new(move |response: isize| {
            let _kept = (&filter, &types);
            let mut paths = Vec::new();
            // NSModalResponseOK
            if response == 1 {
                let urls: id = msg_send![panel, URLs];
                let count: usize = msg_send![urls, count];
                paths.extend((0..count).filter_map(|at| {
                    let url: id = msg_send![urls, objectAtIndex: at];
                    string(msg_send![url, path]).map(PathBuf::from)
                }));
            }
            let _ = chosen.try_send(paths);
        })
        .copy();
        let _: () = msg_send![panel, beginWithCompletionHandler: &*block];
    }
    answer
}

/// Changes what the panel offers when the person picks from its menu.
fn filter_class() -> &'static Class {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    CLASS.get_or_init(|| unsafe {
        let mut decl = ClassDecl::new("DSHPickerFilter", class!(NSObject)).unwrap();
        decl.add_ivar::<id>("panel");
        decl.add_ivar::<id>("types");
        decl.add_method(sel!(dshFilter:), filter as extern "C" fn(&Object, Sel, id));
        decl.register()
    })
}

extern "C" fn filter(this: &Object, _: Sel, menu: id) {
    unsafe {
        let (panel, types): (id, id) = (*this.get_ivar("panel"), *this.get_ivar("types"));
        let any: isize = msg_send![menu, indexOfSelectedItem];
        let everything: id = msg_send![class!(NSArray), array];
        let _: () = msg_send![panel, setAllowedContentTypes: if any == 1 { everything } else { types }];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|entry| (*entry).to_owned()).collect()
    }

    #[test]
    fn a_field_offers_the_files_it_names() {
        let known = |known: &[&str]| Some(list(known));
        // The three lists as WebKit gave them for "image/*,.pdf" and the like.
        assert_eq!(endings(&list(&["image/*"]), &list(&[".pdf"]), known(&["png", "jpg", "pdf"])), ["jpg", "pdf", "png"]);
        assert_eq!(endings(&[], &list(&[".pdf", ".tar.gz"]), known(&["PDF", "tar.gz", "pdf"])), ["gz", "pdf"]);
    }

    #[test]
    fn a_field_that_names_nothing_known_offers_every_file() {
        let any: [String; 0] = [];
        assert_eq!(endings(&[], &[], Some(Vec::new())), any);
        assert_eq!(endings(&list(&["application/x-nope"]), &[], Some(Vec::new())), any);
        assert_eq!(endings(&list(&["*/*"]), &list(&[".png"]), Some(list(&["png"]))), any, "it takes all types");
        assert_eq!(endings(&[], &list(&[".*"]), Some(list(&["*"]))), any);
    }

    #[test]
    fn without_webkit_s_list_only_endings_are_known() {
        assert_eq!(endings(&[], &list(&[".CSV"]), None), ["csv"]);
        assert!(endings(&list(&["image/*"]), &list(&[".csv"]), None).is_empty(), "a filter must not hide the pictures");
    }

    #[test]
    fn every_ending_has_a_type() {
        ensure_framework();
        let types = unsafe { content_types(&list(&["png", "unknownending"])) };
        let count: usize = unsafe { msg_send![*types, count] };
        assert_eq!(count, 2);
    }
}
