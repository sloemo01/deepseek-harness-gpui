//! WebKit's own context menu, which shows where the page has none of its own.
//! It offers to load the page again and to leave it, and both drop what was
//! typed. The original's menu holds only the entries for text.

use super::*;

/// What a page of the application does not offer: the ways off the page, and
/// the entries for a new window or a download, for which the page has its own.
const LEFT_OUT: [&str; 11] = [
    "WKMenuItemIdentifierReload",
    "WKMenuItemIdentifierGoBack",
    "WKMenuItemIdentifierGoForward",
    "WKMenuItemIdentifierOpenLink",
    "WKMenuItemIdentifierOpenLinkInNewWindow",
    "WKMenuItemIdentifierOpenImageInNewWindow",
    "WKMenuItemIdentifierOpenMediaInNewWindow",
    "WKMenuItemIdentifierOpenFrameInNewWindow",
    "WKMenuItemIdentifierDownloadLinkedFile",
    "WKMenuItemIdentifierDownloadImage",
    "WKMenuItemIdentifierDownloadMedia",
];

/// An entry by its identifier, or a line between entries.
#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Item(String),
    Line,
}

/// Which entries stay. A line stays only between two that do.
fn kept(entries: &[Entry]) -> Vec<bool> {
    let mut kept: Vec<bool> =
        entries.iter().map(|entry| matches!(entry, Entry::Item(id) if !LEFT_OUT.contains(&id.as_str()))).collect();
    let mut line = None;
    let mut above = false;
    for ix in 0..entries.len() {
        if entries[ix] == Entry::Line {
            line = above.then_some(ix);
        } else if kept[ix] {
            if let Some(line) = line.take() {
                kept[line] = true;
            }
            above = true;
        }
    }
    kept
}

pub(super) fn add(decl: &mut ClassDecl) {
    unsafe {
        decl.add_method(sel!(willOpenMenu:withEvent:), will_open_menu as extern "C" fn(&Object, Sel, id, id));
    }
}

extern "C" fn will_open_menu(this: &Object, _: Sel, menu: id, event: id) {
    unsafe {
        let _: () = msg_send![super(this, web_view_class()), willOpenMenu: menu withEvent: event];
        if !desk(this).is_some_and(Desk::serves) {
            return;
        }
        let count: isize = msg_send![menu, numberOfItems];
        let entries: Vec<Entry> = (0..count)
            .map(|ix| {
                let item: id = msg_send![menu, itemAtIndex: ix];
                let line: BOOL = msg_send![item, isSeparatorItem];
                if line == YES { Entry::Line } else { Entry::Item(string(msg_send![item, identifier]).unwrap_or_default()) }
            })
            .collect();
        for (ix, _) in kept(&entries).iter().enumerate().rev().filter(|(_, kept)| !**kept) {
            let _: () = msg_send![menu, removeItemAtIndex: ix as isize];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(entries: &[&str]) -> Vec<String> {
        let entries: Vec<Entry> = entries
            .iter()
            .map(|id| if *id == "-" { Entry::Line } else { Entry::Item(format!("WKMenuItemIdentifier{id}")) })
            .collect();
        let kept = kept(&entries);
        entries
            .into_iter()
            .zip(kept)
            .filter(|(_, kept)| *kept)
            .map(|(entry, _)| match entry {
                Entry::Item(id) => id["WKMenuItemIdentifier".len()..].to_owned(),
                Entry::Line => "-".to_owned(),
            })
            .collect()
    }

    #[test]
    fn nothing_in_the_menu_leaves_the_page() {
        assert!(left(&["Reload", "-"]).is_empty());
        assert!(left(&["GoBack", "GoForward", "Reload"]).is_empty());
        assert_eq!(left(&["OpenLink", "OpenLinkInNewWindow", "DownloadLinkedFile", "CopyLink", "-", "ShareMenu"]), ["CopyLink", "-", "ShareMenu"]);
        assert_eq!(left(&["OpenImageInNewWindow", "DownloadImage", "CopyImage", "RevealImage", "-"]), ["CopyImage", "RevealImage"]);
    }

    #[test]
    fn the_entries_for_text_stay() {
        let text = ["LookUp", "-", "Copy", "Paste", "-", "SpellingMenu"];
        assert_eq!(left(&text), text);
        assert_eq!(left(&["Reload", "-", "Copy", "-", "-", "Paste", "-"]), ["Copy", "-", "Paste"]);
    }
}
