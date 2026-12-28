//! The Mac's fonts, for a plugin's page that lets the person choose one.

use std::ffi::{CStr, c_char, c_void};

use objc::runtime::Object;
use objc::{class, msg_send, sel, sel_impl};

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontNameAttribute: *mut Object;
    static kCTFontDisplayNameAttribute: *mut Object;
    static kCTFontFamilyNameAttribute: *mut Object;
    static kCTFontStyleNameAttribute: *mut Object;
    fn CTFontCollectionCreateFromAvailableFonts(options: *const c_void) -> *mut Object;
    fn CTFontCollectionCreateMatchingFontDescriptors(collection: *mut Object) -> *mut Object;
    fn CTFontDescriptorCopyAttribute(descriptor: *mut Object, attribute: *mut Object) -> *mut Object;
}

/// Every installed font: its PostScript name, full name, family and style, in
/// the order of the first. Takes a few tenths of a second; Core Text answers
/// on any thread.
pub(super) fn installed() -> Vec<[String; 4]> {
    let mut fonts = Vec::new();
    unsafe {
        let pool: *mut Object = msg_send![class!(NSAutoreleasePool), new];
        let collection = CTFontCollectionCreateFromAvailableFonts(std::ptr::null());
        let descriptors = CTFontCollectionCreateMatchingFontDescriptors(collection);
        let count: usize = msg_send![descriptors, count];
        for at in 0..count {
            let descriptor: *mut Object = msg_send![descriptors, objectAtIndex: at];
            fonts.push(
                [kCTFontNameAttribute, kCTFontDisplayNameAttribute, kCTFontFamilyNameAttribute, kCTFontStyleNameAttribute]
                    .map(|attribute| taken(CTFontDescriptorCopyAttribute(descriptor, attribute))),
            );
        }
        let _: () = msg_send![descriptors, release];
        let _: () = msg_send![collection, release];
        let _: () = msg_send![pool, drain];
    }
    // Names with a dot in front are the system's own.
    fonts.retain(|[name, _, family, _]| !name.is_empty() && !name.starts_with('.') && !family.starts_with('.'));
    fonts.sort();
    fonts.dedup_by(|a, b| a[0] == b[0]);
    fonts
}

/// The text of `string`, which is released; empty for none.
unsafe fn taken(string: *mut Object) -> String {
    unsafe {
        let bytes: *const c_char = msg_send![string, UTF8String];
        let text = if bytes.is_null() { String::new() } else { CStr::from_ptr(bytes).to_string_lossy().into_owned() };
        let _: () = msg_send![string, release];
        text
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mac_s_own_fonts_are_listed_away_from_the_window() {
        let started = std::time::Instant::now();
        let fonts = std::thread::spawn(super::installed).join().unwrap();
        println!("{} fonts in {:?}", fonts.len(), started.elapsed());
        let named = |name: &str| fonts.iter().find(|font| font[0] == name).unwrap_or_else(|| panic!("{name}: {fonts:?}"));
        assert_eq!(named("Menlo-Regular"), &["Menlo-Regular", "Menlo Regular", "Menlo", "Regular"]);
        assert_eq!(named("Menlo-Bold"), &["Menlo-Bold", "Menlo Bold", "Menlo", "Bold"]);
        assert!(fonts.windows(2).all(|pair| pair[0][0] < pair[1][0]));
    }
}
