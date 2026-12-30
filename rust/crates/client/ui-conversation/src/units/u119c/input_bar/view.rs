//! Draws a suggestion: the text with its glow, and the key after its last word.
//! The renderer has no elements inside a text, so one element measures both.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dsh_ui_prelude::gpui::{
    AnyElement, App, AvailableSpace, Bounds, BoxShadow, Corners, Element, ElementId,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Point, Rgba, SharedString,
    StyledText, TextAlign, TextLayout, TextStyle, Window, WrappedLine, canvas, div, point,
    prelude::*, px, size,
};

use super::arrival::{Colors, Look, alpha};

/// The room above the text, as the draft has it.
const TOP: f32 = 4.0;
/// Between the last word and the key.
const GAP: f32 = 8.0;
pub(super) const KEY_HEIGHT: f32 = 18.0;

/// Where the lines and the key were laid out.
#[derive(Default)]
pub(super) struct Places {
    pub lines: Vec<Bounds<Pixels>>,
    pub key: Option<Bounds<Pixels>>,
}

pub(super) struct SuggestionText {
    pub text: SharedString,
    pub outgoing: Option<(SharedString, f32)>,
    /// The key and its size at full scale and as drawn now.
    pub key: AnyElement,
    pub key_width: f32,
    pub key_scale: f32,
    pub look: Look,
    pub rest: Rgba,
    pub light: Rgba,
    pub blue: Rgba,
    pub near: f32,
    pub far: f32,
    /// The height it grows from, and whether the text is the draft by now,
    /// which leaves the key no line of its own.
    pub from: f32,
    pub accepted: bool,
    /// The height of the empty box.
    pub min: f32,
    pub height: Rc<Cell<f32>>,
    pub places: Rc<RefCell<Places>>,
}

pub(super) struct Laid {
    painted: Vec<AnyElement>,
}

fn shape(
    text: &SharedString,
    style: &TextStyle,
    color: Option<Rgba>,
    wrap: Option<Pixels>,
    window: &Window,
) -> Vec<WrappedLine> {
    let mut run = style.to_run(text.len());
    if let Some(color) = color {
        run.color = color.into();
    }
    let font_size = style.font_size.to_pixels(window.rem_size());
    window
        .text_system()
        .shape_text(text.clone(), font_size, &[run], wrap, None)
        .map(|lines| lines.into_iter().collect())
        .unwrap_or_default()
}

fn line_height(style: &TextStyle, window: &Window) -> Pixels {
    let font_size = style.font_size.to_pixels(window.rem_size());
    style
        .line_height
        .to_pixels(font_size.into(), window.rem_size())
}

/// The height of the lines, where the last one ends, and the widest one.
fn measure(lines: &[WrappedLine], line_height: Pixels) -> (Pixels, Point<Pixels>, Pixels) {
    let (mut height, mut end, mut width) = (px(0.0), point(px(0.0), px(0.0)), px(0.0));
    for line in lines {
        let extent = line.size(line_height);
        if let Some(place) = line.position_for_index(line.len(), line_height) {
            end = point(place.x, height + place.y);
        }
        height += extent.height;
        width = width.max(extent.width);
    }
    (height, end, width)
}

/// The text painted once for each offset, all of it at one opacity, which also
/// holds for the emoji.
fn painted(
    text: SharedString,
    style: TextStyle,
    color: Rgba,
    offsets: Vec<Point<Pixels>>,
    opacity: f32,
) -> AnyElement {
    div()
        .size_full()
        .opacity(opacity)
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| {
                    let lines = shape(&text, &style, Some(color), Some(bounds.size.width), window);
                    let line_height = line_height(&style, window);
                    for offset in &offsets {
                        let mut origin = bounds.origin + *offset;
                        for line in &lines {
                            // A glyph that cannot be drawn is missed in the text itself too.
                            let _ =
                                line.paint(origin, line_height, TextAlign::Left, None, window, cx);
                            origin.y += line.size(line_height).height;
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn ring(radius: f32) -> Vec<Point<Pixels>> {
    (0..8)
        .map(|step| {
            let angle = step as f32 * std::f32::consts::FRAC_PI_4;
            point(px(radius * angle.cos()), px(radius * angle.sin()))
        })
        .collect()
}

impl IntoElement for SuggestionText {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for SuggestionText {
    type RequestLayoutState = TextStyle;
    type PrepaintState = Laid;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, TextStyle) {
        let style = window.text_style();
        let (text, measured) = (self.text.clone(), style.clone());
        let (key_width, from, grow, accepted) =
            (self.key_width, self.from, self.look.grow, self.accepted);
        let min = px(self.min);
        let shown = self.height.clone();
        let layout = window.request_measured_layout(
            Default::default(),
            move |known, available, window, _| {
                let wrap = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });
                let lines = shape(&text, &measured, None, wrap, window);
                let line_height = line_height(&measured, window);
                let (height, end, widest) = measure(&lines, line_height);
                let width = wrap.unwrap_or(widest + px(GAP + key_width));
                let own_line = !accepted && end.x + px(GAP + key_width) > width + px(0.5);
                let to = (px(TOP) + height + if own_line { line_height } else { px(0.0) }).max(min);
                let height = px(from) + (to - px(from)) * grow;
                shown.set(f32::from(height));
                size(width, height)
            },
        );
        (layout, style)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut TextStyle,
        window: &mut Window,
        cx: &mut App,
    ) -> Laid {
        let wrap = bounds.size.width;
        let lines = shape(&self.text, style, None, Some(wrap), window);
        let line_height = line_height(style, window);
        let (height, end, _) = measure(&lines, line_height);
        let origin = bounds.origin + point(px(0.0), px(TOP + self.look.rise));
        let room = size(
            AvailableSpace::Definite(wrap),
            AvailableSpace::Definite(height),
        );
        let mut painted_first: Vec<AnyElement> = Vec::new();
        if self.look.glow > 0.0 {
            for (radius, strength) in [(1.5, self.near), (3.0, self.far)] {
                painted_first.push(painted(
                    self.text.clone(),
                    style.clone(),
                    self.blue,
                    ring(radius),
                    strength * self.look.glow,
                ));
            }
        }
        if let Some((old, opacity)) = self.outgoing.clone() {
            painted_first.push(painted(
                old,
                style.clone(),
                self.rest,
                vec![point(px(0.0), px(0.0))],
                opacity,
            ));
        }
        let mut text = StyledText::new(self.text.clone());
        if let Some(offset) = self.look.light {
            text = text.with_glyph_highlight(self.light.into(), offset);
        }
        let layout: TextLayout = text.layout().clone();
        painted_first.push(
            div()
                .w_full()
                .text_color(self.rest)
                .opacity(self.look.text)
                .child(text)
                .into_any_element(),
        );
        for element in &mut painted_first {
            element.prepaint_as_root(origin, room, window, cx);
        }

        let key_width = px(self.key_width);
        let own_line = end.x + px(GAP) + key_width > wrap + px(0.5);
        let at = if own_line {
            point(px(0.0), end.y + line_height)
        } else {
            point(end.x + px(GAP), end.y)
        };
        let drawn = size(key_width * self.key_scale, px(KEY_HEIGHT * self.key_scale));
        let key = origin
            + at
            + point(
                (key_width - drawn.width) / 2.0,
                (line_height - drawn.height) / 2.0,
            );
        self.key.prepaint_as_root(
            key,
            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
            window,
            cx,
        );
        let mut places = self.places.borrow_mut();
        places.lines = layout.range_bounds(0..self.text.len());
        places.key = Some(Bounds {
            origin: key,
            size: drawn,
        });
        Laid {
            painted: painted_first,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut TextStyle,
        laid: &mut Laid,
        window: &mut Window,
        cx: &mut App,
    ) {
        for element in &mut laid.painted {
            element.paint(window, cx);
        }
        self.key.paint(window, cx);
    }
}

fn shadow(color: Rgba, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color: color.into(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(blur),
        spread_radius: px(spread),
    }
}

/// The blue around the message box, `shown` from 0 to 1.
pub(super) fn halo(colors: &Colors, shown: f32) -> [BoxShadow; 2] {
    [
        shadow(alpha(colors.blue, 0.55 * shown), 0.0, 1.0),
        shadow(alpha(colors.blue, 0.34 * shown), 26.0, 2.0),
    ]
}

/// The light behind each line and around the key. The message box draws it,
/// since the scroll area of the text would cut it off with a hard edge.
pub(super) fn backlight(places: Rc<RefCell<Places>>, colors: &Colors, look: Look) -> AnyElement {
    let line = alpha(colors.blue, colors.band * look.glow);
    let key = alpha(colors.blue, 0.26 * look.key);
    canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            let places = places.borrow();
            for bounds in &places.lines {
                let bar = Bounds {
                    origin: point(bounds.origin.x + px(4.0), bounds.center().y - px(4.0)),
                    size: size((bounds.size.width - px(8.0)).max(px(4.0)), px(8.0)),
                };
                let corners = Corners::all(px(4.0));
                // The renderer fills the middle of a shadow too, so a bar on top of it would show its edges.
                window.paint_shadows(bar, corners, &[shadow(line, 14.0, 5.0)]);
            }
            if let Some(bounds) = places.key {
                window.paint_shadows(bounds, Corners::all(px(6.0)), &[shadow(key, 10.0, 0.0)]);
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
