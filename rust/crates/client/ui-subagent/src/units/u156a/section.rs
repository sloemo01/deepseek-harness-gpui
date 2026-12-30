//! Session-panel subagents section, progress phrase, and running indicator.

use std::rc::Rc;
use std::sync::Arc;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{AnyElement, App, Context, Entity, Render, Window, div, px};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, FocusRing, InputModality, icon};

use super::copy::SubagentCopy;
use super::model::*;
use super::tree::{CatalogActions, CatalogTreeView};

/// `font-variant-numeric: tabular-nums` on the oracle text family.
fn tabular_font(cx: &App) -> dsh_ui_prelude::gpui::Font {
    let mut font = dsh_ui_prelude::gpui::font(cx.theme().typography.text_family.clone());
    font.features = dsh_ui_prelude::gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
    font
}

/// Data passed to the Session panel's fold factory.
pub struct FoldProps {
    pub expanded: bool,
    pub label: String,
    pub name: String,
    pub on_toggle: Rc<dyn Fn(&mut Window, &mut App)>,
}

/// Narrow local facade for `conversation.session.panel.fold`, which belongs to
/// the session-panel lane. Integration supplies this renderer; the section has
/// a native fallback so its folding behavior is complete independently.
pub type FoldRenderer = Rc<dyn Fn(FoldProps, &mut Window, &mut App) -> AnyElement>;

/// Dense subagent tree embedded in the Session panel.
pub struct SubagentsSectionView {
    tree: Entity<CatalogTreeView>,
    session_id: SessionId,
    copy: SubagentCopy,
    fold_renderer: Option<FoldRenderer>,
    unfolded: bool,
    foldable: bool,
    hidden_count: usize,
    hidden: bool,
    progress: String,
    catalogs: Rc<Catalogs>,
    summaries: Rc<Summaries>,
}

impl SubagentsSectionView {
    pub fn new(
        session_id: SessionId,
        copy: SubagentCopy,
        actions: CatalogActions,
        fold_renderer: Option<FoldRenderer>,
        cx: &mut Context<Self>,
    ) -> Self {
        let tree = cx.new(|_| CatalogTreeView::new(session_id.clone(), None, true, copy, actions));
        Self {
            tree,
            session_id,
            copy,
            fold_renderer,
            unfolded: false,
            foldable: false,
            hidden_count: 0,
            hidden: true,
            progress: String::new(),
            catalogs: Rc::default(),
            summaries: Rc::default(),
        }
    }

    /// Publish projection-derived catalogs. Ordering is the web section order:
    /// running first by active-turn start, then inactive by latest activity.
    pub fn set_data(&mut self, catalogs: Catalogs, summaries: Summaries, cx: &mut Context<Self>) {
        self.set_shared_data(Rc::new(catalogs), Rc::new(summaries), cx);
    }

    /// Publish an immutable snapshot without copying the rows of other views.
    pub fn set_shared_data(&mut self, catalogs: Rc<Catalogs>, summaries: Rc<Summaries>, cx: &mut Context<Self>) {
        self.catalogs = catalogs;
        self.summaries = summaries;
        self.publish(cx);
    }

    pub fn activity_progress(&self) -> &str {
        &self.progress
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let rows = super::activity::activities(&self.catalogs, &self.summaries, &self.session_id, self.copy);
        let mut catalog = self.catalogs.get(&self.session_id).cloned().unwrap_or_default();
        let mut paths = std::collections::HashMap::new();
        catalog.entries = rows.into_iter().map(|row| {
            paths.insert(row.entry.id.clone(), (row.parent, row.description));
            row.entry
        }).collect();
        self.progress = progress_of(&catalog, &self.summaries, self.copy);
        self.foldable = catalog.entries.len() > FOLD_LIMIT + 1;
        self.hidden_count = catalog.entries.len().saturating_sub(FOLD_LIMIT);
        self.hidden = catalog.state != ProjectionState::Error && catalog.entries.is_empty();
        catalog.entries = section_order(&catalog.entries, &self.summaries);
        if self.foldable && !self.unfolded {
            catalog.entries.truncate(FOLD_LIMIT);
            paths.retain(|id, _| catalog.entries.iter().any(|entry| entry.id == *id));
            paths.shrink_to_fit();
        }
        let catalogs = Rc::new(Catalogs::from([(self.session_id.clone(), catalog)]));
        self.tree.update(cx, |tree, cx| {
            tree.activity_paths = paths;
            tree.set_shared_data(catalogs, self.summaries.clone(), None, None, cx);
            if self.hidden {
                tree.clear_expanded(cx);
            }
        });
        cx.notify();
    }

    /// Forward the shell reduced-motion preference to spinner rows.
    pub fn set_reduced_motion(&mut self, reduced_motion: bool, cx: &mut Context<Self>) {
        self.tree
            .update(cx, |tree, cx| tree.set_reduced_motion(reduced_motion, cx));
        cx.notify();
    }

    pub fn unfolded(&self) -> bool {
        self.unfolded
    }

    pub fn set_unfolded(&mut self, unfolded: bool, cx: &mut Context<Self>) {
        self.unfolded = unfolded;
        self.publish(cx);
    }

    fn fallback_fold(&self, props: FoldProps, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let expanded = props.expanded;
        let on_toggle = props.on_toggle.clone();
        let keyboard = InputModality::current(cx) == InputModality::Keyboard;
        let secondary = p.alias_label_secondary;
        div()
            .id("subagents-section-fold")
            .flex()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .h(px(28.0))
            .px(px(6.0))
            .rounded(px(radius::SM))
            .cursor_pointer()
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary)
            .focusable()
            .tab_index(0)
            .focus_ring_inset(cx)
            .when(keyboard, move |style| {
                style.focus(move |focused| focused.text_color(secondary))
            })
            .hover(move |style| {
                style
                    .bg(p.alias_interactive_bg_hover)
                    .text_color(p.alias_label_secondary)
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(16.0))
                    .child(if expanded {
                        icon("chevron-up-outline").size(14.0).into_any_element()
                    } else {
                        icon("chevron-down-outline").size(14.0).into_any_element()
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(props.label.clone()),
            )
            .on_click(move |_, window, cx| on_toggle(window, cx))
            .into_any_element()
    }
}

impl Render for SubagentsSectionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.hidden {
            return div().into_any_element();
        }
        let mut body = div().flex().flex_col().min_w_0().child(self.tree.clone());
        if self.foldable {
            let label = if self.unfolded {
                self.copy.t("list.less").to_string()
            } else {
                self.copy
                    .text("list.more", &[("count", self.hidden_count.to_string())])
            };
            let name = self.copy.text("list.foldName", &[("label", label.clone())]);
            let entity = cx.entity();
            let props = FoldProps {
                expanded: self.unfolded,
                label,
                name,
                on_toggle: Rc::new(move |_, app| {
                    let _ = entity.update(app, |this, cx| this.set_unfolded(!this.unfolded, cx));
                }),
            };
            let fold = if let Some(renderer) = &self.fold_renderer {
                renderer(props, window, cx)
            } else {
                self.fallback_fold(props, cx)
            };
            body = body.child(fold);
        }
        body.into_any_element()
    }
}

/// Inline progress phrase beside the panel section title.
pub struct SubagentsProgressView {
    progress: String,
}

impl SubagentsProgressView {
    pub fn new() -> Self {
        Self {
            progress: String::new(),
        }
    }

    pub fn set_progress(&mut self, progress: String, cx: &mut Context<Self>) {
        self.progress = progress;
        cx.notify();
    }

    pub fn progress(&self) -> &str {
        &self.progress
    }
}

impl Default for SubagentsProgressView {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for SubagentsProgressView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        if self.progress.is_empty() {
            return div().into_any_element();
        }
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(p.alias_label_tertiary)
            .font(tabular_font(cx))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .child(self.progress.clone())
            .into_any_element()
    }
}

/// The business-colored dot on the panel toggle while direct non-external
/// subagents run and the panel is not showing them.
pub struct SubagentsRunningIndicatorView {
    count: usize,
    panel_shown: bool,
    copy: SubagentCopy,
}

impl SubagentsRunningIndicatorView {
    pub fn new(copy: SubagentCopy) -> Self {
        Self {
            count: 0,
            panel_shown: false,
            copy,
        }
    }

    pub fn set_state(&mut self, count: usize, panel_shown: bool, cx: &mut Context<Self>) {
        self.count = count;
        self.panel_shown = panel_shown;
        cx.notify();
    }

    pub fn count(&self) -> usize {
        self.count
    }
}

impl Render for SubagentsRunningIndicatorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.panel_shown || self.count == 0 {
            return div().into_any_element();
        }
        let p = cx.theme().palette;
        div()
            .size_full()
            .rounded_full()
            .bg(p.alias_state_business_primary)
            .child(
                div().absolute().size(px(1.0)).overflow_hidden().child(
                    self.copy
                        .text("indicator.running", &[("count", self.count.to_string())]),
                ),
            )
            .into_any_element()
    }
}

/// Count held descendants when no separate summary migration state is available.
pub fn running_descendant_count(catalogs: &Catalogs, session_id: &str) -> usize {
    super::activity::running_count(catalogs, session_id, |_| false)
}

/// Pure count used by the panel toggle integration.
pub fn running_indicator_count(catalogs: &Catalogs, session_id: &str) -> usize {
    catalogs
        .get(session_id)
        .map(|catalog| {
            catalog
                .entries
                .iter()
                .filter(|entry| !entry.mode.is_external() && entry.activity == Activity::Running)
                .count()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u156a::model::{CatalogRow, ProjectionState, SubagentCatalogSnapshot, SubagentMode};

    fn row(id: &str, mode: SubagentMode, activity: Activity) -> CatalogRow {
        CatalogRow { id: id.into(), created_at: 0, mode, label: None, name: None, activity }
    }

    fn catalog(entries: Vec<CatalogRow>) -> SubagentCatalogSnapshot {
        SubagentCatalogSnapshot { state: ProjectionState::Ready, error: None, entries }
    }

    #[test]
    fn the_island_counts_running_subagents_in_the_whole_tree() {
        use Activity::{Inactive, Running};
        let catalogs = Catalogs::from([
            (
                "root".to_owned(),
                catalog(vec![
                    row("a", SubagentMode::OneShot, Running),
                    row("b", SubagentMode::OneShot, Inactive),
                    row("x", SubagentMode::External, Running),
                ]),
            ),
            ("b".to_owned(), catalog(vec![row("c", SubagentMode::OneShot, Running), row("root", SubagentMode::OneShot, Running)])),
        ]);
        assert_eq!(running_indicator_count(&catalogs, "root"), 1);
        assert_eq!(running_descendant_count(&catalogs, "root"), 2);
        assert_eq!(running_descendant_count(&catalogs, "missing"), 0);
    }
}
