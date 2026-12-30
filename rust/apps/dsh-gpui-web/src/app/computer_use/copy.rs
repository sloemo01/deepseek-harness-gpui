//! `cuaActions`, from rc.4 `dsh-cua/src/client/actions/locales.ts`.
//! One sorted index for all eight locales. Substitution must never rescan literal
//! typed text, error messages, or either half of a diagonal scroll.

use dsh_client_ui_core::locale::{Locale, interpolate};

pub(in crate::app) fn text(locale: &str, key: &str, args: &[(&str, &str)]) -> String {
    let Ok(row) = MESSAGES.binary_search_by(|(id, _)| id.cmp(&key)) else {
        return key.to_owned();
    };
    let column = match Locale::from_tag(locale).unwrap_or(Locale::En) {
        Locale::En => 0,
        Locale::Zh => 1,
        Locale::Ja => 2,
        Locale::Es => 3,
        Locale::Fr => 4,
        Locale::De => 5,
        Locale::Ru => 6,
        Locale::Pt => 7,
    };
    interpolate(MESSAGES[row].1[column], args)
}

// Columns: en, zh, ja, es, fr, de, ru, pt.
const MESSAGES: &[(&str, [&str; 8])] = &[
    (
        "action.activate",
        [
            "Activate app",
            "激活应用",
            "アプリをアクティブ化",
            "Activar aplicación",
            "Activer l'application",
            "Anwendung aktivieren",
            "Активировать приложение",
            "Ativar aplicativo",
        ],
    ),
    (
        "action.click",
        [
            "Click",
            "点击",
            "クリック",
            "Hacer clic",
            "Cliquer",
            "Klicken",
            "Щёлкнуть",
            "Clicar",
        ],
    ),
    (
        "action.clickAndHold",
        [
            "Click and hold",
            "点击并按住",
            "クリックして長押し",
            "Hacer clic y mantener",
            "Cliquer et maintenir",
            "Klicken und halten",
            "Щёлкнуть и удерживать",
            "Clicar e manter pressionado",
        ],
    ),
    (
        "action.doubleClick",
        [
            "Double-click",
            "双击",
            "ダブルクリック",
            "Hacer doble clic",
            "Double-cliquer",
            "Doppelklicken",
            "Дважды щёлкнуть",
            "Clicar duas vezes",
        ],
    ),
    (
        "action.doubleClickAndHold",
        [
            "Double-click and hold",
            "双击并按住",
            "ダブルクリックして長押し",
            "Hacer doble clic y mantener",
            "Double-cliquer et maintenir",
            "Doppelklicken und halten",
            "Дважды щёлкнуть и удерживать",
            "Clicar duas vezes e manter pressionado",
        ],
    ),
    (
        "action.drag",
        [
            "Drag",
            "拖动",
            "ドラッグ",
            "Arrastrar",
            "Faire glisser",
            "Ziehen",
            "Перетащить",
            "Arrastar",
        ],
    ),
    (
        "action.findAllApps",
        [
            "List all apps",
            "列出所有应用",
            "すべてのアプリを一覧表示",
            "Listar todas las aplicaciones",
            "Répertorier toutes les applications",
            "Alle Anwendungen auflisten",
            "Получить список всех приложений",
            "Listar todos os aplicativos",
        ],
    ),
    (
        "action.findApps",
        [
            "Search apps",
            "搜索应用",
            "アプリを検索",
            "Buscar aplicaciones",
            "Rechercher des applications",
            "Anwendungen suchen",
            "Найти приложения",
            "Pesquisar aplicativos",
        ],
    ),
    (
        "action.getActionSchema",
        [
            "Check action parameters",
            "查看操作参数",
            "アクションのパラメーターを確認",
            "Consultar parámetros de la acción",
            "Consulter les paramètres de l'action",
            "Aktionsparameter abrufen",
            "Получить параметры действия",
            "Consultar parâmetros da ação",
        ],
    ),
    (
        "action.getApp",
        [
            "Select app",
            "选择应用",
            "アプリを選択",
            "Seleccionar aplicación",
            "Sélectionner l'application",
            "Anwendung auswählen",
            "Выбрать приложение",
            "Selecionar aplicativo",
        ],
    ),
    (
        "action.getAppState",
        [
            "Read app content",
            "读取应用内容",
            "アプリの内容を読み取り",
            "Leer el contenido de la aplicación",
            "Lire le contenu de l'application",
            "Anwendungsinhalt lesen",
            "Прочитать содержимое приложения",
            "Ler conteúdo do aplicativo",
        ],
    ),
    (
        "action.getAppStateChanges",
        [
            "Read app changes",
            "读取应用变化",
            "アプリの変更を読み取り",
            "Leer los cambios de la aplicación",
            "Lire les modifications de l'application",
            "Anwendungsänderungen lesen",
            "Прочитать изменения приложения",
            "Ler alterações do aplicativo",
        ],
    ),
    (
        "action.getCapabilities",
        [
            "Check computer access",
            "检查电脑访问状态",
            "コンピューターへのアクセスを確認",
            "Comprobar el acceso a la computadora",
            "Vérifier l'accès à l'ordinateur",
            "Computerzugriff prüfen",
            "Проверить доступ к компьютеру",
            "Verificar acesso ao computador",
        ],
    ),
    (
        "action.getState",
        [
            "Read window content",
            "读取窗口内容",
            "ウィンドウの内容を読み取り",
            "Leer el contenido de la ventana",
            "Lire le contenu de la fenêtre",
            "Fensterinhalt lesen",
            "Прочитать содержимое окна",
            "Ler conteúdo da janela",
        ],
    ),
    (
        "action.getStateChanges",
        [
            "Read window changes",
            "读取窗口变化",
            "ウィンドウの変更を読み取り",
            "Leer los cambios de la ventana",
            "Lire les modifications de la fenêtre",
            "Fensteränderungen lesen",
            "Прочитать изменения окна",
            "Ler alterações da janela",
        ],
    ),
    (
        "action.keyDown",
        [
            "Hold key down",
            "按住按键",
            "キーを押したままにする",
            "Mantener tecla pulsada",
            "Maintenir la touche enfoncée",
            "Taste gedrückt halten",
            "Зажать клавишу",
            "Manter tecla pressionada",
        ],
    ),
    (
        "action.keyUp",
        [
            "Release key",
            "松开按键",
            "キーを離す",
            "Soltar tecla",
            "Relâcher la touche",
            "Taste loslassen",
            "Отпустить клавишу",
            "Soltar tecla",
        ],
    ),
    (
        "action.launchApp",
        [
            "Launch app",
            "启动应用",
            "アプリを起動",
            "Iniciar aplicación",
            "Lancer l'application",
            "Anwendung starten",
            "Запустить приложение",
            "Iniciar aplicativo",
        ],
    ),
    (
        "action.listActions",
        [
            "List element actions",
            "列出元素操作",
            "要素のアクションを一覧表示",
            "Listar acciones del elemento",
            "Répertorier les actions de l'élément",
            "Elementaktionen auflisten",
            "Получить список действий элемента",
            "Listar ações do elemento",
        ],
    ),
    (
        "action.listApps",
        [
            "List apps",
            "列出应用",
            "アプリを一覧表示",
            "Listar aplicaciones",
            "Répertorier les applications",
            "Anwendungen auflisten",
            "Получить список приложений",
            "Listar aplicativos",
        ],
    ),
    (
        "action.listWindows",
        [
            "List windows",
            "列出窗口",
            "ウィンドウを一覧表示",
            "Listar ventanas",
            "Répertorier les fenêtres",
            "Fenster auflisten",
            "Получить список окон",
            "Listar janelas",
        ],
    ),
    (
        "action.middleClick",
        [
            "Middle-click",
            "中键点击",
            "中クリック",
            "Hacer clic con el botón central",
            "Cliquer avec le bouton central",
            "Mit der mittleren Maustaste klicken",
            "Щёлкнуть средней кнопкой",
            "Clicar com o botão do meio",
        ],
    ),
    (
        "action.middleClickAndHold",
        [
            "Middle-click and hold",
            "中键点击并按住",
            "中クリックして長押し",
            "Hacer clic con el botón central y mantener",
            "Cliquer avec le bouton central et maintenir",
            "Mit der mittleren Maustaste klicken und halten",
            "Щёлкнуть средней кнопкой и удерживать",
            "Clicar com o botão do meio e manter pressionado",
        ],
    ),
    (
        "action.middleDoubleClick",
        [
            "Middle double-click",
            "中键双击",
            "中ダブルクリック",
            "Hacer doble clic con el botón central",
            "Double-cliquer avec le bouton central",
            "Mit der mittleren Maustaste doppelklicken",
            "Дважды щёлкнуть средней кнопкой",
            "Clicar duas vezes com o botão do meio",
        ],
    ),
    (
        "action.middleDoubleClickAndHold",
        [
            "Middle double-click and hold",
            "中键双击并按住",
            "中ダブルクリックして長押し",
            "Hacer doble clic con el botón central y mantener",
            "Double-cliquer avec le bouton central et maintenir",
            "Mit der mittleren Maustaste doppelklicken und halten",
            "Дважды щёлкнуть средней кнопкой и удерживать",
            "Clicar duas vezes com o botão do meio e manter pressionado",
        ],
    ),
    (
        "action.middleDrag",
        [
            "Drag with middle button",
            "中键拖动",
            "中ボタンでドラッグ",
            "Arrastrar con el botón central",
            "Faire glisser avec le bouton central",
            "Mit der mittleren Maustaste ziehen",
            "Перетащить средней кнопкой",
            "Arrastar com o botão do meio",
        ],
    ),
    (
        "action.middleMouseDown",
        [
            "Press middle mouse button",
            "按下鼠标中键",
            "中マウスボタンを押す",
            "Pulsar botón central del ratón",
            "Enfoncer le bouton central de la souris",
            "Mittlere Maustaste drücken",
            "Нажать среднюю кнопку мыши",
            "Pressionar botão do meio do mouse",
        ],
    ),
    (
        "action.middleMouseUp",
        [
            "Release middle mouse button",
            "松开鼠标中键",
            "中マウスボタンを離す",
            "Soltar botón central del ratón",
            "Relâcher le bouton central de la souris",
            "Mittlere Maustaste loslassen",
            "Отпустить среднюю кнопку мыши",
            "Soltar botão do meio do mouse",
        ],
    ),
    (
        "action.mouseDown",
        [
            "Press mouse button",
            "按下鼠标按键",
            "マウスボタンを押す",
            "Pulsar botón del ratón",
            "Enfoncer le bouton de la souris",
            "Maustaste drücken",
            "Нажать кнопку мыши",
            "Pressionar botão do mouse",
        ],
    ),
    (
        "action.mouseMove",
        [
            "Move pointer",
            "移动指针",
            "ポインターを移動",
            "Mover puntero",
            "Déplacer le pointeur",
            "Zeiger bewegen",
            "Переместить указатель",
            "Mover ponteiro",
        ],
    ),
    (
        "action.mouseUp",
        [
            "Release mouse button",
            "松开鼠标按键",
            "マウスボタンを離す",
            "Soltar botón del ratón",
            "Relâcher le bouton de la souris",
            "Maustaste loslassen",
            "Отпустить кнопку мыши",
            "Soltar botão do mouse",
        ],
    ),
    (
        "action.paste",
        [
            "Paste text",
            "粘贴文本",
            "テキストを貼り付け",
            "Pegar texto",
            "Coller du texte",
            "Text einfügen",
            "Вставить текст",
            "Colar texto",
        ],
    ),
    (
        "action.performAction",
        [
            "Perform action",
            "执行操作",
            "アクションを実行",
            "Realizar acción",
            "Effectuer l'action",
            "Aktion ausführen",
            "Выполнить действие",
            "Executar ação",
        ],
    ),
    (
        "action.placeCursorAfter",
        [
            "Place cursor after",
            "将光标移到文本后",
            "テキストの後にカーソルを置く",
            "Colocar el cursor después",
            "Placer le curseur après",
            "Cursor dahinter setzen",
            "Поставить курсор после текста",
            "Posicionar cursor depois",
        ],
    ),
    (
        "action.placeCursorBefore",
        [
            "Place cursor before",
            "将光标移到文本前",
            "テキストの前にカーソルを置く",
            "Colocar el cursor antes",
            "Placer le curseur avant",
            "Cursor davor setzen",
            "Поставить курсор перед текстом",
            "Posicionar cursor antes",
        ],
    ),
    (
        "action.pressKey",
        [
            "Press key",
            "按键",
            "キーを押す",
            "Pulsar tecla",
            "Appuyer sur une touche",
            "Taste drücken",
            "Нажать клавишу",
            "Pressionar tecla",
        ],
    ),
    (
        "action.rightClick",
        [
            "Right-click",
            "右键点击",
            "右クリック",
            "Hacer clic derecho",
            "Faire un clic droit",
            "Rechtsklicken",
            "Щёлкнуть правой кнопкой",
            "Clicar com o botão direito",
        ],
    ),
    (
        "action.rightClickAndHold",
        [
            "Right-click and hold",
            "右键点击并按住",
            "右クリックして長押し",
            "Hacer clic derecho y mantener",
            "Faire un clic droit et maintenir",
            "Rechtsklicken und halten",
            "Щёлкнуть правой кнопкой и удерживать",
            "Clicar com o botão direito e manter pressionado",
        ],
    ),
    (
        "action.rightDoubleClick",
        [
            "Right double-click",
            "右键双击",
            "右ダブルクリック",
            "Hacer doble clic derecho",
            "Double-cliquer avec le bouton droit",
            "Mit der rechten Maustaste doppelklicken",
            "Дважды щёлкнуть правой кнопкой",
            "Clicar duas vezes com o botão direito",
        ],
    ),
    (
        "action.rightDoubleClickAndHold",
        [
            "Right double-click and hold",
            "右键双击并按住",
            "右ダブルクリックして長押し",
            "Hacer doble clic derecho y mantener",
            "Double-cliquer avec le bouton droit et maintenir",
            "Mit der rechten Maustaste doppelklicken und halten",
            "Дважды щёлкнуть правой кнопкой и удерживать",
            "Clicar duas vezes com o botão direito e manter pressionado",
        ],
    ),
    (
        "action.rightDrag",
        [
            "Drag with right button",
            "右键拖动",
            "右ボタンでドラッグ",
            "Arrastrar con el botón derecho",
            "Faire glisser avec le bouton droit",
            "Mit der rechten Maustaste ziehen",
            "Перетащить правой кнопкой",
            "Arrastar com o botão direito",
        ],
    ),
    (
        "action.rightMouseDown",
        [
            "Press right mouse button",
            "按下鼠标右键",
            "右マウスボタンを押す",
            "Pulsar botón derecho del ratón",
            "Enfoncer le bouton droit de la souris",
            "Rechte Maustaste drücken",
            "Нажать правую кнопку мыши",
            "Pressionar botão direito do mouse",
        ],
    ),
    (
        "action.rightMouseUp",
        [
            "Release right mouse button",
            "松开鼠标右键",
            "右マウスボタンを離す",
            "Soltar botón derecho del ratón",
            "Relâcher le bouton droit de la souris",
            "Rechte Maustaste loslassen",
            "Отпустить правую кнопку мыши",
            "Soltar botão direito do mouse",
        ],
    ),
    (
        "action.screenshot",
        [
            "Take screenshot",
            "截图",
            "スクリーンショットを撮る",
            "Tomar captura de pantalla",
            "Faire une capture d'écran",
            "Screenshot aufnehmen",
            "Сделать снимок экрана",
            "Fazer captura de tela",
        ],
    ),
    (
        "action.scroll",
        [
            "Scroll",
            "滚动",
            "スクロール",
            "Desplazar",
            "Faire défiler",
            "Scrollen",
            "Прокрутить",
            "Rolar",
        ],
    ),
    (
        "action.selectText",
        [
            "Select text",
            "选中文本",
            "テキストを選択",
            "Seleccionar texto",
            "Sélectionner le texte",
            "Text auswählen",
            "Выделить текст",
            "Selecionar texto",
        ],
    ),
    (
        "action.setValue",
        [
            "Set value",
            "设置值",
            "値を設定",
            "Establecer valor",
            "Définir la valeur",
            "Wert setzen",
            "Задать значение",
            "Definir valor",
        ],
    ),
    (
        "action.show",
        [
            "Show window",
            "显示窗口",
            "ウィンドウを表示",
            "Mostrar ventana",
            "Afficher la fenêtre",
            "Fenster anzeigen",
            "Показать окно",
            "Exibir janela",
        ],
    ),
    (
        "action.typeText",
        [
            "Type text",
            "输入文本",
            "テキストを入力",
            "Escribir texto",
            "Saisir du texte",
            "Text eingeben",
            "Ввести текст",
            "Digitar texto",
        ],
    ),
    (
        "detail.pair",
        [
            "{first}, {second}",
            "{first}，{second}",
            "{first}、{second}",
            "{first}, {second}",
            "{first}, {second}",
            "{first}, {second}",
            "{first}; {second}",
            "{first}, {second}",
        ],
    ),
    (
        "detail.quoted",
        [
            "“{text}”",
            "“{text}”",
            "「{text}」",
            "“{text}”",
            "« {text} »",
            "„{text}“",
            "«{text}»",
            "“{text}”",
        ],
    ),
    (
        "row.failed",
        [
            "Failed",
            "失败",
            "失敗",
            "Error",
            "Échec",
            "Fehlgeschlagen",
            "Ошибка",
            "Falha",
        ],
    ),
    (
        "row.failedWith",
        [
            "Failed: {reason}",
            "失败：{reason}",
            "失敗：{reason}",
            "Error: {reason}",
            "Échec : {reason}",
            "Fehlgeschlagen: {reason}",
            "Ошибка: {reason}",
            "Falha: {reason}",
        ],
    ),
    (
        "row.imageSize",
        [
            "{width}x{height}px, {bytes} bytes",
            "{width}x{height}px，{bytes} 字节",
            "{width}x{height}px、{bytes} バイト",
            "{width}x{height}px, {bytes} bytes",
            "{width}x{height}px, {bytes} octets",
            "{width}x{height}px, {bytes} Bytes",
            "{width}x{height}px, {bytes} байт",
            "{width}x{height}px, {bytes} bytes",
        ],
    ),
    (
        "row.input",
        ["IN", "输入", "IN", "IN", "IN", "IN", "IN", "IN"],
    ),
    (
        "row.inspect",
        [
            "Inspect",
            "查看",
            "検査",
            "Inspeccionar",
            "Inspecter",
            "Inspizieren",
            "Просмотреть",
            "Inspecionar",
        ],
    ),
    (
        "row.output",
        ["OUT", "输出", "OUT", "OUT", "OUT", "OUT", "OUT", "OUT"],
    ),
    (
        "row.preparing",
        [
            "Preparing computer action",
            "正在准备电脑操作",
            "コンピューター操作を準備中",
            "Preparando la acción en la computadora",
            "Préparation de l'action sur l'ordinateur",
            "Computeraktion wird vorbereitet",
            "Подготовка действия на компьютере",
            "Preparando ação no computador",
        ],
    ),
    (
        "row.running",
        [
            "Running",
            "运行中",
            "実行中",
            "En ejecución",
            "En cours",
            "Wird ausgeführt",
            "Выполняется",
            "Em execução",
        ],
    ),
    (
        "row.stopped",
        [
            "Stopped",
            "已停止",
            "停止",
            "Detenido",
            "Arrêté",
            "Angehalten",
            "Остановлено",
            "Parado",
        ],
    ),
    (
        "row.title",
        [
            "Computer use",
            "电脑操作",
            "コンピューター操作",
            "Uso de la computadora",
            "Utilisation de l'ordinateur",
            "Computernutzung",
            "Работа с компьютером",
            "Uso do computador",
        ],
    ),
    (
        "scroll.down.one",
        [
            "Down {count} line",
            "向下 {count} 行",
            "下へ {count} 行",
            "{count} línea hacia abajo",
            "{count} ligne vers le bas",
            "{count} Zeile nach unten",
            "Вниз на {count} строку",
            "{count} linha para baixo",
        ],
    ),
    (
        "scroll.down.other",
        [
            "Down {count} lines",
            "向下 {count} 行",
            "下へ {count} 行",
            "{count} líneas hacia abajo",
            "{count} lignes vers le bas",
            "{count} Zeilen nach unten",
            "Вниз, строк: {count}",
            "{count} linhas para baixo",
        ],
    ),
    (
        "scroll.left.one",
        [
            "Left {count} line",
            "向左 {count} 行",
            "左へ {count} 行",
            "{count} línea hacia la izquierda",
            "{count} ligne vers la gauche",
            "{count} Zeile nach links",
            "Влево на {count} строку",
            "{count} linha para a esquerda",
        ],
    ),
    (
        "scroll.left.other",
        [
            "Left {count} lines",
            "向左 {count} 行",
            "左へ {count} 行",
            "{count} líneas hacia la izquierda",
            "{count} lignes vers la gauche",
            "{count} Zeilen nach links",
            "Влево, строк: {count}",
            "{count} linhas para a esquerda",
        ],
    ),
    (
        "scroll.right.one",
        [
            "Right {count} line",
            "向右 {count} 行",
            "右へ {count} 行",
            "{count} línea hacia la derecha",
            "{count} ligne vers la droite",
            "{count} Zeile nach rechts",
            "Вправо на {count} строку",
            "{count} linha para a direita",
        ],
    ),
    (
        "scroll.right.other",
        [
            "Right {count} lines",
            "向右 {count} 行",
            "右へ {count} 行",
            "{count} líneas hacia la derecha",
            "{count} lignes vers la droite",
            "{count} Zeilen nach rechts",
            "Вправо, строк: {count}",
            "{count} linhas para a direita",
        ],
    ),
    (
        "scroll.up.one",
        [
            "Up {count} line",
            "向上 {count} 行",
            "上へ {count} 行",
            "{count} línea hacia arriba",
            "{count} ligne vers le haut",
            "{count} Zeile nach oben",
            "Вверх на {count} строку",
            "{count} linha para cima",
        ],
    ),
    (
        "scroll.up.other",
        [
            "Up {count} lines",
            "向上 {count} 行",
            "上へ {count} 行",
            "{count} líneas hacia arriba",
            "{count} lignes vers le haut",
            "{count} Zeilen nach oben",
            "Вверх, строк: {count}",
            "{count} linhas para cima",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(message: &str) -> Vec<&str> {
        let mut slots: Vec<_> = message
            .split('{')
            .skip(1)
            .map(|tail| tail.split_once('}').expect("complete placeholder").0)
            .collect();
        slots.sort_unstable();
        slots
    }

    #[test]
    fn every_action_row_has_all_eight_translations_and_matching_placeholders() {
        assert_eq!(MESSAGES.len(), 69);
        assert_eq!(
            MESSAGES
                .iter()
                .filter(|row| row.0.starts_with("action."))
                .count(),
            49
        );
        assert!(MESSAGES.windows(2).all(|rows| rows[0].0 < rows[1].0));
        for (id, messages) in MESSAGES {
            for (locale, message) in Locale::ALL.into_iter().zip(messages) {
                assert!(!message.trim().is_empty(), "{locale:?}: {id}");
                assert_eq!(slots(message), slots(messages[0]), "{locale:?}: {id}");
                assert_eq!(text(locale.code(), id, &[]), *message);
            }
        }
    }

    #[test]
    fn regional_tags_and_unknown_languages_follow_the_action_dictionary() {
        assert_eq!(text("pt-BR", "action.click", &[]), "Clicar");
        assert_eq!(text("zh_CN", "action.click", &[]), "点击");
        assert_eq!(text("xx", "action.click", &[]), "Click");
        assert_eq!(text("de", "action.unknown", &[]), "action.unknown");
    }

    #[test]
    fn scroll_counts_image_sizes_and_literal_details_are_formatted_once() {
        let up = text("en", "scroll.up.one", &[("count", "1")]);
        let right = text("en", "scroll.right.other", &[("count", "2")]);
        assert_eq!(
            text("en", "detail.pair", &[("first", &up), ("second", &right)]),
            "Up 1 line, Right 2 lines"
        );
        assert_eq!(
            text(
                "ja",
                "detail.quoted",
                &[("text", "{count}"), ("count", "5")]
            ),
            "「{count}」"
        );
        assert_eq!(
            text(
                "en",
                "row.imageSize",
                &[("width", "80"), ("height", "50"), ("bytes", "96")]
            ),
            "80x50px, 96 bytes"
        );
        assert_eq!(text("zh", "row.failedWith", &[("reason", "X")]), "失败：X");
    }
}
