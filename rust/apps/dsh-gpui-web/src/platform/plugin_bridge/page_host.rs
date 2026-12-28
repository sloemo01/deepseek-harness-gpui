//! What the application does for the page of the plugins, in place of the
//! original's desktop shell: for the original's page once that owns the window,
//! and for the boxes of plugins in the native one.

use std::path::PathBuf;
use std::time::Duration;

use dsh_client_ui_sidebar_browser::units::u169b::webkit::{
    Dialog, DialogWords, PickerWords, Request, Shell, choose_files, discard_dragged_files,
};
use dsh_ui_prelude::Localize as _;
use dsh_ui_prelude::locale::{Catalog, Locale};

type Copy = &'static [(Locale, &'static str)];

const ASKED_FILES: Copy = &[
    (Locale::En, "Suggested files"),
    (Locale::Zh, "建议的文件"),
    (Locale::Ja, "推奨されるファイル"),
    (Locale::Es, "Archivos sugeridos"),
    (Locale::Fr, "Fichiers suggérés"),
    (Locale::De, "Vorgeschlagene Dateien"),
    (Locale::Ru, "Подходящие файлы"),
    (Locale::Pt, "Arquivos sugeridos"),
];
const ANY_FILE: Copy = &[
    (Locale::En, "All files"),
    (Locale::Zh, "所有文件"),
    (Locale::Ja, "すべてのファイル"),
    (Locale::Es, "Todos los archivos"),
    (Locale::Fr, "Tous les fichiers"),
    (Locale::De, "Alle Dateien"),
    (Locale::Ru, "Все файлы"),
    (Locale::Pt, "Todos os arquivos"),
];

/// Most panels that wait for the one on screen; a page can ask for any number.
const PANELS: usize = 8;

const PAGE_SAYS: Copy = &[
    (Locale::En, "The page says"),
    (Locale::Zh, "页面消息"),
    (Locale::Ja, "ページからのメッセージ"),
    (Locale::Es, "La página dice"),
    (Locale::Fr, "Message de la page"),
    (Locale::De, "Meldung der Seite"),
    (Locale::Ru, "Сообщение страницы"),
    (Locale::Pt, "A página diz"),
];
const SILENCE: Copy = &[
    (Locale::En, "Don't show more messages from this page"),
    (Locale::Zh, "不再显示此页面的消息"),
    (Locale::Ja, "このページのメッセージを今後表示しない"),
    (Locale::Es, "No mostrar más mensajes de esta página"),
    (Locale::Fr, "Ne plus afficher les messages de cette page"),
    (Locale::De, "Keine weiteren Meldungen dieser Seite anzeigen"),
    (Locale::Ru, "Больше не показывать сообщения этой страницы"),
    (Locale::Pt, "Não mostrar mais mensagens desta página"),
];

fn words(copy: Copy, cx: &gpui::App) -> String {
    let locale = cx.global::<Catalog>().locale();
    let find = |locale| copy.iter().find(|(of, _)| *of == locale).map(|(_, text)| *text);
    find(locale).or_else(|| find(Locale::En)).unwrap_or_default().to_owned()
}

pub(super) fn shell(full: bool, cx: &mut gpui::App) -> Shell {
    static CLEANS: std::sync::Once = std::sync::Once::new();
    CLEANS.call_once(|| {
        cx.on_app_quit(|_| {
            discard_dragged_files();
            async {}
        })
        .detach();
    });
    let (requests, asked) = async_channel::unbounded();
    let (panels, waiting) = async_channel::bounded(PANELS);
    cx.spawn(async move |cx| {
        while let Ok(request) = asked.recv().await {
            match request {
                Request::Open(address) => crate::platform::open_url(&address),
                Request::Note(text) => log::warn!("plugin bridge: {text}"),
                Request::Ask(dialog) => ask(dialog, cx),
                panel => {
                    if panels.try_send(panel).is_err() {
                        log::warn!("plugin bridge: the page asked for more file panels than fit");
                    }
                }
            }
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(panel) = waiting.recv().await {
            show(panel, cx).await;
        }
    })
    .detach();
    // The original's page waits behind the window until it can own it.
    Shell { owns: super::full_client_active, serves: if full { super::full_client_active } else { || true }, requests }
}

/// How often a page that waits for the person counts as answering.
const WAITING: Duration = Duration::from_secs(2);

/// Puts a question of the page to the person. The page cannot answer the window
/// meanwhile, which is no sign that it is stuck.
fn ask(dialog: Dialog, cx: &mut gpui::AsyncApp) {
    let Ok(words) = cx.update(|cx| DialogWords {
        title: words(PAGE_SAYS, cx),
        ok: cx.t("common", "ok").to_string(),
        cancel: cx.t("common", "cancel").to_string(),
        silence: words(SILENCE, cx),
    }) else {
        return;
    };
    // Outside the update: the sheet makes AppKit call the window.
    let open = dialog.show(&words);
    cx.spawn(async move |cx| {
        while !open.is_closed() {
            super::full_page::answered(crate::platform::date_now());
            cx.background_executor().timer(WAITING).await;
        }
    })
    .detach();
}

/// One panel, until it closes. A request let go of tells the page that nothing
/// was chosen.
async fn show(panel: Request, cx: &mut gpui::AsyncApp) {
    match panel {
        Request::Pick { multiple, folders: false, endings, reply } if !endings.is_empty() => {
            let Ok(words) = cx.update(|cx| PickerWords { asked: words(ASKED_FILES, cx), any: words(ANY_FILE, cx) }) else { return };
            if let Ok(paths) = choose_files(multiple, &endings, &words).recv().await {
                reply.answer(&paths);
            }
        }
        Request::Pick { multiple, folders, reply, .. } => {
            let options = gpui::PathPromptOptions { files: !folders, directories: folders, multiple, prompt: None };
            let Ok(chosen) = cx.update(|cx| cx.prompt_for_paths(options)) else { return };
            if let Ok(Ok(Some(paths))) = chosen.await {
                reply.answer(&paths);
            }
        }
        Request::Save { name, reply } => {
            let folder = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Downloads");
            let Ok(chosen) = cx.update(|cx| cx.prompt_for_new_path(&folder, Some(&name))) else { return };
            if let Ok(Ok(Some(path))) = chosen.await {
                reply.answer(&path);
            }
        }
        Request::Open(_) | Request::Note(_) | Request::Ask(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panels_speak_every_language() {
        for copy in [ASKED_FILES, ANY_FILE, PAGE_SAYS, SILENCE] {
            for locale in Locale::ALL {
                assert!(copy.iter().any(|(of, text)| *of == locale && !text.is_empty()), "{locale:?}");
            }
        }
    }
}
