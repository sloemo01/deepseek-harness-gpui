//! The search box of the collapsed sidebar: a small window in the middle of the
//! app that finds chats, divided by workspace, and opens the pages the sidebar
//! would list.
//!
//! Every row has a fixed height, so the box knows its size and the place of its
//! highlight before it is drawn, and both can move there on a spring.

use std::collections::HashMap;

use dsh_client_ui_core::states::search_skeleton_rows;
use dsh_client_ui_core::workspace::text_search::{SearchKeys, TextSearchIndex};
use dsh_ui_prelude::hint::shortcut_keys;
use dsh_ui_prelude::metrics::{radius, states as metrics};
use dsh_ui_prelude::{ActiveTheme, Locale, Localize, icon, locale::ns, touch};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Keystroke, MouseButton, SharedString, Window,
    div, point, prelude::*, px,
};

use super::pages::{Panel, launchers};
use super::search_excerpt::{Marked, plain_title};
use super::sidebar_view::{TITLES_ONLY_COPY, end_sentinel};
use super::session_menu::local_copy;
use super::{Hero, menu, motion, shortcuts_web};

const WIDTH: f32 = 560.0;
/// Smallest space between the box and the window's edges.
const MARGIN: f32 = 16.0;
const FIELD: f32 = 52.0;
/// Ends in the middle of a row, which shows that the list goes on.
const LIST_MAX: f32 = 404.0;
const PAD: f32 = 6.0;
const HEADING: f32 = 28.0;
/// The line that says only titles were searched.
const NOTE: f32 = 40.0;
const ROW_MOUSE: f32 = 36.0;

/// A result's height, which a finger can hit.
fn row_height() -> f32 {
    touch::row(ROW_MOUSE)
}
/// Space around the box on a phone.
const TOUCH_MARGIN: f32 = 8.0;
/// Rows this far outside the list are not built.
const SPARE: f32 = 120.0;
/// The line of keys below the list.
const KEYS: f32 = 34.0;
/// Chats of a workspace listed before anything is typed.
const RECENT: usize = 5;
/// Chats that "Show more" adds.
const MORE: usize = 20;
/// A narrower box leaves the key for the next group out.
const ALL_KEYS_FROM: f32 = 440.0;

const HEIGHT_KEY: &str = "quick-search-height";
const GLIDE_KEY: &str = "quick-search-glide";
const SCROLL_KEY: &str = "quick-search-scroll";
/// Seconds that the highlight and the list take to the row a key goes to. They
/// move in step, so the highlight stands still while the list scrolls by a row.
const GLIDE: f32 = 0.16;

const PLACEHOLDER_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Search sessions and pages"),
    (Locale::Zh, "搜索会话和页面"),
    (Locale::Ja, "セッションとページを検索"),
    (Locale::Es, "Buscar sesiones y páginas"),
    (Locale::Fr, "Rechercher des sessions et des pages"),
    (Locale::De, "Sitzungen und Seiten suchen"),
    (Locale::Ru, "Поиск сеансов и страниц"),
    (Locale::Pt, "Pesquisar sessões e páginas"),
];
const SESSIONS_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Sessions"),
    (Locale::Zh, "会话"),
    (Locale::Ja, "セッション"),
    (Locale::Es, "Sesiones"),
    (Locale::Fr, "Sessions"),
    (Locale::De, "Sitzungen"),
    (Locale::Ru, "Сеансы"),
    (Locale::Pt, "Sessões"),
];
const GO_TO_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Go to"),
    (Locale::Zh, "前往"),
    (Locale::Ja, "移動"),
    (Locale::Es, "Ir a"),
    (Locale::Fr, "Aller à"),
    (Locale::De, "Gehe zu"),
    (Locale::Ru, "Перейти"),
    (Locale::Pt, "Ir para"),
];

const MORE_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Show more"),
    (Locale::Zh, "显示更多"),
    (Locale::Ja, "さらに表示"),
    (Locale::Es, "Mostrar más"),
    (Locale::Fr, "Afficher plus"),
    (Locale::De, "Mehr anzeigen"),
    (Locale::Ru, "Показать ещё"),
    (Locale::Pt, "Mostrar mais"),
];
const MOVE_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Move"),
    (Locale::Zh, "移动"),
    (Locale::Ja, "移動"),
    (Locale::Es, "Mover"),
    (Locale::Fr, "Déplacer"),
    (Locale::De, "Bewegen"),
    (Locale::Ru, "Перемещение"),
    (Locale::Pt, "Mover"),
];
const NEXT_GROUP_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Next group"),
    (Locale::Zh, "下一组"),
    (Locale::Ja, "次のグループ"),
    (Locale::Es, "Grupo siguiente"),
    (Locale::Fr, "Groupe suivant"),
    (Locale::De, "Nächste Gruppe"),
    (Locale::Ru, "Следующая группа"),
    (Locale::Pt, "Próximo grupo"),
];
const OPEN_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Open"),
    (Locale::Zh, "打开"),
    (Locale::Ja, "開く"),
    (Locale::Es, "Abrir"),
    (Locale::Fr, "Ouvrir"),
    (Locale::De, "Öffnen"),
    (Locale::Ru, "Открыть"),
    (Locale::Pt, "Abrir"),
];
const CLOSE_COPY: &[(Locale, &str)] = &[
    (Locale::En, "Close"),
    (Locale::Zh, "关闭"),
    (Locale::Ja, "閉じる"),
    (Locale::Es, "Cerrar"),
    (Locale::Fr, "Fermer"),
    (Locale::De, "Schließen"),
    (Locale::Ru, "Закрыть"),
    (Locale::Pt, "Fechar"),
];

/// What a row opens.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    Session(SharedString),
    /// More chats of the workspace at this path.
    More(SharedString),
    NewSession,
    Page(Panel),
    Settings,
}

impl Place {
    fn label(&self, cx: &App) -> SharedString {
        match self {
            Self::Session(id) => id.clone(),
            Self::More(_) => local_copy(MORE_COPY, cx),
            Self::NewSession => cx.t(ns::SIDEBAR, "session.new.label"),
            Self::Page(panel) => panel.label(cx),
            Self::Settings => cx.t("settings.account", "settings"),
        }
    }

    fn command(&self) -> Option<&'static str> {
        match self {
            Self::NewSession => Some("session.new"),
            Self::Settings => Some("settings.open"),
            Self::Session(_) | Self::More(_) | Self::Page(_) => None,
        }
    }
}

pub(super) struct Group {
    title: SharedString,
    /// Its rows are the chats of one workspace.
    workspace: bool,
    places: Vec<Place>,
}

/// `sessions` with their workspace paths, divided by workspace. A workspace
/// stands where its first chat stood, and its chats keep their order.
fn by_workspace(sessions: Vec<(SharedString, SharedString)>) -> Vec<(SharedString, Vec<SharedString>)> {
    let mut groups: Vec<(SharedString, Vec<SharedString>)> = Vec::new();
    for (path, id) in sessions {
        match groups.iter_mut().find(|(known, _)| *known == path) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((path, vec![id])),
        }
    }
    groups
}

/// The first `shown` chats of a workspace, and a row for the others. That row
/// never stands in for a single chat.
fn first_places(path: &SharedString, ids: Vec<SharedString>, shown: usize) -> Vec<Place> {
    let cut = ids.len() > shown + 1;
    let kept = if cut { shown } else { ids.len() };
    let mut places: Vec<_> = ids.into_iter().take(kept).map(Place::Session).collect();
    places.extend(cut.then(|| Place::More(path.clone())));
    places
}

/// First row of the group after, or before, the one that holds the row `at`.
fn next_group(sizes: &[usize], at: usize, back: bool) -> usize {
    let mut starts = Vec::with_capacity(sizes.len());
    let mut row = 0;
    for size in sizes {
        starts.push(row);
        row += size;
    }
    let group = starts.iter().rposition(|start| *start <= at).unwrap_or(0);
    let step = if back { sizes.len() - 1 } else { 1 };
    starts[(group + step) % sizes.len()]
}

/// Where the box goes in a window of `width` by `height`: its width, the most
/// its list may take, and its top. The top leaves room for the longest list, so
/// the box keeps its place while the results change.
fn placement(width: f32, height: f32) -> (f32, f32, f32) {
    let list = (height - 2.0 * MARGIN - FIELD - KEYS).clamp(0.0, LIST_MAX);
    (
        (width - 2.0 * MARGIN).clamp(0.0, WIDTH),
        list,
        ((height - FIELD - KEYS - list) / 2.0).max(0.0),
    )
}

/// The same under a finger: from the top down and without the line of keys, so
/// that the list stays where it is while the keyboard comes or goes.
fn touch_placement(width: f32, height: f32) -> (f32, f32, f32) {
    let list = (height - 2.0 * TOUCH_MARGIN - FIELD).max(0.0);
    ((width - 2.0 * TOUCH_MARGIN).clamp(0.0, WIDTH), list, TOUCH_MARGIN)
}

/// Height of a list with groups of `sizes` rows and `waiting` rows to come.
fn list_height(sizes: &[usize], waiting: usize) -> f32 {
    let rows = sizes.iter().sum::<usize>() + waiting;
    if rows == 0 {
        return 2.0 * PAD + row_height();
    }
    2.0 * PAD + sizes.len() as f32 * HEADING + rows as f32 * row_height()
}

/// Top of the row `index`, counted through all groups, inside the list.
fn row_top(sizes: &[usize], index: usize) -> f32 {
    let mut before = 0;
    let mut headings = 0;
    for size in sizes {
        headings += 1;
        before += size;
        if index < before {
            break;
        }
    }
    PAD + headings as f32 * HEADING + index as f32 * row_height()
}

/// Scroll offset that shows the row at `top` in a list `height` high. The first
/// row of a group shows its heading as well.
fn revealed(offset: f32, top: f32, height: f32) -> f32 {
    if top - HEADING - PAD < offset {
        (top - HEADING - PAD).max(0.0)
    } else {
        offset.max(top + row_height() + PAD - height)
    }
}

impl Hero {
    /// Whether the box is open.
    pub(super) fn quick_search_open(&self) -> bool {
        self.sessions.search.as_ref().is_some_and(|search| search.floating && search.expanded())
    }

    /// The rows for the text in the field, chats first.
    fn quick_groups(&self, cx: &App) -> Vec<Group> {
        let Some(search) = &self.sessions.search else {
            return Vec::new();
        };
        let pages = launchers()
            .into_iter()
            .filter(|panel| self.panel_offered(*panel))
            .map(Place::Page);
        let places: Vec<Place> =
            [Place::NewSession].into_iter().chain(pages).chain([Place::Settings]).collect();
        let typed = !search.query.is_empty();
        let (sessions, places) = if typed {
            let index = TextSearchIndex::new(places, |place| SearchKeys {
                fuzzy: vec![place.label(cx).to_string()],
                substring: Vec::new(),
            });
            (self.found_sessions(search, cx), index.search(&search.query))
        } else {
            let mut recent = self.recent_sessions();
            // The first row leads back to the chat before this one.
            recent.retain(|id| {
                self.pages.active.is_some() || self.turn.session.as_deref() != Some(id.as_ref())
            });
            (recent, places)
        };
        let paths: HashMap<&str, &str> = self
            .sessions
            .items
            .iter()
            .filter_map(|row| Some((row.session_id.as_ref(), row.cwd.as_deref()?)))
            .collect();
        let mut rest: Vec<_> = sessions
            .into_iter()
            .map(|id| (SharedString::from(paths.get(id.as_ref()).copied().unwrap_or_default().to_owned()), id))
            .collect();
        // Each extension of a long result list is grouped by itself, so that no
        // new chat goes between the rows already there.
        let mut parts = Vec::new();
        let mut taken = 0;
        for &at in if typed { search.breaks.as_slice() } else { &[] } {
            let tail = rest.split_off(at.saturating_sub(taken).min(rest.len()));
            taken = at;
            parts.push(std::mem::replace(&mut rest, tail));
        }
        parts.push(rest);
        parts
            .into_iter()
            .flat_map(by_workspace)
            .map(|(path, ids)| {
                let shown = if typed { ids.len() } else { RECENT + search.more.get(&path).copied().unwrap_or(0) };
                Group {
                    title: if path.is_empty() {
                        local_copy(SESSIONS_COPY, cx)
                    } else {
                        self.workspace_label(&path, cx).into()
                    },
                    workspace: !path.is_empty(),
                    places: first_places(&path, ids, shown),
                }
            })
            .chain([Group { title: local_copy(GO_TO_COPY, cx), workspace: false, places }])
            .filter(|group| !group.places.is_empty())
            .collect()
    }

    /// Keys of the open box. Returns whether the key was used; the others are
    /// text for its field.
    pub(super) fn quick_search_key(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = keystroke.modifiers;
        if !self.quick_search_open() || modifiers.control || modifiers.alt || modifiers.platform {
            return false;
        }
        let Some(search) = &self.sessions.search else {
            return false;
        };
        // Enter and the arrows belong to an input method while it composes.
        if search.input.read(cx).draft().is_composing() {
            return false;
        }
        let key = keystroke.key.as_str();
        match key {
            "escape" => {
                self.close_search(window, cx);
                return true;
            }
            "up" | "down" | "tab" | "enter" => {}
            _ => return false,
        }
        let groups = self.quick_groups(cx);
        let sizes: Vec<_> = groups.iter().map(|group| group.places.len()).collect();
        let places: Vec<_> = groups.into_iter().flat_map(|group| group.places).collect();
        if places.is_empty() {
            return true;
        }
        let at = self.quick_at(&places);
        let next = match key {
            "up" => (at + places.len() - 1) % places.len(),
            "down" => (at + 1) % places.len(),
            "tab" => next_group(&sizes, at, modifiers.shift),
            _ => {
                self.open_place(places[at].clone(), window, cx);
                return true;
            }
        };
        let (_, list, _) = quick_placement(window);
        let height = list_height(&sizes, 0).min(list);
        if let Some(search) = &mut self.sessions.search {
            search.active = Some(places[next].clone());
            let shown = -f32::from(search.scroll.offset().y);
            let offset = revealed(search.reveal.unwrap_or(shown), row_top(&sizes, next), height);
            if (offset - shown).abs() > height {
                // From one end of a long list to the other is no way to follow.
                jump();
            } else if search.reveal.is_none() {
                motion::forget(SCROLL_KEY);
                motion::begin(SCROLL_KEY.into(), shown, GLIDE);
            }
            search.reveal = Some(offset);
        }
        cx.notify();
        true
    }

    /// Index of the highlighted row: the chosen one while it is listed, else the first.
    fn quick_at(&self, places: &[Place]) -> usize {
        self.sessions
            .search
            .as_ref()
            .and_then(|search| search.active.as_ref())
            .and_then(|active| places.iter().position(|place| place == active))
            .unwrap_or(0)
    }

    fn open_place(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if let Place::More(path) = place {
            self.show_more(path, cx);
            return;
        }
        self.close_search(window, cx);
        match place {
            Place::More(_) => {}
            Place::Session(id) => self.open_session(Some(id.as_ref()), window, cx),
            Place::NewSession => self.open_session(None, window, cx),
            Place::Page(panel) => self.open_panel(panel, window, cx),
            Place::Settings => self.open_settings(window, cx),
        }
    }

    /// List more chats of the workspace at `path`; the highlight goes to the
    /// first of them, which takes the place of the row that asked.
    fn show_more(&mut self, path: SharedString, cx: &mut Context<Self>) {
        let row = Place::More(path.clone());
        let places = |hero: &Self, cx: &App| -> Vec<Place> {
            hero.quick_groups(cx).into_iter().flat_map(|group| group.places).collect()
        };
        let at = places(self, cx).iter().position(|place| *place == row);
        if let Some(search) = &mut self.sessions.search {
            *search.more.entry(path).or_default() += MORE;
            search.rows.take();
        }
        let first = at.and_then(|at| places(self, cx).get(at).cloned());
        if let Some(search) = &mut self.sessions.search {
            search.active = first;
        }
        cx.notify();
    }

    /// The open box over the page, which stays as it is; a click beside the box
    /// closes it.
    pub(super) fn quick_search(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.quick_search_open() {
            return None;
        }
        let search = self.sessions.search.as_ref()?;
        let p = cx.theme().palette;
        let (width, list_max, top) = quick_placement(window);
        // A list that only scrolls shows the rows it had.
        let scrolling = search.scrolling.take();
        let kept = search.rows.take().filter(|_| scrolling);
        let groups = kept.unwrap_or_else(|| self.quick_groups(cx).into());
        search.rows.set(Some(groups.clone()));
        let sizes: Vec<_> = groups.iter().map(|group| group.places.len()).collect();
        let count = sizes.iter().sum();
        let waiting = if search.loading_more { 1 } else { waiting(search.pending, count) };
        let goes_on = search.goes_on();
        let note = search.titles_only && !search.pending;
        let full = list_height(&sizes, waiting) + if note { NOTE } else { 0.0 };
        let height = full.min(list_max);
        let offset = (-f32::from(search.scroll.offset().y)).clamp(0.0, full - height);
        let aim = search.reveal.unwrap_or(offset);
        let seen = |top: f32, tall: f32| {
            top + tall > offset.min(aim) - SPARE && top < offset.max(aim) + height + SPARE
        };

        let mut list = div()
            .id("quick-search-list")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .p(px(PAD))
            .overflow_y_scroll()
            .track_scroll(&search.scroll)
            .on_scroll_wheel(cx.listener(|hero, event: &gpui::ScrollWheelEvent, _, _| {
                if let Some(search) = &mut hero.sessions.search {
                    search.reveal = None;
                    search.scrolling.set(!matches!(event.touch_phase, gpui::TouchPhase::Ended));
                }
            }));
        // Without keys no row is ahead of the others.
        if count > 0 && !touch::is() {
            let places: Vec<_> = groups.iter().flat_map(|group| group.places.iter().cloned()).collect();
            let at = self.quick_at(&places);
            list = list.child(motion::sprung(GLIDE_KEY, row_top(&sizes, at), GLIDE, move |top| {
                div()
                    .absolute()
                    .top(px(top))
                    .left(px(PAD))
                    .right(px(PAD))
                    .h(px(row_height()))
                    .rounded(px(radius::LG - PAD))
                    .bg(p.alias_interactive_bg_hover)
                    .into_any_element()
            }));
        }
        let (mut index, mut y, mut skipped) = (0, PAD, 0.0);
        // Where the last chat ends.
        let mut chats_end = 0.0;
        let space = |height: f32| (height > 0.0).then(|| div().flex_none().h(px(height)));
        for group in groups.iter() {
            if seen(y, HEADING) {
                list = list.children(space(std::mem::take(&mut skipped))).child(heading(group, cx));
            } else {
                skipped += HEADING;
            }
            y += HEADING;
            for place in &group.places {
                if seen(y, row_height()) {
                    list = list
                        .children(space(std::mem::take(&mut skipped)))
                        .child(self.quick_row(place.clone(), index, cx));
                } else {
                    skipped += row_height();
                }
                y += row_height();
                index += 1;
                if matches!(place, Place::Session(_)) {
                    chats_end = y;
                }
            }
        }
        list = list.children(space(skipped));
        if goes_on && !search.loading_more && chats_end < offset.max(aim) + height + SPARE {
            // Laid over the list, so that it takes no room of its own.
            list = list.child(
                div()
                    .absolute()
                    .top(px((chats_end - 1.0).max(offset)))
                    .left_0()
                    .w_full()
                    .h(px(1.0))
                    .child(end_sentinel(cx.weak_entity())),
            );
        }
        if waiting > 0 {
            list = list.child(waiting_rows(waiting, cx));
        } else if count == 0 && !goes_on {
            list = list.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(row_height()))
                    .px(px(10.0))
                    .text_size(px(13.0))
                    .text_color(p.alias_label_tertiary)
                    .child(cx.t(ns::WORKSPACE, "search.noMatches")),
            );
        }
        if note {
            list = list.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(NOTE))
                    .px(px(10.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(p.alias_label_tertiary)
                    .child(local_copy(TITLES_ONLY_COPY, cx)),
            );
        }
        let list = match search.reveal {
            Some(offset) => {
                let scroll = search.scroll.clone();
                motion::sprung(SCROLL_KEY, offset, GLIDE, move |offset| {
                    scroll.set_offset(point(px(0.0), px(-offset)));
                    list.into_any_element()
                })
            }
            None => list.into_any_element(),
        };
        let list = motion::sprung(HEIGHT_KEY, height, 0.24, move |height| {
            div().flex_none().h(px(height)).overflow_hidden().child(list).into_any_element()
        });

        let card = menu::card(cx)
            .id("quick-search")
            .w(px(width))
            .p(px(0.0))
            .gap(px(0.0))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.quick_field(cx))
            .child(div().flex_none().h(px(1.0)).bg(p.alias_border_l1))
            .child(list)
            .children((!touch::is()).then(|| key_line(width >= ALL_KEYS_FROM, cx)));
        Some(
            gpui::deferred(
                div()
                    .id("quick-search-outside")
                    .absolute()
                    .inset_0()
                    .flex()
                    .justify_center()
                    .items_start()
                    .pt(px(top))
                    // It takes the click without covering the window, which
                    // would hide what plugins draw beside the box.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, window, cx| {
                            cx.stop_propagation();
                            hero.close_search(window, cx);
                        }),
                    )
                    .child(motion::dialog("quick-search", card)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn quick_field(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let search = self.sessions.search.as_ref();
        let typed = search.is_some_and(|search| !search.query.is_empty());
        div()
            .id("quick-search-field")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(FIELD - 1.0))
            .pl(px(PAD + 10.0))
            .pr(px(PAD + 6.0))
            .cursor_text()
            .text_size(px(15.0))
            .line_height(px(22.0))
            .text_color(p.alias_label_primary)
            .on_click(cx.listener(|hero, _, window, cx| hero.focus_search(window, cx)))
            .child(icon("search-outline").size(16.0).color(p.alias_label_tertiary))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .children(search.map(|search| search.input.clone())),
            )
            .child(
                // Empties the field first, and closes the box once it is empty.
                div()
                    .id("quick-search-clear")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .hit_slop(touch::slop(28.0), touch::slop(28.0))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        cx.stop_propagation();
                        if typed {
                            hero.empty_search(window, cx);
                        } else {
                            hero.close_search(window, cx);
                        }
                    }))
                    .child(icon("close-outline").size(14.0).color(p.alias_label_secondary)),
            )
    }

    fn quick_row(&self, place: Place, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let mut excerpt = None;
        let (mark, label, end) = match &place {
            Place::Session(id) => {
                excerpt = self.sessions.search.as_ref().and_then(|search| search.excerpt(id));
                let title = self.sessions.title_of(id).unwrap_or_else(|| cx.t(ns::WORKSPACE, "session.untitled"));
                let title = plain_title(title);
                let unread =
                    self.sessions.reads.get(id.as_ref()).is_some_and(super::sessions::ReadState::unread);
                let time = self.sessions.updated_at(id).map(|at| super::chat::relative_time(at, cx));
                let mark = if unread {
                    div().size(px(6.0)).rounded_full().bg(p.alias_state_success_primary).into_any_element()
                } else {
                    icon("chat-lines-outline").size(14.0).color(p.alias_menu_icon).into_any_element()
                };
                let end = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .children(time.map(|time| div().flex_none().min_w(px(24.0)).text_right().child(time)))
                    .into_any_element();
                (mark, title, Some(end))
            }
            place => {
                let mark = match place {
                    Place::Page(panel) => panel.mark(14.0, p.alias_menu_icon),
                    Place::More(_) => icon("chevron-down-outline").size(14.0).color(p.alias_label_tertiary).into_any_element(),
                    Place::NewSession => icon("new-chat-outline").size(14.0).color(p.alias_menu_icon).into_any_element(),
                    _ => icon("settings-outline").size(14.0).color(p.alias_menu_icon).into_any_element(),
                };
                let keys = place.command().map(shortcuts_web::keys).unwrap_or_default();
                let end = (!keys.is_empty()).then(|| {
                    shortcut_keys(keys, cx)
                        .text_size(px(11.0))
                        .text_color(p.alias_label_caption)
                        .into_any_element()
                });
                (mark, place.label(cx), end)
            }
        };
        let ink = if matches!(place, Place::More(_)) { p.alias_label_secondary } else { p.alias_label_primary };
        let hovered = place.clone();
        let query = match place {
            Place::More(_) => "",
            _ => self.sessions.search.as_ref().map_or("", |search| &search.query),
        };
        div()
            .id(("quick-search-row", index))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(row_height()))
            .px(px(10.0))
            .rounded(px(radius::LG - PAD))
            .cursor_pointer()
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(ink)
            .map(|row| {
                if touch::is() {
                    return row.hover(move |style| style.bg(p.alias_interactive_bg_hover));
                }
                // Only a pointer that moves takes the highlight, not a list
                // that scrolls under one at rest.
                row.on_mouse_move(cx.listener(move |hero, _, _, cx| {
                    if let Some(search) = &mut hero.sessions.search
                        && search.active.as_ref() != Some(&hovered)
                    {
                        search.active = Some(hovered.clone());
                        // Under a pointer a highlight on its way only lags behind.
                        motion::forget(GLIDE_KEY);
                        cx.notify();
                    }
                }))
            })
            .on_click(cx.listener(move |hero, _, window, cx| hero.open_place(place.clone(), window, cx)))
            .child(div().flex().flex_none().items_center().justify_center().size(px(16.0)).child(mark))
            .child(named(label, excerpt, query, cx))
            .children(end)
            .into_any_element()
    }
}

/// A row's name and the passage that matched: beside it on a Mac, below it in the
/// higher rows of a phone.
fn named(label: SharedString, excerpt: Option<Marked>, query: &str, cx: &App) -> gpui::Div {
    let label = Marked::words(label, query).line(cx);
    let row = div().flex_1().min_w_0();
    let Some(excerpt) = excerpt else {
        return row.child(label);
    };
    let excerpt = div()
        .min_w_0()
        .text_size(px(12.0))
        .line_height(px(17.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(excerpt.line(cx));
    if touch::is() {
        return row.flex().flex_col().child(label).child(excerpt);
    }
    row.flex()
        .items_center()
        .gap(px(10.0))
        // A long name leaves the passage at least the second half.
        .child(div().flex_none().max_w(gpui::relative(0.5)).child(label))
        .child(excerpt.flex_1())
}

/// The name of a group above its rows.
fn heading(group: &Group, cx: &App) -> impl IntoElement {
    let ink = cx.theme().palette.alias_label_tertiary;
    div()
        .flex()
        .flex_none()
        .items_end()
        .gap(px(5.0))
        .h(px(HEADING))
        .px(px(10.0))
        .pb(px(5.0))
        .text_size(px(11.0))
        .line_height(px(16.0))
        .text_color(ink)
        .children(group.workspace.then(|| {
            div().flex().flex_none().items_center().h(px(16.0)).child(icon("folder-close").size(12.0).color(ink))
        }))
        .child(div().min_w_0().child(dsh_ui_prelude::components::truncated(group.title.clone())))
}

fn quick_placement(window: &Window) -> (f32, f32, f32) {
    let size = window.viewport_size();
    let place = if touch::is() { touch_placement } else { placement };
    place(f32::from(size.width), f32::from(size.height))
}

pub(super) fn placeholder(cx: &App) -> SharedString {
    local_copy(PLACEHOLDER_COPY, cx)
}

/// Grey rows for an answer on its way. Below others they would come and go with
/// every letter.
fn waiting(pending: bool, count: usize) -> usize {
    if count == 0 { search_skeleton_rows(pending, count) } else { 0 }
}

/// Let the box take its size and its highlight at once the next time it opens.
pub(super) fn settle() {
    motion::forget(HEIGHT_KEY);
    jump();
}

/// Let the highlight and the list take their next place at once.
pub(super) fn jump() {
    motion::forget(GLIDE_KEY);
    motion::forget(SCROLL_KEY);
}

/// What the keys do, below the list.
fn key_line(all: bool, cx: &App) -> impl IntoElement {
    let p = cx.theme().palette;
    let hint = |keys: &[&str], copy| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.0))
            .child(
                shortcut_keys(keys.iter().map(ToString::to_string).collect(), cx)
                    .text_size(px(11.0))
                    .text_color(p.alias_label_secondary),
            )
            .child(local_copy(copy, cx))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(14.0))
        .h(px(KEYS))
        .px(px(PAD + 10.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .border_t_1()
        .border_color(p.alias_border_l1)
        .text_size(px(11.0))
        .line_height(px(16.0))
        .text_color(p.alias_label_tertiary)
        .child(hint(&["↑", "↓"], MOVE_COPY))
        .children(all.then(|| hint(&["⇥"], NEXT_GROUP_COPY)))
        .child(hint(&["↵"], OPEN_COPY))
        .child(hint(&["esc"], CLOSE_COPY))
}

/// Rows in the place of the chats whose text is still being searched.
fn waiting_rows(count: usize, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let rows = div().flex().flex_none().flex_col().children((0..count).map(|index| {
        div().flex().items_center().gap(px(10.0)).h(px(row_height())).px(px(10.0)).child(
            div().size(px(16.0)).rounded(px(radius::XS)).bg(p.alias_bg_skeleton),
        ).child(
            div()
                .h(px(12.0))
                .w(gpui::relative(if index % 2 == 0 { 0.52 } else { 0.38 }))
                .rounded(px(radius::XS))
                .bg(p.alias_bg_skeleton),
        )
    }));
    if motion::reduced() {
        return rows.into_any_element();
    }
    rows.with_animation(
        "quick-search-waiting",
        Animation::new(metrics::SKELETON_PULSE).repeat(),
        |rows, phase| rows.opacity(metrics::skeleton_opacity(phase)),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_fits_its_window_and_stays_in_the_middle() {
        assert_eq!(placement(1280.0, 860.0), (560.0, 404.0, 185.0));
        assert_eq!(placement(480.0, 860.0), (448.0, 404.0, 185.0));
        let (width, list, top) = placement(360.0, 300.0);
        assert_eq!((width, list, top), (328.0, 182.0, 16.0));
        assert_eq!(top + FIELD + list + KEYS, 300.0 - MARGIN);
    }

    #[test]
    fn on_a_phone_only_the_lower_end_moves_with_the_keyboard() {
        let (closed, open) = (touch_placement(402.0, 778.0), touch_placement(402.0, 442.0));
        assert_eq!(closed, (386.0, 710.0, 8.0));
        assert_eq!((open.0, open.2), (closed.0, closed.2));
        assert_eq!(open.2 + FIELD + open.1, 442.0 - TOUCH_MARGIN);
    }

    #[test]
    fn rows_stand_below_the_headings_before_them() {
        assert_eq!(list_height(&[2, 3], 0), 12.0 + 2.0 * 28.0 + 5.0 * 36.0);
        assert_eq!(list_height(&[], 0), 48.0, "room for the note that nothing was found");
        assert_eq!(list_height(&[], 2), 84.0);
        assert_eq!(row_top(&[2, 3], 0), 34.0);
        assert_eq!(row_top(&[2, 3], 1), 70.0);
        assert_eq!(row_top(&[2, 3], 2), 134.0);
        assert_eq!(row_top(&[2, 3], 4) + row_height() + PAD, list_height(&[2, 3], 0));
    }

    #[test]
    fn chats_are_divided_by_workspace() {
        let row = |path: &str, id: &str| (SharedString::from(path.to_owned()), SharedString::from(id.to_owned()));
        let rows = vec![row("/b", "1"), row("/a", "2"), row("/b", "3"), row("", "4"), row("/a", "5")];
        let groups = by_workspace(rows);
        let seen: Vec<(&str, Vec<&str>)> =
            groups.iter().map(|(path, ids)| (path.as_ref(), ids.iter().map(AsRef::as_ref).collect())).collect();
        assert_eq!(seen, [("/b", vec!["1", "3"]), ("/a", vec!["2", "5"]), ("", vec!["4"])]);

        let ids = |count: usize| (0..count).map(|id| SharedString::from(id.to_string())).collect::<Vec<_>>();
        let path = SharedString::from("/a");
        assert_eq!(first_places(&path, ids(6), 5).len(), 6, "one chat over is listed itself");
        let places = first_places(&path, ids(9), 5);
        assert_eq!((places.len(), places.last()), (6, Some(&Place::More(path))));
    }

    #[test]
    fn tab_goes_from_group_to_group() {
        let sizes = [2, 3, 1];
        assert_eq!([0, 1, 2, 4, 5].map(|at| next_group(&sizes, at, false)), [2, 2, 5, 5, 0]);
        assert_eq!([0, 1, 2, 4, 5].map(|at| next_group(&sizes, at, true)), [5, 5, 0, 0, 2]);
        assert_eq!(next_group(&[4], 2, false), 0);
    }

    #[gpui::test]
    fn an_open_sidebar_search_can_reopen_on_the_compact_rail(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(Hero::new);
        cx.simulate_resize(gpui::size(px(1280.0), px(860.0)));
        hero.update_in(cx, |hero, window, cx| {
            assert!(hero.sidebar_open());
            hero.open_search(window, cx);
            assert!(!hero.quick_search_open());
        });
        cx.run_until_parked();
        cx.simulate_input("plugins");
        hero.update_in(cx, |hero, window, cx| {
            assert_eq!(hero.sessions.search.as_ref().unwrap().query, "plugins");
            hero.toggle_sidebar(window, cx);
            assert!(!hero.sidebar_open());
            hero.open_search(window, cx);
            assert!(hero.quick_search_open(), "search should open in the compact sidebar's box");
            assert_eq!(hero.sessions.search.as_ref().unwrap().query, "plugins");
        });
    }

    #[gpui::test]
    fn a_compact_sidebar_searches_in_the_box(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(1280.0), px(860.0)));
        cx.run_until_parked();
        let search = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| hero.update(cx, |hero, cx| hero.open_search(window, cx)));
            cx.run_until_parked();
        };
        let open = |cx: &mut gpui::VisualTestContext| hero.read_with(cx, |hero, _| hero.quick_search_open());
        let at = |cx: &mut gpui::VisualTestContext| {
            hero.read_with(cx, |hero, cx| {
                let places: Vec<_> = hero.quick_groups(cx).into_iter().flat_map(|group| group.places).collect();
                places[hero.quick_at(&places)].clone()
            })
        };
        search(cx);
        assert!(!open(cx), "an open sidebar has a field of its own");
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                hero.close_search(window, cx);
                hero.toggle_sidebar(window, cx);
            })
        });
        search(cx);
        assert!(open(cx));
        assert!(!hero.read_with(cx, |hero, _| hero.sidebar_open()), "the sidebar stays compact");
        assert_eq!(at(cx), Place::NewSession);
        cx.simulate_keystrokes("down");
        assert_eq!(at(cx), Place::Page(Panel::ALL[0]));
        cx.simulate_keystrokes("up up");
        assert_eq!(at(cx), Place::Settings, "the list goes round");
        cx.simulate_keystrokes("escape");
        assert!(!open(cx));
        search(cx);
        assert_eq!(at(cx), Place::NewSession, "it opens at its top again");
        cx.simulate_input("plug");
        cx.run_until_parked();
        assert_eq!(at(cx), Place::Page(Panel::Plugins));
        cx.simulate_keystrokes("enter");
        assert!(!open(cx));
        assert_eq!(hero.read_with(cx, |hero, _| hero.pages.active), Some(Panel::Plugins));
        search(cx);
        cx.simulate_click(point(px(40.0), px(700.0)), gpui::Modifiers::default());
        assert!(!open(cx), "a click beside it closes it");
    }

    #[gpui::test]
    fn the_keys_go_through_the_workspaces(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(1280.0), px(860.0)));
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                // Used last: b8, then a workspace of eight chats, then a single one.
                let row = |id: String, cwd: &str, at: i64| {
                    serde_json::from_value(serde_json::json!({ "sessionId": id, "cwd": cwd, "updatedAt": at })).unwrap()
                };
                hero.sessions.items = (1..=8).map(|n| row(format!("b{n}"), "/work/b", 100 + n)).collect();
                hero.sessions.items.push(row("a1".into(), "/work/a", 50));
                hero.toggle_sidebar(window, cx);
                hero.open_search(window, cx);
            })
        });
        cx.run_until_parked();
        let session = |id: &'static str| Place::Session(id.into());
        let rows = |cx: &mut gpui::VisualTestContext| {
            hero.read_with(cx, |hero, cx| hero.quick_groups(cx).into_iter().flat_map(|group| group.places).collect::<Vec<_>>())
        };
        let at = |cx: &mut gpui::VisualTestContext| {
            let rows = rows(cx);
            hero.read_with(cx, |hero, _| rows[hero.quick_at(&rows)].clone())
        };
        let more = Place::More("/work/b".into());
        assert_eq!(
            rows(cx)[..8],
            [session("b8"), session("b7"), session("b6"), session("b5"), session("b4"), more.clone(), session("a1"), Place::NewSession]
        );
        cx.simulate_keystrokes("down");
        assert_eq!(at(cx), session("b7"));
        cx.simulate_keystrokes("tab");
        assert_eq!(at(cx), session("a1"), "the first chat of the next workspace");
        cx.simulate_keystrokes("up");
        assert_eq!(at(cx), more, "back over the heading");
        cx.simulate_keystrokes("enter");
        assert!(hero.read_with(cx, |hero, _| hero.quick_search_open()), "more chats, in the same box");
        assert_eq!(at(cx), session("b3"), "the first of the chats that came");
        assert_eq!(rows(cx).iter().filter(|row| matches!(row, Place::Session(_))).count(), 9);
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(at(cx), Place::NewSession, "round to the last group");
        cx.simulate_keystrokes("shift-tab enter");
        assert!(!hero.read_with(cx, |hero, _| hero.quick_search_open()));
    }

    #[gpui::test]
    fn the_list_follows_the_keys_until_the_wheel_moves_it(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(1280.0), px(860.0)));
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                hero.sessions.items = (0..40)
                    .map(|n| {
                        let row = serde_json::json!({ "sessionId": format!("s{n}"), "cwd": format!("/work/{}", n / 5), "updatedAt": 100 - n });
                        serde_json::from_value(row).unwrap()
                    })
                    .collect();
                hero.toggle_sidebar(window, cx);
                hero.open_search(window, cx);
            })
        });
        cx.run_until_parked();
        let search = |cx: &mut gpui::VisualTestContext| {
            hero.read_with(cx, |hero, _| {
                let search = hero.sessions.search.as_ref().unwrap();
                (search.reveal, -f32::from(search.scroll.offset().y))
            })
        };
        for _ in 0..12 {
            cx.simulate_keystrokes("down");
        }
        let (Some(reveal), _) = search(cx) else { panic!("the list goes to the row") };
        assert!(reveal > 100.0, "{reveal}");
        let list = hero.read_with(cx, |hero, _| hero.sessions.search.as_ref().unwrap().scroll.bounds());
        assert!(list.contains(&point(px(640.0), px(400.0))), "the box is in the window: {list:?}");
        cx.simulate_event(gpui::ScrollWheelEvent {
            position: point(px(640.0), px(400.0)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-30.0))),
            ..Default::default()
        });
        assert_eq!(search(cx).0, None, "the wheel takes over");
        cx.simulate_keystrokes("down");
        assert!(search(cx).0.is_some());
        cx.simulate_input("s");
        assert_eq!(search(cx), (None, 0.0), "typing starts at the top");
    }

    #[gpui::test]
    fn chats_found_by_their_text_stay_until_the_next_answer(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(1280.0), px(860.0)));
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                hero.sessions.items = vec![
                    serde_json::from_value(serde_json::json!({ "sessionId": "x1", "cwd": "/work/a", "updatedAt": 1 })).unwrap(),
                ];
                hero.toggle_sidebar(window, cx);
                hero.open_search(window, cx);
            })
        });
        cx.run_until_parked();
        let answer = |cx: &mut gpui::VisualTestContext, answer: Result<serde_json::Value, String>| {
            hero.update(cx, |hero, _| {
                let page = answer.map(|page| serde_json::from_value(page).unwrap());
                hero.sessions.search.as_mut().unwrap().answered(page);
            })
        };
        // A chat that only its text matches.
        let found = serde_json::json!({ "type": "matches", "items": [{ "sessionId": "x1" }] });
        let done = serde_json::json!({ "type": "done", "hasMore": false, "available": true, "complete": true });
        // The chats listed, and whether grey rows stand in for more.
        let list = |cx: &mut gpui::VisualTestContext| {
            hero.read_with(cx, |hero, cx| {
                let chats = hero.quick_groups(cx).iter().flat_map(|group| &group.places).filter(|place| matches!(place, Place::Session(_))).count();
                let search = hero.sessions.search.as_ref().unwrap();
                (chats, search.pending, waiting(search.pending, chats) > 0)
            })
        };
        cx.simulate_input("zq");
        assert_eq!(list(cx), (0, true, true), "nothing to show yet");
        answer(cx, Ok(found.clone()));
        assert_eq!(list(cx), (1, true, false), "more may come");
        answer(cx, Ok(done.clone()));
        assert_eq!(list(cx), (1, false, false));
        cx.simulate_input("w");
        assert_eq!(list(cx), (1, true, false), "one more letter of the same word");
        cx.simulate_keystrokes("backspace");
        assert_eq!(list(cx), (1, true, false), "one letter less");
        answer(cx, Ok(done.clone()));
        assert_eq!(list(cx), (0, false, false), "what was found is not for this text");
        cx.simulate_keystrokes("left");
        cx.simulate_input("k");
        assert_eq!(list(cx), (0, true, true), "another word");
        answer(cx, Ok(found.clone()));
        cx.simulate_keystrokes("right");
        cx.simulate_input("j");
        assert_eq!(list(cx).0, 1);
        answer(cx, Err("no connection".into()));
        assert_eq!(list(cx), (0, false, false), "what was found is not for this text");
    }

    #[test]
    fn the_highlighted_row_scrolls_into_view() {
        assert_eq!(revealed(0.0, 34.0, 200.0), 0.0);
        assert_eq!(revealed(0.0, 206.0, 200.0), 48.0, "down by what is hidden below");
        assert_eq!(revealed(120.0, 34.0, 200.0), 0.0, "back up to the heading");
        assert_eq!(revealed(20.0, 100.0, 200.0), 20.0);
    }
}
