//! How calls of the native computer-use tools read in a transcript: a title
//! for each tool, the application it reached, and what it typed or pressed.

pub(in crate::app) mod copy;
mod model;

use gpui::{App, Context, Global};
use serde_json::{Map, Value};

/// The last successful inventory for this GPUI connection, not the operating
/// system of the machine displaying a browser or replaying a transcript.
#[derive(Default, Clone, Copy)]
struct Provider {
    generation: u64,
    platform: Option<&'static str>,
}
impl Global for Provider {}

fn platform_of(entries: &[Value]) -> Option<&'static str> {
    entries.iter().rev().find_map(|entry| {
        if entry["enabled"] != true { return None; }
        match entry["moduleName"].as_str()? {
            "@deepseek-ai/dsh-cua-macos" => Some("macos"),
            "@deepseek-ai/dsh-cua-windows" => Some("windows"),
            _ => None,
        }
    })
}

pub(super) fn platform(cx: &App) -> Option<&'static str> {
    cx.try_global::<Provider>()?.platform
}

/// As if the Host had said that computer use is on.
#[cfg(test)]
pub(super) fn switched_on(cx: &mut App) {
    cx.set_global(Provider { platform: Some("macos"), ..Provider::default() });
}

/// Called only on Host readiness (including reconnects) and inventory changes.
/// A late or unanswered read must not replace a more recent observation.
pub(super) fn refresh_provider(cx: &mut Context<super::Hero>) {
    let mut request = cx.try_global::<Provider>().copied().unwrap_or_default();
    request.generation = request.generation.wrapping_add(1);
    cx.set_global(request);
    cx.spawn(async move |hero, cx| {
        let Ok(snapshot) = crate::transport::unary::<Value>("pluginInventory/list", serde_json::json!({})).await else { return };
        let Some(entries) = snapshot["entries"].as_array() else { return };
        let next = platform_of(entries);
        let _ = hero.update(cx, |_, cx| {
            if !cx.try_global::<Provider>().is_some_and(|current| current.generation == request.generation) {
                return;
            }
            super::app_chips::sync(next.is_some(), cx);
            if next != request.platform {
                cx.set_global(Provider { platform: next, ..request });
                cx.notify();
            }
        });
    }).detach();
}

/// Never echo marked secure inputs or credential-shaped fields in a collapsed
/// action, in a fallback argument card, or in result text mirroring the input.
fn sensitive_text(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    ["bearer ", "authorization:", "password=", "password:", "token=", "api_key=",
     "api-key:", "secret=", "\"password\":", "\"token\":", "\"apikey\":", "-----begin private key", "sk-proj-", "ghp_", "github_pat_"]
        .iter().any(|marker| lower.contains(marker))
        || lower.split_whitespace().any(|word| word.starts_with("sk-") && word.len() >= 24)
}

fn sensitive_fields(fields: &Map<String, Value>) -> bool {
    fields.iter().any(|(name, value)| {
        let field = name.to_ascii_lowercase().replace(['_', '-'], "");
        (match field.as_str() {
            "secure" | "sensitive" | "redacted" | "issecure" | "issensitive" | "ispassword" => value.as_bool() != Some(false),
            "role" | "subrole" | "type" | "inputtype" => value.as_str().is_some_and(|role| {
                matches!(role.to_ascii_lowercase().replace(['_', '-'], "").as_str(),
                    "password" | "axsecuretextfield" | "securetextfield" | "passwordfield")
            }),
            "password" | "passphrase" | "secret" | "apikey" | "authorization" | "cookie" | "token"
            | "accesstoken" | "refreshtoken" | "privatekey" | "clientsecret" | "credentials" | "passwordvalue" | "recoverycode" | "authheader" => true,
            _ => false,
        }) || sensitive(value)
    })
}

pub(super) fn sensitive(value: &Value) -> bool {
    match value {
        Value::Object(fields) => sensitive_fields(fields),
        Value::Array(items) => items.iter().any(sensitive),
        Value::String(text) => sensitive_text(text),
        _ => false,
    }
}

pub(super) fn action(args: &dsh_client_ui_tool::units::u127a::ToolArgs, locale: &str, host: Option<&str>)
    -> (String, String, &'static str, bool)
{
    let action = model::action(args, locale, host);
    (action.title, action.summary, action.glyph, action.screenshot)
}


/// Prefix of the tools, as the provider registers them.
const PREFIX: &str = "cua_driver_native__";

/// The computer-use group's glyph: rc.3's `CuaActivityIcon` cursor.
pub(super) const GLYPH: &str = "cursor-outline";

pub(super) fn owns(name: &str) -> bool {
    name == "cua" || name.starts_with(PREFIX)
}

/// rc.3 `ACTION_ICONS`: the cursor for acting on something already on screen,
/// the keyboard for entering content, the screenshot for a picture, and the
/// window for finding, opening or reading an application. Anything else takes
/// the generic Tool row's sparkle.
pub(super) fn glyph(name: &str) -> &'static str {
    match name.strip_prefix(PREFIX).unwrap_or(name) {
        "click" | "drag" | "scroll" | "move_cursor" | "gesture" | "draw" | "invoke_menu" => "cursor-outline",
        "type_text" | "press_key" | "hotkey" | "set_value" => "keyboard-outline",
        "zoom" | "screenshot" | "closeup" => "screenshot-outline",
        "list_apps" | "launch_app" | "list_windows" | "get_window_state" | "bring_to_front" => {
            "window-outline"
        }
        _ => "sparkle",
    }
}

/// The row title of a computer-use tool.
pub(super) fn title(name: &str, locale: &str) -> Option<&'static str> {
    let tool = name.strip_prefix(PREFIX)?;
    Some(copy(locale, if known(tool) { tool } else { "other" }))
}

fn known(tool: &str) -> bool {
    COPY.iter().any(|(_, key, _)| *key == tool)
}

/// The application, and the part of the arguments that tells calls apart.
/// `meta` is the result's presentation metadata. Without a `locale` the steps
/// of `run_steps` show only what they typed, pressed or aimed at.
pub(super) fn summary(
    name: &str,
    args: Option<&Map<String, Value>>,
    meta: Option<&Value>,
    locale: Option<&str>,
) -> String {
    let tool = name.strip_prefix(PREFIX).unwrap_or(name);
    if args.is_some_and(sensitive_fields) || meta.is_some_and(sensitive) {
        return String::new();
    }
    if name == "cua" {
        return args.and_then(|fields| fields.get("method")?.as_str()).unwrap_or_default().to_owned();
    }
    let application = meta
        .and_then(|meta| meta.get("application")?.as_str())
        .or_else(|| args?.get("app")?.as_str().filter(|app| !app.trim().is_empty()))
        .map(|app| app.rsplit('/').next().unwrap_or(app).trim_end_matches(".app").to_owned());
    let detail = match tool {
        "run_steps" => args.and_then(|args| args.get("steps")?.as_array()).map(|steps| {
            let lines = steps.iter().map(|step| step_line(step, locale)).filter(|line| !line.is_empty());
            lines.collect::<Vec<_>>().join(", ")
        }),
        _ => args.and_then(|args| detail(tool, args)),
    };
    application
        .into_iter()
        .chain(detail.filter(|detail| !detail.is_empty()))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// One step of several: the action, and what it typed, pressed or aimed at.
fn step_line(step: &Value, locale: Option<&str>) -> String {
    let tool = step["tool"].as_str();
    let args = step["args"].as_object();
    let aim = |part: &Value| ["name", "text"].iter().find_map(|key| part[key].as_str().map(str::to_owned));
    let detail = match tool {
        Some(tool) => args.and_then(|args| detail(tool, args)).or_else(|| aim(&step["args"])),
        None => aim(&step["wait_for"]).or_else(|| aim(&step["expect"])),
    }
    .unwrap_or_default();
    let Some(locale) = locale else { return detail };
    let title = copy(locale, tool.map_or("wait", |tool| if known(tool) { tool } else { "other" }));
    if detail.is_empty() { title.to_owned() } else { format!("{title} “{detail}”") }
}

/// The part of one action's arguments that tells it from others.
fn detail(tool: &str, args: &Map<String, Value>) -> Option<String> {
    let text = |key: &str| args.get(key)?.as_str().filter(|text| !text.trim().is_empty());
    let list = |key: &str| -> Vec<&str> {
        args.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect()
    };
    match tool {
        "type_text" => text("text").map(|text| text.split_whitespace().collect::<Vec<_>>().join(" ")),
        "set_value" => text("value").map(str::to_owned),
        "get_window_state" => text("query").map(str::to_owned),
        "press_key" => text("key").map(|key| keys(list("modifiers").into_iter().chain([key]))),
        "hotkey" => Some(keys(list("keys"))),
        "invoke_menu" => Some(list("path").join(" › ")),
        _ => None,
    }
}

/// A key combination as macOS menus write it.
fn keys<'a>(keys: impl IntoIterator<Item = &'a str>) -> String {
    keys.into_iter()
        .map(|key| match key.to_ascii_lowercase().as_str() {
            "cmd" | "command" => "⌘".to_owned(),
            "shift" => "⇧".to_owned(),
            "option" | "alt" => "⌥".to_owned(),
            "ctrl" | "control" => "⌃".to_owned(),
            "left" => "←".to_owned(),
            "right" => "→".to_owned(),
            "up" => "↑".to_owned(),
            "down" => "↓".to_owned(),
            _ => {
                let mut letters = key.chars();
                letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
            }
        })
        .collect()
}

/// The group title while a computer-use call runs, or once it ended.
pub(super) fn group_title(locale: &str, done: bool) -> &'static str {
    copy(locale, if done { "done" } else { "running" })
}

fn copy(locale: &str, key: &str) -> &'static str {
    let find = |locale: &str| {
        COPY.iter().find(|row| row.0 == locale && row.1 == key).map(|row| row.2)
    };
    find(locale).or_else(|| find("en")).unwrap_or_default()
}

const COPY: &[(&str, &str, &str)] = &[
    ("en", "running", "Using the computer"),
    ("en", "done", "Used the computer"),
    ("en", "other", "Computer use"),
    ("en", "wait", "Wait"),
    ("en", "list_apps", "List applications"),
    ("en", "launch_app", "Open application"),
    ("en", "list_windows", "List windows"),
    ("en", "get_window_state", "Read window"),
    ("en", "run_steps", "Run actions"),
    ("en", "click", "Click"),
    ("en", "drag", "Drag"),
    ("en", "scroll", "Scroll"),
    ("en", "type_text", "Type text"),
    ("en", "press_key", "Press key"),
    ("en", "hotkey", "Press shortcut"),
    ("en", "set_value", "Set value"),
    ("en", "invoke_menu", "Choose menu item"),
    ("en", "bring_to_front", "Bring to front"),
    ("en", "zoom", "Zoom in"),
    ("en", "draw", "Draw"),
    ("en", "closeup", "Look closely"),
    ("zh", "running", "正在操作电脑"),
    ("zh", "done", "已操作电脑"),
    ("zh", "other", "操作电脑"),
    ("zh", "wait", "等待"),
    ("zh", "list_apps", "列出应用"),
    ("zh", "launch_app", "打开应用"),
    ("zh", "list_windows", "列出窗口"),
    ("zh", "get_window_state", "读取窗口"),
    ("zh", "run_steps", "执行多个操作"),
    ("zh", "click", "点击"),
    ("zh", "drag", "拖动"),
    ("zh", "scroll", "滚动"),
    ("zh", "type_text", "输入文字"),
    ("zh", "press_key", "按键"),
    ("zh", "hotkey", "按快捷键"),
    ("zh", "set_value", "设置值"),
    ("zh", "invoke_menu", "选择菜单项"),
    ("zh", "bring_to_front", "切到前台"),
    ("zh", "zoom", "放大查看"),
    ("zh", "draw", "绘画"),
    ("zh", "closeup", "仔细查看"),
    ("ja", "running", "コンピューターを操作中"),
    ("ja", "done", "コンピューターを操作しました"),
    ("ja", "other", "コンピューターを操作"),
    ("ja", "wait", "待機"),
    ("ja", "list_apps", "アプリを一覧表示"),
    ("ja", "launch_app", "アプリを開く"),
    ("ja", "list_windows", "ウィンドウを一覧表示"),
    ("ja", "get_window_state", "ウィンドウを読み取る"),
    ("ja", "run_steps", "操作をまとめて実行"),
    ("ja", "click", "クリック"),
    ("ja", "drag", "ドラッグ"),
    ("ja", "scroll", "スクロール"),
    ("ja", "type_text", "テキストを入力"),
    ("ja", "press_key", "キーを押す"),
    ("ja", "hotkey", "ショートカットを押す"),
    ("ja", "set_value", "値を設定"),
    ("ja", "invoke_menu", "メニュー項目を選択"),
    ("ja", "bring_to_front", "最前面に表示"),
    ("ja", "zoom", "拡大"),
    ("ja", "draw", "描画"),
    ("ja", "closeup", "細部を確認"),
    ("es", "running", "Usando la computadora"),
    ("es", "done", "Se usó la computadora"),
    ("es", "other", "Uso de la computadora"),
    ("es", "wait", "Esperar"),
    ("es", "list_apps", "Listar aplicaciones"),
    ("es", "launch_app", "Abrir aplicación"),
    ("es", "list_windows", "Listar ventanas"),
    ("es", "get_window_state", "Leer ventana"),
    ("es", "run_steps", "Ejecutar acciones"),
    ("es", "click", "Hacer clic"),
    ("es", "drag", "Arrastrar"),
    ("es", "scroll", "Desplazar"),
    ("es", "type_text", "Escribir texto"),
    ("es", "press_key", "Pulsar tecla"),
    ("es", "hotkey", "Pulsar atajo"),
    ("es", "set_value", "Establecer valor"),
    ("es", "invoke_menu", "Elegir elemento del menú"),
    ("es", "bring_to_front", "Traer al frente"),
    ("es", "zoom", "Ampliar"),
    ("es", "draw", "Dibujar"),
    ("es", "closeup", "Mirar de cerca"),
    ("fr", "running", "Utilisation de l’ordinateur"),
    ("fr", "done", "Ordinateur utilisé"),
    ("fr", "other", "Utilisation de l’ordinateur"),
    ("fr", "wait", "Attendre"),
    ("fr", "list_apps", "Lister les applications"),
    ("fr", "launch_app", "Ouvrir l’application"),
    ("fr", "list_windows", "Lister les fenêtres"),
    ("fr", "get_window_state", "Lire la fenêtre"),
    ("fr", "run_steps", "Exécuter des actions"),
    ("fr", "click", "Cliquer"),
    ("fr", "drag", "Glisser"),
    ("fr", "scroll", "Faire défiler"),
    ("fr", "type_text", "Saisir du texte"),
    ("fr", "press_key", "Appuyer sur une touche"),
    ("fr", "hotkey", "Utiliser un raccourci"),
    ("fr", "set_value", "Définir la valeur"),
    ("fr", "invoke_menu", "Choisir un élément de menu"),
    ("fr", "bring_to_front", "Mettre au premier plan"),
    ("fr", "zoom", "Agrandir"),
    ("fr", "draw", "Dessiner"),
    ("fr", "closeup", "Regarder de près"),
    ("de", "running", "Computer wird bedient"),
    ("de", "done", "Computer bedient"),
    ("de", "other", "Computer bedienen"),
    ("de", "wait", "Warten"),
    ("de", "list_apps", "Apps auflisten"),
    ("de", "launch_app", "App öffnen"),
    ("de", "list_windows", "Fenster auflisten"),
    ("de", "get_window_state", "Fenster lesen"),
    ("de", "run_steps", "Aktionen ausführen"),
    ("de", "click", "Klicken"),
    ("de", "drag", "Ziehen"),
    ("de", "scroll", "Scrollen"),
    ("de", "type_text", "Text eingeben"),
    ("de", "press_key", "Taste drücken"),
    ("de", "hotkey", "Tastenkürzel drücken"),
    ("de", "set_value", "Wert festlegen"),
    ("de", "invoke_menu", "Menüeintrag wählen"),
    ("de", "bring_to_front", "In den Vordergrund holen"),
    ("de", "zoom", "Vergrößern"),
    ("de", "draw", "Zeichnen"),
    ("de", "closeup", "Genau ansehen"),
    ("ru", "running", "Работа с компьютером"),
    ("ru", "done", "Работа с компьютером завершена"),
    ("ru", "other", "Работа с компьютером"),
    ("ru", "wait", "Ждать"),
    ("ru", "list_apps", "Список приложений"),
    ("ru", "launch_app", "Открыть приложение"),
    ("ru", "list_windows", "Список окон"),
    ("ru", "get_window_state", "Прочитать окно"),
    ("ru", "run_steps", "Выполнить действия"),
    ("ru", "click", "Нажать"),
    ("ru", "drag", "Перетащить"),
    ("ru", "scroll", "Прокрутить"),
    ("ru", "type_text", "Ввести текст"),
    ("ru", "press_key", "Нажать клавишу"),
    ("ru", "hotkey", "Нажать сочетание клавиш"),
    ("ru", "set_value", "Задать значение"),
    ("ru", "invoke_menu", "Выбрать пункт меню"),
    ("ru", "bring_to_front", "Вывести на передний план"),
    ("ru", "zoom", "Увеличить"),
    ("ru", "draw", "Рисовать"),
    ("ru", "closeup", "Рассмотреть вблизи"),
    ("pt", "running", "Usando o computador"),
    ("pt", "done", "Computador usado"),
    ("pt", "other", "Uso do computador"),
    ("pt", "wait", "Aguardar"),
    ("pt", "list_apps", "Listar aplicativos"),
    ("pt", "launch_app", "Abrir aplicativo"),
    ("pt", "list_windows", "Listar janelas"),
    ("pt", "get_window_state", "Ler janela"),
    ("pt", "run_steps", "Executar ações"),
    ("pt", "click", "Clicar"),
    ("pt", "drag", "Arrastar"),
    ("pt", "scroll", "Rolar"),
    ("pt", "type_text", "Digitar texto"),
    ("pt", "press_key", "Pressionar tecla"),
    ("pt", "hotkey", "Pressionar atalho"),
    ("pt", "set_value", "Definir valor"),
    ("pt", "invoke_menu", "Escolher item de menu"),
    ("pt", "bring_to_front", "Trazer para a frente"),
    ("pt", "zoom", "Ampliar"),
    ("pt", "draw", "Desenhar"),
    ("pt", "closeup", "Ver de perto"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(tool: &str, args: Value, meta: Value) -> String {
        summary(&format!("{PREFIX}{tool}"), args.as_object(), Some(&meta), Some("en"))
    }

    #[test]
    fn last_enabled_native_provider_controls_notation() {
        let entries = serde_json::json!([
            {"moduleName":"@deepseek-ai/dsh-cua-windows","enabled":true},
            {"moduleName":"@deepseek-ai/dsh-cua-macos","enabled":true},
            {"moduleName":"@deepseek-ai/dsh-cua-windows","enabled":false},
            {"moduleName":"unrelated/dsh-cua-windows","enabled":true},
        ]);
        let rows = entries.as_array().unwrap();
        assert_eq!(platform_of(rows), Some("macos"));
        assert_eq!(platform_of(&rows[..1]), Some("windows"));
        assert_eq!(platform_of(&rows[2..]), None);
    }

    #[test]
    fn every_language_titles_every_tool() {
        let keys = |locale: &str| -> Vec<&str> {
            COPY.iter().filter(|row| row.0 == locale).map(|row| row.1).collect()
        };
        for locale in ["zh", "ja", "es", "fr", "de", "ru", "pt"] {
            assert_eq!(keys(locale), keys("en"), "{locale}");
        }
        assert_eq!(title("cua_driver_native__click", "en"), Some("Click"));
        assert_eq!(title("cua_driver_native__later_tool", "en"), Some("Computer use"));
        assert_eq!(title("bash", "en"), None);
    }

    #[test]
    fn a_row_names_the_application_and_what_was_entered() {
        let notes = json!({ "application": "Notes" });
        assert_eq!(line("click", json!({ "pid": 1, "element_token": "s1:2" }), notes.clone()), "Notes");
        assert_eq!(line("type_text", json!({ "text": "Buy\nmilk" }), notes.clone()), "Notes · Buy milk");
        assert_eq!(line("hotkey", json!({ "keys": ["cmd", "shift", "s"] }), notes.clone()), "Notes · ⌘⇧S");
        assert_eq!(line("press_key", json!({ "key": "return", "modifiers": ["option"] }), notes.clone()), "Notes · ⌥Return");
        assert_eq!(line("invoke_menu", json!({ "path": ["File", "Save As…"] }), notes), "Notes · File › Save As…");
        let paint = json!({ "application": "Photoshop" });
        let strokes = json!({ "pid": 1, "strokes": [{ "points": [[1, 2], [3, 4]] }, { "keys": ["b"] }] });
        assert_eq!(line("draw", strokes, paint), "Photoshop");
        assert_eq!(title("cua_driver_native__draw", "de"), Some("Zeichnen"));
        // Before the result arrives, only the arguments are known.
        assert_eq!(line("launch_app", json!({ "app": "/Applications/Maps.app" }), Value::Null), "Maps");
        assert_eq!(line("click", json!({ "pid": 1 }), Value::Null), "");
    }

    #[test]
    fn a_row_of_several_actions_lists_them() {
        let steps = json!({ "app": "Notes", "steps": [
            { "tool": "click", "args": { "role": "button", "name": "New note" } },
            { "tool": "click", "args": { "element_token": "s1:2" } },
            { "tool": "type_text", "args": { "text": "Buy\nmilk" } },
            { "tool": "hotkey", "args": { "keys": ["cmd", "s"] } },
            { "wait_for": { "text": "Saved" } },
        ] });
        assert_eq!(
            line("run_steps", steps.clone(), Value::Null),
            "Notes · Click “New note”, Click, Type text “Buy milk”, Press shortcut “⌘S”, Wait “Saved”",
        );
        assert_eq!(
            summary("cua_driver_native__run_steps", steps.as_object(), None, None),
            "Notes · New note, Buy milk, ⌘S, Saved",
        );
        // While the arguments stream, a step can still be empty.
        assert_eq!(line("run_steps", json!({ "steps": [{}] }), Value::Null), "Wait");
    }
}
