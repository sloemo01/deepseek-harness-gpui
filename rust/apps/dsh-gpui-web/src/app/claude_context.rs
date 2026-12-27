//! What fills the context of a chat with Claude, as Claude Code counts it, and
//! the size at which Claude Code compacts the conversation by itself.

use std::rc::Rc;

use dsh_client_ui_conversation::units::u117c::{
    ContextDetail, ContextPressureProjection, ContextRow, format_tokens,
};
use dsh_ui_prelude::{
    ActiveTheme, FocusRing, Locale, icons::icon, locale::Catalog, menu_style::MenuStyle,
    metrics::radius, touch,
};
use gpui::{
    AnyElement, App, Context, Hsla, SharedString, WeakEntity, Window, div, prelude::*, px, rgb,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Hero, chat::ComposerStat, menu, motion, press, session_menu::local_copy};
use crate::transport;

pub(super) const PROVIDER: &str = "claude-code";
/// The sizes that the Claude app offers beside "Auto".
const SIZES: [u64; 4] = [300_000, 400_000, 500_000, 1_000_000];
/// With less room than this below a size, choosing it would compact right away.
const ROOM: u64 = 50_000;
/// "Auto" is recommended where the model's window is larger than this.
const SMALL_WINDOW: u64 = 200_000;
const LIST: &str = "claude-compacts-at-list";

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClaudeContext {
    used: u64,
    window: u64,
    rows: Vec<Row>,
    compacts_at: Option<u64>,
    /// `None` leaves the size to Claude Code.
    chosen: Option<u64>,
    /// An environment variable sets the size.
    fixed: bool,
    /// Claude Code told this just now, not at an earlier answer.
    live: bool,
}

/// What the panel offers of the size for the automatic compaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sizes {
    /// A subagent's chat, which may take no message.
    Hidden,
    /// Claude works; the command would wait behind its answer.
    Busy,
    Closed,
    /// The list of sizes is open.
    Open,
}

#[derive(Deserialize)]
struct Answer {
    /// `None` before the first answer in a chat.
    context: Option<ClaudeContext>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Row {
    id: String,
    name: String,
    kind: Kind,
    tokens: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Used,
    Buffer,
    Free,
    Deferred,
}

/// The rows with a color of their own, in the order of the bar. Neighbors are
/// told apart also by people who see few colors.
const ORDER: [&str; 8] = [
    "messages",
    "custom_agents",
    "mcp_tools",
    "skills",
    "memory_files",
    "mcp_instructions",
    "system_tools",
    "system_prompt",
];

type Copy = &'static [(Locale, &'static str)];

const NAMES: [(&str, Copy); 11] = [
    (
        "messages",
        &[
            (Locale::En, "Messages"),
            (Locale::Zh, "消息"),
            (Locale::Ja, "メッセージ"),
            (Locale::Es, "Mensajes"),
            (Locale::Fr, "Messages"),
            (Locale::De, "Nachrichten"),
            (Locale::Ru, "Сообщения"),
            (Locale::Pt, "Mensagens"),
        ],
    ),
    (
        "system_prompt",
        &[
            (Locale::En, "System prompt"),
            (Locale::Zh, "系统提示词"),
            (Locale::Ja, "システムプロンプト"),
            (Locale::Es, "Instrucciones del sistema"),
            (Locale::Fr, "Instructions système"),
            (Locale::De, "Systemprompt"),
            (Locale::Ru, "Системный промпт"),
            (Locale::Pt, "Instruções do sistema"),
        ],
    ),
    (
        "system_tools",
        &[
            (Locale::En, "System tools"),
            (Locale::Zh, "系统工具"),
            (Locale::Ja, "システムツール"),
            (Locale::Es, "Herramientas del sistema"),
            (Locale::Fr, "Outils système"),
            (Locale::De, "Systemwerkzeuge"),
            (Locale::Ru, "Системные инструменты"),
            (Locale::Pt, "Ferramentas do sistema"),
        ],
    ),
    (
        "mcp_tools",
        &[
            (Locale::En, "MCP tools"),
            (Locale::Zh, "MCP 工具"),
            (Locale::Ja, "MCP ツール"),
            (Locale::Es, "Herramientas MCP"),
            (Locale::Fr, "Outils MCP"),
            (Locale::De, "MCP-Werkzeuge"),
            (Locale::Ru, "Инструменты MCP"),
            (Locale::Pt, "Ferramentas MCP"),
        ],
    ),
    (
        "mcp_instructions",
        &[
            (Locale::En, "MCP server instructions"),
            (Locale::Zh, "MCP 服务器说明"),
            (Locale::Ja, "MCP サーバーの指示"),
            (Locale::Es, "Instrucciones de servidores MCP"),
            (Locale::Fr, "Instructions des serveurs MCP"),
            (Locale::De, "Anweisungen der MCP-Server"),
            (Locale::Ru, "Инструкции серверов MCP"),
            (Locale::Pt, "Instruções dos servidores MCP"),
        ],
    ),
    (
        "custom_agents",
        &[
            (Locale::En, "Custom agents"),
            (Locale::Zh, "自定义智能体"),
            (Locale::Ja, "カスタムエージェント"),
            (Locale::Es, "Agentes personalizados"),
            (Locale::Fr, "Agents personnalisés"),
            (Locale::De, "Eigene Agenten"),
            (Locale::Ru, "Свои агенты"),
            (Locale::Pt, "Agentes personalizados"),
        ],
    ),
    (
        "memory_files",
        &[
            (Locale::En, "Memory files"),
            (Locale::Zh, "记忆文件"),
            (Locale::Ja, "メモリファイル"),
            (Locale::Es, "Archivos de memoria"),
            (Locale::Fr, "Fichiers de mémoire"),
            (Locale::De, "Speicherdateien"),
            (Locale::Ru, "Файлы памяти"),
            (Locale::Pt, "Arquivos de memória"),
        ],
    ),
    (
        "skills",
        &[
            (Locale::En, "Skills"),
            (Locale::Zh, "技能"),
            (Locale::Ja, "スキル"),
            (Locale::Es, "Habilidades"),
            (Locale::Fr, "Compétences"),
            (Locale::De, "Skills"),
            (Locale::Ru, "Навыки"),
            (Locale::Pt, "Habilidades"),
        ],
    ),
    ("autocompact_buffer", BUFFER),
    ("compact_buffer", BUFFER),
    (
        "free_space",
        &[
            (Locale::En, "Free space"),
            (Locale::Zh, "剩余空间"),
            (Locale::Ja, "空き容量"),
            (Locale::Es, "Espacio libre"),
            (Locale::Fr, "Espace libre"),
            (Locale::De, "Freier Platz"),
            (Locale::Ru, "Свободно"),
            (Locale::Pt, "Espaço livre"),
        ],
    ),
];
const BUFFER: Copy = &[
    (Locale::En, "Autocompact buffer"),
    (Locale::Zh, "自动压缩预留空间"),
    (Locale::Ja, "自動圧縮用の予備"),
    (Locale::Es, "Reserva para compactar"),
    (Locale::Fr, "Réserve de compactage"),
    (Locale::De, "Reserve zum Kürzen"),
    (Locale::Ru, "Резерв для автосжатия"),
    (Locale::Pt, "Reserva para compactar"),
];
const DEFERRED: Copy = &[
    (Locale::En, "deferred"),
    (Locale::Zh, "按需加载"),
    (Locale::Ja, "必要時に読み込み"),
    (Locale::Es, "a demanda"),
    (Locale::Fr, "à la demande"),
    (Locale::De, "bei Bedarf"),
    (Locale::Ru, "по запросу"),
    (Locale::Pt, "sob demanda"),
];
const COMPACTS_AT: Copy = &[
    (Locale::En, "Auto-compact at"),
    (Locale::Zh, "自动压缩阈值"),
    (Locale::Ja, "自動圧縮のサイズ"),
    (Locale::Es, "Compactar al llegar a"),
    (Locale::Fr, "Compacter à partir de"),
    (Locale::De, "Automatisch kürzen ab"),
    (Locale::Ru, "Автосжатие при"),
    (Locale::Pt, "Compactar ao chegar a"),
];
const AUTO: Copy = &[
    (Locale::En, "Auto"),
    (Locale::Zh, "自动"),
    (Locale::Ja, "自動"),
    (Locale::Es, "Auto"),
    (Locale::Fr, "Auto"),
    (Locale::De, "Auto"),
    (Locale::Ru, "Авто"),
    (Locale::Pt, "Auto"),
];
const RECOMMENDED: Copy = &[
    (Locale::En, "Recommended"),
    (Locale::Zh, "推荐"),
    (Locale::Ja, "推奨"),
    (Locale::Es, "Recomendado"),
    (Locale::Fr, "Recommandé"),
    (Locale::De, "Empfohlen"),
    (Locale::Ru, "Рекомендуется"),
    (Locale::Pt, "Recomendado"),
];
const RIGHT_AWAY: Copy = &[
    (Locale::En, "Would compact now"),
    (Locale::Zh, "会立即压缩"),
    (Locale::Ja, "すぐに圧縮されます"),
    (Locale::Es, "Compactaría ya"),
    (Locale::Fr, "Compacterait déjà"),
    (Locale::De, "Würde jetzt kürzen"),
    (Locale::Ru, "Сожмёт сразу"),
    (Locale::Pt, "Compactaria já"),
];
const SHARED: Copy = &[
    (
        Locale::En,
        "Lower uses fewer tokens: Claude summarizes sooner. New chats use it too, also in the Claude app and terminal.",
    ),
    (
        Locale::Zh,
        "数值越低，用量越少，Claude 会更早总结。新对话也会使用，包括 Claude 应用和终端",
    ),
    (
        Locale::Ja,
        "小さいほどトークンを節約し、Claude が早めに要約します。Claude アプリとターミナルを含め、新しいチャットにも使われます。",
    ),
    (
        Locale::Es,
        "Un valor menor gasta menos tokens: Claude resume antes. También vale para los chats nuevos, incluso en la app de Claude y la terminal.",
    ),
    (
        Locale::Fr,
        "Une valeur plus basse consomme moins de tokens : Claude résume plus tôt. Vaut aussi pour les nouveaux chats, y compris dans l'app Claude et le terminal.",
    ),
    (
        Locale::De,
        "Ein kleinerer Wert spart Tokens: Claude fasst früher zusammen. Gilt auch für neue Chats, auch in der Claude-App und im Terminal.",
    ),
    (
        Locale::Ru,
        "Чем меньше, тем экономнее: Claude раньше сжимает историю. Действует и в новых чатах, в том числе в приложении Claude и в терминале.",
    ),
    (
        Locale::Pt,
        "Um valor menor gasta menos tokens: o Claude resume antes. Também vale para novos chats, inclusive no app do Claude e no terminal.",
    ),
];
const BUSY: Copy = &[
    (Locale::En, "You can change this once Claude is done."),
    (Locale::Zh, "Claude 完成后即可更改"),
    (Locale::Ja, "Claude の作業が終わると変更できます。"),
    (Locale::Es, "Podrás cambiarlo cuando Claude termine."),
    (Locale::Fr, "Modifiable dès que Claude aura terminé."),
    (Locale::De, "Änderbar, sobald Claude fertig ist."),
    (Locale::Ru, "Можно изменить, когда Claude закончит."),
    (Locale::Pt, "Você pode mudar quando o Claude terminar."),
];
const EARLIER: Copy = &[
    (
        Locale::En,
        "As of Claude's last answer in this chat. New chats use the size too, also in the Claude app and terminal.",
    ),
    (
        Locale::Zh,
        "数据截至 Claude 在此对话中的上次回复。新对话也会使用该大小，包括 Claude 应用和终端",
    ),
    (
        Locale::Ja,
        "このチャットでの Claude の最後の回答時点の値です。サイズは Claude アプリとターミナルを含め、新しいチャットにも使われます。",
    ),
    (
        Locale::Es,
        "Datos de la última respuesta de Claude en este chat. El tamaño también vale para los chats nuevos, incluso en la app de Claude y la terminal.",
    ),
    (
        Locale::Fr,
        "Valeurs de la dernière réponse de Claude dans ce chat. La taille vaut aussi pour les nouveaux chats, y compris dans l'app Claude et le terminal.",
    ),
    (
        Locale::De,
        "Stand der letzten Antwort von Claude in diesem Chat. Die Größe gilt auch für neue Chats, auch in der Claude-App und im Terminal.",
    ),
    (
        Locale::Ru,
        "Данные на момент последнего ответа Claude в этом чате. Размер действует и в новых чатах, в том числе в приложении Claude и в терминале.",
    ),
    (
        Locale::Pt,
        "Dados da última resposta do Claude neste chat. O tamanho também vale para novos chats, inclusive no app do Claude e no terminal.",
    ),
];
const FIXED: Copy = &[
    (Locale::En, "Set by an environment variable."),
    (Locale::Zh, "由环境变量设定"),
    (Locale::Ja, "環境変数で設定されています。"),
    (Locale::Es, "Lo fija una variable de entorno."),
    (Locale::Fr, "Défini par une variable d'environnement."),
    (Locale::De, "Durch eine Umgebungsvariable festgelegt."),
    (Locale::Ru, "Задано переменной окружения."),
    (Locale::Pt, "Definido por uma variável de ambiente."),
];

impl ClaudeContext {
    /// The ring's numbers, in place of those from the last reply's usage.
    pub(super) fn pressure(&self) -> ContextPressureProjection {
        ContextPressureProjection {
            pressure_tokens: Some(self.used),
            projected_tokens: None,
            context_window: Some(self.window),
        }
    }

    /// The largest first, then what no message takes up.
    fn sorted(&self) -> Vec<&Row> {
        let mut rows: Vec<_> = self.rows.iter().filter(|row| row.tokens > 0).collect();
        rows.sort_by_key(|row| (row.kind, std::cmp::Reverse(row.tokens)));
        rows
    }

    /// Whether choosing `size` leaves the conversation as it is for now.
    fn has_room(&self, size: u64) -> bool {
        self.chosen == Some(size) || self.used + ROOM < size
    }

    /// The Claude app's sizes, and the one in use where that is another.
    fn offered(&self) -> Vec<u64> {
        let mut sizes = SIZES.to_vec();
        sizes.extend(self.chosen);
        sizes.sort_unstable();
        sizes.dedup();
        sizes
    }

    pub(super) fn detail(&self, sizes: Sizes, hero: &WeakEntity<Hero>, cx: &App) -> ContextDetail {
        let rows = self.sorted();
        let of = |id: &str| {
            rows.iter()
                .find(|row| row.kind == Kind::Used && row.id == id)
        };
        let named = ORDER.iter().filter_map(|id| of(id));
        let others = rows
            .iter()
            .filter(|row| row.kind == Kind::Used && !ORDER.contains(&row.id.as_str()));
        let buffer = rows.iter().filter(|row| row.kind == Kind::Buffer);
        let bar = named
            .chain(others)
            .chain(buffer)
            .map(|row| (row.tokens, color(row, cx)));
        ContextDetail {
            bar: bar.collect(),
            rows: rows
                .iter()
                .map(|row| ContextRow {
                    label: label(row, cx),
                    tokens: row.tokens,
                    color: color(row, cx),
                })
                .collect(),
            footer: self
                .compacts_at
                .filter(|_| sizes != Sizes::Hidden)
                .map(|_| self.sizes(sizes, hero, cx)),
        }
    }

    fn sizes(&self, sizes: Sizes, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let language = cx.global::<Catalog>().locale().as_tag();
        let tokens = |size: u64| SharedString::from(format_tokens(size, language));
        let automatic = self.chosen.is_none() && !self.fixed;
        let value = if automatic {
            format!("{} ({})", local_copy(AUTO, cx), tokens(self.window)).into()
        } else {
            tokens(self.window)
        };
        let enabled = !self.fixed && matches!(sizes, Sizes::Closed | Sizes::Open);
        let open = enabled && sizes == Sizes::Open;
        let owner = hero.clone();
        let trigger = div()
            .id(LIST)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(touch::row(24.)))
            .px(px(8.))
            .mr(px(-8.))
            .rounded(px(radius::SM))
            .whitespace_nowrap()
            .text_color(p.alias_label_primary)
            .child(value)
            .when(!self.fixed, |trigger| {
                trigger.child(motion::turning_chevron(
                    LIST,
                    open,
                    180,
                    12.,
                    p.alias_label_tertiary,
                ))
            })
            .when(!enabled, |trigger| trigger.opacity(0.5))
            .when(enabled, |trigger| {
                trigger
                    .tab_index(0)
                    .focus_ring(cx)
                    .cursor_pointer()
                    .when(open, |trigger| trigger.bg(p.alias_interactive_bg_hover))
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |event, window, cx| {
                        if press::closed_by(LIST, event) {
                            return;
                        }
                        let next = if open {
                            ComposerStat::Context
                        } else {
                            ComposerStat::ContextSizes
                        };
                        let _ = owner.update(cx, |hero, cx| {
                            hero.set_composer_stat(Some(next), window, cx)
                        });
                    })
            });
        let note = match () {
            () if self.fixed => FIXED,
            () if sizes == Sizes::Busy => BUSY,
            () if !self.live => EARLIER,
            () => SHARED,
        };
        div()
            .mt(px(8.))
            .pt(px(6.))
            .border_t_1()
            .border_color(p.alias_border_l2)
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(p.alias_label_secondary)
                            .child(local_copy(COMPACTS_AT, cx)),
                    )
                    .child(trigger)
                    .when(open, |row| {
                        // Inside the panel, which a press outside of it closes.
                        let list = self.list(automatic, hero, cx);
                        row.child(
                            div()
                                .absolute()
                                .right_0()
                                .bottom_full()
                                .mb(px(4.))
                                .child(motion::menu("claude-sizes-menu", list)),
                        )
                    }),
            )
            .child(
                div()
                    .mt(px(2.))
                    .text_color(p.alias_label_tertiary)
                    .child(local_copy(note, cx)),
            )
            .into_any_element()
    }

    fn list(&self, automatic: bool, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let language = cx.global::<Catalog>().locale().as_tag();
        let choice = |size: Option<u64>| {
            let selected = self.chosen == size;
            let has_room = size.is_none_or(|size| self.has_room(size));
            // What was chosen before the last answer may no longer hold.
            let enabled = has_room && !(selected && self.live);
            let label = match size {
                Some(size) => format_tokens(size, language),
                None if automatic => {
                    format!(
                        "{} ({})",
                        local_copy(AUTO, cx),
                        format_tokens(self.window, language)
                    )
                }
                None => local_copy(AUTO, cx).to_string(),
            };
            let tag = match size {
                None if automatic && self.window > SMALL_WINDOW => Some(RECOMMENDED),
                Some(_) if !has_room => Some(RIGHT_AWAY),
                _ => None,
            };
            let hero = hero.clone();
            div()
                .id(("claude-compacts-at", size.unwrap_or_default() as usize))
                .menu_row()
                .focus_ring_inset(cx)
                .min_h(px(touch::row(30.)))
                .py(px(2.))
                .whitespace_nowrap()
                .child(label)
                .children(tag.map(|tag| {
                    div()
                        .text_size(px(12.))
                        .text_color(p.alias_label_tertiary)
                        .child(local_copy(tag, cx))
                }))
                .child(div().flex_1())
                .when(selected, |row| {
                    row.child(icon("check-outline").size(14.).color(p.alias_label_primary))
                })
                .when(!has_room, |row| row.opacity(0.5))
                .when(enabled, |row| {
                    row.tab_index(0)
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(move |_, window, cx| {
                            let _ = hero
                                .update(cx, |hero, cx| hero.choose_claude_size(size, window, cx));
                        })
                })
        };
        let owner = hero.clone();
        menu::card(cx)
            .id("claude-sizes")
            .debug_selector(|| "claude-sizes".into())
            .min_w(px(200.))
            // The part of the panel above it, which cuts off what is higher.
            .max_h(px(60. + 24. * self.sorted().len() as f32))
            .overflow_y_scroll()
            .on_mouse_down_out(move |event, window, cx| {
                press::dismissed(LIST, event.position);
                let _ = owner.update(cx, |hero, cx| {
                    if hero.turn.composer_stat == Some(ComposerStat::ContextSizes) {
                        hero.set_composer_stat(Some(ComposerStat::Context), window, cx);
                    }
                });
            })
            .child(choice(None))
            .children(self.offered().into_iter().map(|size| choice(Some(size))))
            .into_any_element()
    }
}

fn label(row: &Row, cx: &App) -> SharedString {
    let id = row.id.strip_suffix("_deferred").unwrap_or(&row.id);
    let known = NAMES.iter().find(|(name, _)| *name == id);
    let Some((_, copy)) = known else {
        return row.name.clone().into();
    };
    let name = local_copy(copy, cx);
    match row.kind {
        Kind::Deferred => format!("{name} ({})", local_copy(DEFERRED, cx)).into(),
        _ => name,
    }
}

fn color(row: &Row, cx: &App) -> Hsla {
    let p = &cx.theme().palette;
    let pick = |light: u32, dark: u32| {
        rgb(if cx.theme().appearance.is_dark() {
            dark
        } else {
            light
        })
        .into()
    };
    match (row.kind, row.id.as_str()) {
        (Kind::Used, "messages") => p.alias_chart_messages.into(),
        (Kind::Used, "system_tools") => p.alias_chart_tools.into(),
        (Kind::Used, "custom_agents") => pick(0xf47230, 0xe76624),
        (Kind::Used, "mcp_tools") => pick(0x00b894, 0x00a888),
        (Kind::Used, "skills") => pick(0xf2a600, 0xd28e05),
        (Kind::Used, "memory_files") => pick(0xee7fac, 0xe24d8b),
        (Kind::Used, "mcp_instructions") => pick(0x008a17, 0x0aac23),
        (Kind::Used, _) => p.alias_chart_system.into(),
        (Kind::Buffer, _) => Hsla::from(p.alias_label_tertiary).opacity(0.45),
        (Kind::Free | Kind::Deferred, _) => p.alias_border_l3.into(),
    }
}

impl Hero {
    pub(super) fn claude_sizes(&self) -> Sizes {
        let session = self.turn.session.as_ref();
        if session.is_some_and(|session| self.subagents.address_of(session).is_some()) {
            Sizes::Hidden
        } else if self.turn_running() {
            Sizes::Busy
        } else if self.turn.composer_stat == Some(ComposerStat::ContextSizes) {
            Sizes::Open
        } else {
            Sizes::Closed
        }
    }

    /// Asks Claude Code what fills the context of the open chat.
    pub(super) fn load_claude_context(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let values = self.turn.projections.borrow();
        if values
            .model()
            .is_none_or(|model| model.provider != PROVIDER)
        {
            return;
        }
        drop(values);
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |this, cx| {
            let args = json!({ "sessionId": session });
            let context = transport::unary::<Answer>("claude/context", args).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                if hero.turn.follow_generation != generation {
                    return;
                }
                match context {
                    Ok(Answer { context }) => {
                        hero.turn.projections.borrow_mut().claude_context = context.map(Rc::new);
                        hero.sync_composer(window, cx);
                        cx.notify();
                    }
                    Err(error) => log::warn!("claude/context: {error}"),
                }
            });
        })
        .detach();
    }

    /// Has Claude Code keep `size` for its model. Its command is a message of the
    /// chat, as in the Claude app; the text in the message box stays.
    fn choose_claude_size(&mut self, size: Option<u64>, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        if let Some(context) = &mut self.turn.projections.borrow_mut().claude_context {
            let context = Rc::make_mut(context);
            context.chosen = size;
            // The window that "Auto" stands for comes with Claude Code's answer.
            context.window = size.unwrap_or(context.window);
        }
        self.set_composer_stat(Some(ComposerStat::Context), window, cx);
        let size = size.map_or("auto".to_owned(), |size| size.to_string());
        let request = json!({
            "requestId": uuid::Uuid::new_v4().to_string(),
            "sessionId": session,
            "content": [{ "type": "text", "text": format!("/autocompact {size}") }],
            "mode": "queue",
        });
        cx.spawn_in(window, async move |this, cx| {
            let sent =
                transport::unary_result::<Value>("session/prompt", json!({ "request": request }))
                    .await;
            let Err(error) = sent else { return };
            let error = match error {
                transport::UnaryFailure::Transport(message) => message,
                transport::UnaryFailure::Remote(error) => {
                    error["message"].as_str().unwrap_or_default().to_owned()
                }
            };
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.load_claude_context(window, cx);
                hero.show_composer_toast(error.into(), window, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_conversation::units::u117c::PopoverViewport;
    use dsh_client_ui_conversation::units::u117c::context_meter::{
        ContextMeterDispatch, ContextMeterState, render_context_meter_with,
    };

    fn context(used: u64, chosen: Option<u64>) -> ClaudeContext {
        serde_json::from_value(json!({
            "used": used,
            "window": 1_000_000,
            "rows": [
                { "id": "system_prompt", "name": "System prompt", "kind": "used", "tokens": 2_489 },
                { "id": "free_space", "name": "Free space", "kind": "free", "tokens": 950_000 },
                { "id": "system_tools_deferred", "name": "System tools (deferred)", "kind": "deferred", "tokens": 11_337 },
                { "id": "messages", "name": "Messages", "kind": "used", "tokens": 9_000 },
                { "id": "memory_files", "name": "Memory files", "kind": "used", "tokens": 0 },
                { "id": "autocompact_buffer", "name": "Autocompact buffer", "kind": "buffer", "tokens": 33_000 },
            ],
            "compactsAt": 967_000,
            "chosen": chosen,
            "fixed": false,
            "live": true,
        }))
        .unwrap()
    }

    #[test]
    fn the_largest_rows_come_first_and_what_is_free_comes_last() {
        let context = context(11_489, None);
        let ids: Vec<_> = context.sorted().iter().map(|row| row.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "messages",
                "system_prompt",
                "autocompact_buffer",
                "free_space",
                "system_tools_deferred"
            ]
        );
    }

    #[test]
    fn a_size_that_would_compact_right_away_cannot_be_chosen() {
        let context = context(360_000, None);
        assert_eq!(
            SIZES.map(|size| context.has_room(size)),
            [false, false, true, true]
        );
    }

    #[test]
    fn a_size_set_elsewhere_is_offered_too() {
        assert_eq!(context(1, Some(500_000)).offered(), SIZES);
        let sizes = context(1, Some(250_000)).offered();
        assert_eq!(sizes, [250_000, 300_000, 400_000, 500_000, 1_000_000]);
    }

    struct Panel(ClaudeContext);

    impl gpui::Render for Panel {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let state = ContextMeterState {
                pressure: Some(self.0.pressure()),
                breakdown: None,
                open: true,
            };
            let size = window.viewport_size();
            let viewport = PopoverViewport::new(size.width.into(), size.height.into());
            let detail = self.0.detail(Sizes::Open, &WeakEntity::new_invalid(), cx);
            let dispatch: ContextMeterDispatch = Rc::new(|_, _, _| ());
            let ring = div().into_any_element();
            let meter = render_context_meter_with(
                &state,
                Some(detail),
                ring,
                "en",
                &dispatch,
                viewport,
                cx,
            );
            div()
                .size_full()
                .child(div().absolute().left_0().bottom(px(20.)).children(meter))
        }
    }

    /// Whatever sticks out of the panel is cut off.
    #[gpui::test]
    fn the_sizes_open_within_the_panel(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, Locale::En);
        });
        for finger in [false, true] {
            touch::set(finger);
            for rows in 2..=6 {
                let mut context = context(1_000, Some(250_000));
                context.rows.retain(|row| row.tokens > 0);
                context.rows.truncate(rows);
                let (_, cx) = cx.add_window_view(|_, _| Panel(context));
                cx.simulate_resize(gpui::size(px(390.), px(667.)));
                cx.run_until_parked();
                let panel = cx.debug_bounds("context-meter-panel").unwrap();
                let list = cx.debug_bounds("claude-sizes").unwrap();
                assert!(panel.contains(&list.origin), "{list:?} in {panel:?}");
                assert!(
                    panel.contains(&list.bottom_right()),
                    "{list:?} in {panel:?}"
                );
            }
        }
        touch::set(false);
    }

    #[test]
    fn every_text_is_there_in_every_language() {
        let names = NAMES.iter().map(|(_, copy)| *copy);
        let texts = [
            DEFERRED,
            COMPACTS_AT,
            AUTO,
            RECOMMENDED,
            RIGHT_AWAY,
            SHARED,
            BUSY,
            EARLIER,
            FIXED,
        ];
        for table in names.chain(texts) {
            assert_eq!(table.len(), 8);
        }
        assert!(
            ORDER
                .iter()
                .all(|id| NAMES.iter().any(|(name, _)| name == id))
        );
    }
}
