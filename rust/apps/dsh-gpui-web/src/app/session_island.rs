//! The session panel toggle and its Session island (oracle rc.3
//! `SessionPanelToggle.tsx`, `island.ts`, `glow.ts`).
//!
//! While the panel is hidden and an activity has ongoing work, the toggle's
//! three-line glyph gives way to one part per such activity: its icon, its
//! title when it is the only one, and its count, with a divider between
//! parts. Parts make room for themselves as they come and go. While any work
//! runs, a hairline rings the toggle and a light with a fading tail laps its
//! border; reduced motion keeps the hairline only.
//!
//! Parts follow the order of the panel's sections, which the reader can
//! change. Computer use counts the applications the chat works in now.

mod light;

use std::cell::RefCell;
use std::collections::HashMap;

use dsh_client_ui_jobs::units::u158a::model::is_live;
use dsh_client_ui_session_panel::units::u126b::activities::IslandPart;
use dsh_client_ui_subagent::units::u156a::{FormatStatus, activity::running_count};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::locale::Localize;
use gpui::prelude::*;
use gpui::{AnyElement, App, Div, FontWeight, Hsla, Stateful, div, px};

use super::Hero;
use super::live_mark::live_mark;
use super::motion::{row_item, sprung};
use dsh_ui_prelude::icons::icon;

/// Toggle corner radius and height.
const RADIUS: f32 = 8.0;
const HEIGHT: f32 = 28.0;

impl Hero {
    /// The open Session's island parts in the order of the panel's sections.
    pub(super) fn session_island(&self, cx: &App) -> Vec<IslandPart> {
        let Some(session) = self.turn.session.as_deref() else {
            return Vec::new();
        };
        let mut parts = vec![IslandPart {
            id: "subagents".into(),
            title: cx.t("subagent", "section.title").to_string(),
            count: Some(running_count(&self.subagents.catalogs, session, |id| {
                self.subagents.summary_of(id).and_then(|row| row.format_status)
                    == Some(FormatStatus::MigrationRequired)
            })),
        }];
        let jobs = self.jobs.as_ref().filter(|jobs| jobs.session() == session).map_or(0, |jobs| {
            jobs.snapshot().borrow().rows.get(session).map_or(0, |rows| rows.iter().filter(|job| is_live(job)).count())
        });
        parts.push(IslandPart {
            id: "background-jobs".into(),
            title: cx.t("job", "list.aria").to_string(),
            count: Some(jobs),
        });
        parts.push(IslandPart {
            id: "computer-use-apps".into(),
            title: super::computer_apps::title(cx).to_string(),
            count: Some(self.active_computer_apps()),
        });
        let order = self.section_order(cx);
        parts.sort_by_key(|part| order.iter().position(|section| *section == part.id));
        parts
    }
}

/// The glyph each part shows (`conversation.session.panel.activity.icon`).
pub(super) fn part_icon(id: &str) -> &'static str {
    match id {
        "subagents" => "agents-outline",
        "background-jobs" => "terminal-outline",
        // `computer-use-apps` (rc.3 `CuaActivityIcon`), and any other part.
        _ => "cursor-outline",
    }
}

/// The toggle button: the glyph, or while the panel is hidden and work is
/// ongoing, the island's parts. `narrow` is a window under 768px, where a
/// lone part drops its title. On a phone several parts stand closer and leave
/// out a count of one, so that the chat's title keeps room.
pub(super) fn session_panel_toggle(parts: &[IslandPart], open: bool, narrow: bool, cx: &App) -> Stateful<Div> {
    let p = cx.theme().palette;
    let ongoing: Vec<&IslandPart> = parts.iter().filter(|part| part.ongoing()).collect();
    let summarized = !open && !ongoing.is_empty();
    let tight = ongoing.len() > 1 && narrow && dsh_ui_prelude::touch::is();
    let (hover, active) = (p.alias_interactive_bg_hover, p.alias_interactive_bg_active);
    let ink = if open { p.alias_label_primary } else { p.alias_label_secondary };
    div()
        .id("session-panel")
        .debug_selector(|| "session-panel-toggle".into())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .h(px(HEIGHT))
        .min_w(px(HEIGHT))
        .rounded(px(RADIUS))
        .cursor_pointer()
        .text_color(ink)
        // rc.3: the open toggle rests on the hover fill and presses on hover.
        .when(open, |button| button.bg(hover))
        .hover(move |style| style.bg(if open { active } else { hover }))
        .child(row_item(
            "session-island-glyph".into(),
            !summarized,
            0.0,
            false,
            div().flex().items_center().px(px(6.0)).child(icon("flat-list-outline").size(16.0)).into_any_element(),
        ))
        .children(parts.iter().map(|part| {
            let shown = summarized && part.ongoing();
            let alone = !narrow && ongoing.iter().all(|other| other.id == part.id);
            let first = ongoing.first().is_none_or(|first| first.id == part.id);
            let title = div().pl(px(5.0)).whitespace_nowrap().child(part.title.clone()).into_any_element();
            let content = div()
                .relative()
                .flex()
                .items_center()
                .h(px(HEIGHT))
                .px(px(if tight { 5.0 } else { 8.0 }))
                .text_size(px(13.0))
                .when(!first, |part| {
                    part.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px((HEIGHT - 11.0) / 2.0))
                            .w(px(0.5))
                            .h(px(11.0))
                            .bg(p.alias_border_l3),
                    )
                })
                .child(live_mark(
                    &format!("session-island-{}-mark", part.id),
                    part_icon(&part.id),
                    part.ongoing(),
                    16.0,
                    ink.into(),
                ))
                .child(row_item(format!("session-island-{}-title", part.id).into(), alone, 0.0, false, title))
                .when_some(shown_count(part).filter(|count| *count > usize::from(tight)), |row, count| {
                    row.child(
                        div()
                            .ml(px(5.0))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(count.to_string()),
                    )
                });
            row_item(format!("session-island-{}", part.id).into(), shown, 0.0, false, content.into_any_element())
        }))
        .child(glow(!ongoing.is_empty(), p.alias_label_secondary.into(), p.alias_border_l3.into()))
}

/// The count of `part`. One without work any more keeps its last count while it
/// leaves.
fn shown_count(part: &IslandPart) -> Option<usize> {
    thread_local! {
        static LAST: RefCell<HashMap<String, Option<usize>>> = RefCell::default();
    }
    LAST.with_borrow_mut(|last| {
        if part.ongoing() {
            last.insert(part.id.to_string(), part.count);
        }
        last.get(&*part.id).copied().flatten()
    })
}

/// The ring while work runs, which fades in and out: a hairline and, unless
/// motion is reduced, the light.
fn glow(lit: bool, ink: Hsla, hairline: Hsla) -> AnyElement {
    const HAIRLINE: f32 = 0.5;
    let moves = !super::motion::reduced();
    sprung("session-island-glow", if lit { 1.0 } else { 0.0 }, 0.4, move |shown| {
        let ring = div().absolute().inset_0();
        if shown <= 0.0 {
            return ring.into_any_element();
        }
        ring.rounded(px(RADIUS))
            .border(px(HAIRLINE))
            .border_color(hairline)
            .opacity(shown)
            // The light covers the hairline, from the button's edge inwards.
            .when(moves, |ring| ring.child(div().absolute().inset(px(-HAIRLINE)).child(light::light(ink, RADIUS))))
            .into_any_element()
    })
}
