use dsh_ui_prelude::Locale;

pub(super) fn message(locale: Locale, key: &str) -> &'static str {
    let row = match key {
        "title" => [
            "Select folder",
            "选择文件夹",
            "フォルダーを選択",
            "Seleccionar carpeta",
            "Choisir un dossier",
            "Ordner auswählen",
            "Выбор папки",
            "Selecionar pasta",
        ],
        "home" => [
            "Home",
            "主目录",
            "ホーム",
            "Inicio",
            "Dossier personnel",
            "Persönlicher Ordner",
            "Домашняя папка",
            "Pasta pessoal",
        ],
        "newFolder" => [
            "New folder",
            "新建文件夹",
            "新しいフォルダ",
            "Nueva carpeta",
            "Nouveau dossier",
            "Neuer Ordner",
            "Новая папка",
            "Nova pasta",
        ],
        "folderName" => [
            "Folder name",
            "文件夹名称",
            "フォルダ名",
            "Nombre de la carpeta",
            "Nom du dossier",
            "Ordnername",
            "Имя папки",
            "Nome da pasta",
        ],
        "createIn" => [
            "New folder in \"{name}\"",
            "在\"{name}\"中新建文件夹",
            "「{name}」内に新しいフォルダ",
            "Nueva carpeta en \"{name}\"",
            "Nouveau dossier dans « {name} »",
            "Neuer Ordner in „{name}“",
            "Расположение новой папки: «{name}»",
            "Nova pasta em \"{name}\"",
        ],
        "untitledFolder" => [
            "Untitled folder",
            "未命名文件夹",
            "名称未設定フォルダ",
            "Carpeta sin título",
            "Dossier sans titre",
            "Unbenannter Ordner",
            "Папка без названия",
            "Pasta sem nome",
        ],
        "create" => [
            "Create",
            "创建",
            "作成",
            "Crear",
            "Créer",
            "Erstellen",
            "Создать",
            "Criar",
        ],
        "cancel" => [
            "Cancel",
            "取消",
            "キャンセル",
            "Cancelar",
            "Annuler",
            "Abbrechen",
            "Отмена",
            "Cancelar",
        ],
        "open" => [
            "Open",
            "打开",
            "開く",
            "Abrir",
            "Ouvrir",
            "Öffnen",
            "Открыть",
            "Abrir",
        ],
        "editPath" => [
            "Edit path",
            "编辑路径",
            "パスを編集",
            "Editar ruta",
            "Modifier le chemin",
            "Pfad bearbeiten",
            "Изменить путь",
            "Editar caminho",
        ],
        "loading" => [
            "Loading…",
            "加载中…",
            "読み込み中…",
            "Cargando…",
            "Chargement…",
            "Laden…",
            "Загрузка…",
            "Carregando…",
        ],
        "truncated" => [
            "Too many folders to list; only the beginning is shown.",
            "文件夹过多，仅显示开头部分。",
            "フォルダが多すぎて一覧表示できません。先頭のみ表示しています。",
            "Hay demasiadas carpetas; solo se muestra el principio.",
            "Trop de dossiers à afficher ; seul le début est affiché.",
            "Zu viele Ordner; nur der Anfang wird angezeigt.",
            "Папок слишком много; показана только начальная часть списка.",
            "Há pastas demais; apenas o início é exibido.",
        ],
        "showHidden" => [
            "Show hidden files",
            "显示隐藏文件",
            "隠しファイルを表示",
            "Mostrar archivos ocultos",
            "Afficher les fichiers cachés",
            "Versteckte Dateien anzeigen",
            "Показывать скрытые файлы",
            "Mostrar arquivos ocultos",
        ],
        _ => return "",
    };
    row[locale as usize]
}

/// `browser.createIn` with its `{name}` interpolation applied.
pub(super) fn create_in(locale: Locale, name: &str) -> String {
    message(locale, "createIn").replace("{name}", name)
}

#[cfg(test)]
mod title_tests {
    use super::*;

    #[test]
    fn the_dialog_asks_for_a_folder() {
        assert_eq!(message(Locale::En, "title"), "Select folder");
        assert_eq!(message(Locale::Zh, "title"), "选择文件夹");
    }
}
