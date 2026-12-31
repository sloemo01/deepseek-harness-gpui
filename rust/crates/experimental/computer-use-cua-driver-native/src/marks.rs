//! Numbered marks on a window picture: each actionable row `[N]` of the same
//! read gets a box and the number N, so the agent can look at the picture and
//! act on a control with `element_token` `<snapshot_id>:N`.

use std::io::Cursor;

use dsh_prelude::serde_json::Value;
use image::codecs::jpeg::JpegEncoder;
use image::{ImageReader, Rgb, RgbImage};

/// Marks drawn at most; a read with more lists the rest only as rows.
const MOST: usize = 150;
/// Smallest control side, in picture pixels, that gets a mark.
const SMALLEST: i64 = 4;
const QUALITY: u8 = 85;
/// A tag on a control may cover one part in this many of it.
const SHARE: i64 = 3;
/// Pixels per font cell.
const CELL: u32 = 2;
const MARK: Rgb<u8> = Rgb([225, 29, 132]);
const INK: Rgb<u8> = Rgb([255, 255, 255]);

/// Digits 0-9 in a 3x5 grid, one row per byte, high bit on the left.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

const MINUS: [u8; 5] = [0, 0, 0b111, 0, 0];

/// One control to mark: its row number and box in picture pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mark {
    index: u64,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    /// The control's row says what it is.
    named: bool,
}

/// The controls of a read that can be marked on a picture of `width` x
/// `height`: rows with a number and a box of at least [`SMALLEST`] pixels that
/// lies at least partly in the picture, at most [`MOST`].
fn marks(elements: &[Value], width: u32, height: u32) -> Vec<Mark> {
    elements
        .iter()
        .filter_map(|element| {
            let index = element["element_index"].as_u64()?;
            let frame = &element["screenshot_frame"];
            let (x, y, w, h) = (
                frame["x"].as_i64()?,
                frame["y"].as_i64()?,
                frame["w"].as_i64()?,
                frame["h"].as_i64()?,
            );
            // Clip to the picture: a scroll area's content can be far larger.
            let (left, top) = (x.max(0), y.max(0));
            let right = (x + w).min(i64::from(width));
            let bottom = (y + h).min(i64::from(height));
            let (w, h) = (right - left, bottom - top);
            // A box over most of the picture is a container, not a control.
            let whole = w * h * 2 > i64::from(width) * i64::from(height);
            (w >= SMALLEST && h >= SMALLEST && !whole).then_some(Mark {
                index,
                x: left,
                y: top,
                w,
                h,
                named: element["label"].as_str().is_some_and(|label| !label.trim().is_empty()),
            })
        })
        .take(MOST)
        .collect()
}

/// The PNG or JPEG picture with the marks of `elements` drawn on it, and
/// their number. `None` when nothing could be marked or the picture could not
/// be read.
pub fn draw(picture: &[u8], elements: &[Value]) -> Option<(RgbImage, usize)> {
    let decoded = ImageReader::new(Cursor::new(picture))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let mut canvas = decoded.to_rgb8();
    let marks = marks(elements, canvas.width(), canvas.height());
    if marks.is_empty() {
        return None;
    }
    for mark in &marks {
        outline(&mut canvas, mark);
    }
    // Numbers after every outline, so no box covers another control's number.
    let mut tags: Vec<[i64; 4]> = Vec::new();
    for mark in &marks {
        if let Some(tag) = place(&marks, mark, &tags, canvas.width(), canvas.height()) {
            label(&mut canvas, mark.index, tag);
            tags.push(tag);
        }
    }
    Some((canvas, marks.len()))
}

/// A marked picture as JPEG.
pub fn encode(canvas: &RgbImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode_image(canvas)
        .ok()?;
    Some(out)
}

fn put(canvas: &mut RgbImage, x: i64, y: i64, color: Rgb<u8>) {
    if x >= 0 && y >= 0 && x < i64::from(canvas.width()) && y < i64::from(canvas.height()) {
        canvas.put_pixel(x as u32, y as u32, color);
    }
}

pub(crate) fn fill(canvas: &mut RgbImage, x: i64, y: i64, w: i64, h: i64, color: Rgb<u8>) {
    for py in y..y + h {
        for px in x..x + w {
            put(canvas, px, py, color);
        }
    }
}

/// A two-pixel box around the control.
fn outline(canvas: &mut RgbImage, mark: &Mark) {
    let Mark { x, y, w, h, .. } = *mark;
    fill(canvas, x, y, w, 2, MARK);
    fill(canvas, x, y + h - 2, w, 2, MARK);
    fill(canvas, x, y, 2, h, MARK);
    fill(canvas, x + w - 2, y, 2, h, MARK);
}

/// Space around a tag's digits.
const PAD: i64 = 2;

/// Where the tag of `mark` goes, as x, y, width and height: on the control's
/// top left corner, inside the picture. On a small control it would hide what
/// the control shows, such as a colour, so there it goes beside the control,
/// off every other control and tag. Without such a place a named control has
/// no tag: its row says which one it is.
fn place(marks: &[Mark], mark: &Mark, tags: &[[i64; 4]], width: u32, height: u32) -> Option<[i64; 4]> {
    let cell = i64::from(CELL);
    let count = i64::try_from(mark.index.to_string().len()).unwrap_or(i64::MAX);
    let (w, h) = (PAD * 2 + count * 3 * cell + (count - 1) * cell, PAD * 2 + 5 * cell);
    let (right, bottom) = (i64::from(width) - w, i64::from(height) - h);
    let on_it = [mark.x.clamp(0, right.max(0)), mark.y.clamp(0, bottom.max(0)), w, h];
    if w * h * SHARE <= mark.w * mark.h {
        return Some(on_it);
    }
    let apart = |[x, y, w, h]: [i64; 4], [ox, oy, ow, oh]: [i64; 4]| {
        x + w <= ox || ox + ow <= x || y + h <= oy || oy + oh <= y
    };
    // What holds the control, such as its toolbar, is under every place.
    let around = |other: &Mark| {
        other.x <= mark.x
            && other.y <= mark.y
            && other.x + other.w >= mark.x + mark.w
            && other.y + other.h >= mark.y + mark.h
    };
    let beside = [
        [mark.x, mark.y - h, w, h],
        [mark.x, mark.y + mark.h, w, h],
        [mark.x + mark.w, mark.y, w, h],
        [mark.x - w, mark.y, w, h],
    ];
    let free = beside.into_iter().find(|&[x, y, ..]| {
        (0..=right).contains(&x)
            && (0..=bottom).contains(&y)
            && tags.iter().all(|tag| apart([x, y, w, h], *tag))
            && marks
                .iter()
                .filter(|other| !around(other))
                .all(|other| apart([x, y, w, h], [other.x, other.y, other.w, other.h]))
    });
    free.or((!mark.named).then_some(on_it))
}

/// The number on a filled tag.
fn label(canvas: &mut RgbImage, index: u64, [x, y, tag_w, tag_h]: [i64; 4]) {
    fill(canvas, x, y, tag_w, tag_h, MARK);
    write(canvas, &index.to_string(), x + PAD, y + PAD, INK);
}

/// Write digits, and a minus sign, with their top left corner at (`x`, `y`).
fn write(canvas: &mut RgbImage, digits: &str, x: i64, y: i64, color: Rgb<u8>) {
    let cell = i64::from(CELL);
    for (n, digit) in digits.bytes().enumerate() {
        let rows = if digit == b'-' { MINUS } else { DIGITS[usize::from(digit - b'0')] };
        let left = x + i64::try_from(n).unwrap_or(0) * 4 * cell;
        for (row, bits) in rows.iter().enumerate() {
            for column in 0..3 {
                if bits & (0b100 >> column) != 0 {
                    let row = i64::try_from(row).unwrap_or(0);
                    fill(canvas, left + column * cell, y + row * cell, cell, cell, color);
                }
            }
        }
    }
}

/// Write a whole number, 10 pixels high.
pub(crate) fn number(canvas: &mut RgbImage, value: f64, x: i64, y: i64, color: Rgb<u8>) {
    write(canvas, &(value.round() as i64).to_string(), x, y, color);
}

/// The width of what [`number`] writes.
pub(crate) fn number_width(value: f64) -> i64 {
    let long = (value.round() as i64).to_string().len();
    (i64::try_from(long).unwrap_or(0) * 4 - 1) * i64::from(CELL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn element(index: u64, x: i64, y: i64, w: i64, h: i64) -> Value {
        json!({ "element_index": index, "screenshot_frame": { "x": x, "y": y, "w": w, "h": h } })
    }

    #[test]
    fn only_numbered_visible_controls_of_a_usable_size_are_marked() {
        let elements = [
            element(1, 10, 10, 40, 20),
            element(2, 10, 10, 3, 20),
            element(3, 500, 10, 40, 20),
            element(4, -50, -50, 40, 20),
            json!({ "screenshot_frame": { "x": 1, "y": 1, "w": 9, "h": 9 } }),
            json!({ "element_index": 6 }),
            element(7, -10, -10, 30, 30),
        ];
        let found: Vec<u64> = marks(&elements, 200, 100)
            .iter()
            .map(|mark| mark.index)
            .collect();
        assert_eq!(found, [1, 7]);
        let clipped = marks(&[element(8, -10, 90, 50, 400)], 200, 100);
        assert_eq!(
            clipped,
            [Mark {
                index: 8,
                x: 0,
                y: 90,
                w: 40,
                h: 10,
                named: false,
            }]
        );
        assert!(marks(&[element(9, 0, 0, 200, 60)], 200, 100).is_empty());
    }

    #[test]
    fn a_small_control_keeps_its_colour() {
        let swatch = Rgb([20, 120, 220]);
        let mut canvas = RgbImage::from_pixel(200, 100, Rgb([255, 255, 255]));
        // A row of swatches, each about as large as its number.
        let boxes: Vec<(i64, i64)> = (0..5).map(|n| (10 + n * 26, 40)).collect();
        for (x, y) in &boxes {
            fill(&mut canvas, *x, *y, 22, 22, swatch);
        }
        let mut png = Vec::new();
        canvas.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut elements: Vec<Value> = boxes
            .iter()
            .zip(30..)
            .map(|((x, y), index)| element(index, *x, *y, 22, 22))
            .collect();
        // The toolbar that holds them takes no place away.
        elements.push(element(9, 4, 8, 150, 60));
        let (marked, count) = draw(&png, &elements).unwrap();
        assert_eq!(count, 6);
        for (x, y) in &boxes {
            for (dx, dy) in [(3, 3), (11, 11), (18, 18)] {
                assert_eq!(*marked.get_pixel((x + dx) as u32, (y + dy) as u32), swatch, "{x} {dx}");
            }
            assert_eq!(*marked.get_pixel(*x as u32, *y as u32 - 14), MARK, "its number is above it");
        }
        // A large control keeps its number on its corner.
        assert_eq!(*marked.get_pixel(5, 9), MARK);
    }

    #[test]
    fn a_small_control_without_room_beside_it_is_left_unmarked_when_it_has_a_name() {
        let grid = |named: bool| -> Vec<Mark> {
            let cell = |n: i64| Mark { index: 40 + n as u64, x: (n % 3) * 20, y: (n / 3) * 20, w: 20, h: 20, named };
            (0..9).map(cell).collect()
        };
        let middle = |marks: &[Mark]| place(marks, &marks[4], &[], 60, 60);
        assert_eq!(middle(&grid(true)), None);
        assert_eq!(middle(&grid(false)), Some([20, 20, 18, 14]));
    }

    #[test]
    fn marks_are_capped() {
        let elements: Vec<Value> = (0..400).map(|i| element(i, 0, 0, 10, 10)).collect();
        assert_eq!(marks(&elements, 100, 100).len(), MOST);
    }

    #[test]
    fn a_marked_picture_is_a_jpeg_of_the_same_size_with_the_box_drawn() {
        let mut png = Vec::new();
        RgbImage::from_pixel(120, 80, Rgb([240, 240, 240]))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (marked, count) = draw(&png, &[element(12, 40, 30, 50, 30)]).unwrap();
        let jpeg = encode(&marked).unwrap();
        assert_eq!(count, 1);
        let marked = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!((marked.width(), marked.height()), (120, 80));
        // The box's bottom edge is drawn in the mark colour (JPEG is lossy).
        let edge = marked.get_pixel(70, 59);
        assert!(edge[0] > 150 && edge[1] < 110, "{edge:?}");
        // A pixel far from the mark keeps the background.
        let away = marked.get_pixel(5, 75);
        assert!(away[0] > 200 && away[1] > 200, "{away:?}");
        assert!(draw(&png, &[]).is_none());
        assert!(draw(b"not a picture", &[element(1, 0, 0, 10, 10)]).is_none());
    }
}
