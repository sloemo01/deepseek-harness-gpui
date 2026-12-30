//! Program calls (`run_code`, `cua_run_code`) and the sub-calls they dispatch
//! (oracle `ui-tool` `ToolCallTree`, `ProgramCallRow`, `sub-call-activity`).
//!
//! The transcript keeps steps flat; the tree is derived here when the rows are
//! laid out: sub-calls follow their program, show only while it is open, and
//! a long list ends in an omission row.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use dsh_client_ui_tool::units::u127a::ToolRowState;

/// Sub-call count above which a program lists only its first sub-calls.
pub(super) const SUB_CALL_LIST_LIMIT: usize = 24;
/// Sub-calls listed above the limit until the omission row is first pressed;
/// each press doubles the count.
pub(super) const SUB_CALL_LIST_INITIAL: usize = 20;

thread_local! {
    /// Listed sub-call count per program row the reader widened.
    static LIMITS: RefCell<HashMap<String, usize>> = RefCell::default();
}

/// Forget the conversation being left.
pub(super) fn reset() {
    LIMITS.with_borrow_mut(HashMap::clear);
}

/// Sub-calls a program row lists.
pub(super) fn limit(program_key: &str, total: usize) -> usize {
    if total <= SUB_CALL_LIST_LIMIT {
        return total;
    }
    LIMITS
        .with_borrow(|limits| limits.get(program_key).copied())
        .unwrap_or(SUB_CALL_LIST_INITIAL)
        .min(total)
}

/// The omission row was pressed: list twice as many.
pub(super) fn reveal(program_key: &str, total: usize) {
    let next = limit(program_key, total) * 2;
    LIMITS.with_borrow_mut(|limits| limits.insert(program_key.to_owned(), next));
}

/// `classifyTool(name) === 'code'`.
pub(super) fn is_program(name: &str) -> bool {
    matches!(name, "run_code" | "cua_run_code")
}

/// What a group of related tools does (`SubCallActivity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Activity {
    Read,
    Search,
    Edit,
    Commands,
    Web,
    Agents,
    Plan,
    Questions,
    Tasks,
    Sessions,
    Computer,
    Browser,
    Messages,
    Skills,
    Deliverables,
    Plugins,
    Workflows,
}

impl Activity {
    /// `toolActivity`: the activity of one built-in tool.
    pub(super) fn of_tool(name: &str) -> Option<Self> {
        Some(match name {
            "read" | "read_image" => Self::Read,
            "grep" | "glob" | "lsp" => Self::Search,
            "write"
            | "edit"
            | "apply_patch"
            | "str_replace_editor"
            | "document_render"
            | "document_convert"
            | "document_recalculate"
            | "office_render"
            | "office_convert"
            | "office_recalculate" => Self::Edit,
            "bash" | "pwsh" | "exec_command" | "write_stdin" | "terminal_open"
            | "terminal_read" | "terminal_send" | "terminal_list" | "terminal_signal"
            | "terminal_close" | "user_terminal_list" | "user_terminal_read" | "run_code"
            | "cua_run_code" => Self::Commands,
            "web_search" | "web_fetch" => Self::Web,
            "subagent"
            | "list_subagent_models"
            | "list_agents"
            | "send_message"
            | "session_send_message"
            | "interrupt_agent"
            | "wait_agent"
            | "spawn_teammate" => Self::Agents,
            "todo_write" | "create_goal" | "get_goal" | "update_goal" | "exit_plan_mode"
            | "team_task_create" | "team_task_get" | "team_task_update" | "team_task_list"
            | "timeline_pull" | "timeline_read" | "timeline_reply" | "timeline_tasks"
            | "timeline_tree" => Self::Plan,
            "ask_user_question" | "request_user_input" => Self::Questions,
            "schedule_create" | "schedule_list" | "schedule_view" | "schedule_edit"
            | "schedule_delete" | "schedule_update" | "job_list" | "job_output" | "job_kill" => {
                Self::Tasks
            }
            "session_event_read"
            | "session_event_search"
            | "session_event_trace"
            | "session_search"
            | "session_trace"
            | "list_session"
            | "list_workspace" => Self::Sessions,
            "cua" => Self::Computer,
            "stagehand_act"
            | "stagehand_extract"
            | "stagehand_navigate"
            | "stagehand_observe"
            | "stagehand_screenshot"
            | "stagehand_tabs" => Self::Browser,
            "im_history" | "im_members" | "im_read" | "im_read_file" | "im_read_image"
            | "im_reply" | "im_send" | "im_send_file" => Self::Messages,
            "skill" => Self::Skills,
            "present" => Self::Deliverables,
            "plugin_manager"
            | "plugin_market"
            | "cordis_define"
            | "cordis_run"
            | "cordis_stop"
            | "cordis_undefine"
            | "cordis_inspect"
            | "cordis_inspect_list"
            | "cordis_inspect_query"
            | "cordis_inspect_self"
            | "cordis_package_inspect"
            | "cordis_runtime_inspect" => Self::Plugins,
            "workflow" | "ralph" => Self::Workflows,
            _ if name.starts_with("subagent_") => Self::Agents,
            _ if super::computer_use::owns(name) => Self::Computer,
            _ => return None,
        })
    }

    /// `tool.activity.*` key.
    pub(super) fn title_key(self) -> &'static str {
        match self {
            Self::Read => "tool.activity.read",
            Self::Search => "tool.activity.search",
            Self::Edit => "tool.activity.edit",
            Self::Commands => "tool.activity.commands",
            Self::Web => "tool.activity.web",
            Self::Agents => "tool.activity.agents",
            Self::Plan => "tool.activity.plan",
            Self::Questions => "tool.activity.questions",
            Self::Tasks => "tool.activity.tasks",
            Self::Sessions => "tool.activity.sessions",
            Self::Computer => "tool.activity.computer",
            Self::Browser => "tool.activity.browser",
            Self::Messages => "tool.activity.messages",
            Self::Skills => "tool.activity.skills",
            Self::Deliverables => "tool.activity.deliverables",
            Self::Plugins => "tool.activity.plugins",
            Self::Workflows => "tool.activity.workflows",
        }
    }

    /// `ACTIVITY_ICONS`; the cursor glyph has no native artwork, so computer
    /// has the screen glyph and browser the generic tool glyph.
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Read => "browse-outline",
            Self::Search | Self::Sessions => "search-outline",
            Self::Edit => "edit-outline",
            Self::Commands => "api-outline",
            Self::Web => "globe-outline",
            Self::Agents => "users-outline",
            Self::Plan => "checklist-outline",
            Self::Questions => "question-outline",
            Self::Tasks => "clock-outline",
            Self::Computer => super::computer_use::GLYPH,
            Self::Browser | Self::Messages => "sparkle",
            Self::Skills => "skill-outline",
            Self::Deliverables => "deliver-doc",
            Self::Plugins => "cordis-plugin-outline",
            Self::Workflows => "branch-outline",
        }
    }
}

/// `sharedSubCallActivity`: the one activity every sub-call belongs to.
pub(super) fn shared_activity<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<Activity> {
    let mut shared = None;
    for name in names {
        let activity = Activity::of_tool(name)?;
        if shared.is_some_and(|shared| shared != activity) {
            return None;
        }
        shared = Some(activity);
    }
    shared
}

/// Program glyph (`IconHubOutlineRegular` has no native artwork).
pub(super) const PROGRAM_GLYPH: &str = "code-outline";

/// The header of a program row, before localization.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ProgramHead {
    pub(super) glyph: &'static str,
    pub(super) title: Title,
    /// `×N`, from the second sub-call.
    pub(super) count: Option<usize>,
    /// Description after the activity title; with no sub-calls it is the title.
    pub(super) description: Option<String>,
    pub(super) detail: Option<Detail>,
    pub(super) running: bool,
    pub(super) expandable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Title {
    /// A `conversation` key: the generic tool title.
    Generic,
    Activity(Activity),
    Description(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Detail {
    Failed,
    Denied(String),
    Stopped,
}

/// `ProgramCallRow`: title, count, description and state of a program call.
pub(super) fn program_head(
    state: ToolRowState,
    description: &str,
    denial: Option<String>,
    sub_calls: &[&str],
) -> ProgramHead {
    let description = if denial.is_some() { "" } else { description };
    let (glyph, title) = if sub_calls.is_empty() {
        let title = if description.is_empty() {
            Title::Generic
        } else {
            Title::Description(description.to_owned())
        };
        (PROGRAM_GLYPH, title)
    } else {
        match shared_activity(sub_calls.iter().copied()) {
            Some(activity) => (activity.glyph(), Title::Activity(activity)),
            None => (PROGRAM_GLYPH, Title::Generic),
        }
    };
    let detail = match state {
        ToolRowState::Error => Some(denial.map_or(Detail::Failed, Detail::Denied)),
        ToolRowState::Stopped => Some(Detail::Stopped),
        _ => None,
    };
    ProgramHead {
        glyph,
        title,
        count: (sub_calls.len() > 1).then_some(sub_calls.len()),
        description: (!sub_calls.is_empty() && !description.is_empty())
            .then(|| description.to_owned()),
        detail,
        running: matches!(state, ToolRowState::Running | ToolRowState::Preparing),
        expandable: state != ToolRowState::Preparing,
    }
}

/// Order rows so each sub-call follows its parent's earlier sub-calls, right
/// after the parent. `calls[i]` is row `i`'s `(call id, parent call id)`; a
/// row whose parent is not listed keeps its place.
pub(super) fn nest_order(calls: &[(Option<&str>, Option<&str>)]) -> Vec<usize> {
    let known: HashSet<&str> = calls.iter().filter_map(|(id, _)| *id).collect();
    let mut children: HashMap<&str, Vec<usize>> = HashMap::new();
    for (ix, (_, parent)) in calls.iter().enumerate() {
        if let Some(parent) = parent.filter(|parent| known.contains(parent)) {
            children.entry(parent).or_default().push(ix);
        }
    }
    fn visit(
        ix: usize,
        calls: &[(Option<&str>, Option<&str>)],
        children: &HashMap<&str, Vec<usize>>,
        seen: &mut Vec<bool>,
        out: &mut Vec<usize>,
    ) {
        if std::mem::replace(&mut seen[ix], true) {
            return;
        }
        out.push(ix);
        if let Some(kids) = calls[ix].0.and_then(|id| children.get(id)) {
            for &kid in kids {
                visit(kid, calls, children, seen, out);
            }
        }
    }
    let mut seen = vec![false; calls.len()];
    let mut out = Vec::with_capacity(calls.len());
    for (ix, (_, parent)) in calls.iter().enumerate() {
        let nested = parent.is_some_and(|parent| known.contains(parent));
        if !nested {
            visit(ix, calls, &children, &mut seen, &mut out);
        }
    }
    // Rows in a parent cycle have no root; keep them in place at the end.
    out.extend((0..calls.len()).filter(|&ix| !seen[ix]));
    out
}

/// Copy `ui-conversation` gained after the bundled catalog was generated.
pub(super) fn copy(locale: &str, key: &str) -> &'static str {
    let find = |locale: &str| {
        PROGRAM_COPY
            .iter()
            .find(|(lang, candidate, _)| *lang == locale && *candidate == key)
            .map(|(_, _, text)| *text)
    };
    find(locale).or_else(|| find("en")).unwrap_or_default()
}

pub(super) static PROGRAM_COPY: &[(&str, &str, &str)] = &[
    ("zh", "row.subCallsOmitted", "显示更多（已折叠 {count} 项）"),
    ("zh", "tool.activity.read", "读取文件"),
    ("zh", "tool.activity.search", "查找文本"),
    ("zh", "tool.activity.edit", "编辑文件"),
    ("zh", "tool.activity.commands", "运行命令"),
    ("zh", "tool.activity.web", "联网"),
    ("zh", "tool.activity.agents", "子智能体"),
    ("zh", "tool.activity.plan", "计划"),
    ("zh", "tool.activity.questions", "提问"),
    ("zh", "tool.activity.tasks", "管理任务"),
    ("zh", "tool.activity.sessions", "读取会话"),
    ("zh", "tool.activity.computer", "操作电脑"),
    ("zh", "tool.activity.browser", "操作浏览器"),
    ("zh", "tool.activity.messages", "消息"),
    ("zh", "tool.activity.skills", "加载技能"),
    ("zh", "tool.activity.deliverables", "交付文件"),
    ("zh", "tool.activity.plugins", "管理插件"),
    ("zh", "tool.activity.workflows", "工作流"),
    ("en", "row.subCallsOmitted", "Show more ({count} hidden)"),
    ("en", "tool.activity.read", "Read file"),
    ("en", "tool.activity.search", "Find text"),
    ("en", "tool.activity.edit", "Edit file"),
    ("en", "tool.activity.commands", "Run command"),
    ("en", "tool.activity.web", "Web"),
    ("en", "tool.activity.agents", "Subagent"),
    ("en", "tool.activity.plan", "Plan"),
    ("en", "tool.activity.questions", "Ask question"),
    ("en", "tool.activity.tasks", "Manage tasks"),
    ("en", "tool.activity.sessions", "Read session"),
    ("en", "tool.activity.computer", "Computer use"),
    ("en", "tool.activity.browser", "Browser use"),
    ("en", "tool.activity.messages", "Message"),
    ("en", "tool.activity.skills", "Load skill"),
    ("en", "tool.activity.deliverables", "Present file"),
    ("en", "tool.activity.plugins", "Manage plugin"),
    ("en", "tool.activity.workflows", "Workflow"),
    (
        "ja",
        "row.subCallsOmitted",
        "さらに表示（{count} 件を非表示）",
    ),
    ("ja", "tool.activity.read", "ファイルを読み取り"),
    ("ja", "tool.activity.search", "テキストを検索"),
    ("ja", "tool.activity.edit", "ファイルを編集"),
    ("ja", "tool.activity.commands", "コマンドを実行"),
    ("ja", "tool.activity.web", "ウェブ"),
    ("ja", "tool.activity.agents", "サブエージェント"),
    ("ja", "tool.activity.plan", "計画"),
    ("ja", "tool.activity.questions", "質問する"),
    ("ja", "tool.activity.tasks", "タスクを管理"),
    ("ja", "tool.activity.sessions", "セッションを読む"),
    ("ja", "tool.activity.computer", "コンピューターを操作"),
    ("ja", "tool.activity.browser", "ブラウザーを操作"),
    ("ja", "tool.activity.messages", "メッセージ"),
    ("ja", "tool.activity.skills", "スキルを読み込み"),
    ("ja", "tool.activity.deliverables", "ファイルを提示"),
    ("ja", "tool.activity.plugins", "プラグインを管理"),
    ("ja", "tool.activity.workflows", "ワークフロー"),
    (
        "es",
        "row.subCallsOmitted",
        "Mostrar más ({count} sin mostrar)",
    ),
    ("es", "tool.activity.read", "Leer archivo"),
    ("es", "tool.activity.search", "Buscar texto"),
    ("es", "tool.activity.edit", "Editar archivo"),
    ("es", "tool.activity.commands", "Ejecutar comando"),
    ("es", "tool.activity.web", "Web"),
    ("es", "tool.activity.agents", "Subagente"),
    ("es", "tool.activity.plan", "Plan"),
    ("es", "tool.activity.questions", "Hacer pregunta"),
    ("es", "tool.activity.tasks", "Gestionar tareas"),
    ("es", "tool.activity.sessions", "Leer sesión"),
    ("es", "tool.activity.computer", "Uso de la computadora"),
    ("es", "tool.activity.browser", "Uso del navegador"),
    ("es", "tool.activity.messages", "Mensaje"),
    ("es", "tool.activity.skills", "Cargar habilidad"),
    ("es", "tool.activity.deliverables", "Presentar archivo"),
    ("es", "tool.activity.plugins", "Gestionar plugin"),
    ("es", "tool.activity.workflows", "Flujo de trabajo"),
    (
        "fr",
        "row.subCallsOmitted",
        "Afficher plus ({count} masqués)",
    ),
    ("fr", "tool.activity.read", "Lire le fichier"),
    ("fr", "tool.activity.search", "Rechercher du texte"),
    ("fr", "tool.activity.edit", "Modifier le fichier"),
    ("fr", "tool.activity.commands", "Exécuter une commande"),
    ("fr", "tool.activity.web", "Web"),
    ("fr", "tool.activity.agents", "Sous-agent"),
    ("fr", "tool.activity.plan", "Plan"),
    ("fr", "tool.activity.questions", "Poser une question"),
    ("fr", "tool.activity.tasks", "Gérer les tâches"),
    ("fr", "tool.activity.sessions", "Lire la session"),
    (
        "fr",
        "tool.activity.computer",
        "Utilisation de l'ordinateur",
    ),
    ("fr", "tool.activity.browser", "Utilisation du navigateur"),
    ("fr", "tool.activity.messages", "Message"),
    ("fr", "tool.activity.skills", "Charger une compétence"),
    ("fr", "tool.activity.deliverables", "Présenter le fichier"),
    ("fr", "tool.activity.plugins", "Gérer le plugin"),
    ("fr", "tool.activity.workflows", "Flux de travail"),
    (
        "de",
        "row.subCallsOmitted",
        "Mehr anzeigen ({count} ausgeblendet)",
    ),
    ("de", "tool.activity.read", "Datei lesen"),
    ("de", "tool.activity.search", "Text suchen"),
    ("de", "tool.activity.edit", "Datei bearbeiten"),
    ("de", "tool.activity.commands", "Befehl ausführen"),
    ("de", "tool.activity.web", "Web"),
    ("de", "tool.activity.agents", "Subagent"),
    ("de", "tool.activity.plan", "Plan"),
    ("de", "tool.activity.questions", "Frage stellen"),
    ("de", "tool.activity.tasks", "Aufgaben verwalten"),
    ("de", "tool.activity.sessions", "Sitzung lesen"),
    ("de", "tool.activity.computer", "Computer bedienen"),
    ("de", "tool.activity.browser", "Browser bedienen"),
    ("de", "tool.activity.messages", "Nachricht"),
    ("de", "tool.activity.skills", "Skill laden"),
    ("de", "tool.activity.deliverables", "Datei präsentieren"),
    ("de", "tool.activity.plugins", "Plugin verwalten"),
    ("de", "tool.activity.workflows", "Workflow"),
    (
        "ru",
        "row.subCallsOmitted",
        "Показать ещё (скрыто: {count})",
    ),
    ("ru", "tool.activity.read", "Прочитать файл"),
    ("ru", "tool.activity.search", "Найти текст"),
    ("ru", "tool.activity.edit", "Редактировать файл"),
    ("ru", "tool.activity.commands", "Выполнить команду"),
    ("ru", "tool.activity.web", "Веб"),
    ("ru", "tool.activity.agents", "Субагент"),
    ("ru", "tool.activity.plan", "План"),
    ("ru", "tool.activity.questions", "Задать вопрос"),
    ("ru", "tool.activity.tasks", "Управлять задачами"),
    ("ru", "tool.activity.sessions", "Прочитать сессию"),
    ("ru", "tool.activity.computer", "Работа с компьютером"),
    ("ru", "tool.activity.browser", "Работа с браузером"),
    ("ru", "tool.activity.messages", "Сообщение"),
    ("ru", "tool.activity.skills", "Загрузить навык"),
    ("ru", "tool.activity.deliverables", "Показать файл"),
    ("ru", "tool.activity.plugins", "Управлять плагином"),
    ("ru", "tool.activity.workflows", "Рабочий процесс"),
    (
        "pt",
        "row.subCallsOmitted",
        "Mostrar mais ({count} não exibidas)",
    ),
    ("pt", "tool.activity.read", "Ler arquivo"),
    ("pt", "tool.activity.search", "Buscar texto"),
    ("pt", "tool.activity.edit", "Editar arquivo"),
    ("pt", "tool.activity.commands", "Executar comando"),
    ("pt", "tool.activity.web", "Web"),
    ("pt", "tool.activity.agents", "Subagente"),
    ("pt", "tool.activity.plan", "Plano"),
    ("pt", "tool.activity.questions", "Fazer pergunta"),
    ("pt", "tool.activity.tasks", "Gerenciar tarefas"),
    ("pt", "tool.activity.sessions", "Ler sessão"),
    ("pt", "tool.activity.computer", "Uso do computador"),
    ("pt", "tool.activity.browser", "Uso do navegador"),
    ("pt", "tool.activity.messages", "Mensagem"),
    ("pt", "tool.activity.skills", "Carregar habilidade"),
    ("pt", "tool.activity.deliverables", "Apresentar arquivo"),
    ("pt", "tool.activity.plugins", "Gerenciar plugin"),
    ("pt", "tool.activity.workflows", "Fluxo de trabalho"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_program_key() {
        let en: Vec<&str> = PROGRAM_COPY
            .iter()
            .filter(|(lang, _, _)| *lang == "en")
            .map(|(_, key, _)| *key)
            .collect();
        assert_eq!(en.len(), 18);
        for lang in ["zh", "ja", "es", "fr", "de", "ru", "pt"] {
            for key in &en {
                assert!(
                    PROGRAM_COPY
                        .iter()
                        .any(|(l, k, text)| *l == lang && k == key && !text.is_empty()),
                    "{lang} lacks {key}"
                );
            }
        }
        assert_eq!(copy("en", "tool.activity.read"), "Read file");
        assert_eq!(
            copy("xx", "row.subCallsOmitted"),
            "Show more ({count} hidden)"
        );
    }

    #[test]
    fn sub_calls_sharing_an_activity_name_the_program() {
        let head = program_head(
            ToolRowState::Ok,
            "Scan logs",
            None,
            &["read", "read_image", "read"],
        );
        assert_eq!(head.title, Title::Activity(Activity::Read));
        assert_eq!(head.glyph, "browse-outline");
        assert_eq!(head.count, Some(3));
        assert_eq!(head.description.as_deref(), Some("Scan logs"));
        assert_eq!(head.detail, None);
    }

    #[test]
    fn mixed_or_unknown_sub_calls_fall_back_to_the_generic_title() {
        let head = program_head(ToolRowState::Ok, "x", None, &["read", "bash"]);
        assert_eq!(head.title, Title::Generic);
        assert_eq!(head.glyph, PROGRAM_GLYPH);
        let head = program_head(ToolRowState::Ok, "x", None, &["mystery"]);
        assert_eq!(head.title, Title::Generic);
        assert_eq!(head.count, None);
        assert_eq!(
            shared_activity(["subagent_explore", "wait_agent"]),
            Some(Activity::Agents)
        );
    }

    #[test]
    fn a_program_without_sub_calls_is_titled_by_its_description() {
        let head = program_head(ToolRowState::Running, "Sum numbers", None, &[]);
        assert_eq!(head.title, Title::Description("Sum numbers".into()));
        assert_eq!(head.description, None);
        assert!(head.running);
        assert_eq!(
            program_head(ToolRowState::Preparing, "", None, &[]).title,
            Title::Generic
        );
        assert!(!program_head(ToolRowState::Preparing, "", None, &[]).expandable);
    }

    #[test]
    fn failed_denied_and_stopped_programs_say_so_last() {
        assert_eq!(
            program_head(ToolRowState::Error, "d", None, &[]).detail,
            Some(Detail::Failed)
        );
        let denied = program_head(ToolRowState::Error, "d", Some("Denied".into()), &["read"]);
        assert_eq!(denied.detail, Some(Detail::Denied("Denied".into())));
        assert_eq!(denied.description, None);
        assert_eq!(
            program_head(ToolRowState::Stopped, "d", None, &[]).detail,
            Some(Detail::Stopped)
        );
    }

    #[test]
    fn sub_calls_follow_their_program_in_order() {
        let calls = [
            (Some("p"), None),
            (Some("other"), None),
            (Some("a"), Some("p")),
            (None, None),
            (Some("b"), Some("p")),
            (Some("a1"), Some("a")),
            (Some("orphan"), Some("gone")),
        ];
        assert_eq!(nest_order(&calls), [0, 2, 5, 4, 1, 3, 6]);
    }

    #[test]
    fn long_lists_start_at_twenty_and_double() {
        reset();
        assert_eq!(limit("k", 24), 24);
        assert_eq!(limit("k", 50), 20);
        reveal("k", 50);
        assert_eq!(limit("k", 50), 40);
        reveal("k", 50);
        assert_eq!(limit("k", 50), 50);
    }
}
