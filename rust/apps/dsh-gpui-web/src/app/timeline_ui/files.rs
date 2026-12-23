//! Local file boundary for rc.4 `TreeTransfer.tsx`. A selection only produces
//! review text: neither a picker nor an export submits a Timeline request.
use dsh_experimental_timeline::units::{
    u053b::{Annotation, CHECKPOINT_BYTES, OutputLanguage, Tree, app_language},
    u057b::tree_transfer::{ExportedTreeFile, export_tree},
};
use gpui::App;

use crate::platform;

type Selection = Result<Option<(String, String)>, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Read,
    Large,
    Save,
}

// Do not expose an OS path, JavaScript exception or untrusted file contents in
// a localized transfer error. Schema errors are owned by TreeTransferState.
impl Failure {
    fn message(self, language: OutputLanguage) -> String {
        use OutputLanguage::*;
        let (read, large, save) = match language {
            En => (
                "Could not read the task tree file.",
                "The task tree file exceeds 2 MiB.",
                "Could not export the task tree.",
            ),
            ZhCn => (
                "无法读取任务树文件。",
                "任务树文件超过 2 MiB。",
                "无法导出任务树。",
            ),
            Ja => (
                "タスクツリーのファイルを読み込めませんでした。",
                "タスクツリーのファイルが 2 MiB を超えています。",
                "タスクツリーをエクスポートできませんでした。",
            ),
            Es => (
                "No se pudo leer el archivo del árbol de tareas.",
                "El archivo del árbol de tareas supera los 2 MiB.",
                "No se pudo exportar el árbol de tareas.",
            ),
            Fr => (
                "Impossible de lire le fichier de l’arborescence des tâches.",
                "Le fichier de l’arborescence des tâches dépasse 2 Mio.",
                "Impossible d’exporter l’arborescence des tâches.",
            ),
            De => (
                "Die Aufgabenbaumdatei konnte nicht gelesen werden.",
                "Die Aufgabenbaumdatei ist größer als 2 MiB.",
                "Der Aufgabenbaum konnte nicht exportiert werden.",
            ),
            Ru => (
                "Не удалось прочитать файл дерева задач.",
                "Размер файла дерева задач превышает 2 МиБ.",
                "Не удалось экспортировать дерево задач.",
            ),
            Pt => (
                "Não foi possível ler o arquivo da árvore de tarefas.",
                "O arquivo da árvore de tarefas excede 2 MiB.",
                "Não foi possível exportar a árvore de tarefas.",
            ),
        };
        match self {
            Self::Read => read,
            Self::Large => large,
            Self::Save => save,
        }
        .to_owned()
    }
}

fn check_size(size: u64) -> Result<(), Failure> {
    if size > CHECKPOINT_BYTES as u64 {
        Err(Failure::Large)
    } else {
        Ok(())
    }
}

/// Match `File.text()` on both targets: strip one initial UTF-8 BOM and
/// replace malformed sequences. Also bound the resulting UTF-8 wire text.
fn decode(bytes: Vec<u8>) -> Result<String, Failure> {
    check_size(bytes.len() as u64)?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let content = String::from_utf8_lossy(bytes);
    check_size(content.len() as u64)?;
    Ok(content.into_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn read_bounded(reader: impl std::io::Read, declared: u64) -> Result<String, Failure> {
    use std::io::Read;
    check_size(declared)?;
    // Metadata isn't a bound: the file may grow after the selection. One
    // sentinel byte distinguishes a full valid checkpoint from a truncated one.
    let mut bytes = Vec::with_capacity(declared as usize + 1);
    reader
        .take(CHECKPOINT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Read)?;
    decode(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_path(path: std::path::PathBuf) -> Result<(String, String), Failure> {
    let name = path
        .file_name()
        .ok_or(Failure::Read)?
        .to_string_lossy()
        .into_owned();
    if !path.is_file() {
        return Err(Failure::Read);
    }
    let file = std::fs::File::open(&path).map_err(|_| Failure::Read)?;
    let metadata = file.metadata().map_err(|_| Failure::Read)?;
    if !metadata.is_file() {
        return Err(Failure::Read);
    }
    Ok((name, read_bounded(file, metadata.len())?))
}

#[cfg(not(target_arch = "wasm32"))]
fn selection<T>(paths: Option<Vec<T>>) -> Option<T> {
    paths.and_then(|paths| paths.into_iter().next())
}

/// Start in the button handler; the returned future owns the dialog and does
/// not keep a borrow of the window. Cancellation is distinct from read failure.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn choose(language: &str, cx: &mut App) -> impl Future<Output = Selection> + use<> {
    let language = app_language(language);
    let executor = cx.background_executor().clone();
    let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    async move {
        let paths = match picked.await {
            Ok(Ok(paths)) => paths,
            _ => return Err(Failure::Read.message(language)),
        };
        let Some(path) = selection(paths) else {
            return Ok(None);
        };
        executor
            .spawn(async move { read_path(path) })
            .await
            .map(Some)
            .map_err(|failure| failure.message(language))
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use futures::channel::oneshot;
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Event, HtmlInputElement};

    // Own both event listeners through completion or task teardown. A new
    // input each time means selecting the same file twice fires change twice.
    struct Picker {
        input: HtmlInputElement,
        listener: Closure<dyn FnMut(Event)>,
    }

    impl Drop for Picker {
        fn drop(&mut self) {
            self.input.set_onchange(None);
            let _ = self.input.remove_event_listener_with_callback(
                "cancel",
                self.listener.as_ref().unchecked_ref(),
            );
            self.input.remove();
        }
    }

    fn open() -> Result<(Picker, oneshot::Receiver<bool>), Failure> {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or(Failure::Read)?;
        let input = document
            .create_element("input")
            .map_err(|_| Failure::Read)?
            .dyn_into::<HtmlInputElement>()
            .map_err(|_| Failure::Read)?;
        input.set_type("file");
        input.set_accept(".json,application/json");
        input.set_multiple(false);
        input.set_hidden(true);
        let (send, receive) = oneshot::channel();
        let mut send = Some(send);
        let listener = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            if let Some(send) = send.take() {
                let _ = send.send(event.type_() == "change");
            }
        });
        let picker = Picker { input, listener };
        let callback = picker.listener.as_ref().unchecked_ref();
        picker.input.set_onchange(Some(callback));
        picker
            .input
            .add_event_listener_with_callback("cancel", callback)
            .map_err(|_| Failure::Read)?;
        document
            .body()
            .ok_or(Failure::Read)?
            .append_child(&picker.input)
            .map_err(|_| Failure::Read)?;
        picker.input.click();
        Ok((picker, receive))
    }

    pub(super) fn choose() -> impl Future<Output = Result<Option<(String, String)>, Failure>> {
        let opened = open(); // must run synchronously under the user's gesture
        async move {
            let (picker, result) = opened?;
            if !result.await.map_err(|_| Failure::Read)? {
                return Ok(None);
            }
            let file = picker.input.files().and_then(|files| files.get(0));
            drop(picker);
            let Some(file) = file else {
                return Ok(None);
            };
            // A browser File is an immutable Blob. Check its size before ever
            // requesting an ArrayBuffer, and check the returned length too.
            check_size(file.size() as u64)?;
            let bytes = platform::file_bytes(&file).await.ok_or(Failure::Read)?;
            Ok(Some((file.name(), decode(bytes)?)))
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn choose(language: &str, _cx: &mut App) -> impl Future<Output = Selection> + use<> {
    let language = app_language(language);
    let selection = browser::choose();
    async move { selection.await.map_err(|failure| failure.message(language)) }
}

fn payload(
    tree: &Tree,
    annotations: &[Annotation],
    session: &str,
    now: f64,
) -> Result<ExportedTreeFile, Failure> {
    export_tree(
        tree,
        annotations,
        session,
        now,
        Some(env!("DSH_PACKAGE_VERSION")),
    )
    .map_err(|_| Failure::Save)
}

/// `save_blob` owns the download location and browser object URL lifetime.
/// The browser needs user activation, and native reveal uses the foreground
/// app handle. Send only the settled result back to the caller's async task.
pub(super) fn save(
    tree: &Tree,
    annotations: &[Annotation],
    session: &str,
    language: &str,
    _cx: &mut App,
) -> impl Future<Output = Result<(), String>> + use<> {
    let saved =
        payload(tree, annotations, session, platform::date_now().floor()).and_then(|file| {
            let blob = platform::blob_from_bytes(file.content.as_bytes(), file.mime)
                .ok_or(Failure::Save)?;
            platform::save_blob(&file.filename, &blob).map_err(|_| Failure::Save)
        });
    std::future::ready(saved.map_err(|failure| failure.message(app_language(language))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_timeline::units::u053b::{AnnotationTarget, Checkpoint};

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn cancelled_or_empty_pick_has_no_replacement() {
        assert_eq!(selection::<&str>(None), None);
        assert_eq!(selection::<&str>(Some(Vec::new())), None);
        assert_eq!(selection(Some(vec!["first", "other"])), Some("first"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn rejects_oversized_metadata_without_reading_and_caps_growth() {
        use std::io::Cursor;
        let mut source = Cursor::new(vec![b' '; CHECKPOINT_BYTES + 3000]);
        assert_eq!(read_bounded(&mut source, u64::MAX), Err(Failure::Large));
        assert_eq!(source.position(), 0);
        assert_eq!(read_bounded(&mut source, 3), Err(Failure::Large));
        assert_eq!(source.position(), CHECKPOINT_BYTES as u64 + 1);
        let full = vec![b' '; CHECKPOINT_BYTES];
        assert_eq!(
            read_bounded(&full[..], CHECKPOINT_BYTES as u64)
                .unwrap()
                .len(),
            CHECKPOINT_BYTES
        );
    }

    #[test]
    fn text_decoding_counts_raw_bytes_before_removing_bom() {
        let mut bytes = b"\xef\xbb\xbf{}".to_vec();
        assert_eq!(decode(bytes.clone()).unwrap(), "{}");
        bytes.resize(CHECKPOINT_BYTES + 1, b' ');
        assert_eq!(decode(bytes), Err(Failure::Large));
        assert_eq!(decode(vec![0xff]).unwrap(), "\u{fffd}");
        assert_eq!(
            decode(vec![0xff; CHECKPOINT_BYTES / 2]),
            Err(Failure::Large)
        );
    }

    #[test]
    fn export_content_round_trips_only_the_selected_trees_discussion() {
        let tree = Tree {
            id: "selected".into(),
            title: "A/B:project".into(),
            description: String::new(),
            tasks: vec![],
            created_at: 0.,
            last_task_update: None,
        };
        let note = |id: &str| Annotation {
            id: format!("note-{id}"),
            target: AnnotationTarget::Tree { tree: id.into() },
            text: id.into(),
            created_at: 1.,
            reply: None,
            control: None,
        };
        let file = payload(
            &tree,
            &[note("selected"), note("other")],
            "fixture-session",
            1234.,
        )
        .unwrap();
        assert_eq!(file.filename, "A-B-project.timeline.json");
        assert_eq!(file.mime, "application/json");
        let read = Checkpoint::from_string(&decode(file.content.into_bytes()).unwrap()).unwrap();
        assert_eq!(read.data.title, tree.title);
        let notes = read.data.discussions.unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].text, "selected");
        let data = read.data.metadata.unwrap();
        assert_eq!(data["sourceSessionId"], "fixture-session");
        assert_eq!(data["sourceTreeId"], "selected");
        assert_eq!(data["pluginVersion"], env!("DSH_PACKAGE_VERSION"));
        assert_eq!(data["exportedAt"], "1970-01-01T00:00:01.234Z");
    }

    #[test]
    fn all_file_failures_have_eight_distinct_translations() {
        for failure in [Failure::Read, Failure::Large, Failure::Save] {
            let messages = ["en", "zh-CN", "ja", "es", "fr", "de", "ru", "pt-BR"]
                .map(|language| failure.message(app_language(language)));
            assert_eq!(
                messages
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
                8
            );
            assert_eq!(failure.message(app_language("unsupported")), messages[0]);
        }
    }
}
