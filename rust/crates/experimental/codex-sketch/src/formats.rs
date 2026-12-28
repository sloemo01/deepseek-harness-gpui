//! Drafts as files, and pictures from outside (sketch-formats.js,
//! importSketchImage). What comes from a file is checked like a command.
use super::{
    commands::{Report, apply},
    document::{Brush, Document, Image, MAX_LAYERS, RATIOS, Shape, Stroke, layer_name},
    effects,
    round,
};
use serde_json::{Value, json};
use std::io::Cursor;
use std::sync::Arc;
use tiny_skia::Pixmap;

pub(crate) const MAX_FILE: usize = 32 * 1024 * 1024;
const MAX_PICTURE: usize = 8 * 1024 * 1024;
const PNG: &str = "data:image/png;base64,";

pub(crate) fn data_url(png: &[u8]) -> String {
    use base64::Engine;
    format!("{PNG}{}", base64::engine::general_purpose::STANDARD.encode(png))
}

/// A draft file.
pub fn encode(doc: &Document) -> String {
    json!({"format":"dsh-sketch","version":1,"doc":doc}).to_string()
}

pub fn decode(text: &str) -> Result<Document, String> {
    if text.len() > MAX_FILE {
        return Err("Draft exceeds 32 MB".into());
    }
    let file: Value = serde_json::from_str(text).map_err(|_| "Invalid sketch file")?;
    if file["format"] != "dsh-sketch" || file["version"] != 1 {
        return Err("Invalid sketch file".into());
    }
    document(&file["doc"])
}

/// A checked document. Layers are numbered from one again.
pub(crate) fn document(source: &Value) -> Result<Document, String> {
    let layers = source["layers"].as_array().filter(|layers| (1..=MAX_LAYERS).contains(&layers.len()));
    let layers = layers.ok_or("Invalid sketch file")?;
    let side = |name: &str| match &source[name] {
        Value::Null => Some(1024),
        value => value.as_u64().filter(|side| (1..=2048).contains(side)).map(|side| side as u32),
    };
    let (Some(width), Some(height)) = (side("width"), side("height")) else {
        return Err("Invalid canvas size".into());
    };
    let ratio = RATIOS.iter().find(|(_, w, h)| (*w, *h) == (width, height)).map_or("custom", |(name, ..)| *name);
    let mut doc = Document { width, height, ratio: ratio.into(), ..Document::default() };
    for (index, layer) in layers.iter().enumerate() {
        if index > 0 {
            doc = apply(&doc, &json!([{"op":"layer","action":"add"}]), &mut Report::default())?;
        }
        let strokes = layer["strokes"].as_array().ok_or("Invalid strokes")?;
        for part in strokes.chunks(256) {
            let commands: Vec<_> = part
                .iter()
                .map(|stroke| {
                    let mut command = stroke.clone();
                    if let Some(command) = command.as_object_mut() {
                        command.insert("op".into(), json!("stroke"));
                        command.insert("layer".into(), json!(doc.active));
                    }
                    command
                })
                .collect();
            doc = apply(&doc, &json!(commands), &mut Report::default())?;
            let added = &mut doc.layers[index].strokes;
            let from = added.len() - part.len();
            for (stroke, source) in added[from..].iter_mut().zip(part) {
                let stroke = Arc::make_mut(stroke);
                (stroke.brush, stroke.pressure, stroke.brush_version) = tip(source)?;
            }
        }
        let target = &mut doc.layers[index];
        target.name = layer_name(&layer["name"]);
        target.visible = layer["visible"] != false;
        target.blend = effects::blend(&layer["blend"])?;
        if !layer["image"].is_null() {
            target.image = Some(Arc::new(picture(&layer["image"])?));
        }
    }
    let active = layers.iter().position(|layer| layer["id"] == source["active"]).unwrap_or(0);
    doc.active = doc.layers[active].id;
    Ok(doc)
}

fn tip(source: &Value) -> Result<(Brush, Option<f64>, Option<u8>), String> {
    let brush = match &source["brush"] {
        Value::Null => Brush::Pen,
        value => serde_json::from_value(value.clone()).map_err(|_| "Invalid brush")?,
    };
    let pressure = match &source["pressure"] {
        Value::Null => None,
        value => Some(effects::finite(value, 0.2, 1.).ok_or("Invalid pressure")?),
    };
    let version = match &source["brushVersion"] {
        Value::Null => None,
        value if *value == 2 => Some(2),
        _ => return Err("Unsupported brush version".into()),
    };
    Ok((brush, pressure, version))
}

fn picture(source: &Value) -> Result<Image, String> {
    use base64::Engine;
    let side = |name: &str| effects::finite(&source[name], 0., 1.).ok_or("Invalid draft image");
    let (x, y, width, height) = (side("x")?, side("y")?, side("width")?, side("height")?);
    let src = source["src"].as_str().filter(|src| src.len() <= MAX_PICTURE).ok_or("Invalid draft image")?;
    let data = src.strip_prefix(PNG).ok_or("Invalid draft image")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "Invalid draft image")?;
    // The size is read before anything is unpacked.
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let fits = |side: Option<u32>| side.is_some_and(|side| (1..=4096).contains(&side));
    if word(0) != Some(0x8950_4e47) || word(4) != Some(0x0d0a_1a0a) || !fits(word(16)) || !fits(word(20)) {
        return Err("Invalid draft image size".into());
    }
    let image = Image::new(src.into(), x, y, width, height);
    if image.pixels().is_none() {
        return Err("Invalid draft image".into());
    }
    Ok(image)
}

/// A picture from outside, at most 1024 pixels long, centered on the canvas.
pub fn import_picture(bytes: &[u8], doc: &Document) -> Result<Image, String> {
    let refuse = || "Image must be PNG, JPEG or WebP under 20 MB".to_owned();
    if bytes.len() > 20 * 1024 * 1024 {
        return Err(refuse());
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| refuse())?;
    use image::ImageFormat::{Jpeg, Png, WebP};
    if !matches!(reader.format(), Some(Png | Jpeg | WebP)) {
        return Err(refuse());
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(32 * 1024 * 1024 * 8);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| refuse())?;
    use image::ImageDecoder;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > 32 * 1024 * 1024 {
        return Err("Image too large".into());
    }
    let turned = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|_| refuse())?;
    picture.apply_orientation(turned);
    let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
    let scale = (1024. / width.max(height)).min(1.);
    if scale < 1. {
        let side = |length: f64| (round(length * scale, 0) as u32).max(1);
        picture = picture.resize_exact(side(width), side(height), image::imageops::FilterType::Triangle);
    }
    let mut png = Vec::new();
    picture.to_rgba8().write_to(&mut Cursor::new(&mut png), Png).map_err(|error| error.to_string())?;
    let (w, h) = (f64::from(doc.width), f64::from(doc.height));
    let fit = (w / width).min(h / height);
    let (width, height) = (width * fit / w, height * fit / h);
    Ok(Image::new(data_url(&png), (1. - width) / 2., (1. - height) / 2., width, height))
}

/// A painted board as a PNG file.
pub(crate) fn png(picture: &Pixmap) -> Result<Vec<u8>, String> {
    picture.encode_png().map_err(|error| error.to_string())
}

/// Whether a stroke is drawn with one of the hand tools' straight shapes.
pub(crate) fn two_points(stroke: &Stroke) -> bool {
    matches!(stroke.shape, Shape::Line | Shape::Arrow | Shape::Rectangle | Shape::Circle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_keeps_its_strokes_hidden_layers_and_selected_layer() {
        let mut doc = apply(
            &Document::default(),
            &json!([{"op":"stroke","color":"#0088ff","points":[{"x":0.1,"y":0.2},{"x":0.3,"y":0.4}],"width":7},{"op":"layer","action":"add","value":"Top"}]),
            &mut Report::default(),
        )
        .unwrap();
        let stroke = Arc::make_mut(&mut doc.layers[0].strokes[0]);
        (stroke.brush, stroke.pressure, stroke.brush_version) = (Brush::Pencil, Some(0.6), Some(2));
        doc.layers[1].visible = false;
        doc.active = 1;
        let back = decode(&encode(&doc)).unwrap();
        assert_eq!(json!(back), json!(doc));
    }

    #[test]
    fn a_draft_is_checked_before_anything_is_unpacked() {
        use base64::Engine;
        assert!(decode(r#"{"format":"dsh-sketch","version":2}"#).is_err());
        let mut header = [0u8; 24];
        header[..8].copy_from_slice(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
        header[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        header[20..].copy_from_slice(&100_000u32.to_be_bytes());
        let src = format!("{PNG}{}", base64::engine::general_purpose::STANDARD.encode(header));
        let image = json!({"src":src,"x":0,"y":0,"width":1,"height":1});
        let file = |layer: Value| json!({"format":"dsh-sketch","version":1,"doc":{"layers":[layer]}}).to_string();
        assert!(decode(&file(json!({"strokes":[],"image":image}))).unwrap_err().contains("image size"));
        let stroke = json!({"color":"#000000","points":[{"x":0,"y":0}],"brush":"crayon"});
        assert_eq!(decode(&file(json!({"strokes":[stroke]}))).unwrap_err(), "Invalid brush");
    }

    #[test]
    fn a_picture_is_scaled_and_centered() {
        let mut wide = Pixmap::new(2048, 1024).unwrap();
        wide.fill(tiny_skia::Color::from_rgba8(10, 20, 30, 255));
        let image = import_picture(&wide.encode_png().unwrap(), &Document::default()).unwrap();
        let pixels = image.pixels().unwrap();
        assert_eq!((pixels.width(), pixels.height()), (1024, 512));
        assert_eq!((image.x, image.y, image.width, image.height), (0., 0.25, 1., 0.5));
        assert!(import_picture(b"GIF89a...", &Document::default()).unwrap_err().contains("PNG, JPEG or WebP"));
    }
}
