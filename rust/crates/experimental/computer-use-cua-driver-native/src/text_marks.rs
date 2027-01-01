//! Text found on a window picture by macOS's on-device text recognition
//! (the Vision framework), with where it is in picture pixels. Applications
//! that draw their own interface, such as Blender, have menus, buttons and
//! file names that the accessibility tree does not list; their text still
//! tells the agent where to click.

/// One piece of text and its centre in picture pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub text: String,
    pub x: i64,
    pub y: i64,
}

/// How far recognition moves a piece that stayed in its place.
const NEAR: i64 = 3;
/// Pieces listed at most.
const MOST: usize = 80;
/// Characters kept of one piece.
const LONGEST: usize = 40;
/// Words a line may have and still be read as one label.
const LABEL_WORDS: usize = 3;

/// The text on a PNG or JPEG picture of `width` x `height` pixels, top to
/// bottom then left to right. Empty when nothing was found or recognition is
/// unavailable.
pub fn find(picture: &[u8], width: u32, height: u32) -> Vec<Found> {
    let (width, height) = (f64::from(width), f64::from(height));
    // Vision boxes are fractions of the picture with the origin at the bottom
    // left; turn them into pixel boxes with the origin at the top left.
    let pixels =
        |[x, y, w, h]: [f64; 4]| [x * width, (1.0 - y - h) * height, w * width, h * height];
    let mut found: Vec<Found> = recognize(picture)
        .into_iter()
        .flat_map(|line| {
            pieces(
                line.into_iter()
                    .map(|(word, rect)| (word, pixels(rect)))
                    .collect(),
            )
        })
        .filter_map(|(text, [x, y, w, h])| {
            let text: String = text.trim().chars().take(LONGEST).collect();
            (!text.is_empty()).then(|| Found {
                text,
                x: (x + w / 2.0).round() as i64,
                y: (y + h / 2.0).round() as i64,
            })
        })
        .collect();
    found.sort_by_key(|piece| (piece.y / 8, piece.x));
    found.truncate(MOST);
    found
}

/// Split one recognized line into the pieces a person would click. Vision
/// reads a row of controls such as a menu bar ("File Edit Render Window") as
/// one line, and its word boxes run up to the next word, so the gaps between
/// controls cannot be told from the gaps between words: a short line, such as
/// "Open Recent", stays one piece, and a longer one becomes one piece a word.
fn pieces(words: Vec<(String, [f64; 4])>) -> Vec<(String, [f64; 4])> {
    if words.len() > LABEL_WORDS {
        return words;
    }
    let mut words = words.into_iter();
    let Some(first) = words.next() else {
        return Vec::new();
    };
    let joined = words.fold(first, |(mut text, a), (word, b)| {
        text.push(' ');
        text.push_str(&word);
        let (left, top) = (a[0].min(b[0]), a[1].min(b[1]));
        let (right, bottom) = (
            (a[0] + a[2]).max(b[0] + b[2]),
            (a[1] + a[3]).max(b[1] + b[3]),
        );
        (text, [left, top, right - left, bottom - top])
    });
    vec![joined]
}

/// The pieces that the last list of the same window did not have there.
pub fn unseen(found: &[Found], last: &[Found]) -> Vec<Found> {
    let near = |a: &Found, b: &Found| a.text == b.text && (a.x - b.x).abs() <= NEAR && (a.y - b.y).abs() <= NEAR;
    found.iter().filter(|now| !last.iter().any(|before| near(now, before))).cloned().collect()
}

/// The line under a picture of a window whose last list the agent has.
pub fn describe_new(found: &[Found], last: &[Found]) -> Option<String> {
    let new = unseen(found, last);
    let same = found.len() - new.len();
    if same == 0 {
        return describe(found);
    }
    let rest = if same == 1 { "One piece of text is".into() } else { format!("{same} pieces of text are") };
    let rest = format!("{rest} where the last list has it.");
    Some(match describe(&new) {
        Some(new) => format!("{} {rest}", new.replacen("Text on this picture,", "New or moved text on this picture,", 1)),
        None => rest,
    })
}

/// The line the agent reads under the picture.
pub fn describe(found: &[Found]) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let pieces: Vec<String> = found
        .iter()
        .map(|piece| format!("{:?} {},{}", piece.text, piece.x, piece.y))
        .collect();
    Some(format!(
        "Text on this picture, with its centre in picture pixels; click it by x,y where no numbered mark covers it: {}.",
        pieces.join("; ")
    ))
}

/// The lines of text on a picture, each as its words with their boxes in
/// Vision's coordinates (fractions of the picture, origin at the bottom left).
#[cfg(target_os = "macos")]
fn recognize(picture: &[u8]) -> Vec<Vec<(String, [f64; 4])>> {
    use std::ffi::{CStr, c_char, c_void};

    use objc2::encode::{Encode, Encoding};
    use objc2::rc::{Allocated, Retained, autoreleasepool};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};

    #[link(name = "Vision", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        origin: Point,
        size: Size,
    }
    // SAFETY: the layouts match CoreGraphics' CGPoint, CGSize and CGRect.
    unsafe impl Encode for Point {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }
    unsafe impl Encode for Size {
        const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
    }
    unsafe impl Encode for Rect {
        const ENCODING: Encoding = Encoding::Struct("CGRect", &[Point::ENCODING, Size::ENCODING]);
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Range {
        location: usize,
        length: usize,
    }
    // SAFETY: the layout matches Foundation's NSRange.
    unsafe impl Encode for Range {
        const ENCODING: Encoding =
            Encoding::Struct("_NSRange", &[usize::ENCODING, usize::ENCODING]);
    }

    autoreleasepool(|_| {
        // SAFETY: plain Foundation and Vision messages with the argument and
        // return types their headers declare; every object is checked for
        // nil before use, and autoreleased results live in this pool.
        unsafe {
            let data: *mut AnyObject = msg_send![
                class!(NSData),
                dataWithBytes: picture.as_ptr().cast::<c_void>(),
                length: picture.len()
            ];
            let options: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
            if data.is_null() || options.is_null() {
                return Vec::new();
            }
            let handler: Allocated<AnyObject> = msg_send![class!(VNImageRequestHandler), alloc];
            let handler: Option<Retained<AnyObject>> =
                msg_send![handler, initWithData: data, options: options];
            let request: Option<Retained<AnyObject>> =
                msg_send![class!(VNRecognizeTextRequest), new];
            let (Some(handler), Some(request)) = (handler, request) else {
                return Vec::new();
            };
            // Accurate recognition, without word correction: interface labels
            // are names, not sentences.
            let _: () = msg_send![&*request, setRecognitionLevel: 0isize];
            let _: () = msg_send![&*request, setUsesLanguageCorrection: Bool::NO];
            let requests: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: &*request];
            let mut error: *mut AnyObject = std::ptr::null_mut();
            let done: Bool = msg_send![&*handler, performRequests: requests, error: &mut error];
            if !done.as_bool() {
                return Vec::new();
            }
            let results: *mut AnyObject = msg_send![&*request, results];
            if results.is_null() {
                return Vec::new();
            }
            let count: usize = msg_send![results, count];
            let mut found = Vec::with_capacity(count);
            for index in 0..count {
                let observation: *mut AnyObject = msg_send![results, objectAtIndex: index];
                let candidates: *mut AnyObject = msg_send![observation, topCandidates: 1usize];
                if candidates.is_null() {
                    continue;
                }
                let best: *mut AnyObject = msg_send![candidates, firstObject];
                if best.is_null() {
                    continue;
                }
                let string: *mut AnyObject = msg_send![best, string];
                if string.is_null() {
                    continue;
                }
                let utf8: *const c_char = msg_send![string, UTF8String];
                if utf8.is_null() {
                    continue;
                }
                let text = CStr::from_ptr(utf8).to_string_lossy().into_owned();
                let whole: Rect = msg_send![observation, boundingBox];
                let whole = [
                    whole.origin.x,
                    whole.origin.y,
                    whole.size.width,
                    whole.size.height,
                ];
                let mut words = Vec::new();
                for (start, word) in words_of(&text) {
                    let range = Range {
                        location: start,
                        length: word.encode_utf16().count(),
                    };
                    let mut error: *mut AnyObject = std::ptr::null_mut();
                    let boxed: *mut AnyObject =
                        msg_send![best, boundingBoxForRange: range, error: &mut error];
                    if boxed.is_null() {
                        words.clear();
                        break;
                    }
                    let rect: Rect = msg_send![boxed, boundingBox];
                    words.push((
                        word.to_owned(),
                        [
                            rect.origin.x,
                            rect.origin.y,
                            rect.size.width,
                            rect.size.height,
                        ],
                    ));
                }
                if words.is_empty() {
                    words.push((text, whole));
                }
                found.push(words);
            }
            found
        }
    })
}

#[cfg(not(target_os = "macos"))]
fn recognize(_: &[u8]) -> Vec<Vec<(String, [f64; 4])>> {
    Vec::new()
}

/// The words of `text` with the UTF-16 offset each starts at, the unit of
/// Foundation's string ranges.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn words_of(text: &str) -> Vec<(usize, &str)> {
    let mut words = Vec::new();
    let mut offset = 0;
    let mut start: Option<(usize, usize)> = None;
    for (byte, character) in text.char_indices() {
        if character.is_whitespace() {
            if let Some((at, from)) = start.take() {
                words.push((at, &text[from..byte]));
            }
        } else if start.is_none() {
            start = Some((offset, byte));
        }
        offset += character.len_utf16();
    }
    if let Some((at, from)) = start {
        words.push((at, &text[from..]));
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_picture_has_no_text() {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(64, 32, image::Rgb([255, 255, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(find(&png, 64, 32).is_empty());
        assert!(find(b"not a picture", 64, 32).is_empty());
        assert_eq!(describe(&[]), None);
    }

    #[test]
    fn a_later_list_names_what_is_new_or_moved() {
        let found = |pieces: &[(&str, i64, i64)]| -> Vec<Found> {
            pieces.iter().map(|(text, x, y)| Found { text: (*text).into(), x: *x, y: *y }).collect()
        };
        let last = found(&[("File", 10, 10), ("Edit", 50, 10), ("Total 4", 90, 300)]);
        let now = found(&[("File", 11, 8), ("Edit", 50, 40), ("Total 5", 90, 300)]);
        let said = describe_new(&now, &last).unwrap();
        assert!(said.starts_with("New or moved text on this picture, with its centre"), "{said}");
        assert!(said.ends_with(": \"Edit\" 50,40; \"Total 5\" 90,300. One piece of text is where the last list has it."), "{said}");
        assert_eq!(describe_new(&last, &last).unwrap(), "3 pieces of text are where the last list has it.");
        assert_eq!(describe_new(&now, &[]), describe(&now));
        assert_eq!(describe_new(&[], &last), None);
    }

    /// Reads `DSH_TEXT_PICTURE` and prints what was found and how long it
    /// took. Run by hand: `cargo test -- --ignored timing`.
    #[test]
    #[ignore = "needs a picture on disk"]
    fn timing() {
        let path = std::env::var("DSH_TEXT_PICTURE").unwrap();
        let picture = std::fs::read(path).unwrap();
        let size = image::load_from_memory(&picture).unwrap();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let found = find(&picture, size.width(), size.height());
            eprintln!("{:?} {found:?}", start.elapsed());
        }
    }

    #[test]
    fn words_carry_their_utf16_offsets() {
        assert_eq!(
            words_of(" File  Édit 🙂x"),
            [(1, "File"), (7, "Édit"), (12, "🙂x")]
        );
    }

    #[test]
    fn a_short_line_is_one_label_and_a_long_one_its_words() {
        let word = |text: &str, x: f64| (text.to_owned(), [x, 0.0, 30.0, 10.0]);
        let label = pieces(vec![word("Open", 0.0), word("Recent", 35.0)]);
        assert_eq!(label, [("Open Recent".to_owned(), [0.0, 0.0, 65.0, 10.0])]);
        let bar = pieces(vec![
            word("File", 0.0),
            word("Edit", 40.0),
            word("Render", 80.0),
            word("Window", 140.0),
        ]);
        let texts: Vec<&str> = bar.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(texts, ["File", "Edit", "Render", "Window"]);
        assert!(pieces(Vec::new()).is_empty());
    }

    #[test]
    fn the_list_gives_each_piece_and_its_centre() {
        let line = describe(&[
            Found {
                text: "File".into(),
                x: 24,
                y: 11,
            },
            Found {
                text: "Edit".into(),
                x: 60,
                y: 11,
            },
        ])
        .unwrap();
        assert!(line.ends_with("\"File\" 24,11; \"Edit\" 60,11."), "{line}");
    }
}
