//! Expanded bodies of tool rows: the terminal, diff, read, search, web,
//! details and question cards, and the input/output text (`ToolRow` and the
//! `ui-primitives` blocks it opens).
//!
//! Folds and scroll positions are keyed here, because GPUI drops element state
//! when a transcript row scrolls out of view.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dsh_client_ui_primitives::units::u129b::{
    AnsiLine, prompt_label, terminal::styled_terminal_line, terminal_lines_empty,
    visible_terminal_lines,
};
use dsh_client_ui_primitives::units::u130a::diff_block::{DiffRow, DiffRowKind, diff_copy_text};
use dsh_client_ui_primitives::units::u146c::code_highlighting::language_for_path;
use dsh_client_ui_tool::units::u127a::{
    AskQuestionCardModel, CHAT_DIFF_MAX_LINES, CHAT_READ_MAX_LINES, CHAT_SEARCH_MAX_LINES,
    ImageCardModel, LocalizedTerminalCardModel, ReadCardModel, SearchCardModel, SearchCardProps,
    ToolDetailItem, ToolDetailsModel, ToolRowState, WebCardModelProps,
};
use dsh_client_ui_trajectory::units::u136b::InspectTarget;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::scrollbar::Scrollbar;
use dsh_ui_prelude::{ActiveTheme, Elevation, Localize, icon};
use gpui::{
    AnyElement, App, Div, FontFeatures, FontWeight, HighlightStyle, Hsla,
    InteractiveElement, IntoElement, ParentElement, Rgba, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement, Styled, StyledText, Transformation, WeakEntity, Window, div,
    prelude::FluentBuilder, px, radians, svg,
};

use super::tool_call::{Body, View};
use super::{Hero, clip, highlight, md};

const CODE: f32 = 11.0;

thread_local! {
    /// Folds switched from their closed default.
    static FOLDS: RefCell<HashSet<String>> = RefCell::default();
    static SCROLLERS: RefCell<HashMap<String, (ScrollHandle, Scrollbar)>> = RefCell::default();
}

/// Forget the conversation being left.
pub(super) fn reset() {
    super::cordis_cards::reset();
    super::program_call::reset();
    FOLDS.with_borrow_mut(HashSet::clear);
    SCROLLERS.with_borrow_mut(HashMap::clear);
}

fn unfolded(key: &str) -> bool {
    FOLDS.with_borrow(|folds| folds.contains(key))
}

fn flip(key: String) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        FOLDS.with_borrow_mut(|folds| {
            if !folds.remove(&key) {
                folds.insert(key.clone());
            }
        });
        window.refresh();
        cx.stop_propagation();
    }
}

/// Text in the code family at `line` px per row.
pub(super) fn mono(element: Div, line: f32, cx: &App) -> Div {
    let mut element = element
        .font_family(cx.theme().typography.code_family.clone())
        .text_size(px(CODE))
        .line_height(px(line));
    // The bundled code face joins operators such as `->`; the oracle's does not.
    element
        .text_style()
        .get_or_insert_with(Default::default)
        .font_features = Some(FontFeatures::disable_ligatures());
    element
}

/// A code-block surface seated under its row.
fn surface(bordered: bool, cx: &App) -> Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .my(px(4.0))
        .ml(px(4.0))
        .rounded(px(radius::LG))
        .bg(p.alias_markdown_code_block)
        .when(bordered, |card| {
            card.border(hairline()).border_color(p.alias_border_l1)
        })
}

/// The kept scroll position and bar of the scroller `key`.
pub(super) fn scroller(key: &str) -> (ScrollHandle, Scrollbar) {
    SCROLLERS.with_borrow_mut(|all| all.entry(key.to_owned()).or_default().clone())
}

/// `content` in a box of at most `max` px that scrolls on its own and leaves
/// a gesture begun at its end to the transcript.
pub(super) fn capped(key: String, max: f32, content: impl IntoElement, cx: &App) -> Div {
    let theme = cx.theme();
    let (handle, bar) = scroller(&key);
    let (scrolled, scroll_key) = (handle.clone(), key.clone());
    div()
        .relative()
        .min_w_0()
        .child(
            div()
                .id(SharedString::from(key))
                .max_h(px(max))
                .overflow_hidden()
                .track_scroll(&handle)
                .on_scroll_wheel(move |event, window, cx| {
                    super::wheel::scroll(&scroll_key, &scrolled, event, window, cx);
                })
                .child(div().flex_none().child(content)),
        )
        .child(
            bar.always(
                &handle,
                theme.scrollbar_thumb(Elevation::L1, false),
                theme.scrollbar_thumb(Elevation::L1, true),
            )
            .right(px(2.0)),
        )
}

/// Rows before and after the fold, and how many it hides.
fn fold(total: usize, max: usize, open: bool) -> (usize, usize, usize) {
    let hidden = total.saturating_sub(max);
    if hidden == 0 || open {
        (total, total, hidden)
    } else {
        let head = max.div_ceil(2);
        (head, total - (max - head), hidden)
    }
}

/// "… 12 more rows", or "Collapse" once open.
fn fold_button(key: String, hidden: usize, open: bool, rest: &str, cx: &App) -> Stateful<Div> {
    let p = cx.theme().palette;
    let label = if open {
        cx.t("common", "collapse")
    } else {
        cx.t_with("conversation", rest, &[("count", &hidden.to_string())])
    };
    div()
        .id(SharedString::from(key.clone()))
        .text_color(p.alias_label_tertiary)
        .cursor_pointer()
        .on_click(flip(key))
        .child(label)
}

/// "Copy", reading "Copied" for a second after a press.
fn copy_text(key: String, text: String, line: f32, cx: &App) -> Stateful<Div> {
    let label = clip::label(&key, cx.t("common", "copy"), cx.t("common", "copied"));
    div()
        .id(SharedString::from(key.clone()))
        .flex_none()
        .cursor_pointer()
        .font_family(cx.theme().typography.text_family.clone())
        .text_size(px(13.0))
        .line_height(px(line))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 8.0)), dsh_ui_prelude::touch::slop(line))
        .text_color(cx.theme().palette.alias_label_secondary)
        .on_click(move |_, window, cx| clip::copy(&key, text.clone(), window, cx))
        .child(label)
}

type Open = Rc<dyn Fn(String, Option<u64>, &mut Window, &mut App)>;

/// The body under an open tool row, and the Inspect control that hovering the
/// call reveals. `group` names the hover group of the whole call.
pub(super) fn body(
    key: &str,
    group: SharedString,
    view: &View,
    call_id: &str,
    typ: super::steps::Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let body = view.body.as_ref()?;
    let failed = view.state == ToolRowState::Error;
    let open: Open = {
        let hero = hero.clone();
        Rc::new(move |path, line, window, cx| {
            let _ = hero.update(cx, |hero, cx| {
                hero.open_workspace_file(path, line, window, cx);
            });
        })
    };
    let card = match body {
        Body::Ask(card) => ask(key, card, typ.body, cx),
        Body::Terminal {
            model,
            lines,
            exit,
        } => {
            let output = model.card.output.as_deref().unwrap_or_default();
            let lines = lines.get_or_init(|| visible_terminal_lines(output));
            terminal(key, model, lines, exit.clone(), cx)
        }
        Body::Diff {
            rows,
            paths,
            failure,
        } => {
            let card = diff(key, rows, paths, cx);
            match failure {
                None => card,
                Some(failure) => div()
                    .flex()
                    .flex_col()
                    .child(card)
                    .child(text_sections(key, None, Some(failure.clone()), true, cx))
                    .into_any_element(),
            }
        }
        Body::Read(model) => read(key, model, cx),
        Body::Image { model, pictures } => image(key, model, pictures, typ.session, &open, hero, cx),
        Body::Search(model) => search(key, model, cx),
        Body::Web(model) => web(key, model, cx),
        Body::Details(model) => details(key, model, &open, cx),
        Body::Timeline(receipt) => super::timeline_card::card(key, receipt, hero, cx),
        Body::Action { raw, input, output, pictures } => {
            use super::message_images::Attached;
            // Only an expanded screenshot reaches the loader. Keep logged I/O
            // available while loading or after a failed read; the gallery owns retry.
            let ready = !pictures.is_empty() && pictures.iter().all(|picture| {
                matches!(picture, Attached::Image(image) if matches!(image.loaded(typ.session, cx), Ok(Some(_))))
            });
            let labels = |id| {
                let locale = cx.global::<dsh_ui_prelude::Catalog>().locale().code();
                SharedString::from(super::computer_use::copy::text(locale, id, &[]))
            };
            div().flex().flex_col().gap(px(8.0))
                .when(!pictures.is_empty(), |column| {
                    column.child(div().mt(px(4.0)).ml(px(4.0)).child(super::message_images::gallery(
                        key, pictures, typ.session, hero, cx,
                    )))
                })
                .when(!ready, |column| {
                    let input = raw.as_ref().map(|raw| input.get_or_init(|| {
                        serde_json::from_str::<serde_json::Value>(raw)
                            .and_then(|value| serde_json::to_string_pretty(&value))
                            .map(SharedString::from).unwrap_or_else(|_| raw.clone())
                    }).clone());
                    column.child(labeled_sections(key, input, output.clone(), failed,
                        [labels("row.input"), labels("row.output")], cx))
                })
                .into_any_element()
        }
        Body::Computer { pictures, output } => div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .when(!pictures.is_empty(), |column| {
                column.child(div().mt(px(4.0)).ml(px(4.0)).child(super::message_images::gallery(
                    key, pictures, typ.session, hero, cx,
                )))
            })
            .when(output.is_some(), |column| {
                column.child(text_sections(key, None, output.clone(), failed, cx))
            })
            .into_any_element(),
        Body::Text {
            program,
            input,
            output,
            pictures,
        } => div()
            .flex()
            .flex_col()
            .when(!pictures.is_empty(), |column| {
                column.child(div().my(px(4.0)).ml(px(4.0)).child(super::message_images::gallery(
                    key, pictures, typ.session, hero, cx,
                )))
            })
            .when_some(program.as_ref(), |column, program| {
                let code = md::code_card(
                    format!("{key}:program"),
                    Some("typescript"),
                    program,
                    true,
                    cx,
                );
                column.child(
                    capped(format!("{key}:program-scroll"), 260.0, code, cx)
                        .my(px(4.0))
                        .ml(px(4.0)),
                )
            })
            .when(input.is_some() || output.is_some(), |column| {
                column.child(text_sections(
                    key,
                    input.clone(),
                    output.clone(),
                    failed,
                    cx,
                ))
            })
            .into_any_element(),
    };
    let details = matches!(body, Body::Details(_));
    Some(
        div()
            .relative()
            .flex()
            .flex_col()
            .child(card)
            .child(if matches!(body, Body::Action { .. }) {
                let locale = cx.global::<dsh_ui_prelude::Catalog>().locale().code();
                let label = super::computer_use::copy::text(locale, "row.inspect", &[]);
                inspect_pill(key, group, call_id, label.into(), hero, cx)
            } else {
                inspect(key, group, call_id, details, hero, cx)
            })
            .into_any_element(),
    )
}

/// The pill that opens the call in Trajectory.
fn inspect(
    key: &str,
    group: SharedString,
    call_id: &str,
    floating: bool,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let pill = pill(key, group, call_id, cx.t("conversation", "row.inspect"), hero, cx);
    if floating {
        pill.absolute()
            .top(px(12.0))
            .right(px(12.0))
            .into_any_element()
    } else {
        div()
            .flex()
            .mt(px(4.0))
            .mb(px(2.0))
            .ml(px(4.0))
            .child(pill)
            .into_any_element()
    }
}

/// `InspectButton` below a card body, with the card's own label.
pub(super) fn inspect_pill(
    key: &str,
    group: SharedString,
    target: impl Into<InspectTarget>,
    label: SharedString,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .mt(px(4.0))
        .mb(px(2.0))
        .ml(px(4.0))
        .child(pill(key, group, target, label, hero, cx))
        .into_any_element()
}

fn pill(
    key: &str,
    group: SharedString,
    target: impl Into<InspectTarget>,
    label: SharedString,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let hero = hero.clone();
    let target = target.into();
    let hover = p.alias_interactive_bg_hover_solid;
    let pill = div()
        .id(SharedString::from(format!("{key}:inspect")))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 4.0)), dsh_ui_prelude::touch::slop(20.0))
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .border(hairline())
        .border_color(p.alias_border_l3)
        .bg(p.alias_bg_base)
        .text_size(px(11.0))
        .line_height(px(16.0))
        .text_color(p.alias_label_secondary)
        .cursor_pointer();
    dsh_ui_prelude::touch::reveal(pill, group)
        .hover(move |pill| pill.bg(hover))
        .on_click(move |_, window, cx| {
            let _ = hero.update(cx, |hero, cx| {
                hero.inspect_record(target.clone(), window, cx);
            });
        })
        .child(
            icon("inspect-outline")
                .size(14.0)
                .color(p.alias_label_secondary),
        )
        .child(label)
}

/// The IN and OUT sections, each scrolling on its own beside its label.
fn text_sections(
    key: &str,
    input: Option<SharedString>,
    output: Option<SharedString>,
    failed: bool,
    cx: &App,
) -> AnyElement {
    labeled_sections(key, input, output, failed, [
        cx.t("conversation", "row.input"),
        cx.t("conversation", "row.output"),
    ], cx)
}

fn labeled_sections(
    key: &str,
    input: Option<SharedString>,
    output: Option<SharedString>,
    failed: bool,
    labels: [SharedString; 2],
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let shown = [input.is_some(), output.is_some()];
    // Both labels share the wider one's column.
    let gutter = labels
        .iter()
        .zip(shown)
        .filter(|(_, shown)| *shown)
        .map(|(label, _)| {
            label
                .chars()
                .map(|ch| if ch.is_ascii() { 6.6 } else { CODE })
                .sum::<f32>()
        })
        .fold(0.0, f32::max)
        .ceil();
    let section = |name: &str, label: SharedString, text: SharedString, color: Rgba| {
        div()
            .flex()
            .gap(px(14.0))
            .pl(px(16.0))
            .child(
                div()
                    .flex_none()
                    .w(px(gutter))
                    .pt(px(12.0))
                    .text_color(p.alias_label_caption)
                    .child(gpui::unselectable(label)),
            )
            .child(
                capped(
                    format!("{key}:{name}"),
                    150.0,
                    div()
                        .py(px(12.0))
                        .pr(px(16.0))
                        .whitespace_normal()
                        .text_color(color)
                        .child(text),
                    cx,
                )
                .flex_1(),
            )
    };
    let [input_label, output_label] = labels;
    mono(surface(true, cx), 16.0, cx)
        .when_some(input, |card, text| {
            card.child(section("in", input_label, text, p.alias_label_secondary))
        })
        .when(shown == [true, true], |card| {
            card.child(div().h(hairline()).bg(p.alias_border_l2))
        })
        .when_some(output, |card, text| {
            let color = if failed {
                p.alias_state_error_primary
            } else {
                p.alias_label_secondary
            };
            card.child(section("out", output_label, text, color))
        })
        .into_any_element()
}

const GUTTER: f32 = 30.0;
const TERMINAL_LINE: f32 = 18.0;

/// `TerminalBlock`: the command banner over its output.
fn terminal(
    key: &str,
    model: &LocalizedTerminalCardModel,
    lines: &[AnsiLine],
    exit: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    let empty = terminal_lines_empty(lines);
    let p = cx.theme().palette;
    let card = &model.card;
    let background = card.background == Some(true);
    let body = !background && (!card.running || !empty);
    let dot = (!background || card.running).then(|| {
        let seat = |size: f32| {
            div()
                .absolute()
                .left(px(8.0 - GUTTER))
                .top(px((TERMINAL_LINE - size) / 2.0))
                .size(px(size))
        };
        if card.running {
            seat(10.0)
                .child(spinner(
                    format!("{key}:running"),
                    10.0,
                    p.alias_label_tertiary.into(),
                ))
                .into_any_element()
        } else {
            seat(10.0)
                .p(px(2.0))
                .child(div().size_full().rounded_full().bg(if exit.is_some() {
                    p.alias_state_error_primary
                } else {
                    p.alias_state_success_primary
                }))
                .into_any_element()
        }
    });
    let command = model.command.strip_suffix('\n').unwrap_or(&model.command);
    let prompt = div()
        .flex()
        .flex_col()
        .pt(px(9.0))
        .pb(px(9.0))
        .pl(px(GUTTER))
        .children(command.split('\n').enumerate().map(|(ix, line)| {
            let cwd = card
                .cwd
                .as_deref()
                .filter(|_| ix == 0)
                .map_or_else(|| "$".to_owned(), |cwd| prompt_label(cwd, None));
            div()
                .relative()
                .flex()
                .items_start()
                .gap(px(8.0))
                .min_h(px(TERMINAL_LINE))
                .child(
                    div()
                        .flex_none()
                        .text_color(p.alias_label_tertiary)
                        .child(cwd),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .text_color(p.alias_label_primary)
                        .child(line.to_owned()),
                )
        }));
    // The dot sits outside the prompt's own box, over the card's gutter.
    let prompt = div()
        .relative()
        .child(prompt)
        .children(dot.map(|dot| div().absolute().left(px(GUTTER)).top(px(9.0)).child(dot)));
    let header = div()
        .flex()
        .items_start()
        .gap(px(12.0))
        .pr(px(14.0))
        .child(capped(format!("{key}:command"), 150.0, prompt, cx).flex_1())
        .when_some(exit, |header, exit| {
            header.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .mt(px(9.0))
                    .h(px(TERMINAL_LINE))
                    .px(px(8.0))
                    .rounded_full()
                    .bg(p.alias_bg_layer_2)
                    .font_family(cx.theme().typography.text_family.clone())
                    .text_size(px(12.0))
                    .text_color(p.alias_state_error_primary)
                    .child(exit),
            )
        })
        .when(!background && !card.running && !empty, |header| {
            let text = card.output.clone().unwrap_or_default();
            header.child(copy_text(format!("{key}:copy"), text, TERMINAL_LINE, cx).mt(px(9.0)))
        });
    let output = body.then(|| {
        let seat = div().pl(px(GUTTER)).pr(px(14.0)).py(px(12.0));
        if empty {
            return seat
                .text_color(p.alias_label_tertiary)
                .child(cx.t("conversation", "terminal.noOutput"))
                .into_any_element();
        }
        let content = seat
            .flex()
            .flex_col()
            .text_color(p.alias_label_primary)
            .children(lines.iter().map(|line| {
                div()
                    .min_h(px(TERMINAL_LINE))
                    .whitespace_normal()
                    .child(styled_terminal_line(line, cx))
            }));
        capped(format!("{key}:output"), 224.0, content, cx).into_any_element()
    });
    mono(surface(true, cx), TERMINAL_LINE, cx)
        .child(header)
        .when_some(output, |card, output| {
            card.child(div().h(hairline()).bg(p.alias_border_l2))
                .child(output)
        })
        .into_any_element()
}

pub(super) fn spinner(id: String, size: f32, color: Hsla) -> AnyElement {
    let glyph = move || {
        svg()
            .path(dsh_ui_prelude::icons::icon_asset_path(
                "loading-outline",
                dsh_ui_prelude::icons::IconWeight::Regular,
            ))
            .size(px(size))
            .text_color(color)
    };
    if super::motion::reduced() {
        return glyph().into_any_element();
    }
    let turn = std::time::Duration::from_millis(1500);
    gpui::live(SharedString::from(id), turn, move |t| {
        glyph().with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))
    })
    .into_any_element()
}

/// Rows that fill the card and scroll sideways together unless wrapped.
pub(super) fn code_rows(
    key: String,
    wrapped: bool,
    (top, bottom): (f32, f32),
    rows: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let size = cx.theme().typography.code_font_size;
    let column = div()
        .flex()
        .flex_col()
        .pt(px(top))
        .pb(px(bottom))
        .children(rows);
    let mut body = div()
        .id(SharedString::from(format!("{key}:rows")))
        .font_family(cx.theme().typography.code_family.clone())
        .text_size(px(size))
        .line_height(px(8.0 + size));
    body.text_style()
        .get_or_insert_with(Default::default)
        .font_features = Some(FontFeatures::disable_ligatures());
    if wrapped {
        return body.child(column.whitespace_normal()).into_any_element();
    }
    // A vertical wheel over the card keeps scrolling the transcript.
    body.style().restrict_scroll_to_axis = Some(true);
    body.flex()
        .items_start()
        .overflow_x_scroll()
        .whitespace_nowrap()
        .child(column.flex_none().min_w_full())
        .into_any_element()
}

/// `DiffBlock`: changed lines with three lines of context.
fn diff(key: &str, rows: &[DiffRow], paths: &[String], cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let key = format!("{key}:diff");
    let lang = paths
        .first()
        .and_then(|path| language_for_path(path))
        .filter(|lang| {
            paths
                .iter()
                .all(|path| language_for_path(path).as_ref() == Some(lang))
        });
    let wrapped = md::wraps(&key, false);
    let fold_key = format!("{key}:fold");
    let open = unfolded(&fold_key);
    let (head, tail, hidden) = fold(rows.len(), CHAT_DIFF_MAX_LINES, open);
    let line = cx.theme().typography.code_font_size + 8.0;
    let row = |row: &DiffRow| {
        let (prefix, color, fill): (&str, Rgba, Option<Rgba>) = match row.kind {
            DiffRowKind::Path => ("", p.alias_label_secondary, None),
            DiffRowKind::Gap => ("", p.alias_label_tertiary, None),
            DiffRowKind::Context => ("  ", p.alias_label_secondary, None),
            DiffRowKind::Del => (
                "- ",
                p.alias_state_error_primary,
                Some(p.alias_code_diff_deleted),
            ),
            DiffRowKind::Add => (
                "+ ",
                p.alias_state_success_primary,
                Some(p.alias_code_diff_added),
            ),
        };
        div()
            .relative()
            .min_h(px(line))
            .px(px(md::code_side()))
            .text_color(color)
            .when(row.kind == DiffRowKind::Path, |row| {
                row.font_weight(FontWeight::MEDIUM)
            })
            .when_some(fill, |row, fill| {
                row.bg(fill).child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(3.0))
                        .bg(color),
                )
            })
            .child(format!("{prefix}{}", row.text))
            .into_any_element()
    };
    let mut lines: Vec<AnyElement> = rows[..head].iter().map(row).collect();
    if hidden > 0 {
        lines.push(
            fold_button(fold_key, hidden, open, "diff.expandRest", cx)
                .px(px(md::code_side()))
                .into_any_element(),
        );
    }
    lines.extend(rows[tail..].iter().map(row));
    surface(false, cx)
        .overflow_hidden()
        .child(gpui::unselectable(md::code_bar(
            md::CodeBar {
                key: &key,
                lang: lang.as_deref(),
                title: None,
                status: None,
                copy: Some(diff_copy_text(rows)),
                wrapped,
                rewraps: true,
            },
            cx,
        )))
        .child(code_rows(key, wrapped, (6.0, 20.0), lines, cx))
        .into_any_element()
}

/// `ReadBlock`: the returned lines with their file line numbers.
fn read(key: &str, model: &ReadCardModel, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    let key = format!("{key}:read");
    let lang = model.lang.as_deref();
    let raw = model
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let spans = lang.and_then(|lang| highlight::spans(&raw, lang));
    // Byte range of each line inside the highlighted window.
    let ranges: Vec<std::ops::Range<usize>> = model
        .lines
        .iter()
        .scan(0, |at, line| {
            let start = *at;
            *at += line.text.len() + 1;
            Some(start..start + line.text.len())
        })
        .collect();
    let digits = model
        .lines
        .iter()
        .map(|line| line.number.to_string().len())
        .max()
        .unwrap_or(0)
        .max(3);
    let gutter = digits as f32 * theme.typography.code_font_size * 0.6;
    let wrapped = md::wraps(&key, false);
    let fold_key = format!("{key}:fold");
    let open = unfolded(&fold_key);
    let (head, tail, hidden) = fold(model.lines.len(), CHAT_READ_MAX_LINES, open);
    let line_height = theme.typography.code_font_size + 8.0;
    let row = |ix: usize| {
        let line = &model.lines[ix];
        let range = &ranges[ix];
        let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = spans
            .iter()
            .flat_map(|spans| spans.iter())
            .filter(|span| span.range.start < range.end && span.range.end > range.start)
            .filter_map(|span| {
                let start = span.range.start.max(range.start) - range.start;
                let end = span.range.end.min(range.end) - range.start;
                Some((start..end, span.style(theme.appearance)?))
            })
            .collect();
        div()
            .flex()
            .min_h(px(line_height))
            .px(px(md::code_side()))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .w(px(gutter))
                    .mr(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(gpui::unselectable(div().child(line.number.to_string()))),
            )
            .child(
                div()
                    .min_w_0()
                    .when(wrapped, |text| text.flex_1())
                    .text_color(p.alias_label_primary)
                    .child(
                        StyledText::new(SharedString::from(line.text.clone()))
                            .with_highlights(highlights),
                    ),
            )
            .into_any_element()
    };
    let mut lines: Vec<AnyElement> = (0..head).map(row).collect();
    if hidden > 0 {
        lines.push(
            fold_button(fold_key, hidden, open, "read.expandRest", cx)
                .pl(px(22.0 + gutter + 12.0))
                .into_any_element(),
        );
    }
    lines.extend((tail..model.lines.len()).map(row));
    let shown = model.lines.len();
    let status = (shown < model.total_lines).then(|| {
        cx.t_with(
            "conversation",
            "read.window",
            &[
                ("shown", &shown.to_string()),
                ("total", &model.total_lines.to_string()),
            ],
        )
    });
    surface(false, cx)
        .child(gpui::unselectable(md::code_bar(
            md::CodeBar {
                key: &key,
                lang,
                title: Some(model.label.clone().into()),
                status,
                copy: (shown > 0).then_some(raw),
                wrapped,
                rewraps: true,
            },
            cx,
        )))
        .child(code_rows(key, wrapped, (6.0, 20.0), lines, cx))
        .into_any_element()
}

enum SearchRow<'a> {
    File {
        ix: usize,
        path: &'a str,
        count: usize,
    },
    Match {
        file: usize,
        number: usize,
        line: &'a str,
    },
    Path(&'a str),
}

/// `SearchBlock`: matches grouped by file, or a list of paths.
fn search(key: &str, model: &SearchCardModel, cx: &App) -> AnyElement {
    const LINE: f32 = 22.0;
    let p = cx.theme().palette;
    let collapsed = |ix: usize| unfolded(&format!("{key}:file:{ix}"));
    let (summary, rows, copy) = match &model.card {
        SearchCardProps::Paths {
            paths,
            truncated,
            total,
        } => (
            cx.t_with(
                "conversation",
                if *truncated {
                    "search.paths.truncated"
                } else {
                    "search.paths"
                },
                &[
                    ("shown", &paths.len().to_string()),
                    ("total", &total.to_string()),
                ],
            ),
            paths.iter().map(|path| SearchRow::Path(path)).collect(),
            paths.join("\n"),
        ),
        SearchCardProps::Matches {
            files,
            truncated,
            total,
        } => {
            let shown: usize = files.iter().map(|file| file.matches.len()).sum();
            let mut rows = Vec::new();
            for (ix, file) in files.iter().enumerate() {
                rows.push(SearchRow::File {
                    ix,
                    path: &file.path,
                    count: file.matches.len(),
                });
                if !collapsed(ix) {
                    rows.extend(file.matches.iter().map(|found| SearchRow::Match {
                        file: ix,
                        number: found.line_number,
                        line: &found.line,
                    }));
                }
            }
            let copy = files
                .iter()
                .map(|file| {
                    std::iter::once(file.path.clone())
                        .chain(
                            file.matches
                                .iter()
                                .map(|found| format!("{}: {}", found.line_number, found.line)),
                        )
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            let summary = cx.t_with(
                "conversation",
                if *truncated {
                    "search.matches.truncated"
                } else {
                    "search.matches"
                },
                &[
                    ("shown", &shown.to_string()),
                    ("total", &total.to_string()),
                    ("files", &files.len().to_string()),
                ],
            );
            (summary, rows, copy)
        }
    };
    let fold_key = format!("{key}:fold");
    let open = unfolded(&fold_key);
    let (head, mut tail, hidden) = fold(rows.len(), CHAT_SEARCH_MAX_LINES, open);
    let draw = |row: &SearchRow<'_>| match row {
        SearchRow::Path(path) => div()
            .min_h(px(LINE))
            .pl(px(14.0))
            .child((*path).to_owned())
            .into_any_element(),
        SearchRow::Match { number, line, .. } => div()
            .flex()
            .min_h(px(LINE))
            .pl(px(14.0))
            .child(
                div()
                    .flex_none()
                    .text_color(p.alias_label_tertiary)
                    .child(format!("{number}: ")),
            )
            .child((*line).to_owned())
            .into_any_element(),
        SearchRow::File { ix, path, count } => {
            let key = format!("{key}:file:{ix}");
            div()
                .id(SharedString::from(key.clone()))
                .flex()
                .gap(px(8.0))
                .min_h(px(LINE))
                .px(px(14.0))
                .cursor_pointer()
                .on_click(flip(key))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child((*path).to_owned()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(p.alias_label_tertiary)
                        .child(count.to_string()),
                )
                .into_any_element()
        }
    };
    let mut lines: Vec<AnyElement> = rows[..head].iter().map(draw).collect();
    if hidden > 0 {
        lines.push(
            fold_button(fold_key, hidden, open, "search.expandRest", cx)
                .px(px(14.0))
                .into_any_element(),
        );
    }
    // A tail that starts inside a file repeats that file's header in place of
    // its first match.
    if let Some(SearchRow::Match { file, .. }) = rows.get(tail) {
        let owner = |row: &&SearchRow<'_>| matches!(row, SearchRow::File { ix, .. } if ix == file);
        if rows[..head].iter().find(owner).is_none()
            && let Some(header) = rows.iter().find(owner)
        {
            lines.push(draw(header));
            tail += 1;
        }
    }
    lines.extend(rows[tail..].iter().map(draw));
    let empty = rows.is_empty();
    let size = cx.theme().typography.code_font_size;
    let mut body = div()
        .id(SharedString::from(format!("{key}:results")))
        .pt(px(8.0))
        .pb(px(12.0))
        .pr(px(14.0))
        .font_family(cx.theme().typography.code_family.clone())
        .text_size(px(size))
        .line_height(px(LINE))
        .whitespace_nowrap()
        .text_color(p.alias_label_primary);
    body.style().restrict_scroll_to_axis = Some(true);
    let card = surface(false, cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(14.0))
                .py(px(9.0))
                .rounded_t(px(radius::LG))
                .bg(p.alias_markdown_code_block_banner)
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_secondary)
                .child(truncated(summary).flex_1())
                .when(!empty, |header| {
                    header.child(copy_text(format!("{key}:copy"), copy, 20.0, cx))
                }),
        )
        .child(if empty {
            body.pl(px(14.0))
                .text_color(p.alias_label_tertiary)
                .child(cx.t("conversation", "search.noResults"))
        } else {
            body.flex()
                .overflow_x_scroll()
                .child(div().flex().flex_col().flex_none().children(lines))
        });
    div()
        .flex()
        .flex_col()
        .child(card)
        .when_some(model.recovery.clone(), |column, recovery| {
            column.child(
                div()
                    .my(px(4.0))
                    .ml(px(4.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .whitespace_normal()
                    .text_color(p.alias_label_tertiary)
                    .child(recovery),
            )
        })
        .into_any_element()
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Host name of `url`, for a source without a title.
fn host(url: &str) -> &str {
    url.split_once("://")
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
        .filter(|host| !host.is_empty())
        .unwrap_or(url)
}

/// `WebBlock`: an answer over its numbered sources, or one fetched page.
fn web(key: &str, model: &WebCardModelProps, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let link = |id: String, url: &str, label: String| {
        let target = url.to_owned();
        div()
            .id(SharedString::from(id))
            .flex()
            .items_start()
            .gap(px(5.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.alias_link)
            .when(is_web(url), |link| {
                link.cursor_pointer()
                    .hover(|link| link.underline())
                    .on_click(move |_, _, _| super::account::open_url(&target))
                    .child(
                        div()
                            .flex_none()
                            .pt(px(3.0))
                            .child(icon("globe-outline").size(15.0).color(p.alias_link)),
                    )
            })
            .child(div().flex_1().min_w_0().whitespace_normal().child(label))
    };
    let card = surface(false, cx).px(px(14.0)).py(px(12.0));
    match model {
        WebCardModelProps::Fetch {
            url,
            status_code,
            truncated,
        } => card
            .gap(px(6.0))
            .child(
                link(format!("{key}:url"), url, url.clone())
                    .font_family(cx.theme().typography.code_family.clone())
                    .text_size(px(13.0))
                    .line_height(px(19.0)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_secondary)
                    .child(format!(
                        "{} {status_code}",
                        cx.t("conversation", "web.http")
                    ))
                    .when(*truncated, |row| {
                        row.child(
                            div()
                                .text_color(p.alias_label_tertiary)
                                .child(cx.t("conversation", "web.contentTruncated")),
                        )
                    }),
            )
            .into_any_element(),
        WebCardModelProps::Search {
            answer,
            sources,
            truncated,
        } => {
            let answer = answer.as_deref().filter(|answer| !answer.is_empty());
            let empty = answer.is_none() && sources.is_empty();
            let list =
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .children(sources.iter().enumerate().map(|(ix, source)| {
                        let title = source
                            .title
                            .clone()
                            .filter(|title| !title.is_empty())
                            .unwrap_or_else(|| host(&source.url).to_owned());
                        let line =
                            |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
                        div()
                            .flex()
                            .flex_none()
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .justify_end()
                                    .w(px(35.0))
                                    .pr(px(5.0))
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .child(format!("{}.", ix + 1)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.0))
                                    .whitespace_normal()
                                    .child(
                                        link(format!("{key}:source:{ix}"), &source.url, title)
                                            .text_size(px(14.0))
                                            .line_height(px(20.0)),
                                    )
                                    .children(line(&source.snippet).map(|text| {
                                        div()
                                            .text_size(px(13.0))
                                            .line_height(px(19.0))
                                            .text_color(p.alias_label_secondary)
                                            .child(text)
                                    }))
                                    .children(line(&source.published_at).map(|text| {
                                        div()
                                            .text_size(px(13.0))
                                            .line_height(px(20.0))
                                            .text_color(p.alias_label_tertiary)
                                            .child(text)
                                    })),
                            )
                    }));
            card.text_color(p.alias_label_primary)
                .when_some(answer, |card, answer| {
                    card.child(
                        div()
                            .mb(px(8.0))
                            .text_size(px(14.0))
                            .line_height(px(24.0))
                            .whitespace_normal()
                            .child(md::render(
                                answer,
                                &format!("{key}:answer"),
                                &md::Mentions::default(),
                                cx,
                            )),
                    )
                })
                .child(if empty {
                    div()
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_secondary)
                        .child(cx.t("conversation", "web.noResults"))
                } else {
                    capped(format!("{key}:sources"), 320.0, list, cx)
                })
                .when(*truncated, |card| {
                    card.child(
                        div()
                            .mt(px(8.0))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_tertiary)
                            .child(cx.t("conversation", "web.sourcesTruncated")),
                    )
                })
                .into_any_element()
        }
    }
}

/// Path and size of each returned image.
fn image(
    key: &str,
    model: &ImageCardModel,
    pictures: &[super::message_images::Attached],
    session: Option<&str>,
    open: &Open,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let sizes = model.images.iter().map(|image| {
        let image = &image.attachment;
        let (width, height, bytes) = (
            image.width.to_string(),
            image.height.to_string(),
            image.bytes.to_string(),
        );
        let mut args: Vec<(&str, &str)> =
            vec![("width", &width), ("height", &height), ("bytes", &bytes)];
        let original = image
            .original_dimensions
            .as_ref()
            .map(|size| (size.width.to_string(), size.height.to_string()));
        let key = match &original {
            None => "row.imageSize",
            Some((width, height)) => {
                args.extend([
                    ("originalWidth", width.as_str()),
                    ("originalHeight", height.as_str()),
                ]);
                "row.imageSizeDownscaled"
            }
        };
        cx.t_with("conversation", key, &args)
    });
    div()
        .my(px(4.0))
        .ml(px(4.0))
        .whitespace_normal()
        .text_color(p.alias_label_tertiary)
        .when(!pictures.is_empty(), |column| {
            column.child(div().pt(px(4.0)).pb(px(2.0)).child(super::message_images::gallery(
                key, pictures, session, hero, cx,
            )))
        })
        .child(
            mono(div().mt(px(4.0)), 16.0, cx)
                .child(div().flex().max_w_full().child({
                    let (open, path) = (open.clone(), model.path.clone());
                    #[cfg(not(test))]
                    let label = path.clone();
                    #[cfg(test)]
                    let label = {
                        let label = gpui::StyledText::new(SharedString::from(path.clone()));
                        super::steps::observe_path_ink(label.layout(), &path, vec![0..path.len()]);
                        label
                    };
                    super::steps::link(
                        format!("{key}:path"),
                        div().child(label).into_any_element(),
                        p.alias_label_tertiary.into(),
                        super::object_menu::Object::File(path.clone()),
                        move |window, cx| open(path.clone(), None, window, cx),
                    )
                }))
                .children(sizes.map(|size| div().child(size))),
        )
        .when_some(model.extra_text.clone(), |column, text| {
            column.child(
                div()
                    .mt(px(4.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .child(text),
            )
        })
        .into_any_element()
}

/// `AskQuestionCard`: each question over its answer.
fn ask(key: &str, model: &AskQuestionCardModel, content_size: f32, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let column = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .px(px(20.0))
        .py(px(16.0))
        .text_size(px(content_size))
        .line_height(px(content_size + 10.0))
        .whitespace_normal()
        .text_color(p.alias_label_primary);
    let content = match model {
        AskQuestionCardModel::Answered {
            questions,
            skipped_label,
        } => column.children(questions.iter().map(|question| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_color(p.alias_label_tertiary)
                        .child(question.question.clone()),
                )
                .children(
                    question
                        .answers
                        .iter()
                        .map(|text| div().child(text.clone())),
                )
                .when(question.answers.is_empty(), |item| {
                    item.child(
                        div()
                            .text_color(p.alias_label_tertiary)
                            .child(skipped_label.clone()),
                    )
                })
        })),
        AskQuestionCardModel::Unanswered { questions, verdict } => {
            column.child(div().child(verdict.clone())).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .text_color(p.alias_label_tertiary)
                    .children(questions.iter().map(|question| {
                        div()
                            .flex()
                            .child(div().flex_none().w(px(20.0)).child("•"))
                            .child(div().flex_1().min_w_0().child(question.question.clone()))
                    })),
            )
        }
    };
    surface(true, cx)
        .bg(p.alias_bg_base)
        .child(capped(format!("{key}:answers"), 360.0, content, cx))
        .into_any_element()
}

/// `ToolDetails`: recorded entities, receipts and report fields.
fn details(key: &str, model: &ToolDetailsModel, open: &Open, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let compact = model.compact == Some(true);
    let (x, y) = if compact { (10.0, 6.0) } else { (14.0, 10.0) };
    let caption = model.caption.clone();
    // The Inspect control floats over the first line.
    let clear = |seat: Div, needed: bool| {
        if needed { seat.pr(px(88.0)) } else { seat }
    };
    let items = |items: &[ToolDetailItem], scope: &str, reserve: bool| {
        div()
            .flex()
            .flex_col()
            .children(items.iter().enumerate().map(|(ix, item)| {
                let only_code = item.code.is_some()
                    && item.title.is_none()
                    && item.fields.is_empty()
                    && item.markdown.is_none();
                let seat = div()
                    .flex_none()
                    .when(!only_code, |seat| seat.px(px(x)).py(px(y)))
                    .when(ix > 0, |seat| {
                        seat.border_t(hairline()).border_color(p.alias_border_l2)
                    });
                clear(seat, reserve && !only_code).child(detail(
                    &format!("{key}:{scope}:{ix}"),
                    item,
                    open,
                    cx,
                ))
            }))
    };
    surface(true, cx)
        .text_size(px(13.0))
        .line_height(px(20.0))
        .whitespace_normal()
        .text_color(p.alias_label_secondary)
        .when_some(caption.clone(), |card, caption| {
            card.child(
                div()
                    .px(px(x))
                    .pt(px(y))
                    .pb(px(if compact { 4.0 } else { 6.0 }))
                    .pr(px(88.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_caption)
                    .child(caption),
            )
        })
        .child(if model.items.is_empty() {
            clear(div().px(px(x)).py(px(y)), caption.is_none())
                .child(model.empty.clone().unwrap_or_default())
        } else {
            capped(
                format!("{key}:items"),
                320.0,
                items(&model.items, "item", caption.is_none()),
                cx,
            )
        })
        .when_some(model.unchanged.as_ref(), |card, unchanged| {
            let fold_key = format!("{key}:unchanged");
            let opened = unfolded(&fold_key);
            card.child(
                div()
                    .border_t(hairline())
                    .border_color(p.alias_border_l2)
                    .text_color(p.alias_label_tertiary)
                    .child(
                        summary(fold_key, unchanged.label.clone(), opened, cx)
                            .px(px(14.0))
                            .py(px(9.0)),
                    )
                    .when(opened, |section| {
                        section.child(capped(
                            format!("{key}:unchanged-items"),
                            320.0,
                            items(&unchanged.items, "unchanged", false),
                            cx,
                        ))
                    }),
            )
        })
        .into_any_element()
}

/// A nested disclosure's heading.
fn summary(key: String, label: String, open: bool, cx: &App) -> Stateful<Div> {
    div()
        .id(SharedString::from(key.clone()))
        .flex()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .on_click(flip(key))
        .child(
            icon(if open {
                "chevron-down-outline"
            } else {
                "chevron-right-outline"
            })
            .size(14.0)
            .color(cx.theme().palette.alias_label_tertiary),
        )
        .child(div().flex_1().min_w_0().child(label))
}

fn detail(key: &str, item: &ToolDetailItem, open: &Open, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let change = item.change.as_ref().map(|change| change.value.as_str());
    let heading = item.title.clone().map(|title| {
        let text = div()
            .id(SharedString::from(format!("{key}:title")))
            .flex_1()
            .min_w_0()
            .when(change == Some("removed"), |text| {
                text.line_through().text_color(p.alias_label_tertiary)
            })
            .when_some(item.location.clone(), |text, location| {
                let open = open.clone();
                text.cursor_pointer()
                    .hover(|text| text.underline())
                    .on_click(move |_, window, cx| {
                        let line = location.line.map(|line| line as u64);
                        open(location.path.clone(), line, window, cx);
                    })
            })
            .child(title);
        div()
            .flex()
            .items_start()
            .gap(px(8.0))
            .when_some(item.status.as_ref(), |row, status| {
                let color = match change {
                    Some("added") => p.alias_state_success_primary,
                    Some("removed") => p.alias_state_error_primary,
                    _ => p.alias_label_secondary,
                };
                let glyph = match (change, status.value.as_str()) {
                    (Some("added"), _) => div().child("+").into_any_element(),
                    (Some("removed"), _) => div().child("−").into_any_element(),
                    (_, "completed") => icon("check-outline")
                        .size(14.0)
                        .color(color)
                        .into_any_element(),
                    (_, "in_progress") => icon("play-outline")
                        .size(14.0)
                        .color(color)
                        .into_any_element(),
                    _ => div()
                        .size(px(10.0))
                        .rounded(px(2.0))
                        .border_1()
                        .border_color(p.alias_label_tertiary)
                        .into_any_element(),
                };
                row.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .w(px(14.0))
                        .h(px(18.0))
                        .text_size(px(16.0))
                        .line_height(px(18.0))
                        .text_color(color)
                        .child(glyph),
                )
            })
            .child(text)
            .when_some(item.badge.as_ref(), |row, badge| {
                let color = match badge.tone.as_str() {
                    "info" => p.alias_state_business_primary,
                    "success" => p.alias_state_success_primary,
                    "warning" => p.alias_state_warn_primary,
                    "error" => p.alias_state_error_primary,
                    _ => p.alias_label_caption,
                };
                row.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(5.0))
                        .text_size(px(12.0))
                        .text_color(color)
                        .child(div().size(px(5.0)).rounded_full().bg(color))
                        .child(badge.label.clone()),
                )
            })
            .when_some(item.status.as_ref(), |row, status| {
                let updated = item
                    .change
                    .as_ref()
                    .filter(|change| change.value == "updated" && item.previous_status.is_none())
                    .map(|change| format!(" · {}", change.label));
                row.child(
                    div()
                        .flex()
                        .flex_none()
                        .text_size(px(12.0))
                        .whitespace_nowrap()
                        .text_color(p.alias_label_caption)
                        .when_some(item.previous_status.clone(), |text, previous| {
                            text.child(
                                div()
                                    .text_color(p.alias_label_tertiary)
                                    .child(format!("{previous} ")),
                            )
                            .child("→ ")
                        })
                        .child(format!("{}{}", status.label, updated.unwrap_or_default())),
                )
            })
    });
    let has_heading = heading.is_some();
    div()
        .flex()
        .flex_col()
        .children(heading)
        .when_some(item.subtitle.clone(), |item, text| {
            item.child(
                div()
                    .mt(px(3.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(text),
            )
        })
        .when_some(item.description.clone(), |item, text| {
            item.child(
                div()
                    .my(px(6.0))
                    .text_color(p.alias_label_caption)
                    .child(text),
            )
        })
        .when(!item.fields.is_empty(), |column| {
            column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .when(has_heading, |fields| fields.mt(px(6.0)))
                    .children(item.fields.iter().map(|field| {
                        div()
                            .flex()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(71.5))
                                    .text_color(p.alias_label_caption)
                                    .child(field.label.clone()),
                            )
                            .child(div().flex_1().min_w_0().child(field.value.clone()))
                    })),
            )
        })
        .when_some(item.lines.as_ref(), |column, lines| {
            column.child(div().flex().flex_col().gap(px(4.0)).mt(px(6.0)).children(
                lines.iter().map(|line| {
                    div()
                        .flex()
                        .child(div().flex_none().w(px(18.0)).pl(px(4.0)).child("•"))
                        .child(div().flex_1().min_w_0().child(line.clone()))
                }),
            ))
        })
        .when_some(item.markdown.as_ref(), |column, text| {
            column.child(
                div()
                    .mt(px(8.0))
                    .text_color(p.alias_label_primary)
                    .child(md::render(
                        text,
                        &format!("{key}:prose"),
                        &md::Mentions::default(),
                        cx,
                    )),
            )
        })
        .when_some(item.code.as_ref(), |column, code| {
            let card = md::code_card(
                format!("{key}:code"),
                code.language.as_deref(),
                &code.text,
                true,
                cx,
            );
            column.child(
                capped(format!("{key}:code-scroll"), 240.0, card, cx)
                    .when(has_heading, |card| card.mt(px(8.0))),
            )
        })
        .children(item.groups.iter().flatten().enumerate().map(|(ix, group)| {
            let fold_key = format!("{key}:group:{ix}");
            let opened = unfolded(&fold_key);
            div()
                .mt(px(8.0))
                .border_t(hairline())
                .border_color(p.alias_border_l2)
                .child(
                    summary(fold_key.clone(), group.label.clone(), opened, cx)
                        .pt(px(8.0))
                        .text_color(p.alias_label_caption),
                )
                .when(opened, |section| {
                    section.children(group.items.iter().enumerate().map(|(child, item)| {
                        div()
                            .pl(px(20.0))
                            .pt(px(9.0))
                            .pb(px(2.0))
                            .when(child > 0, |seat| {
                                seat.border_t(hairline()).border_color(p.alias_border_l2)
                            })
                            .child(detail(&format!("{fold_key}:{child}"), item, open, cx))
                    }))
                })
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fold_keeps_the_larger_half_at_the_top() {
        assert_eq!(fold(20, 9, false), (5, 16, 11));
        assert_eq!(fold(20, 9, true), (20, 20, 11));
        assert_eq!(fold(9, 9, false), (9, 9, 0));
    }

    #[test]
    fn a_source_without_a_title_shows_its_host() {
        assert_eq!(host("https://example.com/a?b"), "example.com");
        assert_eq!(host("notes"), "notes");
    }
}
