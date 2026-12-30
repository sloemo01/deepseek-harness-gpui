//! Texts of the "My plugins" page.

use dsh_ui_prelude::Locale;

/// The text of `key` in `locale`; English for a language without one.
pub fn mine_text(locale: Locale, key: &str) -> &'static str {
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
        "tab",
        [
            "My plugins",
            "我的",
            "マイプラグイン",
            "Mis complementos",
            "Mes plugins",
            "Meine Plugins",
            "Мои плагины",
            "Meus plug-ins",
        ],
    ),
    (
        "installed",
        [
            "Installed",
            "已安装",
            "インストール済み",
            "Instalados",
            "Installés",
            "Installiert",
            "Установленные",
            "Instalados",
        ],
    ),
    (
        "builtIn",
        [
            "Built-in",
            "内置",
            "組み込み",
            "Integrados",
            "Intégrés",
            "Integriert",
            "Встроенные",
            "Integrados",
        ],
    ),
    (
        "experimental",
        [
            "Experimental",
            "实验性",
            "実験的",
            "Experimentales",
            "Expérimentaux",
            "Experimentell",
            "Экспериментальные",
            "Experimentais",
        ],
    ),
    (
        "showMore",
        [
            "Show {count} more",
            "展开其余 {count} 项",
            "さらに {count} 件表示",
            "Mostrar {count} más",
            "Afficher {count} de plus",
            "{count} weitere anzeigen",
            "Показать ещё {count}",
            "Mostrar mais {count}",
        ],
    ),
    (
        "showLess",
        [
            "Show less",
            "收起",
            "折りたたむ",
            "Mostrar menos",
            "Afficher moins",
            "Weniger anzeigen",
            "Свернуть",
            "Mostrar menos",
        ],
    ),
    (
        "search",
        [
            "Search plugin names",
            "搜索插件名称",
            "プラグイン名を検索",
            "Buscar nombres de complementos",
            "Rechercher des noms de plugins",
            "Plugin-Namen suchen",
            "Поиск плагинов по названию",
            "Pesquisar nomes de plug-ins",
        ],
    ),
    (
        "searchEmpty",
        [
            "No matching plugins found",
            "未找到匹配的插件",
            "一致するプラグインが見つかりません",
            "No se encontraron complementos coincidentes",
            "Aucun plugin correspondant trouvé",
            "Keine passenden Plugins gefunden",
            "Подходящие плагины не найдены",
            "Nenhum plug-in correspondente encontrado",
        ],
    ),
    (
        "searchClear",
        [
            "Clear plugin search",
            "清除插件搜索",
            "検索をクリア",
            "Borrar búsqueda de complementos",
            "Effacer la recherche de plugins",
            "Plugin-Suche löschen",
            "Очистить поиск плагинов",
            "Limpar pesquisa de plug-ins",
        ],
    ),
    (
        "resize",
        [
            "Resize plugin sidebar",
            "调整插件侧边栏宽度",
            "プラグインサイドバーの幅を調整",
            "Ajustar el ancho de la barra lateral de complementos",
            "Redimensionner la barre latérale des plugins",
            "Breite der Plugin-Seitenleiste ändern",
            "Изменить ширину боковой панели плагинов",
            "Redimensionar a barra lateral de plug-ins",
        ],
    ),
    (
        "back",
        [
            "Back to plugins",
            "返回插件列表",
            "プラグイン一覧に戻る",
            "Volver a complementos",
            "Retour aux plugins",
            "Zurück zu den Plugins",
            "Назад к плагинам",
            "Voltar para plug-ins",
        ],
    ),
    (
        "emptyTitle",
        [
            "No plugins installed yet",
            "还没有已安装的插件",
            "インストールされたプラグインはありません",
            "Aún no hay complementos instalados",
            "Aucun plugin installé pour le moment",
            "Noch keine Plugins installiert",
            "Плагины ещё не установлены",
            "Nenhum plug-in instalado ainda",
        ],
    ),
    (
        "emptyHint",
        [
            "Install a plugin from Add plugin, or browse built-in settings and experimental plugins on the left.",
            "可通过「添加插件」安装，或在左侧查看内置配置与实验性插件。",
            "「プラグインを追加」からインストールするか、左側から組み込み設定と実験的プラグインを確認できます。",
            "Instale un complemento desde Añadir complemento o explore los ajustes integrados a la izquierda.",
            "Installez un plugin via Ajouter un plugin ou parcourez les paramètres intégrés à gauche.",
            "Installieren Sie ein Plugin über Plugin hinzufügen oder durchsuchen Sie die Liste links.",
            "Установите плагин через «Добавить плагин» или просмотрите встроенные настройки и экспериментальные \
             плагины слева.",
            "Instale um plug-in em Adicionar plug-in ou explore as configurações integradas à esquerda.",
        ],
    ),
    (
        "selectTitle",
        [
            "Manage and configure your plugins",
            "管理和配置你的插件",
            "プラグインの管理と設定",
            "Gestione y configure sus complementos",
            "Gérez et configurez vos plugins",
            "Plugins verwalten und konfigurieren",
            "Управляйте плагинами и настраивайте их",
            "Gerencie e configure seus plug-ins",
        ],
    ),
    (
        "selectHint",
        [
            "Configure official plugins; install and manage other plugins here.",
            "在这里配置官方插件，安装和管理其他插件",
            "ここで公式プラグインを設定し、その他のプラグインをインストール、管理できます。",
            "Configure los complementos oficiales e instale y gestione otros complementos aquí.",
            "Configurez les plugins officiels et installez et gérez d’autres plugins ici.",
            "Konfigurieren Sie hier offizielle Plugins und installieren und verwalten Sie weitere Plugins.",
            "Настраивайте официальные плагины, устанавливайте другие плагины и управляйте ими здесь.",
            "Configure os plug-ins oficiais e instale e gerencie outros plug-ins aqui.",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_text() {
        for (key, texts) in TEXTS {
            assert!(texts.iter().all(|text| !text.is_empty()), "{key}");
        }
        for locale in Locale::ALL {
            assert!(mine_text(locale, "showMore").contains("{count}"));
        }
        assert_eq!(mine_text(Locale::Zh, "tab"), "我的");
    }
}
