//! Designer-authored guide glyph geometry and native fallback chrome.
//!
//! GPUI's SVG element consumes registered asset paths. These constants preserve
//! the exact oracle path data for asset registration while native inline use is
//! represented by precisely sized glyph frames.

/// Compass used by the Start page hero and tab title.
pub const GUIDE_COMPASS_SVG: &str = r#"<svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 14C11.3137 14 14 11.3137 14 8C14 4.68629 11.3137 2 8 2C4.68629 2 2 4.68629 2 8C2 11.3137 4.68629 14 8 14Z" stroke="currentColor"/><path d="M10.6101 5.39014L8.99014 8.99014L5.39014 10.6101L7.01014 7.01014L10.6101 5.39014Z" fill="currentColor"/></svg>"#;

/// Cube used by ordinary guide entry rows.
pub const GUIDE_ENTRY_SVG: &str = r#"<svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M7.99998 2.5L12.9 5.2V10.8L7.99998 13.5L3.09998 10.8V5.2L7.99998 2.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M3.09998 5.19995L7.99998 7.89995M7.99998 7.89995L12.9 5.19995M7.99998 7.89995V13.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

/// Exact fixed-palette Workspace files guide artwork from the TypeScript oracle.
pub const GUIDE_FILES_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10.7603 27.922H24.6817C26.3441 27.922 27.1753 27.922 27.8102 27.5984C28.3687 27.3139 28.8228 26.8598 29.1074 26.3012C29.4309 25.6663 29.4309 24.8351 29.4309 23.1727V15.4936" stroke="#FFCD78" stroke-width="1.97886"/><path d="M13.1597 8.07812C13.4182 8.07818 13.6727 8.14336 13.8989 8.26855L16.7554 9.84961C16.9817 9.97485 17.2369 10.041 17.4956 10.041H26.106C26.9492 10.0412 27.6323 10.7251 27.6323 11.5684V24.5371C27.6323 25.3805 26.9483 26.0645 26.105 26.0645H8.09619C7.25281 26.0645 6.56884 25.3805 6.56885 24.5371V9.60449C6.56909 8.76133 7.25297 8.07812 8.09619 8.07812H13.1597ZM9.81592 14.5508V16.5293H24.3999V14.5508H9.81592Z" fill="#FFBC4D"/></svg>"##;

/// Exact fixed-palette terminal guide artwork from the TypeScript oracle.
pub const GUIDE_TERMINAL_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10 11L16.606 17.606C16.6841 17.6841 16.6841 17.8107 16.606 17.8888L10 24.4948" stroke="#679EFE" stroke-width="3.5"/><path d="M20.1211 24.4946H26.8685" stroke="#679EFE" stroke-width="3.5"/></svg>"##;

/// Exact fixed-palette Browser guide artwork from the TypeScript oracle.
pub const GUIDE_BROWSER_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M17.9995 28.1465C23.6034 28.1465 28.1461 23.6038 28.1461 18C28.1461 12.3963 23.6034 7.85352 17.9995 7.85352C12.3958 7.85352 7.85303 12.3963 7.85303 18C7.85303 23.6038 12.3958 28.1465 17.9995 28.1465Z" stroke="#539CFA" stroke-width="2"/><path d="M8.57764 18H27.4211" stroke="#539CFA" stroke-width="2" stroke-linecap="square"/><path d="M17.999 28.1467C20.0576 28.1467 21.6228 23.6039 21.6228 18C21.6228 12.3963 20.0576 7.85352 17.999 7.85352" stroke="#539CFA" stroke-width="2"/><path d="M17.9992 28.1467C15.9407 28.1467 14.3755 23.6039 14.3755 18C14.3755 12.3963 15.9407 7.85352 17.9992 7.85352" stroke="#539CFA" stroke-width="2"/></svg>"##;

/// Exact 22×22 designer more-action glyph.
pub const GUIDE_MORE_SVG: &str = r##"<svg width="22" height="22" viewBox="0 0 22 22" fill="none" xmlns="http://www.w3.org/2000/svg" stroke="#A6B2C7" stroke-width="1.38181"><path d="M5.45873 5.04102H7.90157C8.57615 5.04102 9.123 5.58787 9.123 6.26244V8.70528C9.123 9.37986 8.57615 9.92671 7.90157 9.92671H5.45873C4.78415 9.92671 4.2373 9.37986 4.2373 8.70528V6.26244C4.2373 5.58787 4.78415 5.04102 5.45873 5.04102Z"/><path d="M5.45873 12.9805H7.90157C8.57615 12.9805 9.123 13.5273 9.123 14.2019V16.6447C9.123 17.3193 8.57615 17.8662 7.90157 17.8662H5.45873C4.78415 17.8662 4.2373 17.3193 4.2373 16.6447V14.2019C4.2373 13.5273 4.78415 12.9805 5.45873 12.9805Z"/><path d="M13.3992 12.9805H15.842C16.5166 12.9805 17.0634 13.5273 17.0634 14.2019V16.6447C17.0634 17.3193 16.5166 17.8662 15.842 17.8662H13.3992C12.7246 17.8662 12.1777 17.3193 12.1777 16.6447V14.2019C12.1777 13.5273 12.7246 12.9805 13.3992 12.9805Z"/><path d="M15.0692 3.86523V6.91879M15.0692 6.91879V9.97235M15.0692 6.91879H12.0156M15.0692 6.91879H18.1227"/></svg>"##;

use std::sync::Arc;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{Image, ImageFormat, Img, div, px};

fn inline_svg(svg: &str, size: f32) -> Img {
    dsh_ui_prelude::gpui::img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        svg.as_bytes().to_vec(),
    )))
    .size(px(size))
    .flex_none()
}

/// Oracle entry cube glyph rendered inline rather than approximated by chrome.
pub fn glyph_frame(size: f32) -> impl IntoElement {
    inline_svg(GUIDE_ENTRY_SVG, size)
}

/// Oracle Start hero/title compass glyph.
pub fn compass_frame(size: f32) -> impl IntoElement {
    inline_svg(GUIDE_COMPASS_SVG, size)
}

/// Oracle More tools glyph.
pub fn more_frame(size: f32) -> impl IntoElement {
    inline_svg(GUIDE_MORE_SVG, size)
}

/// Exact guide artwork keyed by the registration's icon identity.
pub fn guide_entry_artwork(icon: Option<&str>, size: f32) -> Img {
    match icon {
        Some("files") => inline_svg(GUIDE_FILES_ARTWORK_SVG, size),
        Some("terminal") => inline_svg(GUIDE_TERMINAL_ARTWORK_SVG, size),
        Some("browser") => inline_svg(GUIDE_BROWSER_ARTWORK_SVG, size),
        _ => inline_svg(GUIDE_ENTRY_SVG, size),
    }
}
