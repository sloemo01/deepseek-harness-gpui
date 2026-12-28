//! Pictures that are drawn at any size and place, also between device pixels.

use std::sync::Arc;

use gpui::{
    App, Bounds, Canvas, Corners, Div, ParentElement, Pixels, RenderImage, SharedString, Styled, Window,
    canvas, div, point, px, size,
};

use super::places;

/// Longest edge, in pixels, of a picture kept for a full-size view.
pub(super) const EDGE: f32 = 4096.0;

/// The middle part of a `picture` that fills `place`, in fractions of it.
pub(super) fn cover(picture: (f32, f32), place: gpui::Size<Pixels>) -> Bounds<f32> {
    let wanted = f32::from(place.width) / f32::from(place.height).max(f32::EPSILON);
    let ratio = picture.0 / picture.1.max(f32::EPSILON);
    let (width, height) = if wanted > ratio {
        (1.0, ratio / wanted)
    } else {
        (wanted / ratio.max(f32::EPSILON), 1.0)
    };
    Bounds { origin: point((1.0 - width) / 2.0, (1.0 - height) / 2.0), size: size(width, height) }
}

/// Paint `picture` over `bounds`, cropped to its shape.
pub(super) fn paint(
    picture: &Arc<RenderImage>,
    bounds: Bounds<Pixels>,
    corner: Pixels,
    opacity: f32,
    window: &mut Window,
) {
    let natural = picture.size(0);
    let source = cover((natural.width.0 as f32, natural.height.0 as f32), bounds.size);
    let corner = corner.min(bounds.size.width / 2.0).min(bounds.size.height / 2.0);
    if let Err(error) =
        window.paint_picture(bounds, source, Corners::all(corner), picture, 0, opacity)
    {
        log::warn!("picture: {error:#}");
    }
}

/// `picture` as an element, cropped to the shape it is laid out in.
pub(super) fn photo(picture: &Arc<RenderImage>, corner: f32) -> Canvas<()> {
    let picture = picture.clone();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint(&picture, bounds, px(corner), 1.0, window),
    )
    .size_full()
}

/// `picture` over its whole parent, which is the place `key`. The place stays
/// empty while its picture is elsewhere.
pub(super) fn tile(key: &SharedString, picture: &Arc<RenderImage>, corner: f32) -> Div {
    let (picture, place) = (picture.clone(), key.clone());
    div().absolute().inset_0().child(places::note(key.clone(), corner)).child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                if !places::left(&place) {
                    paint(&picture, bounds, px(corner), 1.0, window);
                }
            },
        )
        .size_full(),
    )
}

/// The whole picture in `blob`, reduced when a side is longer than `edge`, and
/// its size before that.
pub(super) async fn read(blob: &crate::platform::Blob, edge: f32) -> Option<(Arc<RenderImage>, (f32, f32))> {
    let (mut drawn, natural) = super::attachments::decode(blob, move |width, height| {
        let scale = (f64::from(edge) / width.max(height)).min(1.0);
        let side = |length: f64| (length * scale).round().max(1.0);
        vec![((0.0, 0.0, width, height), (side(width), side(height)))]
    })
    .await?;
    Some((drawn.pop()?, natural))
}

/// Release the texture of `picture`.
pub(super) fn release(picture: &mut Option<Arc<RenderImage>>, cx: &mut App) {
    if let Some(picture) = picture.take() {
        cx.drop_image(picture, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crop_fills_the_place_and_stays_in_the_middle() {
        let square = cover((200.0, 100.0), size(px(50.0), px(50.0)));
        assert_eq!(square, Bounds { origin: point(0.25, 0.0), size: size(0.5, 1.0) });
        let same = cover((200.0, 100.0), size(px(20.0), px(10.0)));
        assert_eq!(same, Bounds { origin: point(0.0, 0.0), size: size(1.0, 1.0) });
        let wide = cover((100.0, 100.0), size(px(40.0), px(10.0)));
        assert_eq!(wide, Bounds { origin: point(0.0, 0.375), size: size(1.0, 0.25) });
    }
}
