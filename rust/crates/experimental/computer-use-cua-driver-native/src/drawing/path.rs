//! The lines a stroke follows: SVG path data, or a smooth curve through
//! points, as close points along the line.

/// A position in the units the agent draws in.
pub type Point = (f64, f64);

/// Most numbers in one path.
const MOST_NUMBERS: usize = 4000;
/// How far a chord may leave the curve, as a share of `unit`.
const FLAT: f64 = 0.05;
/// Halvings of one curve at most.
const DEEPEST: u32 = 12;

/// Close points along the straight lines from each corner to the next.
pub fn straight(corners: &[Point]) -> Vec<Point> {
    /// Between two points.
    const APART: f64 = 6.0;
    let mut line = Vec::new();
    for pair in corners.windows(2) {
        let steps = (distance(pair[0], pair[1]) / APART).ceil().max(1.0);
        line.extend((0..steps as u32).map(|step| {
            let share = f64::from(step) / steps;
            let along = |from: f64, to: f64| from + (to - from) * share;
            (along(pair[0].0, pair[1].0), along(pair[0].1, pair[1].1))
        }));
    }
    line.extend(corners.last());
    line
}

/// The lines of SVG path data: one for each `M`. `unit` is the length of one
/// pixel in the path's units.
///
/// # Errors
/// A letter that is no path command, or numbers that do not fill one.
pub fn svg(data: &str, unit: f64) -> Result<Vec<Vec<Point>>, String> {
    let mut read = Reader {
        rest: data,
        numbers: 0,
    };
    let mut lines: Vec<Vec<Point>> = Vec::new();
    let mut line: Vec<Point> = Vec::new();
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    // The second handle of the curve before, which S and T mirror.
    let mut handle: Option<(char, Point)> = None;
    let mut command = None;
    while let Some(next) = read.command()? {
        let letter = match next {
            Next::Letter(letter) => letter,
            // Numbers after a full command repeat it; after M they are lines.
            Next::Number => match command.ok_or("path must begin with M")? {
                'M' => 'L',
                'm' => 'l',
                'Z' | 'z' => return Err("path has numbers after Z".into()),
                letter => letter,
            },
        };
        if command.is_none() && !matches!(letter, 'M' | 'm') {
            return Err("path must begin with M".into());
        }
        command = Some(letter);
        let from = if letter.is_ascii_lowercase() {
            at
        } else {
            (0.0, 0.0)
        };
        let point = |read: &mut Reader<'_>| -> Result<Point, String> {
            Ok((from.0 + read.number()?, from.1 + read.number()?))
        };
        let mirrored = |curve: char| match handle {
            Some((kind, (x, y))) if kind == curve => (2.0 * at.0 - x, 2.0 * at.1 - y),
            _ => at,
        };
        let mut next_handle = None;
        if line.is_empty() && !matches!(letter, 'M' | 'm') {
            // After Z the next line begins where the closed one did.
            line.push(at);
        }
        match letter.to_ascii_uppercase() {
            'M' => {
                at = point(&mut read)?;
                start = at;
                if line.len() > 1 {
                    lines.push(std::mem::take(&mut line));
                }
                line = vec![at];
            }
            'L' => {
                at = point(&mut read)?;
                line.push(at);
            }
            'H' => {
                at.0 = from.0 + read.number()?;
                line.push(at);
            }
            'V' => {
                at.1 = from.1 + read.number()?;
                line.push(at);
            }
            'C' | 'S' => {
                let first = if letter.eq_ignore_ascii_case(&'C') {
                    point(&mut read)?
                } else {
                    mirrored('C')
                };
                let (second, end) = (point(&mut read)?, point(&mut read)?);
                cubic([at, first, second, end], FLAT * unit, DEEPEST, &mut line);
                (at, next_handle) = (end, Some(('C', second)));
            }
            'Q' | 'T' => {
                let bend = if letter.eq_ignore_ascii_case(&'Q') {
                    point(&mut read)?
                } else {
                    mirrored('Q')
                };
                let end = point(&mut read)?;
                let toward = |a: Point| {
                    (
                        a.0 + (bend.0 - a.0) * 2.0 / 3.0,
                        a.1 + (bend.1 - a.1) * 2.0 / 3.0,
                    )
                };
                cubic(
                    [at, toward(at), toward(end), end],
                    FLAT * unit,
                    DEEPEST,
                    &mut line,
                );
                (at, next_handle) = (end, Some(('Q', bend)));
            }
            'A' => {
                let (rx, ry, turn) = (read.number()?, read.number()?, read.number()?);
                let (large, sweep) = (read.flag()?, read.flag()?);
                let end = point(&mut read)?;
                arc(
                    at,
                    end,
                    (rx.abs(), ry.abs()),
                    turn,
                    large,
                    sweep,
                    unit,
                    &mut line,
                );
                at = end;
            }
            'Z' => {
                line.push(start);
                at = start;
                lines.push(std::mem::take(&mut line));
            }
            other => return Err(format!("path has {other:?}, which is no path command")),
        }
        handle = next_handle;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        return Err("path is empty".into());
    }
    Ok(lines)
}

/// A smooth curve through `points`, without loops or overshoot where they
/// lie unevenly (a centripetal Catmull-Rom spline).
pub fn through(points: &[Point], unit: f64) -> Vec<Point> {
    let mut points = points.to_vec();
    points.dedup_by(|a, b| distance(*a, *b) < unit * 1e-3);
    if points.len() < 3 {
        return points;
    }
    let closed = distance(points[0], points[points.len() - 1]) < unit * 1e-3;
    let last = points.len() - 1;
    // The neighbours of the ends: around a closed curve, else mirrored.
    let mirror = |a: Point, b: Point| (2.0 * a.0 - b.0, 2.0 * a.1 - b.1);
    let before = if closed {
        points[last - 1]
    } else {
        mirror(points[0], points[1])
    };
    let after = if closed {
        points[1]
    } else {
        mirror(points[last], points[last - 1])
    };
    let mut line = vec![points[0]];
    for index in 0..last {
        let p0 = if index == 0 {
            before
        } else {
            points[index - 1]
        };
        let (p1, p2) = (points[index], points[index + 1]);
        let p3 = if index + 1 == last {
            after
        } else {
            points[index + 2]
        };
        // The same span as a cubic, with knots at the square root of the
        // distances between the points.
        let knot = |a: Point, b: Point| distance(a, b).sqrt().max(1e-9);
        let (d1, d2, d3) = (knot(p0, p1), knot(p1, p2), knot(p2, p3));
        let tangent = |a: Point, b: Point, c: Point, da: f64, db: f64| {
            let axis = |a: f64, b: f64, c: f64| (b - a) / da - (c - a) / (da + db) + (c - b) / db;
            (axis(a.0, b.0, c.0), axis(a.1, b.1, c.1))
        };
        let (out, into) = (tangent(p0, p1, p2, d1, d2), tangent(p1, p2, p3, d2, d3));
        let third = d2 / 3.0;
        let first = (p1.0 + out.0 * third, p1.1 + out.1 * third);
        let second = (p2.0 - into.0 * third, p2.1 - into.1 * third);
        cubic([p1, first, second, p2], FLAT * unit, DEEPEST, &mut line);
    }
    line
}

pub fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Add the points of a Bézier curve after its first, so that no chord leaves
/// the curve by more than `flat`.
fn cubic(curve: [Point; 4], flat: f64, depth: u32, line: &mut Vec<Point>) {
    let [a, b, c, d] = curve;
    // The handles' distance from where a straight line has them bounds the
    // curve's distance from its chord.
    let off =
        |p: Point, share: f64| distance(p, (a.0 + (d.0 - a.0) * share, a.1 + (d.1 - a.1) * share));
    if depth == 0 || off(b, 1.0 / 3.0).max(off(c, 2.0 / 3.0)) * 0.75 <= flat {
        line.push(d);
        return;
    }
    let half = |a: Point, b: Point| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let (ab, bc, cd) = (half(a, b), half(b, c), half(c, d));
    let (abc, bcd) = (half(ab, bc), half(bc, cd));
    let middle = half(abc, bcd);
    cubic([a, ab, abc, middle], flat, depth - 1, line);
    cubic([middle, bcd, cd, d], flat, depth - 1, line);
}

/// Add the points of an SVG arc after its first.
#[allow(clippy::too_many_arguments)]
fn arc(
    from: Point,
    to: Point,
    (mut rx, mut ry): (f64, f64),
    turn: f64,
    large: bool,
    sweep: bool,
    unit: f64,
    line: &mut Vec<Point>,
) {
    if rx < unit * 1e-3 || ry < unit * 1e-3 || distance(from, to) < unit * 1e-6 {
        line.push(to);
        return;
    }
    // The conversion to a centre and two angles from the SVG specification.
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
    let short = (x / rx).powi(2) + (y / ry).powi(2);
    if short > 1.0 {
        (rx, ry) = (rx * short.sqrt(), ry * short.sqrt());
    }
    let spread = (rx * y).powi(2) + (ry * x).powi(2);
    let mut factor = ((rx * ry).powi(2) / spread - 1.0).max(0.0).sqrt();
    if large == sweep {
        factor = -factor;
    }
    let (cx, cy) = (factor * rx * y / ry, -factor * ry * x / rx);
    let centre = (
        cos * cx - sin * cy + (from.0 + to.0) / 2.0,
        sin * cx + cos * cy + (from.1 + to.1) / 2.0,
    );
    let angle = |sign: f64| ((sign * y - cy) / ry).atan2((sign * x - cx) / rx);
    let begin = angle(1.0);
    let mut span = angle(-1.0) - begin;
    if sweep && span < 0.0 {
        span += std::f64::consts::TAU;
    } else if !sweep && span > 0.0 {
        span -= std::f64::consts::TAU;
    }
    let step = (8.0 * FLAT * unit / rx.max(ry)).sqrt().clamp(0.001, 0.5);
    let steps = (span.abs() / step).ceil().max(1.0) as usize;
    for index in 1..steps {
        let (sin_at, cos_at) = (begin + span * index as f64 / steps as f64).sin_cos();
        line.push((
            centre.0 + rx * cos_at * cos - ry * sin_at * sin,
            centre.1 + rx * cos_at * sin + ry * sin_at * cos,
        ));
    }
    line.push(to);
}

enum Next {
    Letter(char),
    Number,
}

struct Reader<'a> {
    rest: &'a str,
    numbers: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        self.rest = self
            .rest
            .trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }

    fn command(&mut self) -> Result<Option<Next>, String> {
        self.space();
        let Some(first) = self.rest.chars().next() else {
            return Ok(None);
        };
        if first.is_ascii_alphabetic() {
            self.rest = &self.rest[1..];
            return Ok(Some(Next::Letter(first)));
        }
        if first.is_ascii_digit() || matches!(first, '+' | '-' | '.') {
            return Ok(Some(Next::Number));
        }
        Err(format!("path has {first:?}, which is no path command"))
    }

    /// The next number. SVG lets the next one begin at a sign or a second
    /// point without a space.
    fn number(&mut self) -> Result<f64, String> {
        self.space();
        let bytes = self.rest.as_bytes();
        let (mut end, mut point, mut digits) = (0, false, false);
        while let Some(byte) = bytes.get(end) {
            match byte {
                b'+' | b'-' if end == 0 || matches!(bytes[end - 1], b'e' | b'E') => {}
                b'0'..=b'9' => digits = true,
                b'.' if !point => point = true,
                b'e' | b'E' if digits => point = true,
                _ => break,
            }
            end += 1;
        }
        self.numbers += 1;
        if self.numbers > MOST_NUMBERS {
            return Err(format!("path has more than {MOST_NUMBERS} numbers"));
        }
        let number = self.rest[..end]
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite());
        let number = number.ok_or_else(|| {
            let near: String = self.rest.chars().take(12).collect();
            match near.is_empty() {
                true => "path ends in the middle of a command".to_owned(),
                false => format!("path needs a number at {near:?}"),
            }
        })?;
        self.rest = &self.rest[end..];
        Ok(number)
    }

    /// The 0 or 1 of an arc, which may stand without a space after it.
    fn flag(&mut self) -> Result<bool, String> {
        self.space();
        let flag = match self.rest.as_bytes().first() {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err("path: the two flags of A are 0 or 1".into()),
        };
        self.rest = &self.rest[1..];
        Ok(flag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Point, b: Point) -> bool {
        distance(a, b) < 1e-6
    }

    #[test]
    fn a_path_is_read_as_its_lines() {
        let lines = svg("M10,20 L30 20 h10v-5 m5 5l1 1 2 2z M0 0", 1.0).unwrap();
        assert_eq!(
            lines[0],
            [(10.0, 20.0), (30.0, 20.0), (40.0, 20.0), (40.0, 15.0)]
        );
        assert_eq!(
            lines[1],
            [(45.0, 20.0), (46.0, 21.0), (48.0, 23.0), (45.0, 20.0)]
        );
        assert_eq!(lines[2], [(0.0, 0.0)], "a single point is a dab");
        // Numbers without spaces between them.
        assert_eq!(
            svg("M1.5.5-2-3e1", 1.0).unwrap()[0],
            [(1.5, 0.5), (-2.0, -30.0)]
        );
        for wrong in [
            "",
            "10 20",
            "L10 20",
            "M10",
            "M10 20 X5",
            "M1 1 C 2 2 3 3",
            "M1 1 z 4 4",
            "M0 0 A5 5 0 2 1 9 9",
        ] {
            assert!(svg(wrong, 1.0).is_err(), "{wrong}");
        }
    }

    #[test]
    fn curves_keep_close_to_their_shape_whatever_the_unit() {
        // A quarter of a circle with radius 100, as a Bézier curve.
        let k = 55.228_474_98;
        let data = format!("M100 0 C100 {k} {k} 100 0 100");
        for unit in [0.1, 1.0, 10.0] {
            let line = &svg(&data, unit).unwrap()[0];
            assert!(near(line[0], (100.0, 0.0)) && near(line[line.len() - 1], (0.0, 100.0)));
            for pair in line.windows(2) {
                let middle = ((pair[0].0 + pair[1].0) / 2.0, (pair[0].1 + pair[1].1) / 2.0);
                assert!(
                    (middle.0.hypot(middle.1) - 100.0).abs() < 0.03 + 0.06 * unit,
                    "{unit}: {middle:?}"
                );
            }
        }
        // S mirrors the handle before it, T the bend.
        let smooth = &svg("M0 0 C0 10 10 10 10 0 S20 -10 20 0", 1.0).unwrap()[0];
        let written = &svg("M0 0 C0 10 10 10 10 0 C10 -10 20 -10 20 0", 1.0).unwrap()[0];
        assert_eq!(smooth, written);
        let bent = &svg("M0 0 Q5 10 10 0 T20 0", 1.0).unwrap()[0];
        assert!(bent.iter().any(|p| p.1 < -4.5) && bent.iter().any(|p| p.1 > 4.5));
    }

    #[test]
    fn arcs_follow_the_circle_they_name() {
        for (flags, side) in [("0 1", 1.0), ("0 0", -1.0)] {
            let line = &svg(&format!("M0 0 A50 50 0 {flags} 100 0"), 1.0).unwrap()[0];
            let far = line.iter().map(|p| -p.1 * side).fold(f64::MIN, f64::max);
            assert!((far - 50.0).abs() < 0.1, "{flags}: {far}");
            assert!(
                line.iter()
                    .all(|p| (distance(*p, (50.0, 0.0)) - 50.0).abs() < 0.01)
            );
        }
        let long = &svg("M0 0 a10 10 0 1 1 10 10", 1.0).unwrap()[0];
        assert!(near(long[long.len() - 1], (10.0, 10.0)));
        let length: f64 = long.windows(2).map(|pair| distance(pair[0], pair[1])).sum();
        assert!(
            (length - 1.5 * std::f64::consts::PI * 10.0).abs() < 0.2,
            "{length}"
        );
    }

    #[test]
    fn a_curve_goes_through_its_points_without_loops() {
        let points = [(0.0, 0.0), (100.0, 0.0), (104.0, 4.0), (104.0, 100.0)];
        let line = through(&points, 1.0);
        for point in points {
            assert!(line.iter().any(|p| near(*p, point)), "{point:?}");
        }
        // Close points beside far ones do not throw the curve far out.
        assert!(
            line.iter()
                .all(|p| (-6.0..=112.0).contains(&p.0) && (-8.0..=106.0).contains(&p.1)),
            "{line:?}"
        );
        assert!(line.len() > 12);
        assert_eq!(through(&points[..2], 1.0), points[..2]);
        // A closed curve has no corner where it closes.
        let ring = through(
            &[
                (10.0, 0.0),
                (0.0, 10.0),
                (-10.0, 0.0),
                (0.0, -10.0),
                (10.0, 0.0),
            ],
            1.0,
        );
        let (first, last) = (ring[1], ring[ring.len() - 2]);
        assert!(
            (first.0 - last.0).abs() < 0.05 && (first.1 + last.1).abs() < 0.05,
            "{first:?} {last:?}"
        );
    }
}
