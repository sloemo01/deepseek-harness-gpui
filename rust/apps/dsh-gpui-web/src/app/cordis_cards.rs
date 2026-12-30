//! Cordis lifecycle cards in the transcript: `cordis_define`, `cordis_run`,
//! `cordis_stop` and `cordis_undefine` (oracle `ui-cordis` `CordisDefineRow`,
//! `CordisRunRow`, `CordisActionRow`, `CordisPreparingRow`).
//!
//! The cards read the frame-wide plugin inventory kept here; the faces they
//! draw are derived purely from the call and that inventory. A Package's own
//! business view cannot be hosted natively, so a running `cordis_run` card
//! shows the oracle's fallback, the activation output, in the business seat.

use std::cell::RefCell;
use std::collections::HashMap;

use dsh_client_ui_tool::units::u127a::{RunningPhase, ToolCallBlock as UiBlock};
use dsh_extensions_ui_cordis::units::u098a::{
    CardReading, CordisActionCard, CordisDefineCard, CordisDynamicRunMode, CordisInventorySnapshot,
    CordisLanguage, CordisRunCard, CordisRunCardPointer, CordisToolState, CordisToolViewKey,
    RunReading, StartedToolCall, ToolCallBlock, ToolCallError, ToolCallReference, ToolResultNode,
    cordis_action_card, cordis_define_card, cordis_run_card, define_card_reading,
    run_attempt_failure_message, run_business_key, run_card_pointer, run_card_reading, translate,
};
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::{ActiveTheme, Catalog, icon};
use gpui::{
    AnyElement, App, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, div, prelude::FluentBuilder, px,
};

use super::Hero;
use super::steps::{self, Type};
use super::tool_call::ToolCall;

/// `.sourcePanel` / `.codeSection`: `max-height: 260px`.
const SECTION_MAX: f32 = 260.0;

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

#[derive(Default)]
struct State {
    inventory: CordisInventorySnapshot,
    /// Newest successful Run card per business view, for supersession.
    run_cards: HashMap<CordisToolViewKey, CordisRunCardPointer>,
    /// Source tab the reader picked per Define card.
    tabs: HashMap<String, Source>,
}

/// Forget the conversation being left.
pub(super) fn reset() {
    STATE.with_borrow_mut(|state| {
        state.run_cards.clear();
        state.tabs.clear();
    });
}

/// Adopt the inventory the Cordis panel last read.
pub(super) fn set_inventory(inventory: CordisInventorySnapshot) {
    STATE.with_borrow_mut(|state| state.inventory = inventory);
}

/// Publish a Run card's ownership, keeping the newest result per view
/// (`CordisRunCardStore.observe`).
fn observe(pointer: CordisRunCardPointer) {
    STATE.with_borrow_mut(|state| {
        let newer = state
            .run_cards
            .get(&pointer.key)
            .is_none_or(|current| pointer.seq >= current.seq);
        if newer {
            state.run_cards.insert(pointer.key.clone(), pointer);
        }
    });
}

/// Tools this module draws.
pub(super) fn owns(name: &str) -> bool {
    matches!(
        name,
        "cordis_define" | "cordis_run" | "cordis_stop" | "cordis_undefine"
    )
}

/// Source tab of the Define body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Client,
    Host,
}

/// What one Cordis call draws, independent of GPUI.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Face {
    Preparing {
        glyph: &'static str,
        title: &'static str,
    },
    Define(DefineFace),
    Run(RunFace),
    Action(ActionFace),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DefineFace {
    pub(super) card: CordisDefineCard,
    pub(super) reading: CardReading,
    /// The plugin name, or the call id before one is known.
    pub(super) name: String,
    pub(super) expandable: bool,
}

impl DefineFace {
    /// The tab shown: the reader's pick while it has source, else Client first.
    pub(super) fn active_source(&self, picked: Option<Source>) -> Source {
        match picked {
            Some(Source::Client) if self.card.client_code.is_some() => Source::Client,
            Some(Source::Host) if self.card.host_code.is_some() => Source::Host,
            _ if self.card.client_code.is_some() => Source::Client,
            _ => Source::Host,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct RunFace {
    pub(super) card: CordisRunCard,
    pub(super) reading: RunReading,
    pub(super) title: &'static str,
    pub(super) summary: String,
    /// The notice under the header: removed, superseded or the failure.
    pub(super) message: Option<MessageText>,
    /// The Package business seat is shown (with its output fallback).
    pub(super) business: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum MessageText {
    Key(&'static str),
    Raw(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ActionFace {
    pub(super) remove: bool,
    pub(super) summary: String,
    pub(super) failed: bool,
    pub(super) output: Option<String>,
    pub(super) state: CordisToolState,
}

/// The `ui-cordis` card block for one native call record.
pub(super) fn cordis_block(name: &str, block: &UiBlock) -> ToolCallBlock {
    match block {
        UiBlock::Running(call) => ToolCallBlock::Started(StartedToolCall {
            phase: match call.phase {
                RunningPhase::Preparing => "preparing",
                RunningPhase::Start => "start",
            }
            .to_owned(),
            call_id: call.call_id.clone(),
            name: name.to_owned(),
            args_raw: call.args_raw.clone().unwrap_or_default(),
            turn: 0,
            step: 0,
            time: 0,
        }),
        UiBlock::Result(result) => ToolCallBlock::Result(ToolResultNode {
            kind: result.kind.clone(),
            seq: result.seq.max(0) as u64,
            time: result.time.max(0) as u64,
            call_id: result.call_id.clone(),
            name: name.to_owned(),
            call: result.call.as_ref().map(|call| ToolCallReference {
                name: call.name.clone(),
                args_raw: call.args_raw.clone(),
            }),
            call_time: 0,
            content: result.content.iter().map(|item| item.to_value()).collect(),
            is_error: result.is_error,
            error: result.error.as_ref().map(|error| ToolCallError {
                name: error.name.clone(),
                code: error.code.clone(),
            }),
            meta: result.meta.clone(),
        }),
    }
}

fn preparing(block: &UiBlock) -> bool {
    matches!(block, UiBlock::Running(call) if call.phase == RunningPhase::Preparing)
}

/// Derive the face of one Cordis call. `run_cards` is the newest Run result
/// per business view.
pub(super) fn face(
    name: &str,
    call_id: &str,
    block: &UiBlock,
    inventory: &CordisInventorySnapshot,
    run_cards: &HashMap<CordisToolViewKey, CordisRunCardPointer>,
) -> Option<Face> {
    if !owns(name) {
        return None;
    }
    let remove = name == "cordis_undefine";
    if preparing(block) {
        let (glyph, title) = match name {
            "cordis_define" => ("code-outline", "row.defineTitle"),
            "cordis_run" => ("code-outline", "row.runTitle"),
            _ if remove => ("trash-outline", "row.removeTitle"),
            _ => ("stop-fill", "row.stopTitle"),
        };
        return Some(Face::Preparing { glyph, title });
    }
    let block = cordis_block(name, block);
    Some(match name {
        "cordis_define" => {
            let card = cordis_define_card(&block);
            let reading = define_card_reading(&card, inventory, &[]);
            Face::Define(DefineFace {
                name: card.name.clone().unwrap_or_else(|| call_id.to_owned()),
                expandable: card.host_code.is_some()
                    || card.client_code.is_some()
                    || card.output.is_some(),
                card,
                reading,
            })
        }
        "cordis_run" => {
            let card = cordis_run_card(&block);
            let reading =
                run_card_reading(&card, call_id, inventory, &[], run_cards, &HashMap::new());
            let summary = card.error_summary.clone().unwrap_or_else(|| {
                match (&card.plugin_id, &card.package_id) {
                    (None, _) => call_id.to_owned(),
                    (Some(plugin), None) => plugin.to_string(),
                    (Some(plugin), Some(package)) => format!("{plugin} · {package}"),
                }
            });
            let message = match reading {
                RunReading::Removed => Some(MessageText::Key("run.removed")),
                RunReading::Superseded => Some(MessageText::Key("run.superseded")),
                RunReading::Failed => {
                    run_attempt_failure_message(&card, inventory).map(MessageText::Raw)
                }
                _ => None,
            };
            Face::Run(RunFace {
                title: if card.mode == Some(CordisDynamicRunMode::Update) {
                    "row.updateTitle"
                } else {
                    "row.runTitle"
                },
                business: reading == RunReading::Running && run_business_key(&card).is_some(),
                summary,
                message,
                reading,
                card,
            })
        }
        _ => {
            let CordisActionCard {
                plugin_id,
                output,
                error_summary,
                state,
            } = cordis_action_card(&block);
            Face::Action(ActionFace {
                remove,
                failed: error_summary.is_some(),
                summary: error_summary
                    .or_else(|| plugin_id.map(|plugin| plugin.to_string()))
                    .unwrap_or_else(|| call_id.to_owned()),
                output,
                state,
            })
        }
    })
}

fn language(cx: &App) -> CordisLanguage {
    cx.global::<Catalog>().locale().into()
}

fn tr(language: CordisLanguage, key: &str) -> SharedString {
    SharedString::from(translate(language, key).to_owned())
}

/// The card of one Cordis call, or `None` for any other tool.
pub(super) fn card(
    key: &str,
    call: &ToolCall,
    expanded: bool,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let (name, call_id) = (call.name(), call.call_id());
    if !owns(name) {
        return None;
    }
    let full = call.block();
    let block = full.as_ref();
    if name == "cordis_run"
        && let UiBlock::Result(_) = block
    {
        let card = cordis_run_card(&cordis_block(name, block));
        if let Some(pointer) = run_card_pointer(&card, call_id) {
            observe(pointer);
        }
    }
    let face = STATE
        .with_borrow(|state| face(name, call_id, block, &state.inventory, &state.run_cards))?;
    let language = language(cx);
    let running = matches!(block, UiBlock::Running(_));
    Some(match face {
        Face::Preparing { glyph, title } => preparing_row(key, glyph, title, language, typ, cx),
        Face::Define(face) => define(key, call_id, &face, expanded, running, language, typ, hero, cx),
        Face::Run(face) => run(key, call_id, &face, running, language, typ, hero, cx),
        Face::Action(face) => action(key, call_id, &face, running, language, typ, hero, cx),
    })
}

fn separator(color: Hsla) -> impl IntoElement {
    div()
        .flex_none()
        .size(px(2.0))
        .mx(px(8.0))
        .rounded_full()
        .bg(color)
}

fn title(text: SharedString, color: Hsla) -> gpui::Div {
    div()
        .flex_none()
        .text_size(px(14.0))
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(24.0))
        .text_color(color)
        .child(text)
}

/// `CordisPreparingRow`: the running title without disclosure.
fn preparing_row(
    key: &str,
    glyph: &'static str,
    title_key: &str,
    language: CordisLanguage,
    typ: Type,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let business = Hsla::from(p.alias_state_business_primary);
    div()
        .flex()
        .items_center()
        .min_h(px(32.0))
        .child(steps::leading_live(
            key, glyph, false, false, false, true, business, typ,
        ))
        .child(
            div()
                .flex_none()
                .text_size(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(24.0))
                .child(super::chat::shimmer_text(
                    tr(language, title_key),
                    p.alias_label_shimmer.into(),
                    format!("{key}:title").into(),
                    false,
                )),
        )
        .into_any_element()
}

/// `CordisDefineRow`: the definition header, and its sources and output while open.
#[allow(clippy::too_many_arguments)]
fn define(
    key: &str,
    call_id: &str,
    face: &DefineFace,
    expanded: bool,
    running: bool,
    language: CordisLanguage,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let card = &face.card;
    let terminal = face.reading == CardReading::Removed;
    let caption = Hsla::from(p.alias_label_caption);
    let (accent, secondary, tertiary) = if terminal {
        (caption, caption, caption)
    } else {
        (
            p.alias_state_business_primary.into(),
            p.alias_label_secondary.into(),
            p.alias_label_tertiary.into(),
        )
    };
    let open = expanded && face.expandable;
    let hot = steps::hot(key);
    let header = div()
        .id(SharedString::from(key.to_owned()))
        .flex()
        .items_center()
        .min_w_0()
        .overflow_hidden()
        .h(px(24.0 + typ.delta()))
        .on_hover(steps::track_hover(key))
        .when(face.expandable, |row| {
            let (key, hero) = (key.to_owned(), hero.clone());
            row.cursor_pointer().on_click(move |event, _, cx| {
                if super::selection::dragged(event) {
                    return;
                }
                let key = key.clone();
                let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
            })
        })
        .child(steps::leading_live(
            key,
            "code-outline",
            open,
            hot,
            face.expandable,
            running,
            accent,
            typ,
        ))
        .child(gpui::unselectable(title(tr(language, "row.defineTitle"), accent)))
        .child(separator(accent))
        .child(match &card.error_summary {
            Some(error) => truncated(error.clone())
                .flex_1()
                .text_size(px(14.0))
                .line_height(px(24.0))
                .text_color(p.alias_state_error_primary)
                .into_any_element(),
            None => truncated(face.name.clone())
                .flex_none()
                .max_w(gpui::relative(0.4))
                .text_size(px(14.0))
                .line_height(px(24.0))
                .text_color(secondary)
                .into_any_element(),
        })
        .when(card.error_summary.is_none(), |row| {
            let purpose = card
                .purpose
                .clone()
                .map(SharedString::from)
                .unwrap_or_else(|| tr(language, "purpose.missing"));
            row.child(
                truncated(purpose)
                    .flex_1()
                    .ml(px(8.0))
                    .text_size(px(13.0))
                    .line_height(px(24.0))
                    .text_color(tertiary),
            )
        })
        .when(card.plugin_id.is_some(), |row| {
            row.child(
                div()
                    .flex_none()
                    .ml(px(8.0))
                    .text_size(px(12.0))
                    .line_height(px(24.0))
                    .text_color(caption)
                    .child(tr(language, face.reading.label_key())),
            )
        });
    let group = SharedString::from(format!("{key}:call"));
    let column = div().group(group.clone()).relative().flex().flex_col().child(header);
    let disclosure = super::stream::of(hero, cx).unwrap_or_default().disclosure(key, open);
    if disclosure == super::stream::Disclosure::Closed {
        return column.into_any_element();
    }
    let mut body = div().flex().flex_col().pl(px(22.0 + typ.delta()));
    let picked = STATE.with_borrow(|state| state.tabs.get(key).copied());
    let active = face.active_source(picked);
    let code = match active {
        Source::Client => card.client_code.as_ref(),
        Source::Host => card.host_code.as_ref(),
    };
    if let Some(code) = code {
        let tab = |source: Source, label: &str| {
            let available = match source {
                Source::Client => card.client_code.is_some(),
                Source::Host => card.host_code.is_some(),
            };
            let selected = source == active;
            let hover = p.alias_interactive_bg_hover;
            let primary = p.alias_label_primary;
            let tab_key = key.to_owned();
            div()
                .id(SharedString::from(format!("{key}:tab:{label}")))
                .relative()
                .flex()
                .items_center()
                .h_full()
                .px(px(10.0))
                .text_size(px(13.0))
                .text_color(if selected {
                    p.alias_state_business_primary
                } else {
                    p.alias_label_tertiary
                })
                .child(tr(language, label))
                .when(!available, |tab| tab.opacity(0.4))
                .when(available, |tab| {
                    tab.cursor_pointer()
                        .when(!selected, |tab| {
                            tab.hover(move |tab| tab.bg(hover).text_color(primary))
                        })
                        .on_click(move |_, window, cx| {
                            STATE.with_borrow_mut(|state| {
                                state.tabs.insert(tab_key.clone(), source);
                            });
                            window.refresh();
                            cx.stop_propagation();
                        })
                })
                .when(selected, |tab| {
                    tab.child(
                        div()
                            .absolute()
                            .left(px(10.0))
                            .right(px(10.0))
                            .bottom_0()
                            .h(px(2.0))
                            .rounded_t(px(1.0))
                            .bg(p.alias_state_business_primary),
                    )
                })
        };
        let source_key = match active {
            Source::Client => "client",
            Source::Host => "host",
        };
        let source = super::md::code_card(
            format!("{key}:source:{source_key}"),
            Some("javascript"),
            code,
            true,
            cx,
        );
        body = body.child(
            div()
                .flex()
                .flex_col()
                .mt(px(4.0))
                .mb(px(4.0))
                .ml(px(4.0))
                .child(
                    div()
                        .flex()
                        .h(px(32.0))
                        .border_b(hairline())
                        .border_color(p.alias_border_l2)
                        .child(tab(Source::Client, "body.clientCode"))
                        .child(tab(Source::Host, "body.hostCode")),
                )
                .child(super::tool_cards::capped(
                    format!("{key}:source-scroll:{source_key}"),
                    SECTION_MAX,
                    source,
                    cx,
                )),
        );
    }
    if let Some(output) = &card.output {
        let failed = card.state == CordisToolState::Error;
        body = body.child(
            div()
                .flex()
                .flex_col()
                .mt(px(4.0))
                .mb(px(4.0))
                .ml(px(4.0))
                .child(
                    div()
                        .py(px(2.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(px(16.0))
                        .text_color(caption)
                        .child(tr(language, "body.output").to_uppercase()),
                )
                .child(super::tool_cards::capped(
                    format!("{key}:output"),
                    SECTION_MAX,
                    output_block(output, failed, 8.0, 10.0, p.alias_border_l1.into(), cx),
                    cx,
                )),
        );
    }
    if card.plugin_id.is_some() {
        body = body.child(
            div()
                .mt(px(4.0))
                .mb(px(2.0))
                .ml(px(4.0))
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(caption)
                .child(tr(language, "panel.hint")),
        );
    }
    body = body.child(super::tool_cards::inspect_pill(
        key,
        group,
        call_id,
        tr(language, "action.inspect"),
        hero,
        cx,
    ));
    let body = super::work_gutter::body(body, key, typ, false, open.then_some(hero), cx);
    column.child(steps::disclosure_body(body, disclosure)).into_any_element()
}

/// `.output`: the result text in the small code-block face.
fn output_block(text: &str, failed: bool, py: f32, px_: f32, border: Hsla, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let p = theme.palette;
    let size = theme.typography.code_font_size;
    div()
        .py(px(py))
        .px(px(px_))
        .border(hairline())
        .border_color(border)
        .rounded(px(8.0))
        .bg(p.alias_markdown_code_block)
        .font_family(theme.typography.code_family.clone())
        .text_size(px(size))
        .line_height(px(size + 7.0))
        .whitespace_normal()
        .text_color(if failed {
            p.alias_state_error_primary
        } else {
            p.alias_label_secondary
        })
        .child(text.to_owned())
}

/// `CordisCallHeader`: the never-expanding header line of the Run, Stop and
/// Remove cards, ending in the inspect button.
#[allow(clippy::too_many_arguments)]
fn call_header(
    key: &str,
    call_id: &str,
    glyph: &'static str,
    running: bool,
    title_text: SharedString,
    summary: String,
    failed: bool,
    status: Option<(SharedString, Hsla)>,
    group: SharedString,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> impl IntoElement {
    let p = cx.theme().palette;
    let accent = Hsla::from(p.alias_state_business_primary);
    let hover = p.alias_interactive_bg_hover;
    let inspect = {
        let (hero, call_id) = (hero.clone(), call_id.to_owned());
        let button = div()
            .id(SharedString::from(format!("{key}:inspect")))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .ml(px(4.0))
            .rounded_full()
            .cursor_pointer();
        dsh_ui_prelude::touch::reveal(button, group)
            .hit_slop(dsh_ui_prelude::touch::slop(24.0), dsh_ui_prelude::touch::slop(24.0))
            .hover(move |button| button.bg(hover))
            .on_click(move |_, window, cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.inspect_record(call_id.as_str(), window, cx);
                });
            })
            .child(
                icon("inspect-outline")
                    .size(14.0)
                    .color(p.alias_label_tertiary),
            )
    };
    div()
        .flex()
        .items_center()
        .min_h(px(32.0))
        .min_w_0()
        .child(steps::leading_live(key, glyph, false, false, false, running, accent, typ))
        .child(title(title_text, accent))
        .child(separator(accent))
        .child(
            truncated(summary)
                .flex_1()
                .text_size(px(13.0))
                .line_height(px(24.0))
                .text_color(if failed {
                    p.alias_state_error_primary
                } else {
                    p.alias_label_secondary
                }),
        )
        .when_some(status, |row, (status, color)| {
            row.child(
                div()
                    .flex_none()
                    .ml(px(8.0))
                    .text_size(px(12.0))
                    .line_height(px(24.0))
                    .text_color(color)
                    .child(status),
            )
        })
        .child(inspect)
}

/// `.card[data-cordis-status]` status colors.
fn status_color(reading: RunReading, cx: &App) -> Hsla {
    let p = cx.theme().palette;
    match reading {
        RunReading::AwaitingApproval | RunReading::ClientPending => p.alias_state_warn_label,
        RunReading::Running => p.alias_state_success_primary,
        RunReading::Failed => p.alias_state_error_primary,
        _ => p.alias_label_caption,
    }
    .into()
}

/// `CordisRunRow`: the activation header, its notice, and the Package seat or output.
#[allow(clippy::too_many_arguments)]
fn run(
    key: &str,
    call_id: &str,
    face: &RunFace,
    running: bool,
    language: CordisLanguage,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let group = SharedString::from(format!("{key}:call"));
    let header = call_header(
        key,
        call_id,
        "code-outline",
        running,
        tr(language, face.title),
        face.summary.clone(),
        face.card.error_summary.is_some(),
        Some((
            tr(language, face.reading.label_key()),
            status_color(face.reading, cx),
        )),
        group.clone(),
        typ,
        hero,
        cx,
    );
    let message = face.message.as_ref().map(|message| {
        div()
            .py(px(8.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .bg(p.alias_button_ghost_active_fill)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary)
            .child(match message {
                MessageText::Key(key) => tr(language, key),
                MessageText::Raw(text) => text.clone().into(),
            })
    });
    let hidden = matches!(face.reading, RunReading::Removed | RunReading::Superseded);
    let output = face.card.output.as_ref().filter(|_| !hidden);
    let body = if face.business {
        // No native host for a Package's own view: the oracle's fallback.
        Some(
            div()
                .min_w_0()
                .overflow_hidden()
                .border(hairline())
                .border_color(p.alias_border_l4)
                .rounded(px(12.0))
                .bg(p.alias_bg_base)
                .children(output.map(|output| {
                    let theme = cx.theme();
                    let size = theme.typography.code_font_size;
                    div()
                        .py(px(10.0))
                        .px(px(12.0))
                        .bg(p.alias_markdown_code_block)
                        .font_family(theme.typography.code_family.clone())
                        .text_size(px(size))
                        .line_height(px(size + 7.0))
                        .text_color(p.alias_label_secondary)
                        .child(output.clone())
                }))
                .into_any_element(),
        )
    } else {
        output.map(|output| {
            output_block(output, false, 10.0, 12.0, p.alias_border_l4.into(), cx).into_any_element()
        })
    };
    div()
        .group(group)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(header)
        .children(message)
        .children(body)
        .into_any_element()
}

/// `CordisActionRow`: the Stop or Remove header and its output.
#[allow(clippy::too_many_arguments)]
fn action(
    key: &str,
    call_id: &str,
    face: &ActionFace,
    running: bool,
    language: CordisLanguage,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let group = SharedString::from(format!("{key}:call"));
    let (glyph, title_key) = if face.remove {
        ("trash-outline", "row.removeTitle")
    } else {
        ("stop-fill", "row.stopTitle")
    };
    div()
        .group(group.clone())
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(call_header(
            key,
            call_id,
            glyph,
            running,
            tr(language, title_key),
            face.summary.clone(),
            face.failed,
            None,
            group,
            typ,
            hero,
            cx,
        ))
        .children(
            face.output.as_ref().map(|output| {
                output_block(output, false, 10.0, 12.0, p.alias_border_l4.into(), cx)
            }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_tool::units::u127a::{
        RunningToolCall, ToolArgs, ToolCallHead, ToolContentBlock, ToolError,
        ToolResultNode as UiResult,
    };
    use dsh_extensions_ui_cordis::units::u098a::{
        CordisDynamicPackageId, CordisDynamicPluginId, DynamicCordisActiveRun,
        DynamicCordisInventoryPackage, DynamicCordisInventoryRow,
    };
    use serde_json::{Value, json};

    fn started(name: &str, args: &Value, phase: RunningPhase) -> UiBlock {
        UiBlock::Running(RunningToolCall {
            phase,
            call_id: "c1".into(),
            parent_call_id: None,
            name: name.into(),
            args: ToolArgs::from_text(&args.to_string()),
            args_raw: Some(args.to_string()),
            sub_calls: Vec::new(),
        })
    }

    fn settled(name: &str, args: &Value, text: &str, is_error: bool, meta: Value) -> UiBlock {
        UiBlock::Result(UiResult {
            kind: "tool-result".into(),
            seq: 7,
            time: 7,
            call_id: "c1".into(),
            parent_call_id: None,
            name: name.into(),
            args: ToolArgs::from_text(&args.to_string()),
            call: Some(ToolCallHead {
                name: name.into(),
                args_raw: args.to_string(),
            }),
            call_time: None,
            content: vec![ToolContentBlock::text(text)],
            is_error,
            error: None,
            meta: (!meta.is_null()).then_some(meta),
            sub_calls: Vec::new(),
        })
    }

    fn face_of(name: &str, block: &UiBlock, inventory: &CordisInventorySnapshot) -> Face {
        face(name, "c1", block, inventory, &HashMap::new()).expect("a Cordis tool")
    }

    fn running_row() -> CordisInventorySnapshot {
        CordisInventorySnapshot {
            rows: vec![DynamicCordisInventoryRow {
                plugin_id: CordisDynamicPluginId::new("abc-1"),
                agent_id: Default::default(),
                packages: vec![DynamicCordisInventoryPackage {
                    package_id: CordisDynamicPackageId::new("p1"),
                    name: "clock".into(),
                    purpose: "tell time".into(),
                    has_host_half: true,
                    has_client_half: false,
                }],
                current_package_id: None,
                next_package_id: None,
                active_run: Some(DynamicCordisActiveRun {
                    plugin_run_id: "r1".into(),
                    package_id: CordisDynamicPackageId::new("p1"),
                }),
                latest_run: None,
            }],
            read: true,
            ..Default::default()
        }
    }

    #[test]
    fn other_tools_have_no_card() {
        let block = started("bash", &json!({}), RunningPhase::Start);
        assert!(face("bash", "c1", &block, &Default::default(), &HashMap::new()).is_none());
    }

    #[test]
    fn a_preparing_call_shows_only_its_title() {
        for (name, glyph, title) in [
            ("cordis_define", "code-outline", "row.defineTitle"),
            ("cordis_run", "code-outline", "row.runTitle"),
            ("cordis_stop", "stop-fill", "row.stopTitle"),
            ("cordis_undefine", "trash-outline", "row.removeTitle"),
        ] {
            let block = started(name, &json!({}), RunningPhase::Preparing);
            assert_eq!(
                face_of(name, &block, &Default::default()),
                Face::Preparing { glyph, title }
            );
        }
    }

    #[test]
    fn a_definition_reads_its_name_purpose_sources_and_package_status() {
        let args = json!({
            "name": "clock", "purpose": "tell time",
            "code": { "host": "export const h = 1", "client": "export const c = 2" },
        });
        let meta = json!({ "pluginId": "abc-1", "packageId": "p1" });
        let block = settled("cordis_define", &args, "Defined abc-1", false, meta);
        let Face::Define(face) = face_of("cordis_define", &block, &Default::default()) else {
            panic!("a Define face");
        };
        assert_eq!(face.name, "clock");
        assert_eq!(face.card.purpose.as_deref(), Some("tell time"));
        assert!(face.expandable);
        assert_eq!(face.reading, CardReading::Idle);
        assert_eq!(face.active_source(None), Source::Client);
        assert_eq!(face.active_source(Some(Source::Host)), Source::Host);

        let Face::Define(face) = face_of("cordis_define", &block, &running_row()) else {
            panic!("a Define face");
        };
        assert_eq!(face.reading, CardReading::Running);
    }

    #[test]
    fn a_host_only_definition_opens_on_host() {
        let args = json!({ "name": "n", "purpose": "p", "code": { "host": "h" } });
        let block = settled("cordis_define", &args, "", false, Value::Null);
        let Face::Define(face) = face_of("cordis_define", &block, &Default::default()) else {
            panic!("a Define face");
        };
        assert_eq!(face.active_source(Some(Source::Client)), Source::Host);
    }

    #[test]
    fn a_failed_definition_summarizes_its_first_error_line() {
        let args = json!({ "name": "n" });
        let block = settled(
            "cordis_define",
            &args,
            "bad code\nat line 2",
            true,
            Value::Null,
        );
        let Face::Define(face) = face_of("cordis_define", &block, &Default::default()) else {
            panic!("a Define face");
        };
        assert_eq!(face.card.error_summary.as_deref(), Some("bad code"));
        assert_eq!(face.card.state, CordisToolState::Error);
    }

    #[test]
    fn a_run_names_its_plugin_and_package_and_reads_running() {
        let args = json!({ "pluginId": "abc-1", "packageId": "p1", "mode": "run" });
        let meta = json!({ "pluginId": "abc-1", "packageId": "p1", "pluginRunId": "r1" });
        let block = settled("cordis_run", &args, "started", false, meta);
        let Face::Run(face) = face_of("cordis_run", &block, &running_row()) else {
            panic!("a Run face");
        };
        assert_eq!(face.summary, "abc-1 · p1");
        assert_eq!(face.title, "row.runTitle");
        assert_eq!(face.reading, RunReading::Running);
        assert!(face.business);
        assert_eq!(face.message, None);
    }

    #[test]
    fn an_update_run_is_titled_update() {
        let args = json!({ "pluginId": "abc-1", "mode": "update" });
        let block = settled("cordis_run", &args, "", false, Value::Null);
        let Face::Run(face) = face_of("cordis_run", &block, &Default::default()) else {
            panic!("a Run face");
        };
        assert_eq!(face.title, "row.updateTitle");
        assert_eq!(face.summary, "abc-1");
        assert!(!face.business);
    }

    #[test]
    fn an_older_run_of_the_same_view_is_superseded() {
        let args = json!({ "pluginId": "abc-1", "packageId": "p1" });
        let meta = json!({ "pluginId": "abc-1", "packageId": "p1", "pluginRunId": "r1" });
        let block = settled("cordis_run", &args, "started", false, meta);
        let card = cordis_run_card(&cordis_block("cordis_run", &block));
        let mut newer = run_card_pointer(&card, "c2").expect("a pointer");
        newer.seq += 1;
        let latest = HashMap::from([(newer.key.clone(), newer)]);
        let Some(Face::Run(face)) = face("cordis_run", "c1", &block, &running_row(), &latest)
        else {
            panic!("a Run face");
        };
        assert_eq!(face.reading, RunReading::Superseded);
        assert_eq!(face.message, Some(MessageText::Key("run.superseded")));
        assert!(!face.business);
    }

    #[test]
    fn a_removed_plugin_marks_its_run_removed() {
        let args = json!({ "pluginId": "abc-1", "packageId": "p1" });
        let block = settled("cordis_run", &args, "started", false, Value::Null);
        let mut inventory = CordisInventorySnapshot::default();
        inventory
            .removed
            .insert(CordisDynamicPluginId::new("abc-1"));
        let Face::Run(face) = face_of("cordis_run", &block, &inventory) else {
            panic!("a Run face");
        };
        assert_eq!(face.reading, RunReading::Removed);
        assert_eq!(face.message, Some(MessageText::Key("run.removed")));
    }

    #[test]
    fn stop_and_remove_name_their_plugin() {
        let block = settled(
            "cordis_stop",
            &json!({ "pluginId": "abc-1" }),
            "stopped",
            false,
            Value::Null,
        );
        assert_eq!(
            face_of("cordis_stop", &block, &Default::default()),
            Face::Action(ActionFace {
                remove: false,
                summary: "abc-1".into(),
                failed: false,
                output: Some("stopped".into()),
                state: CordisToolState::Ok,
            })
        );
        let block = settled(
            "cordis_undefine",
            &json!({ "id": "abc-2" }),
            "nope",
            true,
            Value::Null,
        );
        let Face::Action(face) = face_of("cordis_undefine", &block, &Default::default()) else {
            panic!("an Action face");
        };
        assert!(face.remove && face.failed);
        assert_eq!(face.summary, "nope");
    }

    #[test]
    fn an_interrupted_call_reads_stopped() {
        let mut block = settled("cordis_stop", &json!({}), "", true, Value::Null);
        if let UiBlock::Result(result) = &mut block {
            result.content.clear();
            result.error = Some(ToolError {
                name: "AbortError".into(),
                code: "interrupted".into(),
                extra: Default::default(),
            });
        }
        let Face::Action(face) = face_of("cordis_stop", &block, &Default::default()) else {
            panic!("an Action face");
        };
        assert_eq!(face.state, CordisToolState::Stopped);
        assert_eq!(face.summary, "c1");
    }
}
