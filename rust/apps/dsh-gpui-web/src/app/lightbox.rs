//! The preview over the page. A picture comes out of its tile and goes back
//! into it, and the other pictures of the chat or the draft stand in a strip
//! below. [`super::image_viewer`] has its tools.

use std::{collections::HashMap, rc::Rc, sync::Arc, time::Duration};

use dsh_client_ui_core::spring::{Instant, Spring};
use dsh_ui_prelude::{ActiveTheme, IconWeight, components::hairline, icon, metrics::radius};
use gpui::{
    AnyElement, Bounds, Context, FocusHandle, Pixels, RenderImage, SharedString, Window, canvas,
    div, img, point, prelude::*, px, size,
};

use super::{
    Hero,
    attachments::Edited,
    composer_files,
    image_edits::{self, Edits, Task, Wish},
    image_ink::{Drawn, Ink},
    image_viewer::{self, BAR_SPACE, Room, View, Viewer},
    message_images::{self, Loaded, Picture},
    motion, photo, places,
};

/// The scale of the springs, which rest a 200th of a unit from their target.
const WHOLE: f32 = 100.0;
/// Seconds a picture takes between its tile and the middle of the window.
const FLIGHT: f32 = 0.44;
/// Seconds a picture takes between the strip and the middle of the window.
const LIFT: f32 = 0.46;
/// Edge of a picture in the strip, and the distance from one to the next.
const THUMB: f32 = 48.0;
const PITCH: f32 = 56.0;
/// Height the strip adds below the picture.
const STRIP_SPACE: f32 = THUMB + 14.0;
/// Longest wait for the tile a picture goes to.
const LANDING: Duration = Duration::from_millis(400);

/// One picture of the preview.
pub(super) struct Shown {
    /// The tile it came from and goes back to.
    pub(super) place: SharedString,
    pub(super) loaded: Option<Rc<Loaded>>,
    /// How to load it.
    picture: Option<Picture>,
    /// The composer draft it is, if it is one.
    pub(super) draft: Option<uuid::Uuid>,
    /// What was done to the draft's picture, if anything was.
    pub(super) edited: Option<Rc<Edited>>,
    pub(super) ink: Ink,
    pub(super) wish: Wish,
    /// Chosen in the strip.
    pub(super) picked: bool,
    pub(super) view: View,
    /// Whether it goes to a tile that shows everything drawn on it.
    landing: bool,
    /// The picture at full size.
    whole: Option<Arc<RenderImage>>,
    reading: bool,
    /// Between the strip and the middle.
    lift: Spring,
}

impl Shown {
    fn new(place: SharedString, loaded: Option<Rc<Loaded>>, picture: Option<Picture>) -> Self {
        Self {
            place,
            loaded,
            picture,
            draft: None,
            edited: None,
            ink: Ink::default(),
            wish: Wish::default(),
            picked: false,
            landing: false,
            view: View::default(),
            whole: None,
            reading: false,
            lift: Spring::from_duration(0.0, LIFT, 0.0),
        }
    }

    /// Everything that was done to it in the preview.
    pub(super) fn edits(&self, cx: &gpui::App) -> Edits {
        self.ink.edits(self.wish, cx)
    }

    /// Whether the composer does not have what was done to it.
    pub(super) fn changed(&self, cx: &gpui::App) -> bool {
        let edits = self.edits(cx);
        match &self.edited {
            Some(edited) => !edits.same(&edited.edits),
            None => !edits.is_empty(),
        }
    }

    /// Whether marks or lines are on it that its tile does not show.
    fn unsaved(&self) -> bool {
        let drawn = self.ink.drawn();
        match &self.edited {
            Some(edited) => {
                let places = edited.edits.notes.iter().map(|note| note.0);
                drawn.lines != edited.edits.lines || !places.eq(drawn.marks)
            }
            None => !drawn.is_empty(),
        }
    }

    /// Whether it can be edited. Animated images can't.
    pub(super) fn editable(&self) -> bool {
        !self.loaded.as_ref().is_some_and(|loaded| loaded.blob.type_() == "image/gif")
            && !self.picture.as_ref().is_some_and(Picture::animated)
    }

    fn task(&self, index: usize, cx: &gpui::App) -> Task {
        let edits = self.edits(cx);
        let known = self.edited.as_ref().map(|edited| &edited.edits);
        let redrawn = match known {
            Some(known) => !edits.looks_like(known),
            None => self.draft.is_none() || !self.ink.drawn().is_empty(),
        };
        let erased = known.map(|known| known.erased.as_slice()).unwrap_or_default();
        Task {
            index,
            draft: self.draft,
            loaded: self.loaded.clone(),
            picture: self.picture.clone(),
            ink: redrawn.then(|| self.ink.drawn()),
            // A picture that is written anew can have another size.
            erased_anew: redrawn || erased != edits.erased,
            mask: self.edited.as_ref().and_then(|edited| edited.mask),
            edits,
        }
    }

    /// Width and height of the picture.
    pub(super) fn natural(&self) -> (f32, f32) {
        let known = self.loaded.as_ref().map(|loaded| loaded.natural);
        known.or(self.picture.as_ref().and_then(Picture::size)).unwrap_or((1024.0, 1024.0))
    }
}

/// Edits of closed previews that the composer does not have, by the chat and
/// the place of their picture.
pub(super) type KeptEdits = HashMap<(Option<String>, SharedString), Edits>;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Open,
    /// On its way to a tile that is about to be drawn.
    Landing(Instant),
    Closing,
}

/// The open preview.
pub(super) struct Lightbox {
    pub(super) items: Vec<Shown>,
    /// Index of the picture in the middle.
    pub(super) at: usize,
    pub(super) viewer: Viewer,
    pub(super) session: Option<String>,
    stage: Stage,
    /// Between the tile and the middle, for the picture that is shown.
    curtain: Spring,
    /// How far the strip has moved, in pixels.
    strip: Spring,
    /// Between no notes panel and an open one.
    panel: Spring,
    /// The frames of an animated image, once read.
    animation: Option<Arc<RenderImage>>,
    focus: FocusHandle,
    before: Option<FocusHandle>,
}

impl Lightbox {
    pub(super) fn item(&self) -> &Shown {
        &self.items[self.at]
    }

    pub(super) fn item_mut(&mut self) -> &mut Shown {
        &mut self.items[self.at]
    }

    pub(super) fn is_open(&self) -> bool {
        self.stage == Stage::Open
    }

    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// Whether pictures of the strip can be chosen.
    pub(super) fn picks(&self) -> bool {
        self.items.iter().filter(|item| item.editable()).count() > 1
    }

    /// How many pictures of the strip are chosen.
    pub(super) fn picked(&self) -> usize {
        self.items.iter().filter(|item| item.picked).count()
    }

    /// Indices of the pictures that an action applies to: those that are
    /// chosen, or the one in the middle.
    pub(super) fn targets(&self) -> Vec<usize> {
        let picked: Vec<_> = (0..self.items.len()).filter(|at| self.items[*at].picked).collect();
        if picked.is_empty() { vec![self.at] } else { picked }
    }

    /// Indices of the pictures that the composer gets next: those with edits
    /// it does not have, and the chosen ones that are not in it. Without any,
    /// the one in the middle if it is not in the composer.
    pub(super) fn handed(&self, cx: &gpui::App) -> Vec<usize> {
        let goes = |item: &Shown| {
            item.editable() && (item.changed(cx) || item.picked && item.draft.is_none())
        };
        let found: Vec<_> = (0..self.items.len()).filter(|at| goes(&self.items[*at])).collect();
        if found.is_empty() && self.item().editable() && self.item().draft.is_none() {
            return vec![self.at];
        }
        found
    }

    pub(super) fn tasks(&self, cx: &gpui::App) -> Vec<Task> {
        self.handed(cx).into_iter().map(|at| self.items[at].task(at, cx)).collect()
    }

    /// The part of the window the picture is fitted to.
    pub(super) fn room(&self, window: &Window) -> Room {
        let viewport = window.viewport_size();
        let strip = if self.items.len() > 1 { STRIP_SPACE } else { 0.0 };
        Room::new(
            (f32::from(viewport.width), f32::from(viewport.height)),
            self.panel.value() / WHOLE,
            BAR_SPACE + strip,
        )
    }

    /// Move everything on by a frame; whether something still moves.
    fn tick(&mut self) -> bool {
        self.panel.set_target(if self.item().ink.marks.is_empty() { 0.0 } else { WHOLE });
        self.strip.set_target(self.at as f32 * PITCH);
        for (index, item) in self.items.iter_mut().enumerate() {
            item.lift.set_target(if index == self.at { WHOLE } else { 0.0 });
        }
        if motion::reduced() {
            let springs = [&mut self.curtain, &mut self.panel, &mut self.strip];
            for spring in springs.into_iter().chain(self.items.iter_mut().map(|item| &mut item.lift)) {
                spring.snap(spring.target());
            }
        }
        let mut moving = self.curtain.tick();
        moving |= self.panel.tick();
        moving |= self.strip.tick();
        for item in &mut self.items {
            moving |= item.lift.tick();
            moving |= item.view.tick();
        }
        moving
    }

    fn release(&mut self, cx: &mut gpui::App) {
        for item in &mut self.items {
            places::back(&item.place);
            photo::release(&mut item.whole, cx);
        }
        photo::release(&mut self.animation, cx);
    }
}

/// One picture as it is painted in this frame.
struct Sheet {
    picture: Option<Arc<RenderImage>>,
    natural: (f32, f32),
    bounds: Bounds<Pixels>,
    corner: f32,
    opacity: f32,
    /// Strength of its shadow.
    raised: f32,
    ink: Drawn,
    ink_opacity: f32,
    /// Strength of the erased area, which no tile shows.
    tint: f32,
    /// The tile it is on its way from or to, and how far it is from there.
    tile: Option<(SharedString, f32)>,
    /// Whether it goes to its tile even when that is scrolled out of sight.
    follows: bool,
}

fn mix(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

fn between(from: Bounds<Pixels>, to: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let side = |from: Pixels, to: Pixels| px(mix(from.into(), to.into(), t));
    Bounds::new(
        point(side(from.origin.x, to.origin.x), side(from.origin.y, to.origin.y)),
        size(side(from.size.width, to.size.width), side(from.size.height, to.size.height)),
    )
}

impl Sheet {
    fn paint(mut self, blank: gpui::Hsla, shadows: &[gpui::BoxShadow], window: &mut Window) {
        if let Some((tile, way)) = self.tile.take().filter(|(_, way)| *way != 1.0) {
            match places::at(&tile).filter(|place| place.seen || self.follows) {
                Some(place) => {
                    self.bounds = between(place.bounds, self.bounds, way);
                    self.corner = mix(place.corner.into(), self.corner, way);
                }
                // Its tile is not on the page, so it fades where it is.
                None => {
                    let small = size(self.bounds.size.width * 0.92, self.bounds.size.height * 0.92);
                    let small = Bounds::centered_at(self.bounds.center(), small);
                    self.bounds = between(small, self.bounds, way);
                    self.opacity *= way.clamp(0.0, 1.0);
                }
            }
            self.raised *= way.clamp(0.0, 1.0);
        }
        let corner = px(self.corner.max(0.0));
        if self.raised > 0.0 {
            let shadows: Vec<_> = shadows
                .iter()
                .cloned()
                .map(|mut shadow| {
                    shadow.color = shadow.color.opacity(self.raised * self.opacity);
                    shadow
                })
                .collect();
            window.paint_shadows(self.bounds, gpui::Corners::all(corner), &shadows);
        }
        window.paint_quad(gpui::fill(self.bounds, blank.opacity(self.opacity)).corner_radii(corner));
        let Some(picture) = &self.picture else { return };
        photo::paint(picture, self.bounds, corner, self.opacity, window);
        if !self.ink.is_empty() || !self.ink.erased.is_empty() {
            let part = photo::cover(self.natural, self.bounds.size);
            let whole = size(self.bounds.size.width / part.size.width, self.bounds.size.height / part.size.height);
            let origin = self.bounds.origin - point(whole.width * part.origin.x, whole.height * part.origin.y);
            let mask = Some(gpui::ContentMask { bounds: self.bounds });
            let whole = Bounds::new(origin, whole);
            window.with_content_mask(mask, |window| {
                self.ink.paint_erased(whole, self.opacity * self.tint, window);
                self.ink.paint(whole, self.opacity * self.ink_opacity, window)
            });
        }
    }
}

impl Hero {
    /// Open the picture at `place` with the others of the chat beside it.
    pub(super) fn open_picture(
        &mut self,
        place: SharedString,
        loaded: &Rc<Loaded>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chat = message_images::of_chat(&self.turn.lines.borrow());
        let mut items: Vec<_> =
            chat.into_iter().map(|(place, picture)| Shown::new(place, None, Some(picture))).collect();
        let at = items.iter().position(|item| item.place == place).unwrap_or_else(|| {
            items = vec![Shown::new(place, None, None)];
            0
        });
        items[at].loaded = Some(loaded.clone());
        self.open_lightbox(items, at, window, cx);
    }

    /// Open the draft picture `id` with the others of the draft beside it.
    pub(super) fn open_draft(&mut self, id: uuid::Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.turn.attachments.clone();
        // A mask belongs to its picture and is not edited itself.
        let id = image_edits::marked_by(&rows, id).unwrap_or(id);
        let mut items = Vec::new();
        for row in &rows {
            let Some(picture) = Picture::local(row) else { continue };
            if image_edits::marked_by(&rows, row.id).is_some() {
                continue;
            }
            let mut item = Shown::new(composer_files::place(row.id), None, Some(picture));
            item.draft = Some(row.id);
            if let Some(edited) = &row.edited {
                item.loaded = Some(edited.original.clone());
                item.edited = Some(edited.clone());
                item.ink = Ink::restore(&edited.edits, cx);
                item.wish = edited.edits.wish;
            }
            items.push(item);
        }
        let Some(at) = items.iter().position(|item| item.draft == Some(id)) else { return };
        self.open_lightbox(items, at, window, cx);
    }

    fn open_lightbox(
        &mut self,
        mut items: Vec<Shown>,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut before = window.focused(cx);
        if let Some(mut last) = self.lightbox.take() {
            before = last.before.take();
            last.release(cx);
        }
        let session = self.turn.session.clone();
        for item in &mut items {
            let kept = self.kept_edits.remove(&(session.clone(), item.place.clone()));
            if let Some(kept) = kept {
                item.ink = Ink::restore(&kept, cx);
                item.wish = kept.wish;
            }
        }
        let focus = cx.focus_handle();
        items[at].lift.snap(WHOLE);
        places::leave(&items[at].place);
        let mut curtain = Spring::from_duration(0.0, FLIGHT, 0.0);
        curtain.set_target(WHOLE);
        self.lightbox = Some(Lightbox {
            panel: Spring::from_duration(
                if items[at].ink.marks.is_empty() { 0.0 } else { WHOLE },
                0.34,
                0.0,
            ),
            strip: Spring::from_duration(at as f32 * PITCH, LIFT, 0.0),
            items,
            at,
            viewer: Viewer::default(),
            session,
            stage: Stage::Open,
            curtain,
            animation: None,
            focus: focus.clone(),
            before,
        });
        window.focus(&focus);
        self.read_shown(cx);
        self.animate_lightbox(cx);
        window.refresh();
        cx.notify();
    }

    /// Show the picture `step` places along the strip from the current one.
    pub(super) fn step_gallery(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.lightbox.as_ref().and_then(|open| open.at.checked_add_signed(step)) {
            self.show_item(next, window, cx);
        }
    }

    /// The picture in the middle goes down into the strip and another comes up.
    fn show_item(&mut self, next: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| open.is_open()) else { return };
        if next == open.at || next >= open.items.len() || !open.viewer.can_step() {
            return;
        }
        places::back(&open.item().place);
        open.item_mut().view.fit();
        open.at = next;
        open.viewer.stepped();
        places::leave(&open.item().place);
        photo::release(&mut open.animation, cx);
        window.focus(&open.focus);
        self.read_shown(cx);
        self.animate_lightbox(cx);
        window.refresh();
        cx.notify();
    }

    /// Read the pictures in and beside the middle at full size, and let go of
    /// those further away.
    fn read_shown(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut() else { return };
        let at = open.at;
        for (index, item) in open.items.iter_mut().enumerate() {
            if index.abs_diff(at) > 1 {
                if item.lift.value() <= 0.0 {
                    photo::release(&mut item.whole, cx);
                }
                continue;
            }
            let Some(loaded) = item.loaded.clone() else { continue };
            if item.whole.is_some() || std::mem::replace(&mut item.reading, true) {
                continue;
            }
            let place = item.place.clone();
            cx.spawn(async move |hero, cx| {
                let whole = photo::read(&loaded.blob, photo::EDGE).await;
                let _ = hero.update(cx, |hero, cx| {
                    let item = hero.lightbox.as_mut().and_then(|open| {
                        open.items.iter_mut().find(|item| item.place == place)
                    });
                    let mut whole = whole.map(|(picture, _)| picture);
                    match item {
                        Some(item) => {
                            item.reading = false;
                            std::mem::swap(&mut item.whole, &mut whole);
                            cx.notify();
                        }
                        None => {}
                    }
                    photo::release(&mut whole, cx);
                });
            })
            .detach();
        }
    }

    /// Play the open preview when it is an animated image.
    fn animate_lightbox(&mut self, cx: &mut Context<Self>) {
        let Some(loaded) = self.lightbox.as_ref().and_then(|open| open.item().loaded.clone()) else {
            return;
        };
        if loaded.blob.type_() != "image/gif" {
            return;
        }
        cx.spawn(async move |hero, cx| {
            let Ok((bytes, _)) = image_viewer::source(&loaded).await else {
                return;
            };
            let frames = cx
                .background_executor()
                .spawn(async move { super::image_tools::animation(&bytes) })
                .await;
            let _ = hero.update(cx, |hero, cx| {
                if let Some(open) = hero.lightbox.as_mut()
                    && open.item().loaded.as_ref().is_some_and(|now| Rc::ptr_eq(now, &loaded))
                {
                    open.animation = frames.map(Arc::new);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn close_lightbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_lightbox(window, cx);
    }

    /// Close the preview. The picture goes back to its tile, and edits that the
    /// composer does not have wait for the next preview.
    fn leave_lightbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| open.is_open()) else { return };
        open.stage = Stage::Closing;
        open.viewer = Viewer::default();
        photo::release(&mut open.animation, cx);
        places::clear();
        let session = open.session.clone();
        for item in open.items.iter().filter(|item| !item.landing && item.changed(cx)) {
            self.kept_edits.insert((session.clone(), item.place.clone()), item.edits(cx));
        }
        if open.items.iter().any(|item| item.landing) {
            open.stage = Stage::Landing(Instant::now());
        } else {
            open.curtain.set_target(0.0);
        }
        if let Some(before) = open.before.take() {
            window.focus(&before);
        }
        // Every place that is still there is noted in the next frame.
        window.refresh();
        cx.notify();
    }

    /// Close the preview after the draft took the pictures at the given
    /// indices, which go to their `places` in it.
    pub(super) fn land_lightbox(
        &mut self,
        places: Vec<(usize, SharedString)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(open) = self.lightbox.as_mut().filter(|open| open.is_open()) {
            let room = open.room(window);
            for (index, place) in places {
                // Those the strip does not show are in their tiles at once.
                let shown = index == open.at || open.slot(index, &room, window).1 > 0.0;
                let Some(item) = open.items.get_mut(index) else { continue };
                item.landing = true;
                if item.place != place {
                    places::back(&item.place);
                    item.place = place;
                }
                if shown {
                    places::leave(&item.place);
                }
            }
        }
        self.leave_lightbox(window, cx);
    }

    /// How many of all pictures were made ready for the composer so far, or
    /// `None` when that is over.
    pub(super) fn tell_progress(&mut self, done: Option<(usize, usize)>, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut() {
            open.viewer.adding = done;
        }
        cx.notify();
    }

    /// The picture `index` can't be read: show it, and ask nothing of it.
    pub(super) fn refuse_item(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.lightbox.as_mut().and_then(|open| open.items.get_mut(index))
            && item.loaded.is_none()
        {
            item.picked = false;
            item.wish = Wish::default();
            self.show_item(index, window, cx);
        }
    }

    /// End a preview on its way out at once, because the tile it goes to is
    /// about to move.
    pub(super) fn drop_closing_lightbox(&mut self, cx: &mut Context<Self>) {
        if self.lightbox.as_ref().is_some_and(|open| !open.is_open())
            && let Some(mut open) = self.lightbox.take()
        {
            open.release(cx);
            cx.notify();
        }
    }

    /// Move the preview on by a frame; `false` once it is gone.
    fn advance_lightbox(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = self.lightbox.as_mut() else { return false };
        if let Stage::Landing(since) = open.stage
            && (since.elapsed() > LANDING
                || open.items.iter().any(|item| item.landing && places::at(&item.place).is_some()))
        {
            open.stage = Stage::Closing;
            open.curtain.set_target(0.0);
        }
        let moving = open.tick();
        if open.stage == Stage::Closing && open.curtain.resting() {
            if let Some(mut open) = self.lightbox.take() {
                open.release(cx);
            }
            // The tile takes its picture back in this frame.
            window.on_next_frame(|window, _| window.refresh());
            return false;
        }
        if moving || open.stage != Stage::Open {
            window.request_animation_frame();
        }
        // Pictures of the strip that come into sight.
        let session = open.session.clone();
        let reach = (f32::from(window.viewport_size().width) / PITCH / 2.0).ceil() as usize + 1;
        let mut found = false;
        for (index, item) in open.items.iter_mut().enumerate() {
            if item.loaded.is_none()
                && index.abs_diff(open.at) <= reach
                && let Some(picture) = &item.picture
                && let Ok(Some(loaded)) = picture.loaded(session.as_deref(), cx)
            {
                item.loaded = Some(loaded);
                found |= index.abs_diff(open.at) <= 1;
            }
        }
        if found {
            self.read_shown(cx);
            self.animate_lightbox(cx);
        }
        true
    }

    /// What is painted in this frame, from the back to the front.
    fn sheets(&self, window: &Window) -> Vec<Sheet> {
        let Some(open) = self.lightbox.as_ref() else { return Vec::new() };
        let room = open.room(window);
        let way = open.curtain.value() / WHOLE;
        let seen = way.clamp(0.0, 1.0);
        let mut sheets = Vec::new();
        for (index, item) in open.items.iter().enumerate() {
            let lift = (item.lift.value() / WHOLE).clamp(0.0, 1.0);
            let (slot, shown) = open.slot(index, &room, window);
            let current = index == open.at;
            let flies = current || item.landing;
            if lift <= 0.0 && shown <= 0.0 && !current {
                continue;
            }
            let natural = item.natural();
            let frame = room.frame(natural, &item.view, window.scale_factor());
            let corner = if frame.scale > frame.fit * 1.001 { 0.0 } else { radius::LG };
            let single = item.loaded.as_ref().map(|loaded| loaded.single.clone());
            sheets.push((
                lift,
                Sheet {
                    picture: item.whole.clone().filter(|_| lift > 0.0).or(single),
                    natural,
                    bounds: between(slot, frame.bounds(), lift),
                    corner: mix(10.0, corner, lift),
                    opacity: mix(shown, 1.0, lift) * if flies { 1.0 } else { seen },
                    raised: lift,
                    ink: item.ink.drawn(),
                    ink_opacity: if current && !item.landing && item.unsaved() { seen } else { 1.0 },
                    tint: seen,
                    tile: flies.then(|| (item.place.clone(), way)),
                    // The draft's row scrolls to what was added last.
                    follows: current && item.place.starts_with("draft:"),
                },
            ));
        }
        // The strip lies over a magnified picture; of two pictures that change
        // places the one that comes up is in front.
        sheets.sort_by(|(a, _), (b, _)| {
            (*a <= 0.0).cmp(&(*b <= 0.0)).then(a.total_cmp(b))
        });
        sheets.into_iter().map(|(_, sheet)| sheet).collect()
    }

    /// The preview over the page, `None` while there is none.
    pub(super) fn lightbox(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.advance_lightbox(window, cx) {
            return None;
        }
        let sheets = self.sheets(window);
        let open = self.lightbox.as_ref()?;
        let theme = cx.theme();
        let p = theme.palette;
        let shadows = theme.elevation_prominent(p.alias_border_l4);
        let blank = gpui::Hsla::from(p.specific_input_major);
        let way = (open.curtain.value() / WHOLE).clamp(0.0, 1.0);
        let mask = gpui::Hsla::from(p.alias_bg_mask_photo);
        let pictures = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                for sheet in sheets {
                    sheet.paint(blank, &shadows, window);
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        let page = div().absolute().inset_0().bg(mask.opacity(way)).child(pictures);
        if !open.is_open() {
            return Some(page.into_any_element());
        }
        let room = open.room(window);
        let item = open.item();
        let frame = room.frame(item.natural(), &item.view, window.scale_factor());
        let still = way >= 1.0 && item.lift.resting();
        let animation = open.animation.clone().filter(|_| still).map(|frames| {
            img(frames)
                .id("image-lightbox-animation")
                .absolute()
                .left(px(frame.left))
                .top(px(frame.top))
                .w(px(frame.width))
                .h(px(frame.height))
                .rounded(px(if frame.scale > frame.fit { 0.0 } else { radius::LG }))
        });
        let focus = open.focus.clone();
        let panel = open.panel.value() / WHOLE;
        let brush = self.viewer_brush(&frame);
        let stage = self.viewer_stage(cx);
        let strip = self.strip(&room, window, cx);
        let bar = self.viewer_bar(&frame, window, cx);
        let panel = self.viewer_panel(panel, window, cx);
        // Controls come in once the picture is on its way.
        let controls = div()
            .absolute()
            .inset_0()
            .opacity(((way - 0.4) / 0.6).clamp(0.0, 1.0))
            .children(panel)
            .children(strip)
            .children(bar)
            .child(close_button(cx));
        Some(
            page.id("image-lightbox")
                .track_focus(&focus)
                .occlude()
                .on_key_down(cx.listener(Self::lightbox_key))
                .children(animation)
                .child(stage)
                .children(brush)
                .child(controls)
                .into_any_element(),
        )
    }

    fn lightbox_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let writing = self.viewer_note_focused(window, cx);
        match event.keystroke.key.as_str() {
            "escape" if writing => {
                if let Some(open) = self.lightbox.as_ref() {
                    window.focus(&open.focus);
                }
            }
            "escape" if self.viewer_step_back(cx) => {}
            "escape" => self.close_lightbox(window, cx),
            // A stopped key never reaches a text field's input handler, so a
            // focused note keeps its keys.
            _ if writing => return,
            "a" if event.keystroke.modifiers.platform || event.keystroke.modifiers.control => {
                self.pick_all(true, cx)
            }
            "left" => self.step_gallery(-1, window, cx),
            "right" => self.step_gallery(1, window, cx),
            _ => self.viewer_key(&event.keystroke, window, cx),
        }
        cx.stop_propagation();
    }

    /// Choose the picture `index`, or every one from the last choice to it.
    fn pick(&mut self, index: usize, range: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| open.viewer.adding.is_none()) else {
            return;
        };
        if range {
            let from = open.viewer.anchor.unwrap_or(open.at);
            for item in &mut open.items[from.min(index)..=from.max(index)] {
                item.picked = item.editable();
            }
        } else if let Some(item) = open.items.get_mut(index) {
            item.picked = !item.picked && item.editable();
        }
        open.viewer.anchor = Some(index);
        window.focus(&open.focus);
        cx.notify();
    }

    /// Choose every picture of the strip, or none.
    pub(super) fn pick_all(&mut self, all: bool, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut().filter(|open| open.viewer.adding.is_none()) {
            let all = all && open.picks();
            open.viewer.anchor = None;
            for item in &mut open.items {
                item.picked = all && item.editable();
            }
        }
        cx.notify();
    }

    /// The parts of the strip that take clicks; its pictures are painted with
    /// the one in the middle.
    fn strip(&self, room: &Room, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.lightbox.as_ref().filter(|open| open.items.len() > 1) else {
            return Vec::new();
        };
        let (picks, some) = (open.picks(), open.picked() > 0);
        let brand = gpui::Hsla::from(cx.theme().palette.alias_brand_primary);
        let ring = gpui::white();
        (0..open.items.len())
            .filter_map(|index| {
                let (slot, shown) = open.slot(index, room, window);
                if shown <= 0.0 {
                    return None;
                }
                let (item, current) = (&open.items[index], index == open.at);
                let group = SharedString::from(format!("image-strip-{index}"));
                let tick = (picks && item.editable()).then(|| {
                    let fill = if item.picked { brand } else { gpui::black().opacity(0.45) };
                    div()
                        .id(("image-strip-pick", index))
                        .absolute()
                        .top_0()
                        .right_0()
                        // The target is larger than the circle in it.
                        .size(px(21.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(!some && !current, |tick| {
                            tick.opacity(0.0).group_hover(group.clone(), |tick| tick.opacity(1.0))
                        })
                        .child(
                            div()
                                .size(px(16.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border(px(1.0))
                                .border_color(gpui::white().opacity(if item.picked { 1.0 } else { 0.8 }))
                                .bg(fill)
                                .when(item.picked, |tick| {
                                    tick.child(
                                        icon("check-outline")
                                            .weight(IconWeight::Medium)
                                            .size(10.0)
                                            .color(cx.theme().palette.specific_input_major),
                                    )
                                }),
                        )
                        .cursor_pointer()
                        .on_click(cx.listener(move |hero, event: &gpui::ClickEvent, window, cx| {
                            cx.stop_propagation();
                            hero.pick(index, event.modifiers().shift, window, cx);
                        }))
                });
                let border = if item.picked {
                    brand
                } else {
                    ring.opacity(if current { 0.4 } else { 0.16 })
                };
                let seat = div()
                    .id(("image-strip", index))
                    .group(group)
                    .absolute()
                    .left(slot.left())
                    .top(slot.top())
                    .w(slot.size.width)
                    .h(slot.size.height)
                    .opacity(shown)
                    .rounded(px(10.0))
                    .border(if item.picked { px(2.0) } else { hairline() })
                    .border_color(border)
                    .occlude()
                    .when(!current, |seat| {
                        seat.cursor_pointer()
                            .when(!item.picked, |seat| {
                                seat.hover(|seat| seat.border_color(ring.opacity(0.7)))
                            })
                    })
                    .on_click(cx.listener(move |hero, event: &gpui::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        let keys = event.modifiers();
                        if picks && (keys.platform || keys.control || keys.shift) {
                            hero.pick(index, keys.shift, window, cx);
                        } else {
                            hero.show_item(index, window, cx);
                        }
                    }))
                    .children(image_viewer::badge(item))
                    .children(tick);
                Some(seat.into_any_element())
            })
            .collect()
    }
}

impl Lightbox {
    /// Where the picture `index` stands in the strip, and how much of it shows.
    fn slot(&self, index: usize, room: &Room, window: &Window) -> (Bounds<Pixels>, f32) {
        let away = index as f32 * PITCH - self.strip.value();
        let center = point(
            px(room.center.0 + away),
            window.viewport_size().height - px(BAR_SPACE - 10.0 + THUMB / 2.0),
        );
        let shown = ((room.size.0 / 2.0 - away.abs()) / PITCH).clamp(0.0, 1.0);
        (Bounds::centered_at(center, size(px(THUMB), px(THUMB))), shown)
    }
}

fn close_button(cx: &mut Context<Hero>) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .id("image-lightbox-close")
        .absolute()
        .top(px(20.0))
        .right(px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .size(px(36.0))
        .rounded_full()
        .border(hairline())
        .border_color(p.alias_border_l2_darkmode_thin)
        .bg(p.specific_input_major)
        .cursor_pointer()
        .occlude()
        .hover(|button| button.bg(p.alias_interactive_bg_hover_solid))
        .on_click(cx.listener(|hero, _, window, cx| {
            cx.stop_propagation();
            hero.close_lightbox(window, cx);
        }))
        .child(icon("close-outline").size(18.0).color(p.alias_label_primary))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_moves_between_two_places() {
        let place = |x: f32, width: f32| Bounds::new(point(px(x), px(0.0)), size(px(width), px(10.0)));
        assert_eq!(between(place(0.0, 10.0), place(100.0, 30.0), 0.0), place(0.0, 10.0));
        assert_eq!(between(place(0.0, 10.0), place(100.0, 30.0), 0.5), place(50.0, 20.0));
        assert_eq!(between(place(0.0, 10.0), place(100.0, 30.0), 1.0), place(100.0, 30.0));
    }
}
