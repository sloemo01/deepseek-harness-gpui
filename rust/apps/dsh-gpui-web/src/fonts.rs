//! Font assets installed once for GPUI's browser text system.

use std::borrow::Cow;

pub const TEXT_FAMILY: &str = "Inter";
pub const CODE_FAMILY: &str = "JetBrains Mono";

const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/inter-latin-400-normal.woff2"),
    include_bytes!("../assets/fonts/inter-latin-500-normal.woff2"),
    include_bytes!("../assets/fonts/inter-latin-600-normal.woff2"),
    include_bytes!("../assets/fonts/inter-latin-700-normal.woff2"),
    include_bytes!("../assets/fonts/jetbrains-mono-latin-400-normal.woff2"),
    include_bytes!("../assets/fonts/jetbrains-mono-latin-700-normal.woff2"),
];

pub fn register(cx: &mut gpui::App) {
    let faces = FONTS
        .iter()
        .copied()
        .map(|mut compressed| {
            Cow::Owned(
                woff2_patched::convert_woff2_to_ttf(&mut compressed)
                    .expect("invalid bundled GPUI font"),
            )
        })
        .collect();
    cx.text_system()
        .add_fonts(faces)
        .expect("could not register bundled GPUI fonts");
}
