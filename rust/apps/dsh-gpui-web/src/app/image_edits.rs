//! What the composer is asked to do with the pictures of a draft: the words of
//! the instruction, and handing any number of edited pictures over at once.

use std::{rc::Rc, time::Duration};

use dsh_ui_prelude::Localize;
use gpui::{App, Context, SharedString, WeakEntity, Window};

use super::{
    Hero,
    attachments::{Attachment, Edited, Upload, is_image},
    codex::t,
    composer_files,
    image_ink::{self, Drawn, Line},
    image_tools::{self, Stroke},
    image_viewer::{numbered, renamed, source, with_ending},
    message_images::{self, Loaded, Picture},
    photo,
};

const NS: &str = "conversation";
/// Longest wait for the image limits of a chat that is being created.
const SETTLE: Duration = Duration::from_secs(8);
/// Time between two looks at something that is on its way.
const STEP: Duration = Duration::from_millis(50);

/// What is asked for besides what is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Wish {
    pub(super) background: bool,
    /// The aspect ratio to change to.
    pub(super) ratio: Option<&'static str>,
}

impl Wish {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Everything that was done to a picture.
#[derive(Clone, Debug, Default)]
pub(super) struct Edits {
    /// Places and texts of the numbered marks.
    pub(super) notes: Vec<((f32, f32), String)>,
    pub(super) lines: Vec<Line>,
    /// The area to remove.
    pub(super) erased: Vec<Stroke>,
    /// The order the marks, lines and strokes were made in.
    pub(super) made: Vec<image_ink::Made>,
    pub(super) wish: Wish,
}

impl Edits {
    /// Whether nothing was done to the picture.
    pub(super) fn is_empty(&self) -> bool {
        !self.drawn() && self.erased.is_empty() && self.wish.is_empty()
    }

    /// Whether marks or lines belong on the picture.
    fn drawn(&self) -> bool {
        !self.notes.is_empty() || !self.lines.is_empty()
    }

    /// Whether both ask for the same, in whatever order it was done.
    pub(super) fn same(&self, other: &Self) -> bool {
        self.wish == other.wish
            && self.erased == other.erased
            && self.notes == other.notes
            && self.lines == other.lines
    }

    /// Whether the marks and lines look the same.
    pub(super) fn looks_like(&self, other: &Self) -> bool {
        self.lines == other.lines
            && self.notes.iter().map(|note| note.0).eq(other.notes.iter().map(|note| note.0))
    }
}

/// One image of the draft, as the instruction sees it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Asked {
    /// The notes with the numbers of their marks.
    notes: Vec<String>,
    /// Whether marks or lines are on the image.
    drawn: bool,
    /// The number of the image that marks an area to remove.
    mask: Option<usize>,
    wish: Wish,
}

/// The sentences of the instruction.
struct Words {
    /// For a lone image.
    intro: String,
    background: String,
    erase: String,
    /// For images that are named by their number.
    rules: String,
    marks: String,
    image: String,
    images: String,
    background_of: String,
    erase_of: String,
    /// For an image that only has lines.
    lines_of: String,
    ratio: String,
}

impl Words {
    fn new(cx: &App) -> Self {
        let own = |key: &str| cx.t(NS, key).to_string();
        Self {
            intro: own("native.imageViewer.editIntro"),
            background: t(cx, "imageRemoveBackgroundPrompt").to_owned(),
            erase: t(cx, "imageErasePrompt").to_owned(),
            rules: own("native.imageViewer.editRules"),
            marks: own("native.imageViewer.editMarks"),
            image: own("native.imageViewer.editImage"),
            images: own("native.imageViewer.editImages"),
            background_of: own("native.imageViewer.editBackground"),
            erase_of: own("native.imageViewer.editErase"),
            lines_of: own("native.imageViewer.editLines"),
            ratio: t(cx, "imageResizePrompt").to_owned(),
        }
    }

    /// The instruction for the images of a message in their order, `None` for
    /// one that nothing is asked of. Empty when nothing is asked at all.
    fn instruction(&self, images: &[Option<Asked>]) -> String {
        let ratio = |wish: &Wish| wish.ratio.map(|ratio| self.ratio.replace("{aspectRatio}", ratio));
        // The only image, perhaps with its mask behind it.
        if let Some(Some(only)) = images.first()
            && images.len() == 1 + usize::from(only.mask == Some(2))
        {
            let mut parts = Vec::new();
            if !only.notes.is_empty() {
                parts.push(format!("{}\n{}", self.intro, only.notes.join("\n")));
            } else if only.drawn && (only.mask.is_some() || !only.wish.is_empty()) {
                parts.push(self.marks.clone());
            }
            parts.extend(only.wish.background.then(|| self.background.clone()));
            parts.extend(only.mask.map(|_| self.erase.clone()));
            parts.extend(ratio(&only.wish));
            return parts.join("\n");
        }
        let quiet = |asked: &Asked| {
            asked.notes.is_empty() && asked.mask.is_none() && asked.wish.is_empty()
        };
        if images.iter().flatten().all(quiet) {
            return String::new();
        }
        // Images with the same task share one entry.
        let mut tasks: Vec<(Vec<usize>, Vec<String>, bool)> = Vec::new();
        for (index, asked) in images.iter().enumerate() {
            let Some(asked) = asked else { continue };
            let noted = !asked.notes.is_empty();
            let mut lines = asked.notes.clone();
            lines.extend(asked.wish.background.then(|| self.background_of.clone()));
            lines.extend(
                asked.mask.map(|mask| self.erase_of.replace("{number}", &mask.to_string())),
            );
            lines.extend(ratio(&asked.wish));
            lines.extend((asked.drawn && quiet(asked)).then(|| self.lines_of.clone()));
            if lines.is_empty() {
                continue;
            }
            match tasks.iter_mut().find(|(_, known, _)| !noted && *known == lines) {
                Some((numbers, ..)) => numbers.push(index + 1),
                None => tasks.push((vec![index + 1], lines, noted)),
            }
        }
        let mut text = self.rules.clone();
        if images.iter().flatten().any(|asked| asked.drawn) {
            text = format!("{text}\n{}", self.marks);
        }
        for (numbers, lines, noted) in tasks {
            let name = if numbers.len() == 1 { &self.image } else { &self.images };
            let name = name.replace("{numbers}", &listed(&numbers));
            let gap = if noted || lines.len() > 1 { "\n" } else { " " };
            text = format!("{text}\n\n{name}{gap}{}", lines.join("\n"));
        }
        text
    }
}

/// Ascending `numbers` as a list, where three or more in a row are a range.
fn listed(numbers: &[usize]) -> String {
    let runs = numbers.chunk_by(|one, next| one + 1 == *next);
    let parts = runs.flat_map(|run| match run {
        [first, _, .., last] => vec![format!("{first}–{last}")],
        run => run.iter().map(usize::to_string).collect(),
    });
    parts.collect::<Vec<_>>().join(", ")
}

/// `text` with the instruction `after` where it had `before`. Of a `before`
/// that was partly rewritten, the paragraphs that are still there are renewed.
/// `None` when nothing of it is.
fn renewed(text: &str, before: &str, after: &str) -> Option<String> {
    if before.is_empty() {
        return None;
    }
    if let Some(at) = text.find(before) {
        let next = format!("{}{after}{}", &text[..at], &text[at + before.len()..]);
        return Some(if after.is_empty() { next.trim().to_owned() } else { next });
    }
    let old: Vec<_> = before.split("\n\n").collect();
    let mut new: Vec<_> = after.split("\n\n").map(str::to_owned).collect();
    if old.len() != new.len() {
        // The first paragraph is for all images, the others for some of them.
        let rest = new.split_off(1.min(new.len())).join("\n\n");
        new.push(rest);
        new.resize(old.len().max(2), String::new());
    }
    // All places are looked up before anything changes: a new paragraph can
    // read like the old one after it.
    let mut places: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (old, new) in old.into_iter().zip(new) {
        let mut spots = text.match_indices(old).map(|(at, _)| at..at + old.len());
        let free = |spot: &std::ops::Range<usize>| {
            places.iter().all(|(taken, _)| taken.end <= spot.start || spot.end <= taken.start)
        };
        if let Some(spot) = spots.find(free) {
            places.push((spot, new));
        }
    }
    if places.is_empty() {
        return None;
    }
    places.sort_by_key(|(place, _)| std::cmp::Reverse(place.start));
    let mut next = text.to_owned();
    for (place, new) in places {
        next.replace_range(place, &new);
    }
    Some(if after.is_empty() { next.trim().to_owned() } else { next })
}

/// The instruction that belongs to the draft's files.
fn instruction(rows: &[Attachment], cx: &App) -> String {
    let images: Vec<_> = rows.iter().filter(|row| is_image(&row.file.type_())).collect();
    let asked: Vec<_> = images
        .iter()
        .map(|row| {
            let edited = row.edited.as_ref()?;
            Some(Asked {
                notes: numbered(&edited.edits.notes),
                drawn: edited.edits.drawn(),
                mask: edited
                    .mask
                    .and_then(|mask| images.iter().position(|row| row.id == mask))
                    .map(|index| index + 1),
                wish: edited.edits.wish,
            })
        })
        .collect();
    if asked.iter().all(Option::is_none) {
        return String::new();
    }
    Words::new(cx).instruction(&asked)
}

/// The picture whose erased area the file `id` marks.
pub(super) fn marked_by(rows: &[Attachment], id: uuid::Uuid) -> Option<uuid::Uuid> {
    let owner = |row: &&Attachment| row.edited.as_ref().is_some_and(|edited| edited.mask == Some(id));
    rows.iter().find(owner).map(|row| row.id)
}

/// Take the file `id` out of `rows`. The mask of a picture goes with it, and a
/// picture whose mask goes keeps its other edits.
fn take_out(rows: &mut Vec<Attachment>, id: uuid::Uuid) {
    let mask = rows
        .iter()
        .find(|row| row.id == id)
        .and_then(|row| row.edited.as_ref()?.mask);
    if let Some(owner) = marked_by(rows, id)
        && let Some(row) = rows.iter_mut().find(|row| row.id == owner)
        && let Some(edited) = &row.edited
    {
        let mut left = Edited { mask: None, ..(**edited).clone() };
        left.edits.erased.clear();
        left.edits.made.retain(|made| !matches!(made, image_ink::Made::Erased));
        row.edited = (!left.edits.is_empty()).then(|| Rc::new(left));
    }
    rows.retain(|row| row.id != id && Some(row.id) != mask);
}

/// A picture of the preview that goes to the composer.
pub(super) struct Task {
    /// Its index in the preview.
    pub(super) index: usize,
    pub(super) draft: Option<uuid::Uuid>,
    /// The picture without its edits, `None` while it was not needed yet.
    pub(super) loaded: Option<Rc<Loaded>>,
    /// How to load it.
    pub(super) picture: Option<Picture>,
    /// Marks and lines to put on the picture, `None` when the draft's file has
    /// them already.
    pub(super) ink: Option<Drawn>,
    /// Whether the mask the draft has no longer fits.
    pub(super) erased_anew: bool,
    /// The mask the draft has.
    pub(super) mask: Option<uuid::Uuid>,
    pub(super) edits: Edits,
}

/// The files that were made for a [`Task`].
struct Made {
    index: usize,
    draft: Option<uuid::Uuid>,
    picture: Option<(crate::platform::File, Loaded)>,
    mask: Option<crate::platform::File>,
    erased_anew: bool,
    edited: Edited,
}

/// Width and height of the picture as the composer gets it.
fn sent_size(loaded: &Loaded, drawn: bool) -> (u32, u32) {
    let original = loaded.about.original.as_ref().map(|(_, original)| original);
    let edge = |key: &str, natural: f32| {
        original
            .and_then(|original| original[key].as_u64()?.try_into().ok())
            .unwrap_or(natural as u32)
    };
    let size = (edge("width", loaded.natural.0), edge("height", loaded.natural.1));
    if drawn { image_ink::finished_size(size, photo::EDGE as u32) } else { size }
}

/// Wait until `picture` is loaded.
async fn load(
    hero: &WeakEntity<Hero>,
    picture: &Picture,
    session: Option<&str>,
    cx: &gpui::AsyncApp,
) -> Option<Rc<Loaded>> {
    loop {
        if let Some(loaded) = hero.read_with(cx, |_, cx| picture.loaded(session, cx)).ok()?.ok()? {
            return Some(loaded);
        }
        cx.background_executor().timer(STEP).await;
    }
}

/// Wait until the draft knows the image limits of its chat, which is created
/// for that; `false` when it takes too long.
async fn limits_known(hero: &WeakEntity<Hero>, cx: &mut gpui::AsyncWindowContext) -> bool {
    for _ in 0..SETTLE.as_millis() / STEP.as_millis() {
        let known = hero.update_in(cx, |hero, window, cx| {
            let known = hero.turn.limits_settled() || !hero.accepts_files();
            if !known {
                hero.ensure_composer_session(window, cx);
            }
            known
        });
        if known.unwrap_or(true) {
            return true;
        }
        cx.background_executor().timer(STEP).await;
    }
    false
}

async fn mask(
    loaded: &Loaded,
    edits: &Edits,
    cx: &gpui::AsyncApp,
) -> Option<crate::platform::File> {
    let (size, strokes) = (sent_size(loaded, edits.drawn()), edits.erased.clone());
    let bytes = cx
        .background_executor()
        .spawn(async move { image_tools::erase_mask(size, &strokes) })
        .await?;
    let name = image_tools::mask_name(&with_ending(&loaded.about.name, "image/png"));
    crate::platform::file_from_bytes(&name, "image/png", bytes)
}

async fn make(
    task: Task,
    loaded: Rc<Loaded>,
    svg: gpui::SvgRenderer,
    cx: &gpui::AsyncApp,
) -> Option<Made> {
    let Task { index, draft, ink, erased_anew, mask: old, edits, .. } = task;
    let picture = match ink {
        Some(ink) => {
            let (mut bytes, mut media) = source(&loaded).await.ok()?;
            let mut name = with_ending(&loaded.about.name, &media);
            if !ink.is_empty() {
                let kind = media.clone();
                let (inked, kind) = cx
                    .background_executor()
                    .spawn(async move {
                        image_ink::finished(&bytes, &kind, &ink, photo::EDGE as u32, &svg)
                    })
                    .await?;
                name = renamed(&name, kind);
                (bytes, media) = (inked, kind.to_owned());
            }
            let file = crate::platform::file_from_bytes(&name, &media, bytes)?;
            let shown = message_images::prepare(&file).await?;
            Some((file, shown))
        }
        None => None,
    };
    let mask = if erased_anew && !edits.erased.is_empty() {
        Some(mask(&loaded, &edits, cx).await?)
    } else {
        None
    };
    let edited = Edited { original: loaded, edits, mask: old };
    Some(Made { index, draft, picture, mask, erased_anew, edited })
}

impl Hero {
    /// Put the pictures of `tasks` in the draft, all of them or none. Those
    /// that are there already keep their place in it. `session` is the chat
    /// the pictures belong to.
    pub(super) fn hand_over(
        &mut self,
        tasks: Vec<Task>,
        session: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let total = tasks.len();
        self.tell_progress(Some((0, total)), cx);
        let svg = cx.svg_renderer();
        cx.spawn_in(window, async move |hero, cx| {
            let mut made = Vec::new();
            let mut failed = false;
            // One after the other: a decoded picture can take 64 MB.
            for (done, task) in tasks.into_iter().enumerate() {
                let index = task.index;
                let told = hero.update(cx, |hero, cx| {
                    hero.tell_progress(Some((done + 1, total)), cx);
                    hero.lightbox.as_ref().is_some_and(|open| open.is_open())
                });
                if told.ok() != Some(true) {
                    return;
                }
                let loaded = match (&task.loaded, &task.picture) {
                    (Some(loaded), _) => Some(loaded.clone()),
                    (None, Some(picture)) => load(&hero, picture, session.as_deref(), cx).await,
                    (None, None) => None,
                };
                let made_one = match loaded {
                    Some(loaded) => make(task, loaded, svg.clone(), cx).await,
                    None => None,
                };
                match made_one {
                    Some(next) => made.push(next),
                    None => {
                        failed = true;
                        let _ = hero.update_in(cx, |hero, window, cx| {
                            hero.tell_progress(None, cx);
                            hero.refuse_item(index, window, cx);
                        });
                        break;
                    }
                }
            }
            failed = failed || !limits_known(&hero, cx).await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                hero.tell_progress(None, cx);
                if failed {
                    let text = cx.t(NS, "native.imageViewer.addFailed").into();
                    hero.show_composer_toast(text, window, cx);
                    return;
                }
                // Refused files keep the preview, with all edits, open.
                if let Some(places) = hero.take_over(made, window, cx) {
                    hero.land_lightbox(places, window, cx);
                }
            });
        })
        .detach();
    }

    /// Change the draft as `made` says. The place of each picture in the
    /// draft, by its index in the preview, or `None` when the draft refuses.
    fn take_over(
        &mut self,
        made: Vec<Made>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<(usize, SharedString)>> {
        if !self.accepts_files() {
            self.show_composer_toast(cx.t(NS, "attachment.dropBlocked").into(), window, cx);
            return None;
        }
        let mut files = Vec::new();
        let mut leaving = Vec::new();
        for next in &made {
            if let Some((file, _)) = &next.picture {
                files.push(file.clone());
                leaving.extend(next.draft);
            }
            files.extend(next.mask.clone());
            leaving.extend(next.edited.mask.filter(|_| next.erased_anew));
        }
        if self.refuses(&files, &leaving, window, cx) {
            return None;
        }
        let before = self.instruction(cx);
        let mut places = Vec::new();
        for next in made {
            let Made { index, draft, picture, mask, erased_anew, mut edited } = next;
            let rows = &mut self.turn.attachments;
            if let Some(old) = edited.mask.filter(|_| erased_anew) {
                rows.retain(|row| row.id != old);
                edited.mask = None;
            }
            let file = |id, file| Attachment { id, file, state: Upload::Queued, edited: None };
            let mut at = rows.iter().position(|row| draft == Some(row.id));
            if let Some((picture, shown)) = picture {
                let id = uuid::Uuid::new_v4();
                message_images::adopt(id, picture.name(), shown);
                let row = file(id, picture);
                match at {
                    Some(at) => rows[at] = row,
                    None => {
                        at = Some(rows.len());
                        rows.push(row);
                    }
                }
            }
            let Some(at) = at else { continue };
            if let Some(mask) = mask {
                let id = uuid::Uuid::new_v4();
                edited.mask = Some(id);
                rows.insert(at + 1, file(id, mask));
            }
            rows[at].edited = (!edited.edits.is_empty()).then(|| Rc::new(edited));
            places.push((index, composer_files::place(rows[at].id)));
        }
        let after = self.instruction(cx);
        self.start_uploads(window, cx);
        self.sync_composer(window, cx);
        if !self.swap_text(&before, &after, window, cx) && !after.is_empty() {
            self.append_text(&after, window, cx);
        }
        Some(places)
    }

    /// Take a file out of the draft, with what the instruction says about it.
    pub(super) fn drop_attachment(&mut self, id: uuid::Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.instruction(cx);
        take_out(&mut self.turn.attachments, id);
        self.renew_instruction(&before, window, cx);
    }

    /// What the edits of the draft's pictures ask for.
    pub(super) fn instruction(&self, cx: &App) -> String {
        instruction(&self.turn.attachments, cx)
    }

    /// Let the draft's text ask for what its files need now, where it asked for
    /// `before`. A text that was rewritten stays.
    pub(super) fn renew_instruction(&mut self, before: &str, window: &mut Window, cx: &mut Context<Self>) {
        let after = self.instruction(cx);
        self.swap_text(before, &after, window, cx);
    }

    /// Replace `before` in the draft's text by `after`; `false` when the text
    /// does not have it, because it was rewritten or there was none.
    fn swap_text(
        &mut self,
        before: &str,
        after: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if before == after {
            return true;
        }
        let editor = self.composer.read(cx).editor();
        let now = editor.read(cx).draft().text().to_owned();
        let Some(next) = renewed(&now, before, after) else { return false };
        self.turn.draft = next;
        self.turn.draft_revision += 1;
        self.track_trigger(window, cx);
        self.sync_composer(window, cx);
        true
    }

    fn append_text(&mut self, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let editor = self.composer.read(cx).editor();
        let empty = editor.read(cx).draft().text().is_empty();
        let gap = if empty { "" } else { "\n\n" };
        editor.update(cx, |input, cx| input.insert_text(&format!("{gap}{text}"), cx));
    }
}

/// The notes of several pictures as text, each under the number of its picture
/// unless there is only one.
pub(super) fn notes_text(pictures: &[(usize, Vec<String>)], cx: &App) -> String {
    match pictures {
        [(_, notes)] => notes.join("\n"),
        _ => {
            let name = cx.t(NS, "native.imageViewer.editImage");
            let named = pictures.iter().map(|(number, notes)| {
                format!("{}\n{}", name.replace("{numbers}", &number.to_string()), notes.join("\n"))
            });
            named.collect::<Vec<_>>().join("\n\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words {
        Words {
            intro: "Edit this.".into(),
            background: "Cut this out.".into(),
            erase: "Second from first.".into(),
            rules: "Each alone.".into(),
            marks: "Marks show where.".into(),
            image: "Image {numbers}:".into(),
            images: "Images {numbers}:".into(),
            background_of: "Cut it out.".into(),
            erase_of: "Remove what {number} shows.".into(),
            lines_of: "See its lines.".into(),
            ratio: "Make it {aspectRatio}.".into(),
        }
    }

    fn cut() -> Option<Asked> {
        Some(Asked { wish: Wish { background: true, ratio: None }, ..Asked::default() })
    }

    fn noted(note: &str) -> Option<Asked> {
        Some(Asked { notes: vec![format!("1. {note}")], drawn: true, ..Asked::default() })
    }

    #[test]
    fn a_lone_image_needs_no_number() {
        let words = words();
        assert_eq!(words.instruction(&[noted("red")]), "Edit this.\n1. red");
        assert_eq!(words.instruction(&[cut()]), "Cut this out.");
        let erased = Asked { mask: Some(2), ..Asked::default() };
        assert_eq!(words.instruction(&[Some(erased), None]), "Second from first.");
        let drawn = Asked { drawn: true, ..Asked::default() };
        assert_eq!(words.instruction(&[Some(drawn.clone())]), "");
        let shaped = Asked { wish: Wish { background: false, ratio: Some("1:1") }, ..drawn };
        assert_eq!(words.instruction(&[Some(shaped)]), "Marks show where.\nMake it 1:1.");
    }

    #[test]
    fn several_images_are_named_by_their_numbers() {
        let words = words();
        // The same task is said once, in whatever order the images stand.
        assert_eq!(
            words.instruction(&[cut(), noted("red"), None, cut()]),
            "Each alone.\nMarks show where.\n\nImages 1, 4: Cut it out.\n\nImage 2:\n1. red"
        );
        let lined = || Some(Asked { drawn: true, ..Asked::default() });
        assert_eq!(
            words.instruction(&[cut(), lined()]),
            "Each alone.\nMarks show where.\n\nImage 1: Cut it out.\n\nImage 2: See its lines."
        );
        assert_eq!(words.instruction(&[lined(), lined(), None]), "");
        // One edited image beside another that stays.
        assert_eq!(words.instruction(&[None, cut()]), "Each alone.\n\nImage 2: Cut it out.");
        let both = Asked {
            mask: Some(3),
            wish: Wish { background: false, ratio: Some("16:9") },
            ..Asked::default()
        };
        assert_eq!(
            words.instruction(&[None, Some(both), None]),
            "Each alone.\n\nImage 2:\nRemove what 3 shows.\nMake it 16:9."
        );
    }

    #[test]
    fn an_instruction_is_renewed_where_it_was_not_rewritten() {
        let renew = |text: &str, after: &str| renewed(text, "All.\n\n1: cut\n\n2: red", after);
        assert_eq!(renew("Hi\n\nAll.\n\n1: cut\n\n2: red!", "Cut."), Some("Hi\n\nCut.!".into()));
        assert_eq!(renew("All.\n\n1: cut\n\n2: red", ""), Some(String::new()));
        let mine = "All. Please\n\n1: cut\n\n2: blue";
        assert_eq!(renew(mine, "All.\n\n3: cut\n\n4: red"), Some("All. Please\n\n3: cut\n\n2: blue".into()));
        assert_eq!(renew(mine, "All.\n\n5: red"), Some("All. Please\n\n5: red\n\n2: blue".into()));
        assert_eq!(renew("Something else", "All.\n\n5: red"), None);
        // A picture before them moves both on, and their notes are the same.
        let before = "All.\n\n1: red\n\n2: red";
        let next = renewed("All!\n\n1: red\n\n2: red", before, "All.\n\n2: red\n\n3: red");
        assert_eq!(next, Some("All!\n\n2: red\n\n3: red".into()));
    }

    #[gpui::test]
    fn copied_notes_stand_under_the_number_of_their_picture(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Catalog::init(cx, dsh_client_ui_core::locale::Locale::En);
            let red = || vec!["1. red".to_owned(), "3. blue".to_owned()];
            assert_eq!(notes_text(&[(4, red())], cx), "1. red\n3. blue");
            let both = notes_text(&[(1, red()), (4, vec!["1. hat".into()])], cx);
            assert_eq!(both, "Image 1:\n1. red\n3. blue\n\nImage 4:\n1. hat");
        });
    }

    #[test]
    fn numbers_in_a_row_are_a_range() {
        assert_eq!(listed(&[1, 2, 3, 4, 6, 8, 9]), "1–4, 6, 8, 9");
        assert_eq!(listed(&[2]), "2");
    }

    #[test]
    fn notes_of_two_images_stay_apart_when_they_are_the_same() {
        let text = words().instruction(&[noted("red"), noted("red")]);
        assert!(text.contains("Image 1:\n1. red") && text.contains("Image 2:\n1. red"));
    }
}
