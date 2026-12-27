//! The files the reader marked viewed.
//!
//! Port of viewed-files.ts, host-viewed.ts and the marks of ChangesTab.tsx. The
//! code host keeps the marks of a whole change request when it can; those of
//! chosen commits, and of hosts that keep none, stay in this app.

use std::collections::HashMap;

use dsh_experimental_client_ui_forge::units::u044::types::ForgeDiffFile;
use dsh_experimental_client_ui_forge::units::u048a::review_controls::{
    RING_BOX, RING_RADIUS, RING_STROKE,
};
use dsh_experimental_client_ui_forge::units::u050c::host_viewed::{
    HostViewed, HostViewedChoices, HostViewedFailure, Settlement, failure_of, host_marks_of,
};
#[cfg(not(test))]
use dsh_experimental_client_ui_forge::units::u050c::viewed_files::KeyValueStore;
use dsh_experimental_client_ui_forge::units::u050c::viewed_files::ViewedFiles;
use dsh_experimental_client_ui_forge::units::u054c::model::{
    ViewedMarks, ViewedState, viewed_state_of,
};
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::gpui;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, App, Bounds, Context, Hsla, ListOffset, PathBuilder, Pixels, Point, SharedString,
    Window, canvas, div, point, prelude::*, px,
};
use serde_json::json;

use super::super::forge_panel::{ForgeCopy, Source, unary_value};
use super::ChangesView;
use super::host::Call;
use crate::platform::date_now;
#[cfg(not(test))]
use crate::platform::local_storage;

/// Name the marks of the review page are stored under.
pub(super) const PAGE: &str = "forge-review-page";

/// The app's storage of small values.
#[cfg(not(test))]
#[derive(Default)]
struct Saved;

/// Tests leave the reader's own storage alone.
#[cfg(test)]
type Saved = dsh_experimental_client_ui_forge::units::u050c::viewed_files::MemoryStore;

#[cfg(not(test))]
impl KeyValueStore for Saved {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        let storage = local_storage().ok_or("no storage")?;
        storage.get_item(key).map_err(|error| format!("{error:?}"))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        let storage = local_storage().ok_or("no storage")?;
        storage
            .set_item(key, value)
            .map_err(|error| format!("{error:?}"))
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        let storage = local_storage().ok_or("no storage")?;
        storage
            .remove_item(key)
            .map_err(|error| format!("{error:?}"))
    }
}

/// What the view knows about marks.
pub(super) struct Viewed {
    /// The marks this app keeps.
    files: ViewedFiles<Saved>,
    /// Those the code host keeps for the shown read, or why it could not say.
    host: Option<HostViewed>,
    /// The reader's marks the host is saving or saved since it was read.
    choices: HostViewedChoices,
    /// Number of the shown read. A saved mark gives way to the next one.
    read: u64,
}

impl Viewed {
    /// `store` names the marks this app keeps: those of the review page, or
    /// of one Session.
    pub(super) fn new(store: &str) -> Self {
        Self {
            files: ViewedFiles::new(store, Saved::default()),
            host: None,
            choices: HostViewedChoices::default(),
            read: 0,
        }
    }

    /// Take the marks that came with a read of the files.
    pub(super) fn load(&mut self, host: Option<HostViewed>) {
        self.host = host;
        self.read += 1;
    }

    /// Why the code host's marks could not be read.
    pub(super) fn failure(&self) -> Option<&str> {
        match &self.host {
            Some(HostViewed::Failed { message }) => Some(message),
            _ => None,
        }
    }

    fn read_key(&self, key: &str) -> String {
        format!("{key}\n{}", self.read)
    }

    fn saving(&self, key: &str, path: &str) -> bool {
        self.host.is_some()
            && self
                .choices
                .applying(key, &self.read_key(key))
                .get(path)
                .is_some_and(|choice| choice.saving)
    }
}

/// Marks of the change request `url` at `head` on its code host.
fn host_key(url: &str, head: &str) -> String {
    format!("{url}\n{head}")
}

impl ChangesView {
    /// Change request and head the shown files were read at.
    fn read_at(&self) -> Option<(String, String)> {
        let Source::Change(url) = &self.source else {
            return None;
        };
        let head = self.data.as_ref()?.head_sha.clone()?;
        Some((url.clone(), head))
    }

    /// Identity of the comparison for the marks this app keeps.
    fn kept_key(&self) -> String {
        let commits = self.commits.chosen.wire();
        match &self.source {
            Source::Change(url) => json!(["change", url, commits]).to_string(),
            Source::Local(scope) => self.local_marks_key(*scope),
        }
    }

    /// Work out which marks apply to `files`.
    pub(super) fn marks_for(&mut self, files: &[ForgeDiffFile]) -> ViewedMarks {
        match &self.viewed.host {
            None => {
                let key = self.kept_key();
                self.viewed.files.marks_of(&key)
            }
            Some(HostViewed::Failed { .. }) => ViewedMarks::new(),
            Some(HostViewed::Read { files: host }) => {
                let chosen: HashMap<String, bool> = self
                    .read_at()
                    .map(|(url, head)| {
                        let key = host_key(&url, &head);
                        let read = self.viewed.read_key(&key);
                        self.viewed
                            .choices
                            .applying(&key, &read)
                            .into_iter()
                            .map(|(path, choice)| (path, choice.viewed))
                            .collect()
                    })
                    .unwrap_or_default();
                host_marks_of(files, host, &chosen)
            }
        }
    }

    fn remark(&mut self) {
        let files: Vec<ForgeDiffFile> = self
            .data
            .iter()
            .flat_map(|data| &data.files)
            .map(|file| (**file).clone())
            .collect();
        self.marks = self.marks_for(&files);
    }

    pub(super) fn state_of(&self, file: &ForgeDiffFile) -> ViewedState {
        viewed_state_of(&self.marks, &file.path, &file.digest)
    }

    /// How many of the shown files are viewed.
    fn viewed_count(&self) -> usize {
        self.shown
            .iter()
            .filter(|file| self.state_of(file) == ViewedState::Viewed)
            .count()
    }

    /// Whether the code host is saving a mark of the file, or said nothing
    /// about the marks it keeps.
    fn fixed(&self, path: &str) -> bool {
        self.viewed.failure().is_some()
            || self
                .read_at()
                .is_some_and(|(url, head)| self.viewed.saving(&host_key(&url, &head), path))
    }

    /// Mark a file viewed and close it, or take its mark away and open it.
    pub(super) fn mark(&mut self, path: &str, viewed: bool, cx: &mut Context<Self>) {
        if self.fixed(path) {
            return;
        }
        if self.viewed.host.is_some() {
            self.save_on_host(path, viewed, cx);
        } else {
            let files: Vec<(String, String)> = self
                .data
                .iter()
                .flat_map(|data| &data.files)
                .map(|file| (file.path.clone(), file.digest.clone()))
                .collect();
            let key = self.kept_key();
            let now = date_now() as u64;
            if !self.viewed.files.mark(&key, &files, path, viewed, now) {
                self.notice("viewed.saveFailed", &[], false, cx);
                return;
            }
        }
        // A file that closes while its lines are at the top keeps its header
        // in view.
        let stuck = self
            .shown
            .iter()
            .position(|file| file.path == path)
            .and_then(|index| self.head_of(index))
            .filter(|head| viewed && self.list.logical_scroll_top().item_ix >= *head);
        self.remark();
        self.expansion.marked(path, viewed);
        self.selection.clear();
        self.arrange();
        if let Some(item_ix) = stuck {
            self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.0),
            });
        }
        cx.notify();
    }

    fn save_on_host(&mut self, path: &str, viewed: bool, cx: &mut Context<Self>) {
        let Some((url, head)) = self.read_at() else {
            return;
        };
        let key = host_key(&url, &head);
        let read = self.viewed.read_key(&key);
        let previous = self.viewed.choices.previous_of(&key, &read, path);
        self.viewed.choices.begin_mark(&key, &read, path, viewed);
        let args = json!({
            "url": url,
            "request": {"path": path, "viewed": viewed, "headSha": head},
        });
        let path = path.to_owned();
        let (method, args) = self.remote(Call::SetViewed, args);
        cx.spawn(async move |this, cx| {
            let result = unary_value(method, args).await;
            let _ = this.update(cx, |view, cx| {
                let (kept, failure) = match result {
                    Ok(_) => (true, None),
                    Err(error) => {
                        let code = error.code.as_deref().unwrap_or_default();
                        let (kept, failure) = failure_of(code, &error.message);
                        (kept, Some(failure))
                    }
                };
                let outcome = if kept {
                    Settlement::Confirmed { viewed }
                } else {
                    Settlement::Refused { previous }
                };
                let read = view.viewed.read_key(&key);
                view.viewed.choices.settle(&key, &path, &outcome, &read);
                view.remark();
                view.arrange();
                if let Some(failure) = failure {
                    view.refused_mark(&failure, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refused_mark(&self, failure: &HostViewedFailure, cx: &mut Context<Self>) {
        let copy = super::forge_panel::copy(cx);
        let forge = self.forge(copy);
        match failure {
            HostViewedFailure::Stale => {
                let noun = self.noun(copy);
                let params = [("noun", noun.as_ref()), ("forge", forge.as_str())];
                self.notice("viewed.syncStale", &params, false, cx);
            }
            HostViewedFailure::Failed { message } => {
                let params = [("message", message.as_str()), ("forge", forge.as_str())];
                self.notice("viewed.syncFailed", &params, false, cx);
            }
            HostViewedFailure::Unknown { message } => {
                let params = [("message", message.as_str())];
                self.notice("viewed.syncUnknown", &params, false, cx);
            }
        }
    }

    /// Mark the file pressed last, or else the one at the top, or take its mark
    /// away.
    pub(super) fn toggle_viewed(&mut self, cx: &mut Context<Self>) {
        let pressed = self
            .pressed
            .as_ref()
            .and_then(|path| self.shown.iter().find(|file| file.path == *path));
        let top = || self.at_top().and_then(|index| self.shown.get(index));
        if let Some(file) = pressed.or_else(top).cloned() {
            let viewed = self.state_of(&file) != ViewedState::Viewed;
            self.mark(&file.path, viewed, cx);
        }
    }

    /// The mark at the end of a file's header.
    pub(super) fn viewed_chip(
        &self,
        file: &ForgeDiffFile,
        place: &str,
        roomy: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let viewed = self.state_of(file) == ViewedState::Viewed;
        let fixed = self.fixed(&file.path);
        let forge = self.forge(copy);
        let on_host = [("forge", forge.as_str())];
        let note = if self.viewed.host.is_none() {
            copy.t("viewed.hint")
        } else if self.viewed.failure().is_some() {
            copy.t_with("viewed.unavailable", &on_host)
        } else if fixed {
            copy.t_with("viewed.saving", &on_host)
        } else {
            copy.t_with("viewed.hintHost", &on_host)
        };
        let ink = if fixed {
            p.alias_label_tertiary
        } else {
            p.alias_label_secondary
        };
        let mark = if viewed {
            let color = if fixed {
                ink
            } else {
                p.alias_state_business_primary
            };
            icon("check-circle-outline")
                .size(15.0)
                .color(color)
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(15.0))
                .child(
                    div()
                        .size(px(13.0))
                        .rounded_full()
                        .border_1()
                        .border_color(ink),
                )
                .into_any_element()
        };
        let id = SharedString::from(format!("changes-{place}-viewed-{}", file.path));
        let path = file.path.clone();
        div()
            .id(id.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .rounded(px(radius::SM))
            .whitespace_nowrap()
            .text_color(ink)
            .map(|chip| {
                if roomy {
                    chip.gap(px(6.0))
                        .h(px(24.0))
                        .pl(px(6.0))
                        .pr(px(8.0))
                        .border(hairline())
                        .border_color(p.alias_border_l2)
                        .when(viewed, |chip| chip.bg(p.alias_interactive_bg_hover))
                        .child(mark)
                        .child(copy.t("viewed.label"))
                } else {
                    chip.justify_center().size(px(28.0)).child(mark)
                }
            })
            .when(!fixed, |chip| {
                chip.cursor_pointer()
                    .hover(move |style| {
                        let style = style.text_color(p.alias_label_primary);
                        if roomy {
                            style
                        } else {
                            style.bg(p.alias_interactive_bg_hover)
                        }
                    })
                    .on_click(cx.listener(move |view, _, _, cx| view.mark(&path, !viewed, cx)))
            })
            .child(
                hint(format!("{id}-tip"), note, Side::Bottom)
                    .delay(500)
                    .align_end(),
            )
            .into_any_element()
    }

    /// Words of the toolbar's count, spelled out or bare.
    pub(super) fn progress_text(&self, full: bool, copy: ForgeCopy) -> Option<SharedString> {
        if self.current().is_none() || self.shown.is_empty() {
            return None;
        }
        let key = if full {
            "viewed.progress"
        } else {
            "viewed.count"
        };
        let viewed = self.viewed_count().to_string();
        let total = self.shown.len().to_string();
        Some(copy.t_with(key, &[("viewed", &viewed), ("total", &total)]))
    }

    /// A ring that fills as files are viewed, with the count beside it.
    pub(super) fn progress(&self, text: SharedString, cx: &App) -> gpui::Div {
        let p = cx.theme().palette;
        let done = self.viewed_count() as f32 / self.shown.len().max(1) as f32;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .px(px(4.0))
            .whitespace_nowrap()
            .text_color(p.alias_label_secondary)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        arc(bounds, 1.0, p.alias_border_l3.into(), window);
                        arc(bounds, done, p.alias_state_success_primary.into(), window);
                    },
                )
                .flex_none()
                .size(px(RING_BOX)),
            )
            .child(text)
    }
}

/// Point of the ring `part` of the way round, clockwise from the top.
fn on_ring(bounds: Bounds<Pixels>, part: f32) -> Point<Pixels> {
    let angle = (part - 0.25) * std::f32::consts::TAU;
    let center = bounds.center();
    point(
        center.x + px(RING_RADIUS * angle.cos()),
        center.y + px(RING_RADIUS * angle.sin()),
    )
}

/// Draw the first `part` of the ring, in halves as an arc cannot close itself.
fn arc(bounds: Bounds<Pixels>, part: f32, color: Hsla, window: &mut Window) {
    if part <= 0.0 {
        return;
    }
    let size = point(px(RING_RADIUS), px(RING_RADIUS));
    let mut path = PathBuilder::stroke(px(RING_STROKE));
    path.move_to(on_ring(bounds, 0.0));
    if part > 0.5 {
        path.arc_to(size, px(0.0), false, true, on_ring(bounds, 0.5));
    }
    path.arc_to(size, px(0.0), false, true, on_ring(bounds, part.min(1.0)));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
