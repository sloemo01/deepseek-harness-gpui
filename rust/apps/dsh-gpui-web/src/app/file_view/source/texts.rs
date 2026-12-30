//! The texts of the file viewer, as the original's `codeViewer` namespace has them.

pub(super) const COPY: &[(&str, &str, &str)] = &[
    ("en", "copy", "Copy"),
    ("en", "copied", "Copied"),
    ("en", "search", "Find in file"),
    ("en", "find", "Find"),
    ("en", "next", "Next"),
    ("en", "previous", "Previous"),
    ("en", "matchCase", "Match case"),
    ("en", "regexp", "Regular expression"),
    ("en", "wholeWord", "Whole word"),
    ("en", "close", "Close search"),
    ("en", "matchCount", "{current} of {total}"),
    ("en", "noResults", "No results"),
    ("en", "partial", "Search includes loaded content only"),
    (
        "en",
        "highlightFailed",
        "Syntax highlighting failed to load.",
    ),
    ("zh", "copy", "复制"),
    ("zh", "copied", "已复制"),
    ("zh", "search", "在文件中查找"),
    ("zh", "find", "查找"),
    ("zh", "next", "下一处"),
    ("zh", "previous", "上一处"),
    ("zh", "matchCase", "区分大小写"),
    ("zh", "regexp", "正则表达式"),
    ("zh", "wholeWord", "整词匹配"),
    ("zh", "close", "关闭查找"),
    ("zh", "matchCount", "第 {current} 项，共 {total} 项"),
    ("zh", "noResults", "无结果"),
    ("zh", "partial", "搜索仅包含已加载内容"),
    ("zh", "highlightFailed", "语法高亮加载失败"),
    ("ja", "copy", "コピー"),
    ("ja", "copied", "コピーしました"),
    ("ja", "search", "ファイル内を検索"),
    ("ja", "find", "検索"),
    ("ja", "next", "次へ"),
    ("ja", "previous", "前へ"),
    ("ja", "matchCase", "大文字と小文字を区別"),
    ("ja", "regexp", "正規表現"),
    ("ja", "wholeWord", "単語単位で検索"),
    ("ja", "close", "検索を閉じる"),
    ("ja", "matchCount", "{current}/{total} 件"),
    ("ja", "noResults", "結果なし"),
    ("ja", "partial", "読み込み済みの内容のみを検索します"),
    (
        "ja",
        "highlightFailed",
        "構文ハイライトの読み込みに失敗しました。",
    ),
    ("es", "copy", "Copiar"),
    ("es", "copied", "Copiado"),
    ("es", "search", "Buscar en el archivo"),
    ("es", "find", "Buscar"),
    ("es", "next", "Siguiente"),
    ("es", "previous", "Anterior"),
    ("es", "matchCase", "Coincidir mayúsculas y minúsculas"),
    ("es", "regexp", "Expresión regular"),
    ("es", "wholeWord", "Solo palabras completas"),
    ("es", "close", "Cerrar búsqueda"),
    ("es", "matchCount", "{current} de {total}"),
    ("es", "noResults", "Sin resultados"),
    (
        "es",
        "partial",
        "La búsqueda solo incluye el contenido cargado",
    ),
    (
        "es",
        "highlightFailed",
        "No se pudo cargar el resaltado de sintaxis.",
    ),
    ("fr", "copy", "Copier"),
    ("fr", "copied", "Copié"),
    ("fr", "search", "Rechercher dans le fichier"),
    ("fr", "find", "Rechercher"),
    ("fr", "next", "Suivant"),
    ("fr", "previous", "Précédent"),
    ("fr", "matchCase", "Respecter la casse"),
    ("fr", "regexp", "Expression régulière"),
    ("fr", "wholeWord", "Mot entier"),
    ("fr", "close", "Fermer la recherche"),
    ("fr", "matchCount", "{current} sur {total}"),
    ("fr", "noResults", "Aucun résultat"),
    (
        "fr",
        "partial",
        "La recherche porte uniquement sur le contenu chargé",
    ),
    (
        "fr",
        "highlightFailed",
        "Impossible de charger la coloration syntaxique.",
    ),
    ("de", "copy", "Kopieren"),
    ("de", "copied", "Kopiert"),
    ("de", "search", "In Datei suchen"),
    ("de", "find", "Suchen"),
    ("de", "next", "Nächste"),
    ("de", "previous", "Vorherige"),
    ("de", "matchCase", "Groß- und Kleinschreibung beachten"),
    ("de", "regexp", "Regulärer Ausdruck"),
    ("de", "wholeWord", "Nur ganzes Wort suchen"),
    ("de", "close", "Suche schließen"),
    ("de", "matchCount", "{current} von {total}"),
    ("de", "noResults", "Keine Ergebnisse"),
    ("de", "partial", "Die Suche umfasst nur geladene Inhalte"),
    (
        "de",
        "highlightFailed",
        "Syntaxhervorhebung konnte nicht geladen werden.",
    ),
    ("ru", "copy", "Копировать"),
    ("ru", "copied", "Скопировано"),
    ("ru", "search", "Найти в файле"),
    ("ru", "find", "Найти"),
    ("ru", "next", "Следующее"),
    ("ru", "previous", "Предыдущее"),
    ("ru", "matchCase", "С учетом регистра"),
    ("ru", "regexp", "Регулярное выражение"),
    ("ru", "wholeWord", "Слово целиком"),
    ("ru", "close", "Закрыть поиск"),
    ("ru", "matchCount", "{current} из {total}"),
    ("ru", "noResults", "Нет результатов"),
    (
        "ru",
        "partial",
        "Поиск выполняется только по загруженному содержимому",
    ),
    (
        "ru",
        "highlightFailed",
        "Не удалось загрузить подсветку синтаксиса.",
    ),
    ("pt", "copy", "Copiar"),
    ("pt", "copied", "Copiado"),
    ("pt", "search", "Localizar no arquivo"),
    ("pt", "find", "Localizar"),
    ("pt", "next", "Próximo"),
    ("pt", "previous", "Anterior"),
    ("pt", "matchCase", "Diferenciar maiúsculas de minúsculas"),
    ("pt", "regexp", "Expressão regular"),
    ("pt", "wholeWord", "Palavra inteira"),
    ("pt", "close", "Fechar pesquisa"),
    ("pt", "matchCount", "{current} de {total}"),
    ("pt", "noResults", "Sem resultados"),
    (
        "pt",
        "partial",
        "A pesquisa inclui apenas o conteúdo carregado",
    ),
    (
        "pt",
        "highlightFailed",
        "Falha ao carregar o realce de sintaxe.",
    ),
];

/// One text in `language`, falling back to English.
pub(super) fn copy(language: &str, key: &str) -> &'static str {
    let primary = language.split(['-', '_']).next().unwrap_or(language);
    let find = |lang: &str| {
        COPY.iter()
            .find(|(l, k, _)| *l == lang && *k == key)
            .map(|(_, _, v)| *v)
    };
    find(primary).or_else(|| find("en")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_text() {
        for (_, key, _) in COPY.iter().filter(|(language, _, _)| *language == "en") {
            for language in ["zh", "ja", "es", "fr", "de", "ru", "pt"] {
                assert!(
                    COPY.iter()
                        .any(|(l, k, v)| *l == language && k == key && !v.is_empty()),
                    "{language} {key}"
                );
            }
        }
        assert_eq!(copy("de-CH", "noResults"), "Keine Ergebnisse");
    }
}
