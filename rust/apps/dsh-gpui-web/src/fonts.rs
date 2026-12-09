//! Font assets installed once for GPUI's browser text system.

use std::borrow::Cow;
use std::sync::Mutex;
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
static CONVERSION: Mutex<Option<JoinHandle<Faces>>> = Mutex::new(None);

fn convert_faces() -> Faces {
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

pub fn prewarm() {
    let mut conversion = CONVERSION.lock().expect("font conversion lock poisoned");
    if conversion.is_none() {
        *conversion = Some(std::thread::spawn(convert_faces));
    }
}

pub fn register(cx: &mut gpui::App) {
    let pending = CONVERSION
        .lock()
        .expect("font conversion lock poisoned")
        .take();
    let faces = pending.map_or_else(convert_faces, |task| {
        task.join().expect("bundled GPUI font conversion panicked")
    });
    cx.text_system()
        .add_fonts(faces)
        .expect("could not register bundled GPUI fonts");
}
