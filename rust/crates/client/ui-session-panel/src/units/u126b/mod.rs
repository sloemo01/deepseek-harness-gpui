//! Migration unit `u126b` for `packages/client/ui-session-panel`.
//!
//! Native session-panel behavior and GPUI presentation: persisted docking
//! preference, at-most-one overlay, probe-driven dockability, exact section
//! ordering/reordering semantics, project path presentation, fold/details
//! factories, localized copy, and the panel/toggle visual structure.

pub mod activities;
pub mod behavior;
pub mod details;
pub mod geometry;
pub mod l10n;
pub mod locales;
pub mod panel;
pub mod rows;
pub mod sections;
pub mod sidebar_rail;
pub mod visibility;

use dsh_ui_prelude::Locale;

pub use behavior::*;
pub use details::*;
pub use geometry::*;
pub use panel::*;
pub use rows::*;
pub use sections::*;
pub use sidebar_rail::*;
pub use visibility::*;

/// Locale-owned copy.
#[derive(Clone, Copy, Debug)]
pub struct SessionPanelCopy {
    pub panel_name: &'static str,
    pub toggle_show: &'static str,
    pub toggle_hide: &'static str,
    pub toggle_unavailable: &'static str,
    pub section_environment: &'static str,
    pub project_label: &'static str,
    pub project_actions: &'static str,
}

pub const fn copy_for_locale(locale: Locale) -> SessionPanelCopy {
    match locale {
        Locale::Zh => SessionPanelCopy {
            panel_name: "会话面板",
            toggle_show: "显示会话面板",
            toggle_hide: "隐藏会话面板",
            toggle_unavailable: "切换到「对话」视图后可显示会话面板",
            section_environment: "环境",
            project_label: "工作目录",
            project_actions: "工作目录操作",
        },
        Locale::En => SessionPanelCopy {
            panel_name: "Session panel",
            toggle_show: "Show session panel",
            toggle_hide: "Hide session panel",
            toggle_unavailable: "Switch to the Chat view to show the session panel",
            section_environment: "Environment",
            project_label: "Working folder",
            project_actions: "Working folder actions",
        },
        Locale::Ja => SessionPanelCopy {
            panel_name: "セッションパネル",
            toggle_show: "セッションパネルを表示",
            toggle_hide: "セッションパネルを非表示",
            toggle_unavailable: "「チャット」ビューに切り替えるとセッションパネルを表示できます",
            section_environment: "環境",
            project_label: "作業フォルダー",
            project_actions: "作業フォルダーの操作",
        },
        Locale::Es => SessionPanelCopy {
            panel_name: "Panel de la sesión",
            toggle_show: "Mostrar el panel de la sesión",
            toggle_hide: "Ocultar el panel de la sesión",
            toggle_unavailable: "Cambia a la vista Chat para mostrar el panel de la sesión",
            section_environment: "Entorno",
            project_label: "Carpeta de trabajo",
            project_actions: "Acciones de la carpeta de trabajo",
        },
        Locale::Fr => SessionPanelCopy {
            panel_name: "Panneau de session",
            toggle_show: "Afficher le panneau de session",
            toggle_hide: "Masquer le panneau de session",
            toggle_unavailable: "Passez à la vue Discussion pour afficher le panneau de session",
            section_environment: "Environnement",
            project_label: "Dossier de travail",
            project_actions: "Actions sur le dossier de travail",
        },
        Locale::De => SessionPanelCopy {
            panel_name: "Sitzungsbereich",
            toggle_show: "Sitzungsbereich anzeigen",
            toggle_hide: "Sitzungsbereich ausblenden",
            toggle_unavailable: "Wechseln Sie zur Ansicht „Chat“, um den Sitzungsbereich anzuzeigen",
            section_environment: "Umgebung",
            project_label: "Arbeitsordner",
            project_actions: "Aktionen für den Arbeitsordner",
        },
        Locale::Ru => SessionPanelCopy {
            panel_name: "Панель сессии",
            toggle_show: "Показать панель сессии",
            toggle_hide: "Скрыть панель сессии",
            toggle_unavailable: "Переключитесь на представление «Чат», чтобы показать панель сессии",
            section_environment: "Среда",
            project_label: "Рабочая папка",
            project_actions: "Действия с рабочей папкой",
        },
        Locale::Pt => SessionPanelCopy {
            panel_name: "Painel da sessão",
            toggle_show: "Mostrar painel da sessão",
            toggle_hide: "Ocultar painel da sessão",
            toggle_unavailable: "Mude para a visualização Chat para mostrar o painel da sessão",
            section_environment: "Ambiente",
            project_label: "Pasta de trabalho",
            project_actions: "Ações da pasta de trabalho",
        },
    }
}

/// Exact tooltip/action label for a toggle state.
pub fn toggle_label(copy: SessionPanelCopy, available: bool, open: bool) -> &'static str {
    if !available {
        copy.toggle_unavailable
    } else if open {
        copy.toggle_hide
    } else {
        copy.toggle_show
    }
}
