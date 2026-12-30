//! `subagent` namespace dictionaries transcribed verbatim from `locales.ts`.
//!
//! This copy table is intentionally unit-local while `u156b` owns the sidebar/locale
//! migration chunk; integration can replace it with the shared owner without changing
//! the rendering API.

use dsh_ui_prelude::Locale;
use dsh_ui_prelude::gpui::SharedString;

/// Dictionary namespace owned by the subagent plugin (`NS`).
pub const NS: &str = "subagent";

/// Resolve a raw key in one language. Keys are complete in every shipped dictionary.
pub fn lookup(locale: Locale, key: &str) -> Option<&'static str> {
    let table = match locale {
        Locale::Zh => ZH,
        Locale::En => EN,
        Locale::Ja => JA,
        Locale::Es => ES,
        Locale::Fr => FR,
        Locale::De => DE,
        Locale::Ru => RU,
        Locale::Pt => PT,
    };
    table
        .iter()
        .find_map(|&(name, value)| (name == key).then_some(value))
}

/// Header count copy of one session's direct children.
///
/// The oracle renders `count.total.one|other` for the pill and, while any
/// direct child runs, a visually hidden `count.running.one|other` description
/// (`SubagentHeaderLineage.tsx:555-556,737,779-781`).
pub fn count_copy(total: u64, running: u64, copy: SubagentCopy) -> (String, Option<String>) {
    let total_key = if total == 1 {
        "count.total.one"
    } else {
        "count.total.other"
    };
    let total = copy.text(total_key, &[("count", total.to_string())]);
    let running = (running > 0).then(|| {
        let key = if running == 1 {
            "count.running.one"
        } else {
            "count.running.other"
        };
        copy.text(key, &[("count", running.to_string())])
    });
    (total, running)
}

/// Replace `{name}` placeholders in one left-to-right pass.
pub fn interpolate(template: &str, params: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        if name_len > 0 && after[name_len..].starts_with('}') {
            let name = &after[..name_len];
            match params.iter().find(|(n, _)| *n == name) {
                Some((_, value)) => out.push_str(value),
                None => {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            }
            rest = &after[name_len + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Bound translator matching `ctx.locale.bind(NS)` for the complete subagent namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubagentCopy {
    locale: Locale,
}

impl SubagentCopy {
    pub const fn new(locale: Locale) -> Self {
        Self { locale }
    }

    pub const fn locale(self) -> Locale {
        self.locale
    }

    pub fn template(self, key: &str) -> &'static str {
        lookup(self.locale, key)
            .or_else(|| lookup(Locale::En, key))
            .or_else(|| lookup(Locale::Zh, key))
            .expect("subagent dictionaries are complete")
    }

    pub fn t(self, key: &str) -> SharedString {
        self.template(key).into()
    }

    pub fn t_with(self, key: &str, params: &[(&str, &str)]) -> SharedString {
        interpolate(self.template(key), params).into()
    }

    pub fn text(self, key: &str, params: &[(&str, String)]) -> String {
        let borrowed: Vec<(&str, &str)> = params.iter().map(|(k, v)| (*k, v.as_str())).collect();
        interpolate(self.template(key), &borrowed)
    }
}

const ZH: &[(&str, &str)] = &[
    ("count.total.one", "{count} 个子智能体"),
    ("count.total.other", "{count} 个子智能体"),
    ("count.running.one", "{count} 个子智能体，正在运行"),
    ("count.running.other", "{count} 个子智能体，正在运行"),
    ("section.empty", "暂无子智能体"),
    ("section.title", "子智能体"),
    ("indicator.running", "{count} 个子智能体运行中"),
    ("progress.completed", "{count} 已完成"),
    ("progress.active", "{count} 进行中"),
    ("progress.inactive", "{count} 未运行"),
    ("progress.external", "{count} 外部任务"),
    ("list.more", "显示其余 {count} 个"),
    ("list.less", "收起"),
    ("list.foldName", "{label}（子智能体）"),
    ("duration.seconds", "{seconds}秒"),
    ("duration.minutes", "{minutes}分{seconds}秒"),
    ("duration.hours", "{hours}小时{minutes}分{seconds}秒"),
    ("duration.days", "{days}天"),
    ("duration.daysHours", "{days}天{hours}小时"),
    ("duration.months", "约{months}个月"),
    ("duration.monthsDays", "约{months}个月{days}天"),
    ("duration.years", "约{years}年"),
    ("duration.yearsMonths", "约{years}年{months}个月"),
    (
        "duration.exactDays",
        "{days}天{hours}小时{minutes}分{seconds}秒",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "{value} tok"),
    ("hover.name", "名称：{name}"),
    ("hover.from", "来自：{path}"),
    ("loading.label", "正在加载子智能体…"),
    ("load.idle", "尚未加载子智能体"),
    ("load.error", "无法加载子智能体"),
    ("retry", "重试"),
    ("mode.external", "外部任务"),
    ("mode.oneShot", "一次性"),
    ("mode.continuable", "可继续"),
    ("mode.unknown", "模式未知"),
    ("readonly.unknown.body", "读取子会话后才能确定是否可继续。"),
    ("activity.running", "正在运行"),
    ("activity.completed", "已完成"),
    ("activity.inactive", "当前未运行"),
    ("branch.collapse", "收起 {label} 的下级子智能体"),
    ("branch.expand", "展开 {label} 的下级子智能体"),
    ("switcher.aria", "切换子智能体：{title}"),
    ("tree.aria", "子智能体会话"),
    ("open.sidebar", "在侧边栏打开"),
    ("open.floatWindow", "在浮窗中打开"),
    ("open.sidebar.aria", "在侧边栏打开 {label}"),
    ("sidebar.chat", "聊天"),
    ("readonly.oneShot.title", "一次性子智能体记录"),
    ("readonly.title", "此子智能体暂时只读"),
    (
        "readonly.oneShot.body",
        "一次性任务不支持后续消息，可在这里查看完整执行记录。",
    ),
];

const EN: &[(&str, &str)] = &[
    ("count.total.one", "{count} subagent"),
    ("count.total.other", "{count} subagents"),
    ("count.running.one", "{count} subagent running"),
    ("count.running.other", "{count} subagents running"),
    ("section.empty", "No subagents"),
    ("section.title", "Subagents"),
    ("indicator.running", "Subagents running: {count}"),
    ("progress.completed", "{count} completed"),
    ("progress.active", "{count} in progress"),
    ("progress.inactive", "{count} not running"),
    ("progress.external", "{count} external"),
    ("list.more", "Show {count} more"),
    ("list.less", "Show less"),
    ("list.foldName", "{label} (subagents)"),
    ("duration.seconds", "{seconds}s"),
    ("duration.minutes", "{minutes}m {seconds}s"),
    ("duration.hours", "{hours}h {minutes}m {seconds}s"),
    ("duration.days", "{days}d"),
    ("duration.daysHours", "{days}d {hours}h"),
    ("duration.months", "~{months}mo"),
    ("duration.monthsDays", "~{months}mo {days}d"),
    ("duration.years", "~{years}y"),
    ("duration.yearsMonths", "~{years}y {months}mo"),
    (
        "duration.exactDays",
        "{days}d {hours}h {minutes}m {seconds}s",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "{value} tok"),
    ("hover.name", "Name: {name}"),
    ("hover.from", "From: {path}"),
    ("loading.label", "Loading subagents…"),
    ("load.idle", "Subagents not loaded"),
    ("load.error", "Unable to load subagents"),
    ("retry", "Retry"),
    ("mode.external", "External task"),
    ("mode.oneShot", "one-shot"),
    ("mode.continuable", "continuable"),
    ("mode.unknown", "unknown mode"),
    (
        "readonly.unknown.body",
        "Read the child session to determine whether it can be continued.",
    ),
    ("activity.running", "running"),
    ("activity.completed", "completed"),
    ("activity.inactive", "not running"),
    ("branch.collapse", "Collapse {label} descendants"),
    ("branch.expand", "Expand {label} descendants"),
    ("switcher.aria", "Switch subagent: {title}"),
    ("tree.aria", "Subagent sessions"),
    ("open.sidebar", "Open in sidebar"),
    ("open.floatWindow", "Open in floating panel"),
    ("open.sidebar.aria", "Open {label} in sidebar"),
    ("sidebar.chat", "Chat"),
    ("readonly.oneShot.title", "One-shot subagent record"),
    ("readonly.title", "This subagent is read-only for now"),
    (
        "readonly.oneShot.body",
        "One-shot tasks do not accept follow-ups; review the full execution record here.",
    ),
];

const JA: &[(&str, &str)] = &[
    ("count.total.one", "サブエージェント{count}件"),
    ("count.total.other", "サブエージェント{count}件"),
    ("count.running.one", "実行中のサブエージェント{count}件"),
    ("count.running.other", "実行中のサブエージェント{count}件"),
    ("section.empty", "サブエージェントはありません"),
    ("section.title", "サブエージェント"),
    ("indicator.running", "実行中のサブエージェント: {count}"),
    ("progress.completed", "{count}件完了"),
    ("progress.active", "{count}件進行中"),
    ("progress.inactive", "{count}件停止中"),
    ("progress.external", "{count}件外部タスク"),
    ("list.more", "残り{count}件を表示"),
    ("list.less", "折りたたむ"),
    ("list.foldName", "{label}（サブエージェント）"),
    ("duration.seconds", "{seconds}秒"),
    ("duration.minutes", "{minutes}分{seconds}秒"),
    ("duration.hours", "{hours}時間{minutes}分{seconds}秒"),
    ("duration.days", "{days}日"),
    ("duration.daysHours", "{days}日{hours}時間"),
    ("duration.months", "約{months}ヶ月"),
    ("duration.monthsDays", "約{months}ヶ月{days}日"),
    ("duration.years", "約{years}年"),
    ("duration.yearsMonths", "約{years}年{months}ヶ月"),
    (
        "duration.exactDays",
        "{days}日{hours}時間{minutes}分{seconds}秒",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "{value} tok"),
    ("hover.name", "名前: {name}"),
    ("hover.from", "作成元: {path}"),
    ("loading.label", "サブエージェントを読み込み中…"),
    ("load.idle", "サブエージェントは未読み込みです"),
    ("load.error", "サブエージェントを読み込めません"),
    ("retry", "再試行"),
    ("mode.external", "外部タスク"),
    ("mode.oneShot", "単発"),
    ("mode.continuable", "継続可能"),
    ("mode.unknown", "不明なモード"),
    (
        "readonly.unknown.body",
        "子セッションを確認して、継続できるかどうかを判断してください。",
    ),
    ("activity.running", "実行中"),
    ("activity.completed", "完了"),
    ("activity.inactive", "停止中"),
    ("branch.collapse", "{label}の子孫を折りたたむ"),
    ("branch.expand", "{label}の子孫を展開"),
    ("switcher.aria", "サブエージェントを切り替え: {title}"),
    ("tree.aria", "サブエージェントセッション"),
    ("open.sidebar", "サイドバーで開く"),
    ("open.floatWindow", "フローティングパネルで開く"),
    ("open.sidebar.aria", "{label}をサイドバーで開く"),
    ("sidebar.chat", "チャット"),
    ("readonly.oneShot.title", "単発サブエージェントの記録"),
    (
        "readonly.title",
        "このサブエージェントは現在読み取り専用です",
    ),
    (
        "readonly.oneShot.body",
        "単発タスクは追加のメッセージを受け付けません。ここで実行記録の全体を確認できます。",
    ),
];

const ES: &[(&str, &str)] = &[
    ("count.total.one", "Subagente {count}"),
    ("count.total.other", "Subagentes {count}"),
    ("count.running.one", "Subagente {count} ejecutándose"),
    ("count.running.other", "Subagentes {count} ejecutándose"),
    ("section.empty", "No hay subagentes"),
    ("section.title", "Subagentes"),
    ("indicator.running", "Subagentes en ejecución: {count}"),
    ("progress.completed", "{count} completado"),
    ("progress.active", "{count} en progreso"),
    ("progress.inactive", "{count} sin ejecutar"),
    ("progress.external", "{count} externos"),
    ("list.more", "Mostrar {count} más"),
    ("list.less", "Mostrar menos"),
    ("list.foldName", "{label} (subagentes)"),
    ("duration.seconds", "{seconds}s"),
    ("duration.minutes", "{minutes}m {seconds}s"),
    ("duration.hours", "{hours}h {minutes}m {seconds}s"),
    ("duration.days", "{days}d"),
    ("duration.daysHours", "{days}d {hours}h"),
    ("duration.months", "~{months}mo"),
    ("duration.monthsDays", "~{months}mo {days}d"),
    ("duration.years", "~{years}y"),
    ("duration.yearsMonths", "~{years}y {months}mo"),
    (
        "duration.exactDays",
        "{days}d {hours}h {minutes}m {seconds}s",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "Tok {value}"),
    ("hover.name", "Nombre: {name}"),
    ("hover.from", "De: {path}"),
    ("loading.label", "Cargando subagentes…"),
    ("load.idle", "Subagentes sin cargar"),
    ("load.error", "No se pueden cargar subagentes"),
    ("retry", "Reintentar"),
    ("mode.external", "tarea externa"),
    ("mode.oneShot", "un solo disparo"),
    ("mode.continuable", "continuable"),
    ("mode.unknown", "modo desconocido"),
    (
        "readonly.unknown.body",
        "Lea la sesión secundaria para determinar si se puede continuar.",
    ),
    ("activity.running", "corriendo"),
    ("activity.completed", "completado"),
    ("activity.inactive", "no corriendo"),
    ("branch.collapse", "Contraer descendientes de {label}"),
    ("branch.expand", "Ampliar descendientes de {label}"),
    ("switcher.aria", "Cambiar subagente: {title}"),
    ("tree.aria", "Sesiones de subagente"),
    ("open.sidebar", "Abrir en la barra lateral"),
    ("open.floatWindow", "Abrir en un panel flotante"),
    ("open.sidebar.aria", "Abra {label} en la barra lateral"),
    ("sidebar.chat", "Chat"),
    (
        "readonly.oneShot.title",
        "Registro de subagente de una sola vez",
    ),
    (
        "readonly.title",
        "Este subagente es de solo lectura por ahora",
    ),
    (
        "readonly.oneShot.body",
        "Las tareas únicas no aceptan seguimientos; revise el registro de ejecución completo aquí.",
    ),
];

const FR: &[(&str, &str)] = &[
    ("count.total.one", "Sous-agent {count}"),
    ("count.total.other", "Sous-agents {count}"),
    ("count.running.one", "Sous-agent {count} en cours d'exécution"),
    ("count.running.other", "Sous-agents {count} en cours d'exécution"),
    ("section.empty", "Aucun sous-agent"),
    ("section.title", "Sous-agents"),
    ("indicator.running", "Sous-agents en cours : {count}"),
    ("progress.completed", "{count} terminé"),
    ("progress.active", "{count} en cours"),
    ("progress.inactive", "{count} à l’arrêt"),
    ("progress.external", "{count} externes"),
    ("list.more", "Afficher {count} de plus"),
    ("list.less", "Afficher moins"),
    ("list.foldName", "{label} (sous-agents)"),
    ("duration.seconds", "{seconds}s"),
    ("duration.minutes", "{minutes}m {seconds}s"),
    ("duration.hours", "{hours}h {minutes}m {seconds}s"),
    ("duration.days", "{days}d"),
    ("duration.daysHours", "{days}d {hours}h"),
    ("duration.months", "~{months}mo"),
    ("duration.monthsDays", "~{months}mo {days}d"),
    ("duration.years", "~{years}y"),
    ("duration.yearsMonths", "~{years}y {months}mo"),
    (
        "duration.exactDays",
        "{days}d {hours}h {minutes}m {seconds}s",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "Jeton {value}"),
    ("hover.name", "Nom : {name}"),
    ("hover.from", "De : {path}"),
    ("loading.label", "Chargement des sous-agents…"),
    ("load.idle", "Sous-agents non chargés"),
    ("load.error", "Impossible de charger les sous-agents"),
    ("retry", "Réessayer"),
    ("mode.external", "Tâche externe"),
    ("mode.oneShot", "un coup"),
    ("mode.continuable", "continu"),
    ("mode.unknown", "mode inconnu"),
    (
        "readonly.unknown.body",
        "Lisez la séance enfant pour déterminer si elle peut être poursuivie.",
    ),
    ("activity.running", "courir"),
    ("activity.completed", "terminé"),
    ("activity.inactive", "ne fonctionne pas"),
    ("branch.collapse", "Réduire les descendants de {label}"),
    ("branch.expand", "Développer les descendants de {label}"),
    ("switcher.aria", "Changer de sous-agent : {title}"),
    ("tree.aria", "Sessions de sous-agents"),
    ("open.sidebar", "Ouvrir dans la barre latérale"),
    ("open.floatWindow", "Ouvrir dans un panneau flottant"),
    ("open.sidebar.aria", "Ouvrir {label} dans la barre latérale"),
    ("sidebar.chat", "Discussion"),
    (
        "readonly.oneShot.title",
        "Enregistrement de sous-agent unique",
    ),
    (
        "readonly.title",
        "Ce sous-agent est actuellement en lecture seule",
    ),
    (
        "readonly.oneShot.body",
        "Les tâches ponctuelles n’acceptent pas de messages de suivi ; consultez leur journal d’exécution complet ici.",
    ),
];

const DE: &[(&str, &str)] = &[
    ("count.total.one", "{count}-Subagent"),
    ("count.total.other", "{count}-Subagenten"),
    ("count.running.one", "{count}-Subagent läuft"),
    ("count.running.other", "{count} Subagenten laufen"),
    ("section.empty", "Keine Subagenten"),
    ("section.title", "Subagenten"),
    ("indicator.running", "Laufende Subagenten: {count}"),
    ("progress.completed", "{count} abgeschlossen"),
    ("progress.active", "{count} in Bearbeitung"),
    ("progress.inactive", "{count} nicht aktiv"),
    ("progress.external", "{count} extern"),
    ("list.more", "{count} weitere anzeigen"),
    ("list.less", "Weniger anzeigen"),
    ("list.foldName", "{label} (Subagenten)"),
    ("duration.seconds", "{seconds}s"),
    ("duration.minutes", "{minutes}m {seconds}s"),
    ("duration.hours", "{hours}h {minutes}m {seconds}s"),
    ("duration.days", "{days}d"),
    ("duration.daysHours", "{days}d {hours}h"),
    ("duration.months", "~{months}mo"),
    ("duration.monthsDays", "~{months}mo {days}d"),
    ("duration.years", "~{years}y"),
    ("duration.yearsMonths", "~{years}y {months}mo"),
    (
        "duration.exactDays",
        "{days}d {hours}h {minutes}m {seconds}s",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "{value}-Token"),
    ("hover.name", "Name: {name}"),
    ("hover.from", "Von: {path}"),
    ("loading.label", "Subagenten werden geladen…"),
    ("load.idle", "Subagenten nicht geladen"),
    ("load.error", "Subagenten können nicht geladen werden"),
    ("retry", "Erneut versuchen"),
    ("mode.external", "Externe Aufgabe"),
    ("mode.oneShot", "One-Shot"),
    ("mode.continuable", "fortsetzbar"),
    ("mode.unknown", "Unbekannter Modus"),
    (
        "readonly.unknown.body",
        "Lesen Sie die untergeordnete Sitzung, um festzustellen, ob sie fortgesetzt werden kann.",
    ),
    ("activity.running", "laufen"),
    ("activity.completed", "abgeschlossen"),
    ("activity.inactive", "läuft nicht"),
    ("branch.collapse", "{label}-Nachkommen reduzieren"),
    ("branch.expand", "Erweitern Sie {label}-Nachkommen"),
    ("switcher.aria", "Subagent wechseln: {title}"),
    ("tree.aria", "Subagentensitzungen"),
    ("open.sidebar", "In der Seitenleiste öffnen"),
    ("open.floatWindow", "In schwebendem Panel öffnen"),
    (
        "open.sidebar.aria",
        "Öffnen Sie {label} in der Seitenleiste",
    ),
    ("sidebar.chat", "Chat"),
    ("readonly.oneShot.title", "Einmaliger Subagentendatensatz"),
    (
        "readonly.title",
        "Dieser Subagent ist derzeit schreibgeschützt",
    ),
    (
        "readonly.oneShot.body",
        "Einmalige Aufgaben akzeptieren keine Folgeaufgaben; Sehen Sie sich hier den vollständigen Ausführungsbericht an.",
    ),
];

const RU: &[(&str, &str)] = &[
    ("count.total.one", "Субагент {count}"),
    ("count.total.other", "Субагенты {count}"),
    ("count.running.one", "Субагент {count} работает"),
    ("count.running.other", "Субагенты {count} работают"),
    ("section.empty", "Нет субагентов"),
    ("section.title", "Субагенты"),
    ("indicator.running", "Выполняется субагентов: {count}"),
    ("progress.completed", "{count} завершено"),
    ("progress.active", "{count} в процессе"),
    ("progress.inactive", "{count} не выполняются"),
    ("progress.external", "{count} внешних"),
    ("list.more", "Показать ещё {count}"),
    ("list.less", "Свернуть"),
    ("list.foldName", "{label} (субагенты)"),
    ("duration.seconds", "{seconds} с"),
    ("duration.minutes", "{minutes} мин {seconds} с"),
    ("duration.hours", "{hours} ч {minutes} мин {seconds} с"),
    ("duration.days", "{days} дн."),
    ("duration.daysHours", "{days} дн. {hours} ч"),
    ("duration.months", "~{months} мес."),
    ("duration.monthsDays", "~{months} мес. {days} дн."),
    ("duration.years", "~{years} г."),
    ("duration.yearsMonths", "~{years} г. {months} мес."),
    (
        "duration.exactDays",
        "{days} дн. {hours} ч {minutes} мин {seconds} с",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "{value} ток"),
    ("hover.name", "Имя: {name}"),
    ("hover.from", "От: {path}"),
    ("loading.label", "Загрузка субагентов…"),
    ("load.idle", "Субагенты не загружены"),
    ("load.error", "Не удалось загрузить субагентов"),
    ("retry", "Повторить"),
    ("mode.external", "Внешняя задача"),
    ("mode.oneShot", "одноразовый"),
    ("mode.continuable", "продолжаемый"),
    ("mode.unknown", "неизвестный режим"),
    (
        "readonly.unknown.body",
        "Можно ли его продолжить, станет известно после чтения дочерней сессии.",
    ),
    ("activity.running", "выполняется"),
    ("activity.completed", "завершен"),
    ("activity.inactive", "не запущен"),
    ("branch.collapse", "Свернуть потомков субагента «{label}»"),
    ("branch.expand", "Развернуть потомков субагента «{label}»"),
    ("switcher.aria", "Переключить субагента: {title}"),
    ("tree.aria", "Сессии субагентов"),
    ("open.sidebar", "Открыть на боковой панели"),
    ("open.floatWindow", "Открыть на плавающей панели"),
    ("open.sidebar.aria", "Открыть «{label}» на боковой панели"),
    ("sidebar.chat", "Чат"),
    ("readonly.oneShot.title", "Запись одноразового субагента"),
    (
        "readonly.title",
        "Этот субагент пока доступен только для чтения",
    ),
    (
        "readonly.oneShot.body",
        "Одноразовые задачи не принимают последующих сообщений; полную запись выполнения можно просмотреть здесь.",
    ),
];

const PT: &[(&str, &str)] = &[
    ("count.total.one", "{count} subagente"),
    ("count.total.other", "{count} subagentes"),
    ("count.running.one", "{count} subagente em execução"),
    ("count.running.other", "{count} subagentes em execução"),
    ("section.empty", "Nenhum subagente"),
    ("section.title", "Subagentes"),
    ("indicator.running", "Subagentes em execução: {count}"),
    ("progress.completed", "{count} concluído"),
    ("progress.active", "{count} em andamento"),
    ("progress.inactive", "{count} sem execução"),
    ("progress.external", "{count} externos"),
    ("list.more", "Mostrar mais {count}"),
    ("list.less", "Mostrar menos"),
    ("list.foldName", "{label} (subagentes)"),
    ("duration.seconds", "{seconds}s"),
    ("duration.minutes", "{minutes}m {seconds}s"),
    ("duration.hours", "{hours}h {minutes}m {seconds}s"),
    ("duration.days", "{days}d"),
    ("duration.daysHours", "{days}d {hours}h"),
    ("duration.months", "~{months} mês"),
    ("duration.monthsDays", "~{months}mês {days}d"),
    ("duration.years", "~{years}y"),
    ("duration.yearsMonths", "~{years}a {months}mês"),
    (
        "duration.exactDays",
        "{days}d {hours}h {minutes}m {seconds}s",
    ),
    ("tokens.thousand", "{value}K"),
    ("tokens.million", "{value}M"),
    ("tokens.total", "{value} valor"),
    ("hover.name", "Nome: {name}"),
    ("hover.from", "De: {path}"),
    ("loading.label", "Carregando subagentes…"),
    ("load.idle", "Subagentes não carregados"),
    ("load.error", "Não foi possível carregar subagentes"),
    ("retry", "Tentar novamente"),
    ("mode.external", "Tarefa externa"),
    ("mode.oneShot", "tiro único"),
    ("mode.continuable", "continuável"),
    ("mode.unknown", "modo desconhecido"),
    (
        "readonly.unknown.body",
        "Leia a sessão secundária para determinar se ela pode continuar.",
    ),
    ("activity.running", "correndo"),
    ("activity.completed", "concluído"),
    ("activity.inactive", "não está funcionando"),
    ("branch.collapse", "Recolher {label} descendentes"),
    ("branch.expand", "Expandir {label} descendentes"),
    ("switcher.aria", "Alternar subagente: {title}"),
    ("tree.aria", "Sessões de subagente"),
    ("open.sidebar", "Abrir na barra lateral"),
    ("open.floatWindow", "Abrir em painel flutuante"),
    ("open.sidebar.aria", "Abra {label} na barra lateral"),
    ("sidebar.chat", "Chat"),
    ("readonly.oneShot.title", "Registro de subagente único"),
    (
        "readonly.title",
        "Este subagente é somente leitura por enquanto",
    ),
    (
        "readonly.oneShot.body",
        "Tarefas únicas não aceitam acompanhamentos; revise o registro completo da execução aqui.",
    ),
];
