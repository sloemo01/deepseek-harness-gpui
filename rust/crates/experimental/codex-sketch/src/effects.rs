//! Gradient fills, soft edges, blending and clips (sketch-effects.js). Gradient
//! geometry is relative to the shape's own box, so it moves and scales with it.
use super::document::{Point, Shape};
use super::round;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_BLUR: f64 = 64.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub offset: f64,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Gradient {
    Linear {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stops: Vec<Stop>,
    },
    Radial {
        cx: f64,
        cy: f64,
        r: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ry: Option<f64>,
        fx: f64,
        fy: f64,
        stops: Vec<Stop>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Blend {
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    HardLight,
    ColorDodge,
    ColorBurn,
    Darken,
    Lighten,
    Lighter,
}

/// An outline that keeps a stroke inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub shape: Shape,
    pub points: Vec<Point>,
}

/// A number from `min` to `max`.
pub(crate) fn finite(value: &Value, min: f64, max: f64) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && (min..=max).contains(n))
}

/// Points inside the canvas, or none when one is not.
pub(crate) fn points(value: &Value) -> Option<Vec<Point>> {
    value
        .as_array()?
        .iter()
        .map(|p| Some(Point { x: finite(&p["x"], 0., 1.)?, y: finite(&p["y"], 0., 1.)? }))
        .collect()
}

pub(crate) fn is_color(text: &str) -> bool {
    text.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(crate) fn blur(value: &Value) -> Result<Option<f64>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let value = finite(value, 0., MAX_BLUR).ok_or_else(|| format!("blur must be 0–{MAX_BLUR} canvas pixels"))?;
    Ok((value >= 0.5).then(|| round(value, 1)))
}

pub(crate) fn blend(value: &Value) -> Result<Option<Blend>, String> {
    if value.is_null() || value == "normal" {
        return Ok(None);
    }
    serde_json::from_value(value.clone()).map(Some).map_err(|_| {
        "blend must be one of normal, multiply, screen, overlay, soft-light, hard-light, color-dodge, color-burn, darken, lighten, lighter".into()
    })
}

pub(crate) fn gradient(value: &Value) -> Result<Option<Gradient>, String> {
    if value.is_null() || value["type"] == "none" {
        return Ok(None);
    }
    if !value.is_object() {
        return Err("Invalid gradient".into());
    }
    let linear = value["type"] == "linear";
    if !linear && value["type"] != "radial" {
        return Err("gradient.type must be linear or radial".into());
    }
    let listed = value["stops"]
        .as_array()
        .filter(|stops| (2..=8).contains(&stops.len()))
        .ok_or("gradient needs 2–8 stops")?;
    let mut stops = Vec::with_capacity(listed.len());
    for stop in listed {
        let opacity = match &stop["opacity"] {
            Value::Null => Some(1.),
            value => finite(value, 0., 1.),
        };
        let color = stop["color"].as_str().filter(|color| is_color(color));
        let (Some(offset), Some(color), Some(opacity)) = (finite(&stop["offset"], 0., 1.), color, opacity) else {
            return Err("Each gradient stop needs offset 0–1 and color #rrggbb (optional opacity 0–1)".into());
        };
        stops.push(Stop { offset, color: color.to_lowercase(), opacity: (opacity < 1.).then_some(opacity) });
    }
    stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    let number = |name: &str, fallback: f64, min: f64| match &value[name] {
        Value::Null => Ok(round(fallback, 4)),
        value => finite(value, min, 8.)
            .map(|n| round(n, 4))
            .ok_or_else(|| format!("gradient.{name} must be a number")),
    };
    if linear {
        return Ok(Some(Gradient::Linear {
            x1: number("x1", 0., -8.)?,
            y1: number("y1", 0., -8.)?,
            x2: number("x2", 0., -8.)?,
            y2: number("y2", 1., -8.)?,
            stops,
        }));
    }
    let (cx, cy) = (number("cx", 0.5, -8.)?, number("cy", 0.5, -8.)?);
    let r = number("r", 0.5, 0.0001)?;
    let ry = Some(number("ry", r, 0.0001)?).filter(|ry| *ry != r);
    Ok(Some(Gradient::Radial { cx, cy, r, ry, fx: number("fx", cx, -8.)?, fy: number("fy", cy, -8.)?, stops }))
}

pub(crate) fn clip(value: &Value) -> Result<Option<Clip>, String> {
    if value.is_null() || value["shape"] == "none" {
        return Ok(None);
    }
    if !value.is_object() {
        return Err("Invalid clip".into());
    }
    let shape = serde_json::from_value::<Shape>(value["shape"].clone())
        .ok()
        .filter(|shape| shape.fillable())
        .ok_or("clip.shape must be polygon, bezier, rectangle or circle")?;
    let mut points = points(&value["points"]).ok_or("clip.points must be {x,y} pairs inside 0..1")?;
    let count = points.len();
    match shape {
        Shape::Rectangle | Shape::Circle if count != 2 => {
            return Err("clip rectangle and circle need exactly two opposite corners".into());
        }
        Shape::Polygon if !(3..=2000).contains(&count) => return Err("clip polygon needs 3–2000 points".into()),
        Shape::Bezier if !(4..=193).contains(&count) || !(count - 1).is_multiple_of(3) => {
            return Err("clip bezier needs 4, 7, ... 193 points (start + control1/control2/end per segment)".into());
        }
        _ => (),
    }
    for point in &mut points {
        *point = Point { x: round(point.x, 5), y: round(point.y, 5) };
    }
    Ok(Some(Clip { shape, points }))
}
