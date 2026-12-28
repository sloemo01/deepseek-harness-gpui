//! The whale that breaches behind the home page after a click on empty space,
//! drawn in dots and in code lettering by turns.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_brand_official::units::u144a::{
    ATLAS, CANVAS_OPACITY, CodeLayout, Fill, SceneLayout, WHALE_ARTWORK, WhaleAtlas,
    decode_embedded_atlas, playback_frame_at, raster::grayscale,
};
use dsh_ui_prelude::ActiveTheme;
use gpui::{
    AnyElement, App, Bounds, Context, Hsla, Pixels, Point, ShapedLine, TextRun, Window, canvas,
    fill, point, prelude::*, px, size,
};

use super::Hero;

struct Lettering {
    width: f32,
    layout: CodeLayout,
    lines: HashMap<&'static str, ShapedLine>,
}

#[derive(Default)]
struct State {
    atlas: RefCell<Option<WhaleAtlas>>,
    lettering: RefCell<Option<Lettering>>,
    /// What the last playback was drawn with.
    last_fill: Cell<Fill>,
    started: Cell<Option<f64>>,
    failed: Cell<bool>,
    /// Where the controls of the page were drawn.
    controls: RefCell<Vec<Bounds<Pixels>>>,
}

/// State of the home page's decoration. Clones share it.
#[derive(Clone, Default)]
pub(super) struct HomeWhale(Rc<State>);

impl HomeWhale {
    /// Called before the page is drawn, so that only its controls are known.
    pub(super) fn begin_page(&self) {
        self.0.controls.borrow_mut().clear();
    }

    /// Forgets the playback and its pixels once another page is shown.
    pub(super) fn leave_page(&self) {
        if self.0.atlas.take().is_some() {
            self.0.lettering.take();
            self.0.started.set(None);
            self.0.last_fill.set(Fill::default());
        }
    }

    /// Marks its parent, which must be positioned, as a control: clicks on it
    /// don't start a playback.
    pub(super) fn control(&self) -> AnyElement {
        let state = self.0.clone();
        canvas(
            move |bounds, _, _| state.controls.borrow_mut().push(bounds),
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
    }

    fn blank(&self, position: Point<Pixels>) -> bool {
        !self
            .0
            .controls
            .borrow()
            .iter()
            .any(|bounds| bounds.contains(&position))
    }

    /// Starts a playback unless one is running. Returns whether it did.
    fn play(&self) -> bool {
        let state = &self.0;
        if state.failed.get() || state.started.get().is_some() || super::motion::reduced() {
            return false;
        }
        if state.atlas.borrow().is_none() {
            match decode_embedded_atlas() {
                Ok(atlas) => *state.atlas.borrow_mut() = Some(atlas),
                Err(error) => {
                    log::warn!("Home whale animation is unavailable: {error}");
                    state.failed.set(true);
                    return false;
                }
            }
        }
        state.last_fill.set(state.last_fill.get().next());
        state.started.set(Some(crate::platform::date_now()));
        true
    }

    pub(super) fn layer(&self) -> AnyElement {
        let whale = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| whale.paint(bounds, window, cx),
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let state = &self.0;
        let Some(started) = state.started.get() else {
            return;
        };
        let elapsed = Duration::from_secs_f64((crate::platform::date_now() - started).max(0.0) / 1000.0);
        let Some(frame) = playback_frame_at(
            Duration::ZERO,
            elapsed,
            state.last_fill.get(),
            WHALE_ARTWORK,
        ) else {
            state.started.set(None);
            return;
        };
        let atlas = state.atlas.borrow();
        let Some(atlas) = atlas.as_ref() else {
            return;
        };
        let scene = SceneLayout::new(
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
            window.scale_factor(),
        );
        let origin = bounds.origin + point(px(scene.left), px(scene.top));
        let palette = cx.theme().palette;
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            match frame.fill {
                Fill::Pixels => {
                    let ink = Hsla::from(grayscale(palette.alias_label_secondary));
                    let level = WHALE_ARTWORK.active_opacity * frame.fade * 0.8 * CANVAS_OPACITY;
                    let cell = scene.scene_width / ATLAS.width as f32;
                    for y in 0..ATLAS.height {
                        for x in 0..ATLAS.width {
                            let alpha = f32::from(atlas.opacity(frame.index, x, y)) / 255.0;
                            if alpha < 0.015 {
                                continue;
                            }
                            let radius = f32::from(atlas.radius(frame.index, x, y)) / 255.0 * cell;
                            let center = origin
                                + point(px((x as f32 + 0.5) * cell), px((y as f32 + 0.5) * cell));
                            let dot = Bounds::new(
                                center - point(px(radius), px(radius)),
                                size(px(radius * 2.0), px(radius * 2.0)),
                            );
                            window.paint_quad(
                                fill(dot, ink.opacity(alpha * level)).corner_radii(px(radius)),
                            );
                        }
                    }
                }
                Fill::Code => {
                    let ink = Hsla::from(grayscale(palette.alias_label_primary));
                    let level =
                        (WHALE_ARTWORK.active_opacity * 1.5).min(1.0) * frame.fade * CANVAS_OPACITY;
                    let mut lettering = state.lettering.borrow_mut();
                    if lettering
                        .as_ref()
                        .is_none_or(|lettering| lettering.width != scene.scene_width)
                    {
                        *lettering = Some(Lettering::new(scene.scene_width, window, cx));
                    }
                    let Some(lettering) = lettering.as_ref() else {
                        return;
                    };
                    for word in &lettering.layout.words {
                        let line = &lettering.lines[word.text];
                        let baseline =
                            word.y + (f32::from(line.ascent) - f32::from(line.descent)) / 2.0;
                        for run in &line.runs {
                            for glyph in &run.glyphs {
                                let x = word.x + f32::from(glyph.position.x);
                                let alpha = atlas.scaled_opacity(
                                    frame.index,
                                    x + WHALE_ARTWORK.font_size * 0.3,
                                    word.y,
                                    scene.scene_width,
                                    scene.scene_height,
                                ) * word.alpha
                                    * level;
                                if alpha < 0.004 {
                                    continue;
                                }
                                let _ = window.paint_glyph(
                                    origin + point(px(x), px(baseline)),
                                    run.font_id,
                                    glyph.id,
                                    line.font_size,
                                    ink.opacity(alpha),
                                );
                            }
                        }
                    }
                }
            }
        });
    }
}

impl Lettering {
    fn new(width: f32, window: &Window, cx: &App) -> Self {
        let font = gpui::font(cx.theme().typography.code_family.clone());
        let lines: HashMap<_, _> = WHALE_ARTWORK
            .phrases
            .iter()
            .map(|phrase| {
                let run = TextRun {
                    len: phrase.len(),
                    font: font.clone(),
                    color: gpui::black(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(
                    (*phrase).into(),
                    px(WHALE_ARTWORK.font_size),
                    &[run],
                    None,
                );
                (*phrase, line)
            })
            .collect();
        let layout = CodeLayout::new(WHALE_ARTWORK, width, |text| f32::from(lines[text].width));
        Self {
            width,
            layout,
            lines,
        }
    }
}

impl Hero {
    /// A click on the home page that no control took.
    pub(super) fn home_clicked(&mut self, event: &gpui::ClickEvent, cx: &mut Context<Self>) {
        let blank = event.standard_click()
            && !self.workspace_open
            && event
                .mouse_position()
                .is_some_and(|position| self.whale.blank(position));
        if !blank || !self.whale.play() {
            return;
        }
        let whale = self.whale.clone();
        cx.spawn(async move |hero, cx| {
            let interval = Duration::from_secs(1) / WHALE_ARTWORK.frame_rate;
            while whale.0.started.get().is_some() {
                if hero.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                cx.background_executor().timer(interval).await;
            }
        })
        .detach();
        cx.notify();
    }
}
