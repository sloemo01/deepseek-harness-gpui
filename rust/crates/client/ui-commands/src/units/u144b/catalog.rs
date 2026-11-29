//! Oracle slash-command catalog, built-in identity resolution, localized
//! presentation faces, and command-namespace copy.

/// Languages whose command-namespace dictionaries the oracle package ships.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CommandLocale {
    /// Simplified Chinese.
    Zh,
    /// English.
    En,
    /// Japanese.
    Ja,
    /// Spanish.
    Es,
    /// French.
    Fr,
    /// German.
    De,
    /// Russian.
    Ru,
    /// Portuguese.
    Pt,
}

impl Default for CommandLocale {
    fn default() -> Self {
        Self::En
    }
}

impl CommandLocale {
    /// Resolve a BCP-47-ish language tag to the shipped dictionary language,
    /// falling back to English exactly as an unknown oracle dictionary does.
    pub fn from_language_tag(tag: &str) -> Self {
        match tag
            .trim()
            .to_ascii_lowercase()
            .split(['-', '_'])
            .next()
            .unwrap_or("en")
        {
            "zh" => Self::Zh,
            "ja" => Self::Ja,
            "es" => Self::Es,
            "fr" => Self::Fr,
            "de" => Self::De,
            "ru" => Self::Ru,
            "pt" => Self::Pt,
            _ => Self::En,
        }
    }
}

/// First-party command capabilities, independent of their registered names.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum BuiltinCommand {
    /// `@deepseek-ai/dsh-command-goal`.
    Goal,
    /// `@deepseek-ai/dsh-plan-mode`.
    Plan,
    /// `@deepseek-ai/dsh-command-feedback`.
    Feedback,
    /// `@deepseek-ai/dsh-command-compact`.
    Compact,
    /// `@deepseek-ai/dsh-permission-presets`.
    Permission,
    /// `@deepseek-ai/dsh-session-log-export`.
    Export,
}

impl BuiltinCommand {
    /// Oracle `BUILTINS` key order.
    pub const ALL: [Self; 6] = [
        Self::Goal,
        Self::Plan,
        Self::Feedback,
        Self::Compact,
        Self::Permission,
        Self::Export,
    ];

    /// Capability key used in dictionary suffixes.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Goal => "goal",
            Self::Plan => "plan",
            Self::Feedback => "feedback",
            Self::Compact => "compact",
            Self::Permission => "permission",
            Self::Export => "export",
        }
    }

    /// Stable plugin-owned definition id.
    pub fn definition_id(self) -> &'static str {
        match self {
            Self::Goal => "@deepseek-ai/dsh-command-goal",
            Self::Plan => "@deepseek-ai/dsh-plan-mode",
            Self::Feedback => "@deepseek-ai/dsh-command-feedback",
            Self::Compact => "@deepseek-ai/dsh-command-compact",
            Self::Permission => "@deepseek-ai/dsh-permission-presets",
            Self::Export => "@deepseek-ai/dsh-session-log-export",
        }
    }

    /// English input spelling recognized by the oracle resolver.
    pub fn english_token(self) -> &'static str {
        self.as_str()
    }

    /// Simplified Chinese input spelling recognized by the oracle resolver.
    pub fn chinese_token(self) -> &'static str {
        match self {
            Self::Goal => "目标",
            Self::Plan => "计划",
            Self::Feedback => "反馈",
            Self::Compact => "压缩",
            Self::Permission => "权限",
            Self::Export => "导出",
        }
    }

    /// The two alias spellings `resolveCommand` recognizes, in oracle map order.
    pub fn resolver_tokens(self) -> [&'static str; 2] {
        [self.chinese_token(), self.english_token()]
    }
}

/// Menu glyph identities. These names mirror the oracle ui-primitives assets;
/// the render layer owns the concrete SVG/component type for its framework.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SlashCommandIcon {
    /// `IconGoalOutlineRegular`.
    GoalOutline,
    /// `IconPlanOutlineRegular`.
    PlanOutline,
    /// `IconPaperPlaneOutlineRegular`.
    PaperPlaneOutline,
    /// `IconCompactOutlineRegular`.
    CompactOutline,
    /// `PermissionIconFullAccessRegular`.
    PermissionFullAccess,
    /// `IconDownloadOutlineRegular`.
    DownloadOutline,
    /// `IconPaperclipOutlineRegular` (the client File contribution).
    PaperclipOutline,
    /// `IconDataOutlineRegular` (the client Model contribution).
    DataOutline,
}

impl SlashCommandIcon {
    /// Oracle ui-primitives product icon asset where one exists. Permission is
    /// a permission-category glyph rather than a product asset and returns None.
    pub fn product_asset(self) -> Option<&'static str> {
        match self {
            Self::GoalOutline => Some("goal-outline"),
            Self::PlanOutline => Some("plan-outline"),
            Self::PaperPlaneOutline => Some("paper-plane-outline"),
            Self::CompactOutline => Some("compact-outline"),
            Self::PermissionFullAccess => None,
            Self::DownloadOutline => Some("download-outline"),
            Self::PaperclipOutline => Some("paperclip-outline"),
            Self::DataOutline => Some("data-outline"),
        }
    }
}

/// Exact command-namespace dictionary lookup. Keys are the oracle keys such as
/// `label.goal`, `description.plan`, `token.compact`, and `section.add`.
pub fn command_text(locale: CommandLocale, key: &str) -> Option<&'static str> {
    match (locale, key) {
        (CommandLocale::Zh, "section.add") => Some("添加"),
        (CommandLocale::Zh, "section.commands") => Some("指令"),
        (CommandLocale::Zh, "label.goal") => Some("目标"),
        (CommandLocale::Zh, "label.plan") => Some("计划"),
        (CommandLocale::Zh, "label.feedback") => Some("反馈"),
        (CommandLocale::Zh, "label.compact") => Some("压缩"),
        (CommandLocale::Zh, "label.permission") => Some("权限"),
        (CommandLocale::Zh, "label.export") => Some("下载日志"),
        (CommandLocale::Zh, "description.goal") => Some("设置或查看长期任务目标"),
        (CommandLocale::Zh, "description.plan") => Some("进入或退出计划模式"),
        (CommandLocale::Zh, "description.feedback") => Some("发送关于当前会话的反馈"),
        (CommandLocale::Zh, "description.compact") => Some("压缩以上对话内容"),
        (CommandLocale::Zh, "description.permission") => Some("切换权限预设（沙箱模式与审批策略）"),
        (CommandLocale::Zh, "description.export") => Some("将当前会话内容导出为 ZIP"),
        (CommandLocale::Zh, "token.goal") => Some("目标"),
        (CommandLocale::Zh, "token.plan") => Some("计划"),
        (CommandLocale::Zh, "token.feedback") => Some("反馈"),
        (CommandLocale::Zh, "token.compact") => Some("压缩"),
        (CommandLocale::Zh, "token.permission") => Some("权限"),
        (CommandLocale::Zh, "token.export") => Some("导出"),
        (CommandLocale::Zh, "search.placeholder") => Some("搜索…"),
        (CommandLocale::Zh, "search.aria") => Some("筛选选项"),
        (CommandLocale::Zh, "status.loading") => Some("正在加载选项…"),
        (CommandLocale::Zh, "status.applying") => Some("正在应用…"),
        (CommandLocale::Zh, "status.empty") => Some("无选项"),
        (CommandLocale::Zh, "overlay.aria") => Some("/{command} 选项"),
        (CommandLocale::Zh, "listbox.aria") => Some("/{command} 匹配项"),
        (CommandLocale::Zh, "notice.attachmentsUnsupported") => {
            Some("/{command} 不接受附件，请先移除附件")
        }
        (CommandLocale::En, "section.add") => Some("Add"),
        (CommandLocale::En, "section.commands") => Some("Commands"),
        (CommandLocale::En, "label.goal") => Some("Goal"),
        (CommandLocale::En, "label.plan") => Some("Plan"),
        (CommandLocale::En, "label.feedback") => Some("Feedback"),
        (CommandLocale::En, "label.compact") => Some("Compact"),
        (CommandLocale::En, "label.permission") => Some("Permission"),
        (CommandLocale::En, "label.export") => Some("Export"),
        (CommandLocale::En, "description.goal") => {
            Some("Set or view the goal for a long-running task")
        }
        (CommandLocale::En, "description.plan") => Some("Enter or leave plan mode"),
        (CommandLocale::En, "description.feedback") => Some("Record feedback about this session"),
        (CommandLocale::En, "description.compact") => Some("Compact older conversation history"),
        (CommandLocale::En, "description.permission") => {
            Some("Switch the permission preset (sandbox mode + approval policy)")
        }
        (CommandLocale::En, "description.export") => {
            Some("Download this Session log as a ZIP archive")
        }
        (CommandLocale::En, "token.goal") => Some("goal"),
        (CommandLocale::En, "token.plan") => Some("plan"),
        (CommandLocale::En, "token.feedback") => Some("feedback"),
        (CommandLocale::En, "token.compact") => Some("compact"),
        (CommandLocale::En, "token.permission") => Some("permission"),
        (CommandLocale::En, "token.export") => Some("export"),
        (CommandLocale::En, "search.placeholder") => Some("Search…"),
        (CommandLocale::En, "search.aria") => Some("Filter options"),
        (CommandLocale::En, "status.loading") => Some("Loading options…"),
        (CommandLocale::En, "status.applying") => Some("Applying…"),
        (CommandLocale::En, "status.empty") => Some("No options"),
        (CommandLocale::En, "overlay.aria") => Some("/{command} options"),
        (CommandLocale::En, "listbox.aria") => Some("/{command} matches"),
        (CommandLocale::En, "notice.attachmentsUnsupported") => {
            Some("/{command} does not accept attachments; remove them first")
        }
        (CommandLocale::Ja, "section.add") => Some("追加"),
        (CommandLocale::Ja, "section.commands") => Some("コマンド"),
        (CommandLocale::Ja, "label.goal") => Some("目標"),
        (CommandLocale::Ja, "label.plan") => Some("計画"),
        (CommandLocale::Ja, "label.feedback") => Some("フィードバック"),
        (CommandLocale::Ja, "label.compact") => Some("圧縮"),
        (CommandLocale::Ja, "label.permission") => Some("権限"),
        (CommandLocale::Ja, "label.export") => Some("エクスポート"),
        (CommandLocale::Ja, "description.goal") => {
            Some("長時間実行するタスクの目標を設定または表示")
        }
        (CommandLocale::Ja, "description.plan") => Some("計画モードに入るまたは終了する"),
        (CommandLocale::Ja, "description.feedback") => {
            Some("このセッションに関するフィードバックを記録")
        }
        (CommandLocale::Ja, "description.compact") => Some("古い会話履歴を圧縮"),
        (CommandLocale::Ja, "description.permission") => {
            Some("権限プリセットを切り替える (サンドボックスモード + 承認ポリシー)")
        }
        (CommandLocale::Ja, "description.export") => {
            Some("このセッションログを ZIP アーカイブとしてダウンロード")
        }
        (CommandLocale::Ja, "token.goal") => Some("goal"),
        (CommandLocale::Ja, "token.plan") => Some("plan"),
        (CommandLocale::Ja, "token.feedback") => Some("feedback"),
        (CommandLocale::Ja, "token.compact") => Some("compact"),
        (CommandLocale::Ja, "token.permission") => Some("permission"),
        (CommandLocale::Ja, "token.export") => Some("export"),
        (CommandLocale::Ja, "search.placeholder") => Some("検索…"),
        (CommandLocale::Ja, "search.aria") => Some("オプションを絞り込む"),
        (CommandLocale::Ja, "status.loading") => Some("オプションを読み込み中…"),
        (CommandLocale::Ja, "status.applying") => Some("適用中…"),
        (CommandLocale::Ja, "status.empty") => Some("オプションなし"),
        (CommandLocale::Ja, "overlay.aria") => Some("/{command} のオプション"),
        (CommandLocale::Ja, "listbox.aria") => Some("/{command} の一致項目"),
        (CommandLocale::Ja, "notice.attachmentsUnsupported") => {
            Some("/{command} は添付ファイルを受け付けません。先に削除してください")
        }
        (CommandLocale::Es, "section.add") => Some("Añadir"),
        (CommandLocale::Es, "section.commands") => Some("Comandos"),
        (CommandLocale::Es, "label.goal") => Some("Objetivo"),
        (CommandLocale::Es, "label.plan") => Some("Planificar"),
        (CommandLocale::Es, "label.feedback") => Some("Comentarios"),
        (CommandLocale::Es, "label.compact") => Some("Compacto"),
        (CommandLocale::Es, "label.permission") => Some("Permiso"),
        (CommandLocale::Es, "label.export") => Some("Exportar"),
        (CommandLocale::Es, "description.goal") => {
            Some("Establecer o ver el objetivo de una tarea de larga duración")
        }
        (CommandLocale::Es, "description.plan") => Some("Entrar o salir del modo plan"),
        (CommandLocale::Es, "description.feedback") => {
            Some("Registrar comentarios sobre esta sesión")
        }
        (CommandLocale::Es, "description.compact") => {
            Some("Historial de conversaciones antiguo compacto")
        }
        (CommandLocale::Es, "description.permission") => Some(
            "Cambiar el ajuste preestablecido de permisos (modo sandbox + política de aprobación)",
        ),
        (CommandLocale::Es, "description.export") => {
            Some("Descargue este registro de sesión como un archivo ZIP")
        }
        (CommandLocale::Es, "token.goal") => Some("objetivo"),
        (CommandLocale::Es, "token.plan") => Some("planear"),
        (CommandLocale::Es, "token.feedback") => Some("retroalimentación"),
        (CommandLocale::Es, "token.compact") => Some("compacto"),
        (CommandLocale::Es, "token.permission") => Some("permiso"),
        (CommandLocale::Es, "token.export") => Some("exportar"),
        (CommandLocale::Es, "search.placeholder") => Some("Buscar…"),
        (CommandLocale::Es, "search.aria") => Some("Opciones de filtro"),
        (CommandLocale::Es, "status.loading") => Some("Cargando opciones…"),
        (CommandLocale::Es, "status.applying") => Some("Aplicando…"),
        (CommandLocale::Es, "status.empty") => Some("Sin opciones"),
        (CommandLocale::Es, "overlay.aria") => Some("Opciones de /{command}"),
        (CommandLocale::Es, "listbox.aria") => Some("/{command} coincidencias"),
        (CommandLocale::Es, "notice.attachmentsUnsupported") => {
            Some("/{command} no acepta archivos adjuntos; eliminarlos primero")
        }
        (CommandLocale::Fr, "section.add") => Some("Ajouter"),
        (CommandLocale::Fr, "section.commands") => Some("Commandes"),
        (CommandLocale::Fr, "label.goal") => Some("Objectif"),
        (CommandLocale::Fr, "label.plan") => Some("Planifier"),
        (CommandLocale::Fr, "label.feedback") => Some("Commentaires"),
        (CommandLocale::Fr, "label.compact") => Some("Compacte"),
        (CommandLocale::Fr, "label.permission") => Some("Autorisation"),
        (CommandLocale::Fr, "label.export") => Some("Exporter"),
        (CommandLocale::Fr, "description.goal") => {
            Some("Définir ou afficher l'objectif d'une tâche de longue durée")
        }
        (CommandLocale::Fr, "description.plan") => Some("Entrer ou quitter le mode Plan"),
        (CommandLocale::Fr, "description.feedback") => {
            Some("Enregistrer les commentaires sur cette session")
        }
        (CommandLocale::Fr, "description.compact") => {
            Some("Compacter l’historique des conversations anciennes")
        }
        (CommandLocale::Fr, "description.permission") => {
            Some("Changer le préréglage d'autorisation (mode sandbox + politique d'approbation)")
        }
        (CommandLocale::Fr, "description.export") => {
            Some("Téléchargez ce journal de session sous forme d'archive ZIP")
        }
        (CommandLocale::Fr, "token.goal") => Some("objectif"),
        (CommandLocale::Fr, "token.plan") => Some("planifier"),
        (CommandLocale::Fr, "token.feedback") => Some("commentaires"),
        (CommandLocale::Fr, "token.compact") => Some("compacte"),
        (CommandLocale::Fr, "token.permission") => Some("autorisation"),
        (CommandLocale::Fr, "token.export") => Some("exporter"),
        (CommandLocale::Fr, "search.placeholder") => Some("Rechercher…"),
        (CommandLocale::Fr, "search.aria") => Some("Options de filtrage"),
        (CommandLocale::Fr, "status.loading") => Some("Options de chargement…"),
        (CommandLocale::Fr, "status.applying") => Some("Application…"),
        (CommandLocale::Fr, "status.empty") => Some("Aucune option"),
        (CommandLocale::Fr, "overlay.aria") => Some("Options /{command}"),
        (CommandLocale::Fr, "listbox.aria") => Some("/{command} correspondances"),
        (CommandLocale::Fr, "notice.attachmentsUnsupported") => {
            Some("/{command} n'accepte pas les pièces jointes ; retirez-les d'abord")
        }
        (CommandLocale::De, "section.add") => Some("Hinzufügen"),
        (CommandLocale::De, "section.commands") => Some("Befehle"),
        (CommandLocale::De, "label.goal") => Some("Ziel"),
        (CommandLocale::De, "label.plan") => Some("Planen"),
        (CommandLocale::De, "label.feedback") => Some("Rückmeldung"),
        (CommandLocale::De, "label.compact") => Some("Kompakt"),
        (CommandLocale::De, "label.permission") => Some("Erlaubnis"),
        (CommandLocale::De, "label.export") => Some("Exportieren"),
        (CommandLocale::De, "description.goal") => Some(
            "Legen Sie das Ziel für eine Aufgabe mit langer Laufzeit fest oder zeigen Sie es an",
        ),
        (CommandLocale::De, "description.plan") => {
            Some("Aktivieren oder verlassen Sie den Planmodus")
        }
        (CommandLocale::De, "description.feedback") => {
            Some("Zeichnen Sie Feedback zu dieser Sitzung auf")
        }
        (CommandLocale::De, "description.compact") => Some("Kompakter älterer Gesprächsverlauf"),
        (CommandLocale::De, "description.permission") => Some(
            "Ändern Sie die Berechtigungsvoreinstellung (Sandbox-Modus + Genehmigungsrichtlinie).",
        ),
        (CommandLocale::De, "description.export") => {
            Some("Laden Sie dieses Sitzungsprotokoll als ZIP-Archiv herunter")
        }
        (CommandLocale::De, "token.goal") => Some("Ziel"),
        (CommandLocale::De, "token.plan") => Some("planen"),
        (CommandLocale::De, "token.feedback") => Some("Rückmeldung"),
        (CommandLocale::De, "token.compact") => Some("kompakt"),
        (CommandLocale::De, "token.permission") => Some("Erlaubnis"),
        (CommandLocale::De, "token.export") => Some("exportieren"),
        (CommandLocale::De, "search.placeholder") => Some("Suchen…"),
        (CommandLocale::De, "search.aria") => Some("Filteroptionen"),
        (CommandLocale::De, "status.loading") => Some("Ladeoptionen…"),
        (CommandLocale::De, "status.applying") => Some("Wird angewendet…"),
        (CommandLocale::De, "status.empty") => Some("Keine Optionen"),
        (CommandLocale::De, "overlay.aria") => Some("/{command}-Optionen"),
        (CommandLocale::De, "listbox.aria") => Some("/{command} stimmt überein"),
        (CommandLocale::De, "notice.attachmentsUnsupported") => {
            Some("/{command} akzeptiert keine Anhänge; Entfernen Sie sie zuerst")
        }
        (CommandLocale::Ru, "section.add") => Some("Добавить"),
        (CommandLocale::Ru, "section.commands") => Some("Команды"),
        (CommandLocale::Ru, "label.goal") => Some("Цель"),
        (CommandLocale::Ru, "label.plan") => Some("План"),
        (CommandLocale::Ru, "label.feedback") => Some("Обратная связь"),
        (CommandLocale::Ru, "label.compact") => Some("Компактный"),
        (CommandLocale::Ru, "label.permission") => Some("Разрешение"),
        (CommandLocale::Ru, "label.export") => Some("Экспорт"),
        (CommandLocale::Ru, "description.goal") => {
            Some("Установите или просмотрите цель для долгосрочной задачи")
        }
        (CommandLocale::Ru, "description.plan") => Some("Войти в режим плана или выйти из него"),
        (CommandLocale::Ru, "description.feedback") => Some("Запишите отзыв об этом сеансе"),
        (CommandLocale::Ru, "description.compact") => Some("Сжать старую историю разговоров"),
        (CommandLocale::Ru, "description.permission") => {
            Some("Переключение настроек разрешений (режим песочницы + политика утверждения)")
        }
        (CommandLocale::Ru, "description.export") => {
            Some("Загрузите этот журнал сеанса в виде ZIP-архива.")
        }
        (CommandLocale::Ru, "token.goal") => Some("цель"),
        (CommandLocale::Ru, "token.plan") => Some("план"),
        (CommandLocale::Ru, "token.feedback") => Some("обратная связь"),
        (CommandLocale::Ru, "token.compact") => Some("компактный"),
        (CommandLocale::Ru, "token.permission") => Some("разрешение"),
        (CommandLocale::Ru, "token.export") => Some("экспорт"),
        (CommandLocale::Ru, "search.placeholder") => Some("Искать…"),
        (CommandLocale::Ru, "search.aria") => Some("Параметры фильтра"),
        (CommandLocale::Ru, "status.loading") => Some("Загрузка параметров…"),
        (CommandLocale::Ru, "status.applying") => Some("Применение…"),
        (CommandLocale::Ru, "status.empty") => Some("Нет вариантов"),
        (CommandLocale::Ru, "overlay.aria") => Some("Опции /{command}"),
        (CommandLocale::Ru, "listbox.aria") => Some("/{command} совпадений"),
        (CommandLocale::Ru, "notice.attachmentsUnsupported") => {
            Some("/{command} не принимает вложения; сначала удали их")
        }
        (CommandLocale::Pt, "section.add") => Some("Adicionar"),
        (CommandLocale::Pt, "section.commands") => Some("Comandos"),
        (CommandLocale::Pt, "label.goal") => Some("Objetivo"),
        (CommandLocale::Pt, "label.plan") => Some("Plano"),
        (CommandLocale::Pt, "label.feedback") => Some("Comentários"),
        (CommandLocale::Pt, "label.compact") => Some("Compacto"),
        (CommandLocale::Pt, "label.permission") => Some("Permissão"),
        (CommandLocale::Pt, "label.export") => Some("Exportar"),
        (CommandLocale::Pt, "description.goal") => {
            Some("Defina ou visualize a meta para uma tarefa de longa duração")
        }
        (CommandLocale::Pt, "description.plan") => Some("Entrar ou sair do modo de plano"),
        (CommandLocale::Pt, "description.feedback") => Some("Registre feedback sobre esta sessão"),
        (CommandLocale::Pt, "description.compact") => {
            Some("Histórico compacto de conversas antigas")
        }
        (CommandLocale::Pt, "description.permission") => {
            Some("Alterar a predefinição de permissão (modo sandbox + política de aprovação)")
        }
        (CommandLocale::Pt, "description.export") => {
            Some("Baixe este log de sessão como um arquivo ZIP")
        }
        (CommandLocale::Pt, "token.goal") => Some("objetivo"),
        (CommandLocale::Pt, "token.plan") => Some("planejar"),
        (CommandLocale::Pt, "token.feedback") => Some("comentários"),
        (CommandLocale::Pt, "token.compact") => Some("compacto"),
        (CommandLocale::Pt, "token.permission") => Some("permissão"),
        (CommandLocale::Pt, "token.export") => Some("exportar"),
        (CommandLocale::Pt, "search.placeholder") => Some("Pesquisar…"),
        (CommandLocale::Pt, "search.aria") => Some("Opções de filtro"),
        (CommandLocale::Pt, "status.loading") => Some("Carregando opções…"),
        (CommandLocale::Pt, "status.applying") => Some("Aplicando…"),
        (CommandLocale::Pt, "status.empty") => Some("Sem opções"),
        (CommandLocale::Pt, "overlay.aria") => Some("/{command} opções"),
        (CommandLocale::Pt, "listbox.aria") => Some("/{command} correspondências"),
        (CommandLocale::Pt, "notice.attachmentsUnsupported") => {
            Some("/{command} não aceita anexos; remova-os primeiro")
        }
        _ => None,
    }
}

/// One localized command face field lookup helper.
fn localized(locale: CommandLocale, prefix: &str, command: BuiltinCommand) -> &'static str {
    let key = format!("{prefix}.{}", command.as_str());
    command_text(locale, &key).expect("generated command dictionary is complete")
}

/// Localized menu face of one built-in command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuiltinCommandFace {
    /// Menu row title.
    pub label: &'static str,
    /// Menu row description.
    pub description: &'static str,
    /// Menu-picked claim spelling.
    pub token: &'static str,
    /// Oracle glyph identity.
    pub icon: SlashCommandIcon,
}

/// Resolve the localized built-in face.
pub fn builtin_face(command: BuiltinCommand, locale: CommandLocale) -> BuiltinCommandFace {
    BuiltinCommandFace {
        label: localized(locale, "label", command),
        description: localized(locale, "description", command),
        token: localized(locale, "token", command),
        icon: match command {
            BuiltinCommand::Goal => SlashCommandIcon::GoalOutline,
            BuiltinCommand::Plan => SlashCommandIcon::PlanOutline,
            BuiltinCommand::Feedback => SlashCommandIcon::PaperPlaneOutline,
            BuiltinCommand::Compact => SlashCommandIcon::CompactOutline,
            BuiltinCommand::Permission => SlashCommandIcon::PermissionFullAccess,
            BuiltinCommand::Export => SlashCommandIcon::DownloadOutline,
        },
    }
}

/// The two empty-query section headings in oracle order.
pub fn section_labels(locale: CommandLocale) -> (&'static str, &'static str) {
    (
        command_text(locale, "section.add").expect("generated dictionary"),
        command_text(locale, "section.commands").expect("generated dictionary"),
    )
}

/// Format the composer refusal for attachments, replacing the oracle `{command}` parameter.
pub fn attachments_unsupported(locale: CommandLocale, command: &str) -> String {
    command_text(locale, "notice.attachmentsUnsupported")
        .expect("generated dictionary")
        .replace("{command}", command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_dictionaries_cover_every_key_and_exact_primary_faces() {
        for locale in [
            CommandLocale::Zh,
            CommandLocale::En,
            CommandLocale::Ja,
            CommandLocale::Es,
            CommandLocale::Fr,
            CommandLocale::De,
            CommandLocale::Ru,
            CommandLocale::Pt,
        ] {
            for key in [
                "section.add",
                "section.commands",
                "label.goal",
                "description.goal",
                "token.goal",
                "label.plan",
                "description.plan",
                "token.plan",
                "label.feedback",
                "description.feedback",
                "token.feedback",
                "label.compact",
                "description.compact",
                "token.compact",
                "label.permission",
                "description.permission",
                "token.permission",
                "label.export",
                "description.export",
                "token.export",
                "search.placeholder",
                "notice.attachmentsUnsupported",
            ] {
                assert!(command_text(locale, key).is_some(), "{locale:?} {key}");
            }
        }
        let face = builtin_face(BuiltinCommand::Goal, CommandLocale::En);
        assert_eq!(face.label, "Goal");
        assert_eq!(
            face.description,
            "Set or view the goal for a long-running task"
        );
        assert_eq!(face.token, "goal");
        assert_eq!(face.icon, SlashCommandIcon::GoalOutline);
        let zh = builtin_face(BuiltinCommand::Plan, CommandLocale::Zh);
        assert_eq!(zh.token, "计划");
        assert_eq!(zh.icon, SlashCommandIcon::PlanOutline);
    }

    #[test]
    fn locale_tags_use_primary_language_and_attachment_notice_substitutes() {
        assert_eq!(CommandLocale::from_language_tag("zh-CN"), CommandLocale::Zh);
        assert_eq!(CommandLocale::from_language_tag("en_US"), CommandLocale::En);
        assert_eq!(
            CommandLocale::from_language_tag("unknown"),
            CommandLocale::En
        );
        assert_eq!(
            attachments_unsupported(CommandLocale::En, "goal"),
            "/goal does not accept attachments; remove them first"
        );
    }
}
