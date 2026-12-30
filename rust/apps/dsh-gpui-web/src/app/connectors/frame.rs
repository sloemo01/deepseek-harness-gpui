//! A connector's or plugin's wide picture made 16:9, the shape of the page's stage.

use std::borrow::Cow;

/// The value of `name` in the tag `tag`.
fn value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

/// A picture wider than 16:9 with a rectangle that fills it gets more of that
/// colour above and below. Any other picture stays as it is.
pub(in crate::app) fn sixteen_by_nine(svg: &str) -> Cow<'_, str> {
    framed(svg).map_or(Cow::Borrowed(svg), Cow::Owned)
}

fn framed(svg: &str) -> Option<String> {
    let start = svg.find("<svg")?;
    let end = start + svg[start..].find('>')?;
    let root = &svg[start..end];
    let mut view = value(root, "viewBox")?.split_ascii_whitespace().map(str::parse::<f32>);
    let (Some(Ok(x)), Some(Ok(y)), Some(Ok(width)), Some(Ok(height))) =
        (view.next(), view.next(), view.next(), view.next())
    else {
        return None;
    };
    let tall = width * 9.0 / 16.0;
    if x != 0.0 || y != 0.0 || height <= 0.0 || tall - height < 1.0 {
        return None;
    }
    // The background: the first rectangle that fills the picture with a colour.
    let fill = svg[end..].match_indices("<rect").find_map(|(at, _)| {
        let rect = &svg[end + at..];
        let rect = &rect[..rect.find('>')?];
        let full = |name: &str| value(rect, name).and_then(|value| value.parse::<f32>().ok());
        if full("width") != Some(width) || full("height") != Some(height) {
            return None;
        }
        value(rect, "fill")
    })?;
    let top = (tall - height) / 2.0;
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{tall}" viewBox="0 0 {width} {tall}"><rect width="{width}" height="{tall}" fill="{fill}"/><svg x="0" y="{top}"{}</svg>"#,
        &svg[start + "<svg".len()..],
    ))
}

#[cfg(test)]
mod tests {
    use super::sixteen_by_nine;

    #[test]
    fn a_wide_picture_is_filled_up_to_sixteen_by_nine() {
        let svg = r##"<svg xmlns="x" width="640" height="300" viewBox="0 0 640 300"><rect width="640" height="300" fill="#F5F6FC"/></svg>"##;
        let framed = sixteen_by_nine(svg);
        assert!(framed.contains(r#"viewBox="0 0 640 360""#), "{framed}");
        assert!(
            framed.contains(r##"<rect width="640" height="360" fill="#F5F6FC"/>"##),
            "{framed}"
        );
        assert!(framed.contains(r#"<svg x="0" y="30" xmlns="x""#), "{framed}");
        let done = framed.into_owned();
        assert_eq!(sixteen_by_nine(&done), done, "a 16:9 picture stays");
        let bare = r#"<svg viewBox="0 0 640 300"><path/></svg>"#;
        assert_eq!(sixteen_by_nine(bare), bare, "no colour to fill with");
    }

    #[test]
    fn every_connector_picture_fills_the_stage() {
        for connector in &super::super::CONNECTORS {
            for bytes in [connector.preview, connector.preview_zh] {
                let svg = std::str::from_utf8(bytes).unwrap();
                assert!(
                    sixteen_by_nine(svg).contains(r#"viewBox="0 0 640 360""#),
                    "{}",
                    connector.id
                );
            }
        }
    }
}
