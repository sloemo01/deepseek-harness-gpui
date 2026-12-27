//! SVG as editable strokes (sketch-svg.js). What cannot be shown is refused by
//! name; what is only approximated is reported as a warning.
use super::{commands::Report, document::{Document, Point, bounds}, effects, round};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub(crate) const MAX_CHARACTERS: usize = 200_000;
const MAX_SEGMENTS: usize = 64;
const FLATTEN_STEPS: usize = 10;
/// The distance of a quarter circle's controls, for a radius of one.
const ROUND: f64 = 0.5522847498;

const COLORS: &[(&str, &str)] = &[
    ("black", "#000000"), ("white", "#ffffff"), ("red", "#ff0000"), ("green", "#008000"), ("blue", "#0000ff"),
    ("yellow", "#ffff00"), ("orange", "#ffa500"), ("purple", "#800080"), ("pink", "#ffc0cb"), ("brown", "#a52a2a"),
    ("gray", "#808080"), ("grey", "#808080"), ("silver", "#c0c0c0"), ("gold", "#ffd700"), ("navy", "#000080"),
    ("teal", "#008080"), ("maroon", "#800000"), ("olive", "#808000"), ("lime", "#00ff00"), ("aqua", "#00ffff"),
    ("cyan", "#00ffff"), ("magenta", "#ff00ff"), ("fuchsia", "#ff00ff"), ("ivory", "#fffff0"), ("beige", "#f5f5dc"),
    ("tan", "#d2b48c"), ("khaki", "#f0e68c"), ("coral", "#ff7f50"), ("salmon", "#fa8072"), ("crimson", "#dc143c"),
    ("indigo", "#4b0082"), ("violet", "#ee82ee"), ("turquoise", "#40e0d0"), ("skyblue", "#87ceeb"),
    ("darkgray", "#a9a9a9"), ("darkgrey", "#a9a9a9"), ("lightgray", "#d3d3d3"), ("lightgrey", "#d3d3d3"),
    ("darkred", "#8b0000"), ("darkgreen", "#006400"), ("darkblue", "#00008b"), ("transparent", "none"),
];
const IGNORED: &[&str] = &[
    "title", "desc", "metadata", "defs", "clipPath", "linearGradient", "radialGradient", "stop", "filter", "namedview",
    "sodipodi:namedview",
];

type Pair = (f64, f64);
type Matrix = [f64; 6];
const IDENTITY: Matrix = [1., 0., 0., 1., 0., 0.];

#[derive(Debug, Default)]
struct Node {
    name: String,
    attrs: HashMap<String, String>,
    children: Vec<Node>,
}
impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }
    /// A length, as far as it starts with a number; 0 when it is missing.
    fn number(&self, name: &str) -> f64 {
        self.attr(name).and_then(leading).unwrap_or(0.)
    }
    /// An attribute, or the CSS property of that name in `style`.
    fn property(&self, name: &str) -> Option<&str> {
        self.attr(name).or_else(|| {
            let rules = self.attr("style")?.split(';').filter_map(|rule| rule.split_once(':'));
            rules.filter(|(key, _)| key.trim() == name).map(|(_, value)| value.trim()).last()
        })
    }
    fn href(&self) -> Option<&str> {
        self.attr("href").or_else(|| self.attr("xlink:href"))
    }
}

fn decode(text: &str) -> String {
    text.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn parse_xml(text: &str) -> Result<Node, String> {
    let mut stack = vec![Node::default()];
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        let special = [("<!--", "-->"), ("<?", "?>"), ("<![CDATA[", "]]>"), ("<!", ">")];
        if let Some((_, end)) = special.iter().find(|(start, _)| rest.starts_with(start)) {
            rest = rest.find(end).map_or("", |at| &rest[at + end.len()..]);
            continue;
        }
        // A `>` inside a quoted value does not end the tag.
        let mut quote = None;
        let end = rest.char_indices().find_map(|(at, c)| {
            match quote {
                Some(open) if c == open => quote = None,
                Some(_) => (),
                None if matches!(c, '"' | '\'') => quote = Some(c),
                None if c == '>' => return Some(at),
                None => (),
            }
            None
        });
        let end = end.ok_or("SVG is malformed: a tag is not closed")?;
        let tag = rest[1..end].trim();
        rest = &rest[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            let name = name.trim();
            if stack.len() < 2 || stack.last().is_none_or(|node| node.name != name) {
                return Err(format!("SVG is malformed: unexpected </{name}>"));
            }
            let node = stack.pop().unwrap_or_default();
            stack.last_mut().expect("the root stays").children.push(node);
            continue;
        }
        let (tag, single) = tag.strip_suffix('/').map_or((tag, false), |tag| (tag, true));
        let split = tag.find(char::is_whitespace).unwrap_or(tag.len());
        let mut node = Node { name: tag[..split].into(), ..Node::default() };
        let mut attrs = tag[split..].trim_start();
        while let Some((name, value)) = attrs.split_once('=') {
            let value = value.trim_start();
            let open = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let closed = open.and_then(|open| value[1..].split_once(open));
            let Some((value, next)) = closed else {
                return Err(format!("SVG is malformed: an attribute of <{}> has no quotes", node.name));
            };
            node.attrs.insert(name.trim().into(), decode(value));
            attrs = next.trim_start();
        }
        if single {
            stack.last_mut().expect("the root stays").children.push(node);
        } else {
            stack.push(node);
            if stack.len() > 64 {
                return Err("SVG is nested too deeply".into());
            }
        }
    }
    match stack.pop() {
        Some(root) if stack.is_empty() => Ok(root),
        node => Err(format!("SVG is malformed: <{}> is not closed", node.unwrap_or_default().name)),
    }
}

fn multiply(m: &Matrix, n: &Matrix) -> Matrix {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}
fn place(m: &Matrix, (x, y): Pair) -> Pair {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
fn determinant(m: &Matrix) -> f64 {
    (m[0] * m[3] - m[1] * m[2]).abs()
}

/// The length in bytes of the number `text` starts with.
fn number_length(text: &str) -> Option<usize> {
    let b = text.as_bytes();
    let digits = |from: usize| b[from.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut at = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let whole = digits(at);
    at += whole;
    if b.get(at) == Some(&b'.') {
        let part = digits(at + 1);
        if whole + part == 0 {
            return None;
        }
        at += 1 + part;
    } else if whole == 0 {
        return None;
    }
    if matches!(b.get(at), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(at + 1), Some(b'+' | b'-')));
        let exponent = digits(at + 1 + sign);
        if exponent > 0 {
            at += 1 + sign + exponent;
        }
    }
    Some(at)
}
fn leading(text: &str) -> Option<f64> {
    let text = text.trim_start();
    text[..number_length(text)?].parse().ok()
}
fn numbers(text: &str) -> Vec<f64> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at < text.len() {
        if !text.is_char_boundary(at) {
            at += 1;
        } else if let Some(length) = number_length(&text[at..]) {
            out.extend(text[at..at + length].parse::<f64>());
            at += length;
        } else {
            at += 1;
        }
    }
    out
}

fn parse_transform(text: Option<&str>) -> Result<Matrix, String> {
    let mut matrix = IDENTITY;
    let source = text.unwrap_or_default();
    let mut rest = source.trim_matches([' ', ',', '\n', '\t', '\r']);
    while !rest.is_empty() {
        let refuse = || format!("Unsupported SVG transform: {source}");
        let (name, tail) = rest.split_once('(').ok_or_else(refuse)?;
        let (values, tail) = tail.split_once(')').ok_or_else(refuse)?;
        let v = numbers(values);
        let radians = |degrees: f64| degrees.to_radians();
        let next = match (name.trim(), v.len()) {
            ("matrix", 6) => [v[0], v[1], v[2], v[3], v[4], v[5]],
            ("translate", 1..) => [1., 0., 0., 1., v[0], v.get(1).copied().unwrap_or(0.)],
            ("scale", 1..) => [v[0], 0., 0., v.get(1).copied().unwrap_or(v[0]), 0., 0.],
            ("rotate", 1..) => {
                let (s, c) = radians(v[0]).sin_cos();
                let turn = [c, s, -s, c, 0., 0.];
                if v.len() >= 3 {
                    multiply(&multiply(&[1., 0., 0., 1., v[1], v[2]], &turn), &[1., 0., 0., 1., -v[1], -v[2]])
                } else {
                    turn
                }
            }
            ("skewX", 1) => [1., 0., radians(v[0]).tan(), 1., 0., 0.],
            ("skewY", 1) => [1., radians(v[0]).tan(), 0., 1., 0., 0.],
            _ => return Err(refuse()),
        };
        matrix = multiply(&matrix, &next);
        rest = tail.trim_start_matches([' ', ',', '\n', '\t', '\r']);
    }
    Ok(matrix)
}

/// `#rrggbb`, or none for no paint.
fn parse_color(value: &str) -> Result<Option<String>, String> {
    let text = value.trim().to_lowercase();
    if text.is_empty() || text == "none" {
        return Ok(None);
    }
    if text == "currentcolor" {
        return Ok(Some("#000000".into()));
    }
    if let Some((_, color)) = COLORS.iter().find(|(name, _)| *name == text) {
        return Ok((*color != "none").then(|| (*color).into()));
    }
    if effects::is_color(&text) {
        return Ok(Some(text));
    }
    if let Some(hex) = text.strip_prefix('#')
        && hex.len() == 3
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Ok(Some(format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>())));
    }
    let function = text.strip_prefix("rgba(").or_else(|| text.strip_prefix("rgb("));
    if let Some(inner) = function.and_then(|text| text.strip_suffix(')')) {
        let parts: Vec<_> = inner.split([' ', ',', '/', '\t', '\n']).filter(|part| !part.is_empty()).collect();
        let channel = |part: &&str| {
            let value = leading(part).unwrap_or(0.) * if part.ends_with('%') { 2.55 } else { 1. };
            value.round().clamp(0., 255.) as u8
        };
        if let [r, g, b, ..] = parts.iter().map(channel).collect::<Vec<_>>()[..] {
            return Ok(Some(format!("#{r:02x}{g:02x}{b:02x}")));
        }
    }
    Err(format!(
        "Unsupported SVG color: {value}. Use #rrggbb, #rgb, rgb(), a basic color name, none, or a gradient id."
    ))
}

#[derive(Clone)]
struct Style {
    fill: String,
    stroke: String,
    stroke_width: f64,
    fill_opacity: f64,
    stroke_opacity: f64,
    opacity: f64,
    hidden: bool,
    blur: f64,
    blend: Option<String>,
    clip: Option<Value>,
}
impl Style {
    fn of(node: &Node, parent: &Self) -> Self {
        // A rule in `style` wins over the attribute of the same name.
        let own = |name: &str| {
            let rules = node.attr("style").unwrap_or_default().split(';').filter_map(|rule| rule.split_once(':'));
            rules.filter(|(key, _)| key.trim() == name).map(|(_, value)| value.trim()).last().or(node.attr(name))
        };
        let pick = |name: &str, fallback: &str| {
            own(name).filter(|value| *value != "inherit").unwrap_or(fallback).to_owned()
        };
        let number = |name: &str, fallback: f64| {
            own(name).filter(|value| *value != "inherit").map_or(fallback, |value| leading(value).unwrap_or(fallback))
        };
        Self {
            fill: pick("fill", &parent.fill),
            stroke: pick("stroke", &parent.stroke),
            stroke_width: number("stroke-width", parent.stroke_width),
            fill_opacity: number("fill-opacity", parent.fill_opacity),
            stroke_opacity: number("stroke-opacity", parent.stroke_opacity),
            opacity: parent.opacity * number("opacity", 1.),
            hidden: own("display") == Some("none") || own("visibility") == Some("hidden"),
            blur: parent.blur,
            blend: match own("mix-blend-mode") {
                None => parent.blend.clone(),
                Some("normal") => None,
                Some(mode) => Some(mode.into()),
            },
            clip: parent.clip.clone(),
        }
    }
}

/// One run of a path. Straight pieces are cubics too, so a run can stay a Bezier.
struct Subpath {
    start: Pair,
    /// First control, second control and end of each piece.
    curves: Vec<[Pair; 3]>,
    closed: bool,
    straight: bool,
}
impl Subpath {
    fn polyline(points: &[Pair], closed: bool) -> Self {
        let mut path = Self { start: points[0], curves: Vec::new(), closed, straight: true };
        for pair in points.windows(2) {
            path.curves.push([pair[0], pair[1], pair[1]]);
        }
        let last = points[points.len() - 1];
        if closed && last != points[0] {
            path.curves.push([last, points[0], points[0]]);
        }
        path
    }
    fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Self {
        let (kx, ky) = (rx * ROUND, ry * ROUND);
        let curves = vec![
            [(cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)],
            [(cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)],
            [(cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)],
            [(cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)],
        ];
        Self { start: (cx + rx, cy), curves, closed: true, straight: false }
    }
    fn rounded(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> Self {
        let (rx, ry) = (rx.min(w / 2.), ry.min(h / 2.));
        let (kx, ky) = (rx * ROUND, ry * ROUND);
        let (right, bottom) = (x + w, y + h);
        let line = |from: Pair, to: Pair| [from, to, to];
        let curves = vec![
            line((x + rx, y), (right - rx, y)),
            [(right - rx + kx, y), (right, y + ry - ky), (right, y + ry)],
            line((right, y + ry), (right, bottom - ry)),
            [(right, bottom - ry + ky), (right - rx + kx, bottom), (right - rx, bottom)],
            line((right - rx, bottom), (x + rx, bottom)),
            [(x + rx - kx, bottom), (x, bottom - ry + ky), (x, bottom - ry)],
            line((x, bottom - ry), (x, y + ry)),
            [(x, y + ry - ky), (x + rx - kx, y), (x + rx, y)],
        ];
        Self { start: (x + rx, y), curves, closed: true, straight: false }
    }
    /// The ends of the pieces; a closed run does not repeat its start.
    fn vertices(&self) -> Vec<Pair> {
        let ends = self.curves.iter().map(|curve| curve[2]);
        let mut out: Vec<_> = std::iter::once(self.start).chain(ends).collect();
        if self.closed {
            out.pop();
        }
        out
    }
    fn controls(&self, from: usize, to: usize) -> Vec<Pair> {
        let start = if from == 0 { self.start } else { self.curves[from - 1][2] };
        std::iter::once(start).chain(self.curves[from..to].iter().flatten().copied()).collect()
    }
    fn flattened(&self) -> Vec<Pair> {
        let mut out = vec![self.start];
        let mut from = self.start;
        for &[a, b, end] in &self.curves {
            for step in 1..=FLATTEN_STEPS {
                let t = step as f64 / FLATTEN_STEPS as f64;
                let u = 1. - t;
                let at = |p: f64, a: f64, b: f64, e: f64| {
                    u * u * u * p + 3. * u * u * t * a + 3. * u * t * t * b + t * t * t * e
                };
                out.push((at(from.0, a.0, b.0, end.0), at(from.1, a.1, b.1, end.1)));
            }
            from = end;
        }
        out
    }
}

fn arc(from: Pair, radii: Pair, rotation: f64, large: bool, sweep: bool, to: Pair) -> Vec<[Pair; 3]> {
    if from == to {
        return Vec::new();
    }
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx == 0. || ry == 0. {
        return vec![[from, to, to]];
    }
    let (sin, cos) = rotation.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2., (from.1 - to.1) / 2.);
    let (px, py) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let lambda = (px * px) / (rx * rx) + (py * py) / (ry * ry);
    if lambda > 1. {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let denominator = rx * rx * py * py + ry * ry * px * px;
    let sign = if large == sweep { -1. } else { 1. };
    let factor = sign * ((rx * rx * ry * ry - denominator) / denominator).max(0.).sqrt();
    let (cxp, cyp) = (factor * rx * py / ry, -factor * ry * px / rx);
    let cx = cos * cxp - sin * cyp + (from.0 + to.0) / 2.;
    let cy = sin * cxp + cos * cyp + (from.1 + to.1) / 2.;
    let angle = |u: Pair, v: Pair| (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
    let first = ((px - cxp) / rx, (py - cyp) / ry);
    let theta = angle((1., 0.), first);
    let mut delta = angle(first, ((-px - cxp) / rx, (-py - cyp) / ry));
    if !sweep && delta > 0. {
        delta -= std::f64::consts::TAU;
    }
    if sweep && delta < 0. {
        delta += std::f64::consts::TAU;
    }
    let count = (delta.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.);
    let step = delta / count;
    let k = 4. / 3. * (step / 4.).tan();
    let point = |a: f64| {
        let (x, y) = (rx * a.cos(), ry * a.sin());
        let (tx, ty) = (-rx * a.sin() * k, ry * a.cos() * k);
        ((cos * x - sin * y + cx, sin * x + cos * y + cy), (cos * tx - sin * ty, sin * tx + cos * ty))
    };
    (0..count as usize)
        .map(|index| {
            let start = theta + index as f64 * step;
            let ((p1, t1), (p2, t2)) = (point(start), point(start + step));
            [(p1.0 + t1.0, p1.1 + t1.1), (p2.0 - t2.0, p2.1 - t2.1), p2]
        })
        .collect()
}

struct PathReader<'a> {
    source: &'a str,
    at: usize,
}
impl PathReader<'_> {
    fn skip(&mut self) {
        let rest = &self.source[self.at..];
        self.at += rest.len() - rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace()).len();
    }
    fn number(&mut self) -> Result<f64, String> {
        self.skip();
        let rest = &self.source[self.at..];
        let near = || format!("Malformed SVG path data near \"{}\"", rest.chars().take(12).collect::<String>());
        let length = number_length(rest).ok_or_else(near)?;
        self.at += length;
        rest[..length].parse().map_err(|_| near())
    }
    fn pair(&mut self, origin: Pair) -> Result<Pair, String> {
        Ok((self.number()? + origin.0, self.number()? + origin.1))
    }
    /// Arc flags may follow each other without a separator.
    fn flag(&mut self) -> Result<bool, String> {
        self.skip();
        let flag = match self.source.as_bytes().get(self.at) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err("Malformed SVG arc flag in path data".into()),
        };
        self.at += 1;
        Ok(flag)
    }
}

fn parse_path(source: &str) -> Result<Vec<Subpath>, String> {
    let mut read = PathReader { source, at: 0 };
    let mut done: Vec<Subpath> = Vec::new();
    let mut open: Option<Subpath> = None;
    let (mut at, mut start) = ((0., 0.), (0., 0.));
    let (mut command, mut before) = (' ', ' ');
    // The last control of a smooth command's predecessor.
    let mut control: Option<Pair> = None;
    loop {
        read.skip();
        let Some(next) = source[read.at..].chars().next() else { break };
        if "MmLlHhVvCcSsQqTtAaZz".contains(next) {
            command = next;
            read.at += 1;
        } else {
            command = match command {
                ' ' => return Err("SVG path data must start with a command".into()),
                'Z' | 'z' => return Err("Unexpected number after Z in SVG path data".into()),
                'M' => 'L',
                'm' => 'l',
                same => same,
            };
        }
        let origin = if command.is_ascii_lowercase() { at } else { (0., 0.) };
        let upper = command.to_ascii_uppercase();
        if upper == 'M' {
            at = read.pair(origin)?;
            start = at;
            done.extend(open.replace(Subpath { start, curves: Vec::new(), closed: false, straight: true }));
            control = None;
        } else if upper == 'Z' {
            if let Some(mut path) = open.take() {
                if at != start {
                    path.curves.push([at, start, start]);
                }
                path.closed = true;
                done.push(path);
            }
            at = start;
            control = None;
        } else {
            if open.is_none() {
                start = at;
            }
            let path = open.get_or_insert_with(|| Subpath { start: at, curves: Vec::new(), closed: false, straight: true });
            let mirrored = |kinds: &str| match control {
                Some(c) if kinds.contains(before) => (2. * at.0 - c.0, 2. * at.1 - c.1),
                _ => at,
            };
            match upper {
                'L' | 'H' | 'V' => {
                    let to = match upper {
                        'L' => read.pair(origin)?,
                        'H' => (read.number()? + origin.0, at.1),
                        _ => (at.0, read.number()? + origin.1),
                    };
                    path.curves.push([at, to, to]);
                    at = to;
                }
                'C' | 'S' => {
                    let a = if upper == 'C' { read.pair(origin)? } else { mirrored("CScs") };
                    let (b, to) = (read.pair(origin)?, read.pair(origin)?);
                    path.curves.push([a, b, to]);
                    path.straight = false;
                    (control, at) = (Some(b), to);
                }
                'Q' | 'T' => {
                    let q = if upper == 'Q' { read.pair(origin)? } else { mirrored("QTqt") };
                    let to = read.pair(origin)?;
                    let toward = |p: Pair| (p.0 + 2. / 3. * (q.0 - p.0), p.1 + 2. / 3. * (q.1 - p.1));
                    path.curves.push([toward(at), toward(to), to]);
                    path.straight = false;
                    (control, at) = (Some(q), to);
                }
                _ => {
                    let radii = (read.number()?, read.number()?);
                    let (rotation, large, sweep) = (read.number()?, read.flag()?, read.flag()?);
                    let to = read.pair(origin)?;
                    let pieces = arc(at, radii, rotation, large, sweep, to);
                    path.straight &= pieces.is_empty();
                    path.curves.extend(pieces);
                    (control, at) = (None, to);
                }
            }
        }
        before = command;
    }
    done.extend(open);
    done.retain(|path| !path.curves.is_empty());
    Ok(done)
}

/// The outline of a basic shape; none when it is empty or no shape at all.
fn outline(node: &Node) -> Result<Vec<Subpath>, String> {
    let n = |name: &str| node.number(name);
    let one = |drawn: bool, path: &dyn Fn() -> Subpath| if drawn { vec![path()] } else { Vec::new() };
    Ok(match node.name.as_str() {
        "path" => parse_path(node.attr("d").unwrap_or_default())?,
        "rect" => {
            let (x, y, w, h) = (n("x"), n("y"), n("width"), n("height"));
            let (has_x, has_y) = (node.attr("rx").is_some(), node.attr("ry").is_some());
            let rx = if has_x { n("rx") } else { n("ry") };
            let ry = if has_y { n("ry") } else { rx };
            one(w > 0. && h > 0., &|| {
                if rx > 0. || ry > 0. {
                    Subpath::rounded(x, y, w, h, rx, ry)
                } else {
                    Subpath::polyline(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)
                }
            })
        }
        "circle" => one(n("r") > 0., &|| Subpath::ellipse(n("cx"), n("cy"), n("r"), n("r"))),
        "ellipse" => {
            one(n("rx") > 0. && n("ry") > 0., &|| Subpath::ellipse(n("cx"), n("cy"), n("rx"), n("ry")))
        }
        "line" => vec![Subpath::polyline(&[(n("x1"), n("y1")), (n("x2"), n("y2"))], false)],
        "polyline" | "polygon" => {
            let values = numbers(node.attr("points").unwrap_or_default());
            if values.len() < 4 || !values.len().is_multiple_of(2) {
                return Err(format!("<{}> needs an even number of coordinates, at least two points", node.name));
            }
            let points: Vec<_> = values.chunks(2).map(|pair| (pair[0], pair[1])).collect();
            vec![Subpath::polyline(&points, node.name == "polygon")]
        }
        _ => Vec::new(),
    })
}

/// The id inside `url(#id)`.
fn reference(value: &str) -> &str {
    let inner = value.trim().strip_prefix("url(").and_then(|rest| rest.split(')').next()).unwrap_or_default();
    inner.trim().trim_matches(['"', '\'']).strip_prefix('#').unwrap_or_default()
}

struct Importer<'a> {
    nodes: HashMap<&'a str, &'a Node>,
    origin: Pair,
    view: Pair,
    /// Canvas pixels per unit of the picture.
    scale: f64,
    layer: &'a Value,
    used: &'a mut HashSet<String>,
    counter: usize,
    clamped: usize,
    warnings: Vec<String>,
    commands: Vec<Value>,
}

impl<'a> Importer<'a> {
    fn warn(&mut self, text: String) {
        if !self.warnings.contains(&text) {
            self.warnings.push(text);
        }
    }
    fn next_id(&mut self, suffix: &str) -> String {
        loop {
            self.counter += 1;
            let id = format!("svg-{}{suffix}", self.counter);
            if self.used.insert(id.clone()) {
                return id;
            }
        }
    }
    fn normal(&mut self, matrix: &Matrix, at: Pair) -> Point {
        let (x, y) = place(matrix, at);
        let mut clamp = |value: f64| {
            self.clamped += usize::from(!(0. ..=1.).contains(&value));
            value.clamp(0., 1.)
        };
        Point { x: clamp((x - self.origin.0) / self.view.0), y: clamp((y - self.origin.1) / self.view.1) }
    }
    fn normals(&mut self, matrix: &Matrix, points: &[Pair]) -> Vec<Point> {
        points.iter().map(|&at| self.normal(matrix, at)).collect()
    }

    fn gradient_node(&self, paint: &str) -> Result<&'a Node, String> {
        self.nodes.get(reference(paint)).copied().filter(|node| node.name.ends_with("Gradient")).ok_or_else(|| {
            format!("SVG paint {paint} does not reference a gradient defined in the same SVG")
        })
    }
    /// A gradient and those it takes its stops and attributes from.
    fn gradient_chain(&self, node: &'a Node) -> Vec<&'a Node> {
        let mut chain = vec![node];
        while chain.len() < 5 {
            let next = chain[chain.len() - 1].href().and_then(|href| self.nodes.get(href.strip_prefix('#')?));
            match next.filter(|node| node.name.ends_with("Gradient")) {
                Some(next) => chain.push(next),
                None => break,
            }
        }
        chain
    }
    fn gradient_stops(&self, node: &'a Node) -> Result<Vec<(f64, String, f64)>, String> {
        let chain = self.gradient_chain(node);
        let holder = chain.iter().find(|node| node.children.iter().any(|child| child.name == "stop"));
        let holder = holder.ok_or_else(|| format!("Gradient {} has no stops", node.attr("id").unwrap_or_default()))?;
        let mut last = 0f64;
        let mut stops = Vec::new();
        for stop in holder.children.iter().filter(|child| child.name == "stop") {
            let raw = stop.attr("offset").unwrap_or("0").trim();
            let offset = leading(raw).unwrap_or(0.) / if raw.ends_with('%') { 100. } else { 1. };
            last = last.max(offset.min(1.));
            let opacity = stop.property("stop-opacity").and_then(leading).unwrap_or(1.).clamp(0., 1.);
            if let Some(color) = parse_color(stop.property("stop-color").unwrap_or("#000000"))? {
                stops.push((last, color, opacity));
            }
        }
        Ok(stops)
    }
    fn average_color(&self, paint: &str) -> Result<String, String> {
        let node = self.gradient_node(paint)?;
        let stops = self.gradient_stops(node)?;
        if stops.is_empty() {
            return Err(format!("Gradient {} has no usable stops", node.attr("id").unwrap_or_default()));
        }
        let channel = |at: usize| {
            let sum: f64 =
                stops.iter().map(|(_, color, _)| f64::from(u8::from_str_radix(&color[at..at + 2], 16).unwrap_or(0))).sum();
            (sum / stops.len() as f64).round() as u8
        };
        Ok(format!("#{:02x}{:02x}{:02x}", channel(1), channel(3), channel(5)))
    }
    /// The gradient of a filled shape, relative to the shape's own box.
    fn native_gradient(&self, paint: &str, matrix: &Matrix, points: &[Point]) -> Result<Option<Value>, String> {
        let node = self.gradient_node(paint)?;
        let chain = self.gradient_chain(node);
        let attr = |name: &str| chain.iter().find_map(|node| node.attr(name));
        let stops = self.gradient_stops(node)?;
        let (bx, by, bw, bh) = bounds(points);
        if stops.len() < 2 || bw <= 1e-4 || bh <= 1e-4 {
            return Ok(None);
        }
        let by_box = attr("gradientUnits").unwrap_or("objectBoundingBox") == "objectBoundingBox";
        let own = parse_transform(attr("gradientTransform"))?;
        let full = if by_box { own } else { multiply(matrix, &own) };
        let (vw, vh) = self.view;
        let length = |name: &str, fraction: f64, whole: f64| match attr(name).map(str::trim) {
            Some(raw) if !raw.ends_with('%') => leading(raw).unwrap_or(0.),
            raw => {
                let part = raw.map_or(fraction, |raw| leading(raw).unwrap_or(0.) / 100.);
                if by_box { part } else { part * whole }
            }
        };
        // A point of the gradient, as a fraction of the shape's box.
        let at = |x: f64, y: f64| {
            let (px, py) = place(&full, (x, y));
            if by_box {
                (px, py)
            } else {
                (((px - self.origin.0) / vw - bx) / bw, ((py - self.origin.1) / vh - by) / bh)
            }
        };
        let stops: Vec<_> = stops
            .iter()
            .take(8)
            .map(|(offset, color, opacity)| json!({"offset":offset,"color":color,"opacity":opacity}))
            .collect();
        let gradient = if node.name == "radialGradient" {
            let diagonal = vw.hypot(vh) / std::f64::consts::SQRT_2;
            let (cx0, cy0, r0) = (length("cx", 0.5, vw), length("cy", 0.5, vh), length("r", 0.5, diagonal));
            let (cx, cy) = at(cx0, cy0);
            let fx0 = attr("fx").map_or(cx0, |_| length("fx", 0.5, vw));
            let fy0 = attr("fy").map_or(cy0, |_| length("fy", 0.5, vh));
            let (fx, fy) = at(fx0, fy0);
            let r = r0 * determinant(&full).sqrt();
            let (r, ry) = if by_box { (r, r) } else { (r / vw / bw, r / vh / bh) };
            json!({"type":"radial","cx":cx,"cy":cy,"r":r,"ry":ry,"fx":fx,"fy":fy,"stops":stops})
        } else {
            let (x1, y1) = at(length("x1", 0., vw), length("y1", 0., vh));
            let (x2, y2) = at(length("x2", 1., vw), length("y2", 0., vh));
            json!({"type":"linear","x1":x1,"y1":y1,"x2":x2,"y2":y2,"stops":stops})
        };
        effects::gradient(&gradient).map(|gradient| gradient.map(|gradient| json!(gradient)))
    }

    fn emit(&mut self, path: &Subpath, matrix: &Matrix, style: &Style) -> Result<(), String> {
        let gradient_fill = style.fill.starts_with("url(");
        let fill = if gradient_fill { Some(self.average_color(&style.fill)?) } else { parse_color(&style.fill)? };
        let line = if style.stroke.starts_with("url(") {
            let id = reference(&style.stroke).to_owned();
            self.warn(format!(
                "Gradient {id} was flattened to its average color (a gradient on a stroke line, or on a path that had to be split)."
            ));
            Some(self.average_color(&style.stroke)?)
        } else {
            parse_color(&style.stroke)?
        };
        let mut extra = Map::new();
        let blur = round(style.blur * self.scale * determinant(matrix).sqrt(), 1).min(64.);
        if blur >= 0.5 {
            extra.insert("blur".into(), json!(blur));
        }
        if let Some(clip) = &style.clip {
            extra.insert("clip".into(), clip.clone());
        }
        if let Some(blend) = &style.blend {
            extra.insert("blend".into(), json!(blend));
        }
        let opacity = style.fill_opacity * style.opacity;
        if let Some(color) = fill.filter(|_| opacity > 0.) {
            let mut pieces = self.build(path, matrix, style, &color, opacity, true)?;
            if gradient_fill {
                let gradient = match &pieces[..] {
                    [(_, points)] => self.native_gradient(&style.fill, matrix, points)?,
                    _ => None,
                };
                match gradient {
                    Some(gradient) => pieces[0].0["gradient"] = gradient,
                    None => self.warn("A gradient fill was flattened to its average color (the path was split into several pieces, or its box is empty).".into()),
                }
            }
            self.add(pieces, &extra);
        }
        let opacity = style.stroke_opacity * style.opacity;
        if let Some(color) = line.filter(|_| opacity > 0. && style.stroke_width > 0.) {
            let pieces = self.build(path, matrix, style, &color, opacity, false)?;
            self.add(pieces, &extra);
        }
        Ok(())
    }
    fn add(&mut self, pieces: Vec<(Value, Vec<Point>)>, extra: &Map<String, Value>) {
        for (mut command, points) in pieces {
            command["points"] = json!(points);
            if !self.layer.is_null() {
                command["layer"] = self.layer.clone();
            }
            command.as_object_mut().expect("a command is an object").extend(extra.clone());
            self.commands.push(command);
        }
    }
    /// The strokes of one run, each with its points.
    fn build(
        &mut self,
        path: &Subpath,
        matrix: &Matrix,
        style: &Style,
        color: &str,
        opacity: f64,
        filled: bool,
    ) -> Result<Vec<(Value, Vec<Point>)>, String> {
        let base = if style.stroke_width > 0. { style.stroke_width } else { 1. };
        let width = (base * self.scale * matrix[0].hypot(matrix[1])).clamp(1., 256.);
        let mut out = Vec::new();
        let mut piece = |this: &mut Self, shape: &str, points: &[Pair]| {
            let id = this.next_id(if filled { "" } else { "-line" });
            let points = this.normals(matrix, points);
            let command = json!({
                "op":"stroke", "id":id, "shape":shape, "color":color, "opacity":opacity.clamp(0., 1.),
                "fill":filled, "width":width,
            });
            out.push((command, points));
        };
        if path.straight {
            let vertices = path.vertices();
            if (filled || path.closed) && vertices.len() >= 3 {
                piece(self, "polygon", &vertices);
            } else if !filled && vertices.len() == 2 {
                piece(self, "line", &vertices);
            } else if !filled {
                for from in (0..vertices.len().saturating_sub(1)).step_by(1900) {
                    piece(self, "pen", &vertices[from..vertices.len().min(from + 1901)]);
                }
            }
            return Ok(out);
        }
        let segments = path.curves.len();
        if filled && segments > MAX_SEGMENTS {
            self.warn(format!("A filled path with {segments} curve segments was flattened to a polygon (more than {MAX_SEGMENTS} segments cannot stay a Bezier)."));
            let flat = path.flattened();
            if flat.len() > 2000 {
                return Err("A filled path is too complex to import; simplify it or split it into several paths.".into());
            }
            piece(self, "polygon", &flat);
            return Ok(out);
        }
        for from in (0..segments).step_by(MAX_SEGMENTS) {
            piece(self, "bezier", &path.controls(from, segments.min(from + MAX_SEGMENTS)));
        }
        Ok(out)
    }

    /// The softness of a filter; its other effects are only reported.
    fn filter_blur(&mut self, value: &str, group: bool) -> f64 {
        let Some(filter) = self.nodes.get(reference(value)).copied().filter(|node| node.name == "filter") else {
            self.warn(format!("Filter {value} was ignored (it must be a <filter> defined in the same SVG)."));
            return 0.;
        };
        let (blurs, others): (Vec<_>, Vec<_>) =
            filter.children.iter().partition(|child| child.name == "feGaussianBlur");
        if !others.is_empty() {
            let id = filter.attr("id").unwrap_or_default();
            self.warn(format!("Filter {id}: only feGaussianBlur is applied; other effects were ignored."));
        }
        if !blurs.is_empty() && group {
            self.warn("A blur filter on a group softens each shape inside it separately.".into());
        }
        let deviations = blurs.iter().flat_map(|blur| numbers(blur.attr("stdDeviation").unwrap_or("0")));
        deviations.fold(0., f64::max)
    }
    /// The first shape of a clipPath, placed as the element that uses it.
    fn clip(&mut self, value: &str, matrix: &Matrix) -> Result<Option<Value>, String> {
        let Some(clip) = self.nodes.get(reference(value)).copied().filter(|node| node.name == "clipPath") else {
            self.warn(format!("clip-path {value} was ignored (it must be a <clipPath> defined in the same SVG)."));
            return Ok(None);
        };
        let id = clip.attr("id").unwrap_or_default();
        let shapes: Vec<_> = clip
            .children
            .iter()
            .filter(|child| matches!(child.name.as_str(), "path" | "rect" | "circle" | "ellipse" | "polygon"))
            .collect();
        let Some(shape) = shapes.first() else {
            self.warn(format!("clipPath {id} has no path, rect, circle, ellipse or polygon and was ignored."));
            return Ok(None);
        };
        if shapes.len() > 1 {
            self.warn(format!("clipPath {id} has several shapes; only the first is used (merge them into one path)."));
        }
        let own = multiply(matrix, &parse_transform(clip.attr("transform"))?);
        let own = multiply(&own, &parse_transform(shape.attr("transform"))?);
        let Some(path) = outline(shape)?.into_iter().next() else { return Ok(None) };
        let (shape, points) = if path.straight {
            ("polygon", path.vertices())
        } else if path.curves.len() <= MAX_SEGMENTS {
            ("bezier", path.controls(0, path.curves.len()))
        } else {
            ("polygon", path.flattened())
        };
        if !(3..=2000).contains(&points.len()) {
            return Ok(None);
        }
        Ok(Some(json!({"shape":shape,"points":self.normals(&own, &points)})))
    }

    fn walk(&mut self, node: &'a Node, matrix: &Matrix, parent: &Style, depth: usize) -> Result<(), String> {
        if depth > 24 {
            return Err("SVG is nested too deeply".into());
        }
        let name = node.name.as_str();
        if IGNORED.contains(&name) || name.starts_with("fe") {
            return Ok(());
        }
        let group = matches!(name, "svg" | "g" | "a");
        let shape = matches!(name, "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon");
        if !group && !shape && name != "use" {
            return Err(format!("Unsupported SVG element <{name}>. Draw with path, rect, circle, ellipse, line, polyline, polygon, g and use; add text with a native text command."));
        }
        if node.attr("mask").is_some_and(|mask| mask != "none") {
            return Err("Unsupported SVG attribute mask. Bake it into the shapes instead.".into());
        }
        let mut style = Style::of(node, parent);
        if style.hidden {
            return Ok(());
        }
        if let Some(filter) = node.property("filter").filter(|value| *value != "none") {
            style.blur = style.blur.max(self.filter_blur(filter, !shape));
        }
        let local = multiply(matrix, &parse_transform(node.attr("transform"))?);
        if let Some(clip) = node.property("clip-path").filter(|value| *value != "none") {
            style.clip = self.clip(clip, &local)?;
        }
        if name == "use" {
            let href = node.href();
            let target = href.and_then(|href| self.nodes.get(href.strip_prefix('#')?)).copied();
            let target = target.ok_or_else(|| {
                format!("<use> must reference an element in the same SVG ({})", href.unwrap_or("missing href"))
            })?;
            let moved = multiply(&local, &[1., 0., 0., 1., node.number("x"), node.number("y")]);
            return self.walk(target, &moved, &style, depth + 1);
        }
        if group {
            return node.children.iter().try_for_each(|child| self.walk(child, &local, &style, depth + 1));
        }
        outline(node)?.iter().try_for_each(|path| self.emit(path, &local, &style))
    }
}

/// The commands that draw an SVG document on a `width` by `height` canvas.
fn import(
    text: &str,
    (width, height): (u32, u32),
    layer: &Value,
    used: &mut HashSet<String>,
    report: &mut Report,
) -> Result<Vec<Value>, String> {
    if text.trim().is_empty() {
        return Err("svg must be a non-empty SVG document".into());
    }
    let length = text.chars().count();
    if length > MAX_CHARACTERS {
        return Err(format!("svg is too large: {length} characters, limit {MAX_CHARACTERS}. Split it across several svg commands."));
    }
    let document = parse_xml(text)?;
    let root = document.children.iter().find(|node| node.name == "svg").ok_or("svg must contain an <svg> element")?;
    let (origin, view) = match numbers(root.attr("viewBox").unwrap_or_default())[..] {
        [x, y, w, h] => ((x, y), (w, h)),
        _ => ((0., 0.), (root.number("width"), root.number("height"))),
    };
    if !(view.0 > 0. && view.1 > 0.) {
        return Err("<svg> needs a viewBox=\"0 0 W H\" (or width and height)".into());
    }
    let ratio = f64::from(width) / f64::from(height);
    if (view.0 / view.1 - ratio).abs() > 0.01 * ratio {
        return Err(format!(
            "SVG viewBox {}x{} does not match the {width}x{height} sketch ratio. Use viewBox=\"0 0 {width} {height}\".",
            view.0, view.1
        ));
    }
    let mut nodes = HashMap::new();
    let mut open = vec![root];
    while let Some(node) = open.pop() {
        if let Some(id) = node.attr("id") {
            nodes.insert(id, node);
        }
        open.extend(&node.children);
    }
    let mut importer = Importer {
        nodes,
        origin,
        view,
        scale: f64::from(width) / view.0,
        layer,
        used,
        counter: 0,
        clamped: 0,
        warnings: Vec::new(),
        commands: Vec::new(),
    };
    let base = Style {
        fill: "#000000".into(),
        stroke: "none".into(),
        stroke_width: 1.,
        fill_opacity: 1.,
        stroke_opacity: 1.,
        opacity: 1.,
        hidden: false,
        blur: 0.,
        blend: None,
        clip: None,
    };
    importer.walk(root, &IDENTITY, &base, 0)?;
    if importer.commands.is_empty() {
        return Err("The SVG contained no drawable shapes".into());
    }
    report.clamped += importer.clamped;
    for warning in importer.warnings {
        if !report.warnings.contains(&warning) {
            report.warnings.push(warning);
        }
    }
    Ok(importer.commands)
}

/// Replaces `svg` commands with the strokes they stand for.
pub(crate) fn expand(commands: &[Value], doc: &Document, report: &mut Report) -> Result<Vec<Value>, String> {
    let mut used: HashSet<_> =
        doc.layers.iter().flat_map(|layer| &layer.strokes).map(|stroke| stroke.id.clone()).collect();
    let mut out = Vec::with_capacity(commands.len());
    for command in commands {
        if command["op"] == "svg" {
            let text = command["svg"].as_str().unwrap_or_default();
            out.extend(import(text, (doc.width, doc.height), &command["layer"], &mut used, report)?);
        } else {
            used.extend(command["id"].as_str().map(str::to_owned));
            out.push(command.clone());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(body: &str) -> Result<(Vec<Value>, Report), String> {
        let mut report = Report::default();
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1024 768\">{body}</svg>");
        let commands = import(&svg, (1024, 768), &Value::Null, &mut HashSet::new(), &mut report)?;
        Ok((commands, report))
    }
    fn commands(body: &str) -> Vec<Value> {
        convert(body).unwrap().0
    }
    fn near(value: &Value, expected: f64) -> bool {
        (value.as_f64().unwrap() - expected).abs() < 1e-9
    }

    #[test]
    fn basic_shapes_become_normalized_strokes() {
        let drawn = commands(r##"<rect x="0" y="0" width="512" height="384" fill="#ff0000"/><circle cx="512" cy="384" r="100" fill="none" stroke="#00f" stroke-width="4"/><line x1="0" y1="0" x2="1024" y2="768" stroke="#000"/>"##);
        let [rect, circle, line] = &drawn[..] else { panic!("{drawn:?}") };
        assert_eq!((&rect["shape"], &rect["fill"], &rect["color"]), (&json!("polygon"), &json!(true), &json!("#ff0000")));
        assert_eq!(rect["points"][2], json!({"x":0.5,"y":0.5}));
        assert_eq!((&circle["shape"], &circle["fill"], &circle["color"]), (&json!("bezier"), &json!(false), &json!("#0000ff")));
        assert_eq!((circle["width"].as_f64(), circle["points"].as_array().unwrap().len()), (Some(4.), 13));
        assert_eq!((&line["shape"], &line["points"]), (&json!("line"), &json!([{"x":0.0,"y":0.0},{"x":1.0,"y":1.0}])));
    }

    #[test]
    fn path_data_covers_relative_commands_arcs_and_compact_flags() {
        let drawn = commands(r##"<path d="M100 100 h200 v100 q50 50 0 100 t-100 0 a50 50 0 0 1 -50 -50 s-20 -20 -50 0 z" fill="#123456"/>"##);
        assert_eq!((drawn.len(), &drawn[0]["shape"], &drawn[0]["fill"]), (1, &json!("bezier"), &json!(true)));
        let points = drawn[0]["points"].as_array().unwrap();
        assert_eq!((points.len() - 1) % 3, 0);
        assert_eq!(points.first(), points.last());
        assert_eq!(commands(r##"<path d="M100 100a50 50 0 1150 50" fill="none" stroke="#000"/>"##)[0]["shape"], "bezier");
        let straight = commands(r##"<path d="M10 10L100 10L100 100Z" fill="#00ff00"/>"##);
        assert_eq!((&straight[0]["shape"], straight[0]["points"].as_array().unwrap().len()), (&json!("polygon"), 3));
    }

    #[test]
    fn groups_pass_down_style_and_use_inlines_a_definition() {
        let drawn = commands(r##"<defs><rect id="tile" width="100" height="100"/></defs><g fill="#ff8800" opacity="0.5" transform="translate(200 100) scale(2)"><use href="#tile" x="10" y="0"/></g>"##);
        assert_eq!((drawn.len(), &drawn[0]["color"], &drawn[0]["opacity"]), (1, &json!("#ff8800"), &json!(0.5)));
        assert!(near(&drawn[0]["points"][0]["x"], 220. / 1024.) && near(&drawn[0]["points"][2]["y"], 300. / 768.));
    }

    #[test]
    fn fill_and_line_are_two_strokes_and_long_fills_flatten() {
        let both = commands(r##"<circle cx="500" cy="400" r="50" fill="#fff" stroke="#000" stroke-width="3"/>"##);
        assert_eq!((&both[0]["fill"], &both[1]["fill"]), (&json!(true), &json!(false)));
        let d: String = (0..80).map(|i| format!(" C{i} 0 {} 5 {} 10", i + 1, i + 1)).collect();
        let (long, report) = convert(&format!(r##"<path d="M0 0{d} Z" fill="#000"/>"##)).unwrap();
        assert_eq!(long[0]["shape"], "polygon");
        assert!(report.warnings[0].contains("flattened to a polygon"));
    }

    #[test]
    fn what_cannot_be_shown_is_refused_by_name() {
        let (line, report) = convert(r##"<defs><linearGradient id="g"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></linearGradient></defs><path d="M0 0L100 100" fill="none" stroke="url(#g)" stroke-width="4"/>"##).unwrap();
        assert_eq!(line[0]["color"], "#808080");
        assert!(report.warnings[0].contains("average color"));
        for (body, expected) in [
            (r#"<text x="1" y="1">hi</text>"#, "Unsupported SVG element <text>"),
            (r##"<rect width="5" height="5" mask="url(#f)"/>"##, "Unsupported SVG attribute mask"),
            ("<style>.a{fill:red}</style>", "<style>"),
            ("<g><rect width='5' height='5'/>", "malformed"),
            ("", "no drawable shapes"),
        ] {
            let error = convert(body).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        let svg = r#"<svg viewBox="0 0 100 100"><rect width="5" height="5"/></svg>"#;
        let error = import(svg, (1024, 768), &Value::Null, &mut HashSet::new(), &mut Report::default()).unwrap_err();
        assert!(error.contains("does not match the 1024x768"), "{error}");
    }

    #[test]
    fn gradients_stay_relative_to_the_shape() {
        let gradient = |body: &str| commands(body)[0]["gradient"].clone();
        let object = gradient(r##"<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffcc66"/><stop offset="1" stop-color="#ff6644" stop-opacity="0.5"/></linearGradient></defs><rect x="100" y="100" width="200" height="300" fill="url(#g)"/>"##);
        assert_eq!(object, json!({"type":"linear","x1":0.0,"y1":0.0,"x2":0.0,"y2":1.0,"stops":[{"offset":0.0,"color":"#ffcc66"},{"offset":1.0,"color":"#ff6644","opacity":0.5}]}));
        let user = gradient(r##"<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="768"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fff"/></linearGradient></defs><rect x="0" y="384" width="1024" height="384" fill="url(#g)"/>"##);
        assert_eq!((&user["y1"], &user["y2"]), (&json!(-1.0), &json!(1.0)));
        let radial = gradient(r##"<defs><radialGradient id="r" cx="512" cy="384" r="256" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#000"/></radialGradient></defs><rect width="1024" height="768" fill="url(#r)"/>"##);
        assert_eq!([&radial["cx"], &radial["cy"], &radial["r"], &radial["ry"]], [&json!(0.5), &json!(0.5), &json!(0.25), &json!(0.3333)]);
        let shared = gradient(r##"<defs><linearGradient id="base"><stop offset="0" stop-color="#111"/><stop offset="1" stop-color="#eee"/></linearGradient><linearGradient id="g" href="#base" x2="1" y2="0"/></defs><rect width="10" height="10" fill="url(#g)"/>"##);
        assert_eq!((shared["stops"].as_array().unwrap().len(), &shared["x2"], &shared["y2"]), (2, &json!(1.0), &json!(0.0)));
    }

    #[test]
    fn blur_clip_and_blend_reach_the_shapes_they_cover() {
        let soft = commands(r##"<defs><filter id="b"><feGaussianBlur stdDeviation="12"/></filter></defs><circle cx="200" cy="200" r="80" fill="#ffd27a" filter="url(#b)"/><circle cx="500" cy="200" r="30" fill="#fff"/>"##);
        assert_eq!((&soft[0]["blur"], &soft[1]["blur"]), (&json!(12.0), &Value::Null));
        let (other, report) = convert(r##"<defs><filter id="d"><feGaussianBlur stdDeviation="4"/><feOffset dx="3"/></filter></defs><g filter="url(#d)"><rect width="50" height="50"/></g>"##).unwrap();
        assert_eq!(other[0]["blur"], 4.0);
        assert!(report.warnings.iter().any(|text| text.contains("only feGaussianBlur")));
        let shaded = commands(r##"<defs><clipPath id="c"><circle cx="200" cy="200" r="100"/></clipPath></defs><g clip-path="url(#c)" style="mix-blend-mode:multiply"><rect x="0" y="0" width="1000" height="700" fill="#336699"/></g><rect width="10" height="10" fill="#fff"/>"##);
        assert_eq!((&shaded[0]["blend"], &shaded[0]["clip"]["shape"]), (&json!("multiply"), &json!("bezier")));
        assert!(near(&shaded[0]["clip"]["points"][0]["x"], 300. / 1024.));
        assert!(shaded[1]["clip"].is_null() && shaded[1]["blend"].is_null());
        let (missing, report) = convert(r##"<rect width="40" height="40" clip-path="url(#nope)"/>"##).unwrap();
        assert!(missing[0]["clip"].is_null() && report.warnings[0].contains("was ignored"));
    }

    #[test]
    fn points_outside_the_canvas_are_clamped_and_counted() {
        let (drawn, report) = convert(r##"<rect x="-50" y="-50" width="2000" height="2000" fill="#000"/>"##).unwrap();
        assert!(report.clamped > 0);
        assert_eq!(drawn[0]["points"][0], json!({"x":0.0,"y":0.0}));
    }
}
