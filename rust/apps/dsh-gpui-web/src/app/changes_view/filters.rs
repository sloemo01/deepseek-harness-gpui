//! Host-provided filters are independent of the layer and hide-tests choices.
use super::{ChangesView, ForgeDiffFile, Source, shown_by};
use crate::app::{forge_panel::ForgeCopy, menu};
use crate::transport::Mux;
use dsh_experimental_client_ui_forge::units::{
    u044::{
        lens_version::lens_version_of_files,
        types::{ForgeExtensionState, ForgeLensFrame, ForgeLensKeep, ForgeRegisteredLens},
    },
    u048a::lens_filter::{LensResults, lens_key_of},
    u050c::lens_filter::folded_hunks,
};
use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub(super) fn version(files: &[ForgeDiffFile]) -> String {
    lens_version_of_files(
        files
            .iter()
            .map(|file| (file.path.as_str(), file.digest.as_str())),
    )
}

#[derive(Default)]
pub(super) struct Filters {
    offered: Vec<ForgeRegisteredLens>,
    chosen: Option<String>,
    results: LensResults,
    unfolded: HashSet<String>,
    generation: u64,
    running: bool,
    progress: Option<(u64, u64)>,
    pub(super) failure: Option<(String, String)>,
}

impl Filters {
    pub(super) fn chosen(&self) -> Option<&str> {
        self.chosen.as_deref()
    }
    pub(super) fn available(&self) -> bool {
        !self.offered.is_empty()
    }
    fn active(&self) -> Option<&ForgeRegisteredLens> {
        self.offered
            .iter()
            .find(|item| Some(&item.id) == self.chosen.as_ref())
    }
    pub(super) fn kept(&self) -> Option<&HashMap<String, ForgeLensKeep>> {
        self.results.result_of(self.active()?)
    }
    pub(super) fn folds(&self, file: &ForgeDiffFile) -> HashSet<usize> {
        if !self.unfolded.contains(&file.path)
            && let Some(keep) = self.kept().and_then(|files| files.get(&file.path))
        {
            return folded_hunks(&file.hunks, keep);
        }
        HashSet::new()
    }
    pub(super) fn loaded(&mut self, source: &str, version: &str) {
        let scope = format!("{source}\0{version}");
        if self.results.scope.as_ref() != Some(&scope) {
            self.results.clear_for_scope(&scope);
            self.reset();
        }
    }
    fn reset(&mut self) {
        self.generation += 1;
        self.unfolded.clear();
        self.running = false;
        self.progress = None;
        self.failure = None;
    }
}

// GPUI discards this state when the tab is no longer drawn, dropping both
// sockets. The view itself keeps completed results across tab switches.
#[derive(Default)]
struct Streams {
    extensions: Option<Mux>,
    run: Option<(u64, Mux)>,
    attempted: Option<u32>,
}

enum Event {
    Frame(ForgeLensFrame),
    Error(String, String),
}
impl Event {
    fn interrupted() -> Self {
        Self::Error("forgePanel/lens-interrupted".into(), String::new())
    }
}

impl ChangesView {
    pub(super) fn choose_filter(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.open = None;
        self.filters.chosen = id;
        self.filters.reset();
        self.redraw(cx);
    }
    pub(super) fn unfold_filter(&mut self, path: &str, cx: &mut Context<Self>) {
        self.filters.unfolded.insert(path.to_owned());
        self.redraw_file(path, cx);
    }
    fn registered(&mut self, mut lenses: Vec<ForgeRegisteredLens>, cx: &mut Context<Self>) {
        // With no Client description the original uses the Host identity.
        lenses.sort_by(|a, b| a.id.cmp(&b.id));
        let previous = self.filters.active().cloned();
        self.filters
            .results
            .files
            .retain(|name, _| lenses.iter().any(|lens| lens_key_of(lens) == *name));
        self.filters.offered = lenses;
        if self.filters.active() != previous.as_ref() {
            if self.filters.active().is_none()
                && let Some(id) = self.filters.chosen.take()
            {
                self.notice("filterLens.removed", &[("lens", &id)], false, cx);
                self.open = None;
            }
            self.filters.reset();
            self.redraw(cx);
        }
        cx.notify();
    }
    fn filter_request(&self) -> Option<Value> {
        let data = self.current()?;
        let session = &self.session.as_ref()?.id;
        let lens = self.filters.active()?;
        let source = match &self.source {
            Source::Local(scope) => {
                json!({"kind":"local","scope":scope.wire_with(self.head_ref(), self.base_ref(), self.commits.chosen.range())})
            }
            Source::Change(url) => {
                json!({"kind":"change","url":url,"commits":self.commits.chosen.wire()})
            }
        };
        Some(
            json!({"sessionId":session,"request":{"source":source,"version":data.lens_version,"lens":lens.id}}),
        )
    }
    fn filter_event(&mut self, generation: u64, event: Event, cx: &mut Context<Self>) {
        let filters = &mut self.filters;
        if filters.generation != generation || !filters.running {
            return;
        }
        match event {
            Event::Frame(ForgeLensFrame::Progress { done, total }) => {
                filters.progress = Some((done, total))
            }
            Event::Frame(ForgeLensFrame::Result { files }) => {
                let Some(lens) = filters.active().cloned() else {
                    return;
                };
                filters.running = false;
                filters.results.files.insert(lens_key_of(&lens), files);
                self.redraw(cx);
            }
            Event::Error(code, message) => {
                filters.running = false;
                filters.failure = Some((code, message));
            }
        }
        cx.notify();
    }
    pub(super) fn sync_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let id = cx.entity_id();
        let visible =
            window.use_keyed_state(("changes-filters", id), cx, |_, _| Streams::default());
        if visible.read(cx).attempted != Some(self.attempt) && visible.read(cx).extensions.is_none()
        {
            let owner = cx.weak_entity();
            let app = cx.to_async();
            let weak = visible.downgrade();
            let failures = app.clone();
            let extensions = Mux::open(
                &[("forgePanel/extensions", json!({}))],
                move |_, value| {
                    if let Ok(frame) = serde_json::from_value::<ForgeExtensionState>(value) {
                        let _ = owner.update(&mut app.clone(), |view, cx| {
                            view.registered(frame.lenses, cx)
                        });
                    }
                },
                move |_| {
                    let _ = weak.update(&mut failures.clone(), |state, _| state.extensions = None);
                },
            )
            .ok();
            visible.update(cx, |state, _| {
                state.attempted = Some(self.attempt);
                state.extensions = extensions;
            });
        }
        let current = visible
            .read(cx)
            .run
            .as_ref()
            .map(|(generation, _)| *generation);
        let wanted = self.filters.active().is_some()
            && self.filters.kept().is_none()
            && self.filters.failure.is_none()
            && self.current().is_some();
        if current.is_some() && (!wanted || current != Some(self.filters.generation)) {
            visible.update(cx, |state, _| state.run = None);
        }
        if !wanted || current == Some(self.filters.generation) {
            return;
        }
        let Some(args) = self.filter_request() else {
            return;
        };
        self.filters.reset();
        self.filters.running = true;
        let generation = self.filters.generation;
        let owner = cx.weak_entity();
        let app = cx.to_async();
        let send = Rc::new(move |event| {
            let _ = owner.update(&mut app.clone(), |view, cx| {
                view.filter_event(generation, event, cx)
            });
        });
        let (item, remote, failed) = (send.clone(), send.clone(), send.clone());
        let mux = Mux::open_finite_remote(
            "forgePanel/changesLens",
            args,
            move |value| {
                item(
                    serde_json::from_value(value)
                        .map(Event::Frame)
                        .unwrap_or_else(|_| Event::interrupted()),
                )
            },
            move |error| {
                remote(Event::Error(
                    error["code"].as_str().unwrap_or_default().into(),
                    error["message"].as_str().unwrap_or_default().into(),
                ))
            },
            move |message| failed(Event::Error(String::new(), message)),
            move || send(Event::interrupted()),
        );
        match mux {
            Ok(mux) => visible.update(cx, |state, _| state.run = Some((generation, mux))),
            Err(message) => {
                self.filters.running = false;
                self.filters.failure = Some((String::new(), message));
            }
        }
    }
    fn filter_count(&self, lens: &ForgeRegisteredLens) -> Option<usize> {
        let files = self.filters.results.result_of(lens)?;
        Some(
            self.current()?
                .files
                .iter()
                .filter(|file| shown_by(file, &self.lens, self.hide_tests, Some(files)))
                .count(),
        )
    }
    pub(super) fn filter_label(&self, copy: ForgeCopy) -> SharedString {
        let Some(lens) = self.filters.active() else {
            return copy.t("filterLens.label");
        };
        let suffix = if self.filters.running {
            self.filters.progress.map_or_else(
                || "…".to_string(),
                |(done, total)| {
                    copy.t_with(
                        "filterLens.progress",
                        &[("done", &done.to_string()), ("total", &total.to_string())],
                    )
                    .to_string()
                },
            )
        } else {
            self.filter_count(lens)
                .map(|n| n.to_string())
                .unwrap_or_default()
        };
        format!("{} {suffix}", lens.id).into()
    }
    pub(super) fn filter_rows(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("changes-filter-list")
            .max_h(px(280.))
            .overflow_y_scroll()
            .child(menu::label(copy.t("filterLens.heading"), cx))
            .child(
                menu::choice(
                    "changes-filter-none",
                    "",
                    copy.t("filterLens.none"),
                    self.filters.chosen.is_none(),
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| view.choose_filter(None, cx))),
            )
            .children(self.filters.offered.iter().enumerate().map(|(ix, lens)| {
                let id = lens.id.clone();
                let count = self
                    .filter_count(lens)
                    .map_or_else(|| "—".to_owned(), |n| n.to_string());
                menu::row(
                    ("changes-filter", ix),
                    "",
                    id.clone().into(),
                    Vec::new(),
                    Some(menu::Tone::Normal),
                    cx,
                )
                .child(div().ml(px(12.)).text_size(px(11.)).child(count))
                .child(menu::mark(self.filters.chosen.as_ref() == Some(&id), cx))
                .on_click(
                    cx.listener(move |view, _, _, cx| view.choose_filter(Some(id.clone()), cx)),
                )
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{local::tests::local_window, model::Drawn, toolbar::Open};
    use super::*;
    use dsh_ui_prelude::Locale;
    use gpui::TestAppContext;

    fn lens(version: &str) -> ForgeRegisteredLens {
        ForgeRegisteredLens {
            id: "focus".into(),
            version: version.into(),
        }
    }

    #[gpui::test]
    fn filter_is_reachable_and_only_completed_versions_filter(cx: &mut TestAppContext) {
        let (view, cx) = local_window(cx);
        cx.simulate_resize(gpui::size(px(1350.), px(700.)));
        view.update(cx, |view, cx| view.registered(vec![lens("one")], cx));
        cx.run_until_parked();
        let trigger = cx
            .debug_bounds("changes-menu-filter")
            .expect("lens trigger");
        cx.simulate_click(trigger.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        view.update(cx,|view,cx|{
            assert_eq!(view.open,Some(Open::Filter));
            view.choose_filter(Some("focus".into()),cx);
            assert_eq!(view.filter_request().unwrap(),json!({"sessionId":"","request":{"lens":"focus","version":"","source":{"kind":"local","scope":{"kind":"branch","base":null,"commits":null}}}}));
            let generation=view.filters.generation;
            view.filters.running=true;
            view.filter_event(generation,Event::Frame(ForgeLensFrame::Progress{done:2,total:3}),cx);
            assert_eq!(view.filter_label(ForgeCopy::new(Locale::En)),"focus 2/3");
            assert_eq!(view.shown.len(),1);
            view.filter_event(generation,Event::Frame(ForgeLensFrame::Result{files:HashMap::new()}),cx);
            view.filter_event(generation,Event::interrupted(),cx);
            assert!(view.filters.failure.is_none());
            assert!(view.shown.is_empty());
            view.choose_filter(None,cx);
            assert_eq!(view.shown.len(),1);
            view.choose_filter(Some("focus".into()),cx);
            assert!(view.shown.is_empty(),"same scope and version use the result again");
            view.registered(vec![lens("two")],cx);
            assert_eq!(view.shown.len(),1);
            view.filters.running=true;
            view.filter_event(generation,Event::Frame(ForgeLensFrame::Result{files:HashMap::new()}),cx);
            assert_eq!(view.shown.len(),1,"old generation ignored");
            view.filter_event(view.filters.generation,Event::interrupted(),cx);
            assert_eq!(view.filters.failure.as_ref().unwrap().0,"forgePanel/lens-interrupted");
            view.registered(vec![],cx);
            assert!(view.filters.chosen().is_none());
            assert!(view.filters.failure.is_none());
        });
    }

    #[gpui::test]
    fn ranges_fold_hunks_until_the_file_is_revealed(cx: &mut TestAppContext) {
        let (view, cx) = local_window(cx);
        view.update(cx,|view,cx|{
            view.registered(vec![lens("one")],cx);
            view.choose_filter(Some("focus".into()),cx);
            let file=view.shown[0].clone();
            let result=serde_json::from_value(json!({"kind":"result","files":{(file.path.clone()):{"ranges":{"old":[],"new":[]}}}})).unwrap();
            view.filters.running=true;
            view.filter_event(view.filters.generation,Event::Frame(result),cx);
            assert!(view.body(&file).rows.contains(&Drawn::Folded(1)));
            view.unfold_filter(&file.path,cx);
            assert!(!view.body(&file).rows.contains(&Drawn::Folded(1)));
            view.filters.loaded("other scope", "");
            assert!(view.filters.kept().is_none());
        });
    }

    #[test]
    fn lens_and_archive_notices_have_local_copy() {
        for locale in [
            Locale::Zh,
            Locale::En,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            let copy = ForgeCopy::new(locale);
            for name in [
                "filterLens.label",
                "filterLens.heading",
                "filterLens.none",
                "filterLens.progress",
                "filterLens.clear",
                "filterLens.failed",
                "filterLens.stale",
                "filterLens.removed",
                "filterLens.interrupted",
                "filterLens.folded",
                "filterLens.unfold",
                "toast.archiveCleanupScheduled",
                "toast.archiveCleanupFailed",
            ] {
                assert!(copy.has(name), "{locale:?}: {name}");
            }
        }
    }
}
