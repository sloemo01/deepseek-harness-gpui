//! Texts of a plugin's page.

use dsh_ui_prelude::Locale;

/// The text of `key` in `locale`; English for a language without one.
pub fn detail_text(locale: Locale, key: &str) -> &'static str {
    let column = match locale.code() {
        "zh" => 1,
        "ja" => 2,
        "es" => 3,
        "fr" => 4,
        "de" => 5,
        "ru" => 6,
        "pt" => 7,
        _ => 0,
    };
    TEXTS
        .iter()
        .find(|(name, _)| *name == key)
        .map_or("", |(_, texts)| texts[column])
}

/// English, Chinese, Japanese, Spanish, French, German, Russian, Portuguese.
const TEXTS: &[(&str, [&str; 8])] = &[
    (
        "enable",
        [
            "Enable",
            "启用插件",
            "有効化",
            "Habilitar",
            "Activer",
            "Aktivieren",
            "Включить",
            "Ativar",
        ],
    ),
    (
        "disable",
        [
            "Disable",
            "停用插件",
            "無効化",
            "Deshabilitar",
            "Désactiver",
            "Deaktivieren",
            "Отключить",
            "Desativar",
        ],
    ),
    (
        "install",
        [
            "Install",
            "安装插件",
            "インストール",
            "Instalar",
            "Installer",
            "Installieren",
            "Установить",
            "Instalar",
        ],
    ),
    ("more", ["More", "更多", "その他", "Más", "Plus", "Mehr", "Ещё", "Mais"]),
    (
        "settings",
        [
            "Settings",
            "设置",
            "設定",
            "Ajustes",
            "Paramètres",
            "Einstellungen",
            "Настройки",
            "Configurações",
        ],
    ),
    (
        "overview",
        [
            "Overview",
            "概述",
            "概要",
            "Resumen",
            "Aperçu",
            "Übersicht",
            "Обзор",
            "Visão geral",
        ],
    ),
    (
        "information",
        [
            "Version information",
            "版本信息",
            "バージョン情報",
            "Información de versión",
            "Informations sur la version",
            "Versionsinformationen",
            "Информация о версии",
            "Informações da versão",
        ],
    ),
    (
        "packageName",
        [
            "Package name",
            "包名",
            "パッケージ名",
            "Nombre del paquete",
            "Nom du paquet",
            "Paketname",
            "Имя пакета",
            "Nome do pacote",
        ],
    ),
    (
        "noSettings",
        [
            "This plugin has no registered settings.",
            "此插件没有需要配置的设置项。",
            "このプラグインには設定項目がありません。",
            "Este complemento no tiene ajustes registrados.",
            "Ce plugin ne propose aucun paramètre.",
            "Dieses Plugin hat keine Einstellungen.",
            "У этого плагина нет настраиваемых параметров.",
            "Este plug-in não possui configurações registradas.",
        ],
    ),
    (
        "viewDetails",
        [
            "View details",
            "查看详情",
            "詳細を表示",
            "Ver detalles",
            "Afficher les détails",
            "Details anzeigen",
            "Показать подробности",
            "Ver detalhes",
        ],
    ),
    (
        "hideDetails",
        [
            "Hide details",
            "收起详情",
            "詳細を閉じる",
            "Ocultar detalles",
            "Masquer les détails",
            "Details ausblenden",
            "Скрыть подробности",
            "Ocultar detalhes",
        ],
    ),
    (
        "errorVersion",
        [
            "This plugin is incompatible with the current DSH version",
            "此插件与当前 DSH 版本不兼容",
            "このプラグインは現在の DSH バージョンに対応していません",
            "Este plugin no es compatible con la versión actual de DSH",
            "Ce plugin est incompatible avec la version actuelle de DSH",
            "Dieses Plugin ist mit der aktuellen DSH-Version nicht kompatibel",
            "Этот плагин несовместим с текущей версией DSH",
            "Este plugin não é compatível com a versão atual do DSH",
        ],
    ),
    (
        "errorBundle",
        [
            "This plugin declares no manageable bundle and cannot be used",
            "未声明可管理的组合包，无法使用",
            "管理可能なバンドルが宣言されていないため、このプラグインは使用できません",
            "Este plugin no declara un paquete administrable y no se puede usar",
            "Ce plugin ne déclare aucun bundle gérable et ne peut pas être utilisé",
            "Dieses Plugin deklariert kein verwaltbares Bundle und kann nicht verwendet werden",
            "Этот плагин не объявляет управляемый набор плагинов, поэтому его нельзя использовать",
            "Este plugin não declara um pacote gerenciável e não pode ser usado",
        ],
    ),
    (
        "errorRead",
        [
            "Could not read or parse this plugin",
            "无法读取或解析此插件",
            "このプラグインを読み取りまたは解析できません",
            "No se pudo leer o analizar este plugin",
            "Impossible de lire ou d’analyser ce plugin",
            "Dieses Plugin konnte nicht gelesen oder analysiert werden",
            "Не удалось прочитать или разобрать этот плагин",
            "Não foi possível ler ou analisar este plugin",
        ],
    ),
    (
        "couldNotEnable",
        [
            "Could not enable",
            "启用失败",
            "有効化できませんでした",
            "No se pudo habilitar",
            "Impossible d'activer",
            "Konnte nicht aktiviert werden",
            "Не удалось включить",
            "Não foi possível ativar",
        ],
    ),
    (
        "couldNotDisable",
        [
            "Could not disable",
            "停用失败",
            "無効化できませんでした",
            "No se pudo desactivar",
            "Impossible de désactiver",
            "Konnte nicht deaktiviert werden",
            "Не удалось отключить",
            "Não foi possível desativar",
        ],
    ),
    (
        "couldNotUninstall",
        [
            "Could not uninstall",
            "卸载失败",
            "アンインストールできませんでした",
            "No se pudo desinstalar",
            "Impossible de désinstaller",
            "Konnte nicht deinstalliert werden",
            "Не удалось удалить",
            "Não foi possível desinstalar",
        ],
    ),
    (
        "copy",
        [
            "Copy",
            "复制",
            "コピー",
            "Copiar",
            "Copier",
            "Kopieren",
            "Копировать",
            "Copiar",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_there_in_every_language() {
        for (key, texts) in TEXTS {
            assert!(texts.iter().all(|text| !text.is_empty()), "{key}");
        }
    }
}
