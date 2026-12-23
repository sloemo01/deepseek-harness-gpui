//! Tests of how the vendored GPUI draws text and pictures. Its own test
//! targets are outside this workspace, so they run here.

use std::sync::Arc;

use gpui::{
    Context, Image, ImageFormat, IntoElement, ParentElement, Render, SharedString, Styled,
    StyledText, SvgRenderer, TestAppContext, TextLayout, Window, div, px, size, svg_raster_width,
};

struct Page(TextLayout, SharedString);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let text = StyledText::new(self.1.clone());
        self.0 = text.layout().clone();
        // Layout asks for the narrowest width of a shrinking text, and for its own.
        div().flex().flex_col().child(
            div()
                .flex()
                .items_center()
                .w(px(600.0))
                .child(div().min_w_0().child(text)),
        )
    }
}

#[gpui::test]
fn a_narrow_probe_leaves_the_text_on_its_line(cx: &mut TestAppContext) {
    let text = "Only affects conversation content";
    let (page, cx) = cx.add_window_view(|_, _| Page(TextLayout::default(), text.into()));
    cx.simulate_resize(size(px(800.0), px(400.0)));
    cx.run_until_parked();
    let layout = page.update(cx, |page, _| page.0.clone());
    let first = layout.position_for_index(0).unwrap();
    let last = layout.position_for_index(text.len()).unwrap();
    assert_eq!(first.y, last.y, "one line, not a column of letters");
    assert!(last.x > first.x);
}

#[test]
fn an_svg_is_drawn_from_pixels_of_the_size_it_is_shown_at() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="12"><path d="M0 0h48v12H0z"/></svg>"#;
    let image = Image::from_bytes(ImageFormat::Svg, svg.to_vec());
    assert_eq!(
        svg_raster_width(&image, 48, 96.2),
        Some(96),
        "a small picture gets its own pixels"
    );
    assert_eq!(
        svg_raster_width(&image, 48, 300.0),
        Some(512),
        "wide ones share a step"
    );
    assert_eq!(svg_raster_width(&image, 48, 9000.0), Some(2048));
    assert_eq!(
        svg_raster_width(&image, 48, 48.0),
        None,
        "the natural decode is already right"
    );
    assert_eq!(
        svg_raster_width(&image, 4000, 9000.0),
        None,
        "never below the natural decode"
    );
    assert_eq!(svg_raster_width(&image, 48, 0.0), None);
    let png = Image::from_bytes(ImageFormat::Png, Vec::new());
    assert_eq!(svg_raster_width(&png, 48, 96.0), None);

    let drawn = image
        .rasterize_svg(SvgRenderer::new(Arc::new(())), 96)
        .unwrap();
    assert_eq!((drawn.size(0).width.0, drawn.size(0).height.0), (96, 24));
}
