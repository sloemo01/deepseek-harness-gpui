//! Shortcut-control artwork mirrored path-by-path from `Icons.tsx`.

use dsh_ui_prelude::gpui::{self, Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};

/// Exact 12×12 edit-glyph SVG path used by the web implementation.
pub const EDIT_PATH: &str = "M7.4553 1.01221C8.02829 0.676881 8.73746 0.676959 9.31048 1.01221C9.52928 1.14026 9.72631 1.34353 9.98255 1.59978C10.2388 1.85601 10.4421 2.05305 10.5701 2.27185C10.9053 2.84485 10.9054 3.55407 10.5701 4.12703C10.4421 4.34576 10.2387 4.54293 9.98255 4.7991L4.99422 9.78744C4.71024 10.0714 4.50494 10.2832 4.2488 10.4324C3.99266 10.5815 3.70709 10.6557 3.32001 10.7625L2.43268 11.0072C2.08118 11.1042 1.75876 11.1948 1.50071 11.2265C1.2387 11.2585 0.884455 11.2512 0.607798 10.9745C0.331166 10.6979 0.323805 10.3436 0.35587 10.0816C0.387501 9.82358 0.47815 9.50112 0.575111 9.14964L0.819864 8.26232C0.926638 7.87525 1.00083 7.58966 1.14992 7.33353C1.2991 7.07739 1.5109 6.87209 1.79489 6.58811L6.78322 1.59978C7.03941 1.34359 7.23656 1.14027 7.4553 1.01221ZM11.6568 11.13H5.6639L6.72503 10.0689H11.6568V11.13ZM2.54509 7.33831C2.22348 7.65993 2.13155 7.75784 2.06755 7.86768C2.0036 7.97757 1.96369 8.10606 1.84272 8.54454L1.59797 9.43187C1.5011 9.78304 1.44118 10.0065 1.4162 10.1653C1.57504 10.1404 1.79876 10.0814 2.15046 9.98436L3.03779 9.7396C3.47631 9.61863 3.60475 9.57874 3.71464 9.51478C3.82448 9.45077 3.92239 9.35885 4.24401 9.03723L8.04047 5.23998L6.34155 3.54106L2.54509 7.33831ZM8.77473 1.92824C8.53277 1.78664 8.233 1.78664 7.99104 1.92824C7.91987 1.97 7.83628 2.04713 7.53343 2.34998L7.09176 2.79085L8.79068 4.48977L9.23235 4.0489C9.53517 3.74608 9.61232 3.66245 9.65409 3.59128C9.79567 3.34935 9.79564 3.04954 9.65409 2.8076C9.61237 2.73635 9.53565 2.65329 9.23235 2.34998C8.92899 2.04662 8.84598 1.96995 8.77473 1.92824Z";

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

    fn skip_separators(&mut self) {
        while self
            .text
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',')
        {
            self.at += 1;
        }
    }

    fn peek_command(&mut self) -> Option<u8> {
        self.skip_separators();
        self.text
            .get(self.at)
            .copied()
            .filter(|byte| byte.is_ascii_alphabetic())
    }

    fn command(&mut self) -> Option<u8> {
        let command = self.peek_command()?;
        self.at += 1;
        Some(command)
    }

    fn exhausted(&mut self) -> bool {
        self.skip_separators();
        self.at >= self.text.len()
    }

    fn number(&mut self) -> Option<f32> {
        self.skip_separators();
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
        if matches!(self.text.get(self.at), Some(b'e') | Some(b'E')) {
            let exponent = self.at;
            self.at += 1;
            if matches!(self.text.get(self.at), Some(b'+') | Some(b'-')) {
                self.at += 1;
            }
            let exponent_digits = self.at;
            while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
                self.at += 1;
            }
            if self.at == exponent_digits {
                self.at = exponent;
            }
        }
        std::str::from_utf8(&self.text[start..self.at])
            .ok()?
            .parse()
            .ok()
    }
}

/// Parse the absolute/relative M/L/C/H/V/Z subset present in the oracle icon.
fn parse_path(data: &str) -> Option<Vec<PathOp>> {
    let mut parser = Parser::new(data);
    let mut ops = Vec::new();
    let mut command: Option<u8> = None;
    let mut x = 0.0;
    let mut y = 0.0;
    let mut start_x = 0.0;
    let mut start_y = 0.0;
    while !parser.exhausted() {
        if let Some(next) = parser.command() {
            command = Some(next);
        }
        let raw = command?;
        let upper = raw.to_ascii_uppercase();
        let relative = raw.is_ascii_lowercase();
        match upper {
            b'Z' => {
                ops.push(PathOp::Close);
                x = start_x;
                y = start_y;
                command = None;
            }
            b'M' | b'L' => {
                let mut consumed = false;
                let mut first = true;
                while parser.peek_command().is_none() {
                    let (Some(mut nx), Some(mut ny)) = (parser.number(), parser.number()) else {
                        break;
                    };
                    if relative {
                        nx += x;
                        ny += y;
                    }
                    if upper == b'M' && first {
                        ops.push(PathOp::MoveTo(nx, ny));
                        start_x = nx;
                        start_y = ny;
                    } else {
                        ops.push(PathOp::LineTo(nx, ny));
                    }
                    x = nx;
                    y = ny;
                    consumed = true;
                    first = false;
                }
                if !consumed {
                    return None;
                }
                if upper == b'M' {
                    command = Some(if relative { b'l' } else { b'L' });
                }
            }
            b'H' | b'V' => {
                let mut consumed = false;
                while parser.peek_command().is_none() {
                    let Some(value) = parser.number() else { break };
                    if upper == b'H' {
                        x = if relative { x + value } else { value };
                    } else {
                        y = if relative { y + value } else { value };
                    }
                    ops.push(PathOp::LineTo(x, y));
                    consumed = true;
                }
                if !consumed {
                    return None;
                }
            }
            b'C' => {
                let mut consumed = false;
                while parser.peek_command().is_none() {
                    let (
                        Some(mut c1x),
                        Some(mut c1y),
                        Some(mut c2x),
                        Some(mut c2y),
                        Some(mut nx),
                        Some(mut ny),
                    ) = (
                        parser.number(),
                        parser.number(),
                        parser.number(),
                        parser.number(),
                        parser.number(),
                        parser.number(),
                    )
                    else {
                        break;
                    };
                    if relative {
                        c1x += x;
                        c1y += y;
                        c2x += x;
                        c2y += y;
                        nx += x;
                        ny += y;
                    }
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

fn paint_edit_path(
    bounds: gpui::Bounds<gpui::Pixels>,
    ops: &[PathOp],
    color: Hsla,
    window: &mut gpui::Window,
) {
    let scale_x = f32::from(bounds.size.width) / 12.0;
    let scale_y = f32::from(bounds.size.height) / 12.0;
    let origin_x = f32::from(bounds.origin.x);
    let origin_y = f32::from(bounds.origin.y);
    let at = |x: f32, y: f32| point(px(origin_x + x * scale_x), px(origin_y + y * scale_y));
    let mut builder = PathBuilder::fill();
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
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Render the exact inline 12×12 shortcut-edit artwork in its oracle `currentColor`.
pub fn edit_icon(color: Hsla) -> impl IntoElement {
    let ops = parse_path(EDIT_PATH).expect("oracle shortcut edit path must parse");
    canvas(
        move |_, _, _| ops.clone(),
        move |bounds, ops, window, _| paint_edit_path(bounds, &ops, color, window),
    )
    .w(px(12.0))
    .h(px(12.0))
    .flex_none()
}

/// Semantic shortcut artwork kinds used by rows and toast feedback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutIconKind {
    Edit,
    Error,
    Success,
}

impl ShortcutIconKind {
    /// Asset-backed glyph name where the shared GPUI asset catalog has the primitive.
    pub const fn asset_name(self) -> &'static str {
        match self {
            Self::Edit => "edit-outline",
            Self::Error => "warning-outline",
            Self::Success => "check-circle-outline",
        }
    }

    /// Native glyph pixel size; the custom edit artwork is 12px and feedback icons are 16px.
    pub const fn size(self) -> f32 {
        match self {
            Self::Edit => 12.0,
            Self::Error | Self::Success => 16.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_edit_path_parses_all_subpaths() {
        let ops = parse_path(EDIT_PATH).expect("edit artwork");
        assert_eq!(
            ops.iter()
                .filter(|op| matches!(op, PathOp::MoveTo(..)))
                .count(),
            4
        );
        assert_eq!(
            ops.iter().filter(|op| matches!(op, PathOp::Close)).count(),
            4
        );
        assert!(ops.iter().any(|op| matches!(op, PathOp::CubicTo(..))));
    }
}
