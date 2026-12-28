//! Font assets installed once for GPUI's browser text system.

use std::borrow::Cow;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use std::thread::JoinHandle;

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

type Faces = Vec<Cow<'static, [u8]>>;
#[cfg(not(target_arch = "wasm32"))]
static CONVERSION: Mutex<Option<JoinHandle<Faces>>> = Mutex::new(None);

#[cfg(target_arch = "wasm32")]
fn convert_faces() -> Faces {
    FONTS
        .iter()
        .copied()
        .map(|mut compressed| {
            Cow::Owned(
                woff2_patched::convert_woff2_to_ttf(&mut compressed)
                    .expect("invalid bundled GPUI font"),
            )
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn convert_faces() -> Faces {
    std::thread::scope(|scope| {
        FONTS
            .iter()
            .copied()
            .map(|mut compressed| {
                scope.spawn(move || {
                    Cow::Owned(
                        woff2_patched::convert_woff2_to_ttf(&mut compressed)
                            .expect("invalid bundled GPUI font"),
                    )
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|task| task.join().expect("bundled GPUI font conversion panicked"))
            .collect()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn prewarm() {
    let mut conversion = CONVERSION.lock().expect("font conversion lock poisoned");
    if conversion.is_none() {
        *conversion = Some(std::thread::spawn(convert_faces));
    }
}

#[cfg(target_arch = "wasm32")]
pub fn prewarm() {}

pub fn register(cx: &mut gpui::App) {
    #[cfg(not(target_arch = "wasm32"))]
    let faces = {
        let pending = CONVERSION
            .lock()
            .expect("font conversion lock poisoned")
            .take();
        pending.map_or_else(convert_faces, |task| {
            task.join().expect("bundled GPUI font conversion panicked")
        })
    };
    #[cfg(target_arch = "wasm32")]
    let faces = convert_faces();
    cx.text_system()
        .add_fonts(faces)
        .expect("could not register bundled GPUI fonts");
}
