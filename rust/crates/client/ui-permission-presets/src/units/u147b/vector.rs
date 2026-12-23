//! Inline permission SVG artwork painted as native vectors.
//!
//! The oracle permission glyphs are inline React SVG rather than theme assets.
//! This module keeps their exact path data and `vector-effect="non-scaling-stroke"`
//! semantics: coordinates scale into the rendered box while stroke widths do not.

use dsh_ui_prelude::gpui::{
    self, Hsla, IntoElement, PathBuilder, PathStyle, Styled, Window, canvas, point, px,
};
use lyon::tessellation::{LineCap, LineJoin, StrokeOptions};

use super::{AUTO_REVIEW, FULL_ACCESS};

const SHIELD: &str = "M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z";
const WORKSPACE_SHIELD: &str = "M14 6.68994V4L9.40444 2.14859C8.49914 1.80919 7.50155 1.80917 6.59624 2.14853L2 4V7.11961C2 11.6089 5.44423 13.5975 8.00035 14.5779C8.404 14.4231 8.8303 14.2432 9.264 14.035";
const READ_ONLY_MARK: &str = "M5.08545 8.13775L7.18455 10.2368C7.26636 10.3187 7.4003 10.3142 7.47649 10.2271L11.5148 5.61194";
const WORKSPACE_LINES: &str = "M5.5 6.5H10.5M5.5 10H8.5";
const WORKSPACE_WRITE_MARK: &str = "M10.37865 13.47795L14.23015 8.23882M12.5 13H15.5";
const FULL_ACCESS_MARK: &str = "M8 4.5V10";
const FULL_ACCESS_DOT: &str = "M8 11V12";
const AUTO_MARK: &str = "M5.75 10.15L8 4.95L10.25 10.15M6.5 8.5H9.5";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionGlyphSurface {
    Menu,
    Trigger,
}

#[derive(Clone, Copy, Debug)]
struct VectorShape {
    data: &'static str,
    width: f32,
    cap: LineCap,
    join: LineJoin,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PathOp {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text: text.as_bytes(),
            at: 0,
        }
    }

    fn separators(&mut self) {
        while self
            .text
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',')
        {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.separators();
        let byte = self.text.get(self.at).copied()?.to_ascii_uppercase();
        matches!(byte, b'M' | b'L' | b'H' | b'V' | b'C' | b'Z').then(|| {
            self.at += 1;
            byte
        })
    }

    fn number(&mut self) -> Option<f32> {
        self.separators();
        let start = self.at;
        if matches!(self.text.get(self.at), Some(b'+') | Some(b'-')) {
            self.at += 1;
        }
        let mut digits = false;
        while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
            digits = true;
        }
        if self.text.get(self.at) == Some(&b'.') {
            self.at += 1;
            while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
                self.at += 1;
                digits = true;
            }
        }
        if !digits {
            self.at = start;
            return None;
        }
        std::str::from_utf8(&self.text[start..self.at])
            .ok()?
            .parse()
            .ok()
    }

    fn done(&mut self) -> bool {
        self.separators();
        self.at >= self.text.len()
    }
}

fn parse_path(data: &str) -> Option<Vec<PathOp>> {
    fn has_number(parser: &mut Parser<'_>) -> bool {
        let at = parser.at;
        let result = parser.number().is_some();
        parser.at = at;
        result
    }

    let mut parser = Parser::new(data);
    let mut command = parser.command()?;
    let mut x = 0.0;
    let mut y = 0.0;
    let mut start = (0.0, 0.0);
    let mut ops = Vec::new();
    while !parser.done() {
        if let Some(next) = parser.command() {
            command = next;
        }
        match command {
            b'Z' => {
                ops.push(PathOp::Close);
                x = start.0;
                y = start.1;
            }
            b'M' | b'L' => {
                let mut first = true;
                let mut consumed = false;
                while has_number(&mut parser) {
                    let (Some(nx), Some(ny)) = (parser.number(), parser.number()) else {
                        return None;
                    };
                    if command == b'M' && first {
                        ops.push(PathOp::MoveTo(nx, ny));
                        start = (nx, ny);
                    } else {
                        ops.push(PathOp::LineTo(nx, ny));
                    }
                    x = nx;
                    y = ny;
                    first = false;
                    consumed = true;
                }
                if !consumed {
                    return None;
                }
                if command == b'M' {
                    command = b'L';
                }
            }
            b'H' => {
                let mut consumed = false;
                while has_number(&mut parser) {
                    let Some(nx) = parser.number() else {
                        return None;
                    };
                    ops.push(PathOp::LineTo(nx, y));
                    x = nx;
                    consumed = true;
                }
                if !consumed {
                    return None;
                }
            }
            b'V' => {
                let mut consumed = false;
                while has_number(&mut parser) {
                    let Some(ny) = parser.number() else {
                        return None;
                    };
                    ops.push(PathOp::LineTo(x, ny));
                    y = ny;
                    consumed = true;
                }
                if !consumed {
                    return None;
                }
            }
            b'C' => {
                let mut consumed = false;
                while has_number(&mut parser) {
                    let (Some(c1x), Some(c1y), Some(c2x), Some(c2y), Some(nx), Some(ny)) = (
                        parser.number(),
                        parser.number(),
                        parser.number(),
                        parser.number(),
                        parser.number(),
                        parser.number(),
                    ) else {
                        return None;
                    };
                    ops.push(PathOp::CubicTo(c1x, c1y, c2x, c2y, nx, ny));
                    x = nx;
                    y = ny;
                    consumed = true;
                }
                if !consumed {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(ops)
}

fn build_path(
    ops: &[PathOp],
    at: impl Fn(f32, f32) -> gpui::Point<gpui::Pixels> + Copy,
    shape: VectorShape,
) -> Result<gpui::Path<gpui::Pixels>, dsh_prelude::anyhow::Error> {
    let options = StrokeOptions::default()
        .with_line_width(shape.width)
        .with_line_cap(shape.cap)
        .with_line_join(shape.join);
    let mut builder = PathBuilder::stroke(px(shape.width)).with_style(PathStyle::Stroke(options));
    for op in ops {
        match *op {
            PathOp::MoveTo(x, y) => builder.move_to(at(x, y)),
            PathOp::LineTo(x, y) => builder.line_to(at(x, y)),
            PathOp::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                builder.cubic_bezier_to(at(x, y), at(c1x, c1y), at(c2x, c2y));
            }
            PathOp::Close => builder.close(),
        }
    }
    builder.build()
}

fn paint_shapes(
    bounds: gpui::Bounds<gpui::Pixels>,
    shapes: &[VectorShape],
    color: Hsla,
    window: &mut Window,
) {
    let scale_x = f32::from(bounds.size.width) / 16.0;
    let scale_y = f32::from(bounds.size.height) / 16.0;
    let origin_x = f32::from(bounds.origin.x);
    let origin_y = f32::from(bounds.origin.y);
    let at = move |x: f32, y: f32| point(px(origin_x + x * scale_x), px(origin_y + y * scale_y));
    for shape in shapes {
        let Some(ops) = parse_path(shape.data) else {
            continue;
        };
        if let Ok(path) = build_path(&ops, at, *shape) {
            window.paint_path(path, color);
        }
    }
}

fn shapes(value: &str, stroke: f32) -> Option<Vec<VectorShape>> {
    let plain = |data| VectorShape {
        data,
        width: stroke,
        cap: LineCap::Butt,
        join: LineJoin::Miter,
    };
    let joined = |data| VectorShape {
        data,
        width: stroke,
        cap: LineCap::Butt,
        join: LineJoin::Round,
    };
    let round = |data| VectorShape {
        data,
        width: stroke,
        cap: LineCap::Round,
        join: LineJoin::Round,
    };
    Some(match value {
        "read-only" => vec![plain(READ_ONLY_MARK), joined(SHIELD)],
        "workspace-write" => vec![
            joined(WORKSPACE_SHIELD),
            plain(WORKSPACE_LINES),
            plain(WORKSPACE_WRITE_MARK),
        ],
        FULL_ACCESS => vec![
            joined(SHIELD),
            plain(FULL_ACCESS_MARK),
            plain(FULL_ACCESS_DOT),
        ],
        AUTO_REVIEW => vec![joined(SHIELD), round(AUTO_MARK)],
        _ => return None,
    })
}

/// Paint the exact built-in permission glyph for a trigger or menu row.
/// Host-defined values intentionally have no glyph, as in the oracle.
pub fn permission_glyph(
    value: &str,
    surface: PermissionGlyphSurface,
    size: f32,
    color: Hsla,
) -> Option<gpui::AnyElement> {
    let stroke = match surface {
        PermissionGlyphSurface::Menu => 1.0,
        PermissionGlyphSurface::Trigger => 1.3,
    };
    let shapes = shapes(value, stroke)?;
    Some(
        canvas(
            move |_, _, _| shapes.clone(),
            move |bounds, shapes, window, _| paint_shapes(bounds, &shapes, color, window),
        )
        .flex_none()
        .size(px(size))
        .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_artwork_paths_parse_completely() {
        for data in [
            SHIELD,
            WORKSPACE_SHIELD,
            READ_ONLY_MARK,
            WORKSPACE_LINES,
            WORKSPACE_WRITE_MARK,
            FULL_ACCESS_MARK,
            FULL_ACCESS_DOT,
            AUTO_MARK,
        ] {
            assert!(parse_path(data).is_some(), "{data}");
        }
    }

    #[test]
    fn repeated_horizontal_and_vertical_commands_parse() {
        assert_eq!(
            parse_path("M5.5 6.5H10.5M5.5 10H8.5"),
            Some(vec![
                PathOp::MoveTo(5.5, 6.5),
                PathOp::LineTo(10.5, 6.5),
                PathOp::MoveTo(5.5, 10.0),
                PathOp::LineTo(8.5, 10.0),
            ]),
        );
    }

    #[test]
    fn built_in_machine_values_have_exact_shape_counts() {
        assert_eq!(shapes("read-only", 1.0).unwrap().len(), 2);
        assert_eq!(shapes("workspace-write", 1.0).unwrap().len(), 3);
        assert_eq!(shapes(FULL_ACCESS, 1.0).unwrap().len(), 3);
        assert_eq!(shapes(AUTO_REVIEW, 1.0).unwrap().len(), 2);
        assert!(shapes("host-defined", 1.0).is_none());
    }
}
