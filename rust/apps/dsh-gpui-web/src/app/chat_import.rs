//! General > Data management. Only a positive owner limits read offers an
//! import. The dialog owns interaction; the Host owns all Session writes.

use dsh_experimental_deepseek_chat_import::units::u071c::{
    DeepseekChatImportLimits as Limits, DeepseekChatImportOutcome as Outcome, ImportCopy,
    ImportDialogView, ImportFile, ImportOutcomeReason, ImportUiAction, ImportWorkspace,
    UploadAnswer, UploadCancellation, UploadProgress, outcome_from_upload_answer,
    preflight_rejection, unknown_outcome, failure_text, DialogState,
};
use dsh_ui_prelude::{ActiveTheme, Catalog, locale::ns, metrics::radius};
use futures::{StreamExt, channel::{mpsc, oneshot}};
use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

const LIMITS: &str = "deepseekChatImport/limits";

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
struct Archive {
    file: std::sync::Arc<std::fs::File>,
    modified: Option<std::time::SystemTime>,
    metadata: ImportFile,
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
struct Archive {
    file: web_sys::File,
    metadata: ImportFile,
}

/// Probe once per General visit. An unavailable result (including a transport
/// failure) is not a permanent permission decision or a reason to poll on paint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Access {
    #[default]
    Unchecked,
    Checking,
    Unavailable,
    Ready,
    Opening,
}

#[derive(Default)]
pub(super) struct ChatImport {
    pub(super) dialog: Option<Entity<ImportDialogView>>,
    access: Access,
    archive: Option<Archive>,
    operation: Option<UploadCancellation>,
    revision: u64,
}

impl Drop for ChatImport {
    fn drop(&mut self) {
        if let Some(operation) = self.operation.take() { operation.cancel(); }
    }
}

impl ChatImport {
    pub(super) fn leave_general(&mut self) {
        if self.access != Access::Unchecked { self.reset(); }
    }

    pub(super) fn reset(&mut self) {
        self.close();
        self.access = Access::Unchecked;
    }

    fn start_limits(&mut self, active: bool, request: Access) -> Option<u64> {
        if !active || self.dialog.is_some() || !matches!((self.access, request),
            (Access::Unchecked, Access::Checking) | (Access::Ready, Access::Opening)) {
            return None;
        }
        self.access = request;
        self.revision += 1;
        Some(self.revision)
    }

    fn live(&self, active: bool, revision: u64) -> bool {
        active && self.revision == revision
    }

    fn finish_limits(&mut self, active: bool, revision: u64, allowed: bool) -> bool {
        if !self.live(active, revision) || !matches!(self.access, Access::Checking | Access::Opening) {
            return false;
        }
        self.access = if allowed { Access::Ready } else { Access::Unavailable };
        true
    }

    fn close(&mut self) {
        if let Some(operation) = self.operation.take() { operation.cancel(); }
        self.revision += 1;
        self.dialog = None;
        self.archive = None;
    }
}

fn zip(name: &str, mime: &str) -> bool {
    matches!(mime, "application/zip" | "application/x-zip-compressed") || name.to_ascii_lowercase().ends_with(".zip")
}

#[cfg(not(target_arch = "wasm32"))]
fn select_archive(path: std::path::PathBuf) -> Option<Archive> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    if !zip(&name, "") || !path.metadata().ok()?.is_file() { return None; }
    // Keep a handle to the file the user chose, not a pathname that might
    // resolve to different bytes by the time Import is pressed.
    let file = std::fs::File::open(path).ok()?;
    let stat = file.metadata().ok()?;
    if !stat.is_file() { return None; }
    Some(Archive { file: file.into(), modified: stat.modified().ok(), metadata: ImportFile { name, size: stat.len() } })
}

impl Hero {
    pub(super) fn chat_import_action(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let active = self.settings.general_active();
        if let Some(revision) = self.chat_import.start_limits(active, Access::Checking) {
            cx.spawn_in(window, async move |hero, cx| {
                // The section may have changed between scheduling and polling.
                if !hero.update_in(cx, |hero, _, _| hero.import_live(revision)).unwrap_or(false) { return; }
                let allowed = transport::unary::<Limits>(LIMITS, json!({})).await.is_ok();
                let _ = hero.update_in(cx, |hero, _, cx| {
                    if hero.chat_import.finish_limits(hero.settings.general_active(), revision, allowed) {
                        cx.notify();
                    }
                });
            }).detach();
        }
        if !active || !matches!(self.chat_import.access, Access::Ready | Access::Opening) { return None; }
        let p = cx.theme().palette;
        let copy = ImportCopy::new(cx.global::<Catalog>().locale().code());
        Some(div().flex().items_center().gap(px(24.0)).py(px(16.0)).flex_none()
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.0))
                .child(div().text_size(px(14.0)).line_height(px(20.0)).child(copy.t("settings.title")))
                .child(div().text_size(px(12.0)).line_height(px(18.0)).text_color(p.alias_label_secondary).child(copy.t("settings.description"))))
            .child(div().id("deepseek-chat-import-trigger").flex_none().flex().items_center().justify_center()
                .min_w(px(58.0)).h(px(36.0)).px(px(14.0)).rounded(px(radius::MD)).text_size(px(14.0))
                .bg(p.alias_bg_module_platform).hover(move |s| s.bg(p.alias_interactive_bg_hover)).cursor_pointer()
                .when(self.chat_import.access == Access::Opening, |button| button.opacity(0.5))
                .on_click(cx.listener(|hero, _, window, cx| hero.open_chat_import(window, cx)))
                .child(copy.t("settings.action"))).into_any_element())
    }

    fn import_live(&self, revision: u64) -> bool {
        self.chat_import.live(self.settings.general_active(), revision)
    }

    fn open_chat_import(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(revision) = self.chat_import.start_limits(self.settings.general_active(), Access::Opening) else { return; };
        cx.notify();
        cx.spawn_in(window, async move |hero, cx| {
            if !hero.update_in(cx, |hero, _, _| hero.import_live(revision)).unwrap_or(false) { return; }
            let limits = transport::unary::<Limits>(LIMITS, json!({})).await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                if !hero.chat_import.finish_limits(hero.settings.general_active(), revision, limits.is_ok()) { return; }
                cx.notify();
                let catalog = cx.global::<Catalog>();
                let copy = ImportCopy::new(catalog.locale().code());
                let Ok(limits) = limits else {
                    let text = copy.t_with("error.request-failed", &[("message", &catalog.t(ns::COMMON, "load.failed"))]);
                    hero.show_warning_toast(text.into(), window, cx);
                    return;
                };
                let default = catalog.t(ns::COMMON, "workspace.defaultName").to_string();
                let workspaces = hero.workspaces.iter().map(|workspace| ImportWorkspace {
                    workspace_id: workspace.workspace_id.clone(), title: workspace.display_title(&default),
                    path: workspace.path.clone(), session_ids: workspace.session_ids.clone(),
                }).collect();
                let dialog = cx.new(|cx| {
                    let mut view = ImportDialogView::new(workspaces, hero.turn.session.as_deref(), copy.language(), cx);
                    view.max_sessions = limits.max_sessions;
                    view.account_offered = limits.account;
                    view.account_selected = limits.account;
                    view
                });
                let account = hero.account.ui.clone();
                let sync = |view: &mut ImportDialogView, account: Entity<dsh_client_ui_settings_account::units::u152b::AccountUi>, cx: &mut Context<ImportDialogView>| {
                    if !view.account_offered || view.model.running() { return; }
                    let ui = account.read(cx);
                    view.signed_in = ui.signed_in();
                    let profile = ui.profile().filter(|_| view.signed_in);
                    view.account_name = profile.and_then(|p| p.name.as_ref()).map(ToString::to_string);
                    view.contact = profile.and_then(|p| p.contact.as_ref()).map(ToString::to_string);
                    cx.notify();
                };
                dialog.update(cx, |view, cx| {
                    sync(view, account.clone(), cx);
                    cx.observe(&account, sync).detach();
                });
                cx.subscribe_in(&dialog, window, |hero, sender, event: &ImportUiAction, window, cx| {
                    if !hero.settings.general_active() || hero.chat_import.dialog.as_ref() != Some(sender) { return; }
                    match event {
                        ImportUiAction::CloseDialog => hero.chat_import.close(),
                        ImportUiAction::SignIn => {
                            hero.chat_import.close();
                            hero.close_settings(window, cx);
                            hero.open_sign_in(cx);
                        }
                        ImportUiAction::ChooseFile => hero.choose_import_file(window, cx),
                        ImportUiAction::Drop(path) => {
                            #[cfg(not(target_arch = "wasm32"))]
                            hero.read_import_path(path.clone(), window, cx);
                            #[cfg(target_arch = "wasm32")]
                            let _ = path;
                        }
                        ImportUiAction::Submit { file, workspace } => hero.begin_chat_import(file.clone(), workspace.clone(), window, cx),
                        ImportUiAction::PickWorkspace { .. } | ImportUiAction::PickerOpen(_) => {}
                    }
                    cx.notify();
                }).detach();
                hero.chat_import.dialog = Some(dialog);
            });
        }).detach();
    }

    pub(super) fn chat_import_dialog(&self) -> Option<AnyElement> {
        if !self.settings.general_active() { return None; }
        self.chat_import.dialog.clone().map(|dialog| gpui::deferred(div().absolute().inset_0().child(dialog)).with_priority(3).into_any_element())
    }

    fn adopt_import_file(&mut self, revision: u64, archive: Option<Archive>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.import_live(revision) || self.chat_import.operation.is_some() { return; }
        let Some(dialog) = self.chat_import.dialog.clone() else { return; };
        let view = dialog.read(cx);
        if view.account_selected || !matches!(view.model.state, DialogState::Editing { .. }) { return; }
        if let Some(archive) = archive {
            dialog.update(cx, |view, cx| view.set_file(archive.metadata.clone(), cx));
            self.chat_import.archive = Some(archive);
        } else {
            // A rejected replacement never displaces the previously chosen ZIP.
            let message = view.copy.t("error.unreadable-archive");
            self.show_warning_toast(message.into(), window, cx);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_import_path(&mut self, path: std::path::PathBuf, window: &Window, cx: &mut Context<Self>) {
        self.chat_import.revision += 1;
        let revision = self.chat_import.revision;
        let reading = cx.background_executor().spawn(async move { select_archive(path) });
        cx.spawn_in(window, async move |hero, cx| {
            let file = reading.await;
            let _ = hero.update_in(cx, |hero, window, cx| hero.adopt_import_file(revision, file, window, cx));
        }).detach();
    }

    fn choose_import_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat_import.revision += 1;
        let revision = self.chat_import.revision;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pick = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
            cx.spawn_in(window, async move |hero, cx| {
                let paths = pick.await;
                let _ = hero.update_in(cx, |hero, window, cx| {
                    if !hero.import_live(revision) { return; }
                    match paths {
                        Ok(Ok(Some(paths))) => if let Some(path) = paths.into_iter().next() { hero.read_import_path(path, window, cx); },
                        Ok(Ok(None)) => {},
                        _ => hero.adopt_import_file(revision, None, window, cx),
                    }
                });
            }).detach();
        }
        #[cfg(target_arch = "wasm32")]
        {
            let Ok(pick) = crate::platform::pick_files(cx) else { return self.adopt_import_file(revision, None, window, cx); };
            cx.spawn_in(window, async move |hero, cx| {
                let Some(file) = pick.await.into_iter().next() else { return; };
                let archive = zip(&file.name(), &file.type_()).then(|| Archive { metadata: ImportFile { name: file.name(), size: file.size() as u64 }, file });
                let _ = hero.update_in(cx, |hero, window, cx| hero.adopt_import_file(revision, archive, window, cx));
            }).detach();
        }
    }

    fn begin_chat_import(&mut self, selected: Option<ImportFile>, workspace: ImportWorkspace, window: &Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.chat_import.dialog.clone() else { return; };
        if self.chat_import.operation.is_some() { return; }
        let archive = self.chat_import.archive.clone();
        let account = selected.is_none();
        let signed_in = self.account.ui.read(cx).signed_in() && dialog.read(cx).account_offered;
        let mut client = super::account::client_metadata();
        client["locale"] = json!(cx.global::<Catalog>().locale().code());
        let cancel = UploadCancellation::default();
        self.chat_import.operation = Some(cancel.clone());
        self.chat_import.revision += 1;
        let revision = self.chat_import.revision;
        if account { dialog.update(cx, |view,cx| view.set_progress(UploadProgress::Requesting, cx)); }
        let (progress, mut updates) = mpsc::channel(8);
        cx.spawn_in(window, async move |hero, cx| {
            while let Some(step) = updates.next().await {
                let _ = hero.update_in(cx, |hero, _, cx| {
                    if hero.import_live(revision) {
                        if let Some(dialog) = &hero.chat_import.dialog {
                            dialog.update(cx, |view, cx| view.set_progress(step, cx));
                        }
                    }
                });
            }
        }).detach();
        cx.spawn_in(window, async move |hero, cx| {
            if !hero.update_in(cx, |hero, _, _| hero.import_live(revision)).unwrap_or(false) { return; }
            let mut attempted = false;
            let outcome = async {
                let limits = match transport::unary::<Limits>(LIMITS, json!({})).await {
                    Err(_) => return refused(ImportOutcomeReason::Unknown), Ok(limits) => limits,
                };
                if cancel.is_cancelled() || !hero.update_in(cx, |hero, _, _| hero.import_live(revision)).unwrap_or(false) {
                    return unknown_outcome("cancelled");
                }
                let archive = if let Some(selected) = selected {
                    let Some(file) = archive.filter(|file| file.metadata == selected) else { return refused(ImportOutcomeReason::UnreadableArchive); };
                    if let Some(error) = preflight_rejection(selected.size, limits.max_upload_bytes) { return error; }
                    Some(file)
                } else {
                    if !signed_in || !limits.account { return refused(ImportOutcomeReason::SignedOut); }
                    None
                };
                let (tx, rx) = oneshot::channel();
                let id = workspace.workspace_id.clone();
                attempted = transport::spawn_background(async move {
                    let answer = request_import(archive, client, id, progress, cancel).await;
                    let _ = tx.send(answer);
                });
                let answer = rx.await.unwrap_or_else(|_| UploadAnswer::transport("connection unavailable"));
                if account && let UploadAnswer::Transport(message) = &answer {
                    return Outcome::Err { reason: ImportOutcomeReason::RequestFailed, message: message.clone(), limit: None };
                }
                outcome_from_upload_answer(answer)
            }.await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                if hero.import_live(revision) {
                    hero.chat_import.operation = None;
                    if outcome.is_ok() {
                        hero.chat_import.archive = None;
                        dialog.update(cx, |view, cx| {
                            view.model.settle(outcome, &workspace.title, view.copy);
                            cx.notify();
                        });
                    } else {
                        // As in ImportToast, the report outlives the dialog. Never
                        // surface arbitrary server/transport diagnostics in it.
                        let catalog = cx.global::<Catalog>();
                        let message = notice(&outcome, dialog.read(cx).copy, &catalog.t(ns::COMMON, "load.failed"));
                        dialog.update(cx, |view, cx| {
                            view.model.state = DialogState::default();
                            cx.notify();
                        });
                        hero.show_warning_toast(message.into(), window, cx);
                    }
                }
                // An abort or late failure may follow a partial write.
                if attempted || hero.import_live(revision) {
                    hero.refresh_sessions(window, cx);
                    cx.notify();
                }
            });
        }).detach();
    }
}

/// Only a local size check and typed failure codes carry display-safe data.
/// Other errors can contain archive paths, provider responses or account data.
fn notice(outcome: &Outcome, copy: ImportCopy, fallback: &str) -> String {
    match outcome {
        Outcome::Err { reason: ImportOutcomeReason::TooLarge, limit: None, .. } => {
            copy.t_with("error.unknown", &[("message", fallback)])
        }
        Outcome::Err { reason: reason @ (ImportOutcomeReason::UploadFailed | ImportOutcomeReason::RequestFailed | ImportOutcomeReason::Unknown), .. } => {
            failure_text(&Outcome::Err { reason: *reason, message: fallback.to_owned(), limit: None }, copy)
        }
        _ => failure_text(outcome, copy),
    }
}

fn refused(reason: ImportOutcomeReason) -> Outcome {
    Outcome::Err { reason, message: String::new(), limit: None }
}

#[cfg(not(target_arch = "wasm32"))]
async fn request_import(
    archive: Option<Archive>, client: Value, workspace: String, progress: mpsc::Sender<UploadProgress>, cancel: UploadCancellation,
) -> UploadAnswer {
    use dsh_experimental_deepseek_chat_import::units::u071c::{CONNECTION_FAILED, send_import};
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let Some(request) = transport::chat_import_request(archive.is_none()) else {
        return UploadAnswer::transport(CONNECTION_FAILED);
    };
    let request = if let Some(archive) = archive {
        let Ok(file) = archive.file.try_clone() else { return invalid_archive(); };
        let mut file = tokio::fs::File::from_std(file);
        let Ok(stat) = file.metadata().await else { return invalid_archive(); };
        let total = archive.metadata.size;
        if total == 0 || stat.len() != total || stat.modified().ok() != archive.modified || file.rewind().await.is_err() {
            return invalid_archive();
        }
        // The body reads at most one chunk per demand, never a complete export.
        let body = futures::stream::try_unfold((file, 0_u64, progress.clone(), cancel.clone()), move |(mut file, offset, mut sender, cancel)| async move {
            if offset == total || cancel.is_cancelled() { return Ok::<_, std::io::Error>(None); }
            let mut chunk = vec![0u8; (total - offset).min(64 * 1024) as usize];
            file.read_exact(&mut chunk).await?;
            let next = offset + chunk.len() as u64;
            let _ = sender.try_send(if next == total { UploadProgress::Reading } else { UploadProgress::Uploading { fraction: next as f64 / total as f64 } });
            Ok(Some((chunk, (file, next, sender, cancel))))
        });
        request.query(&[("workspaceId", workspace)]).header("content-type", "application/octet-stream").header("content-length", total).body(reqwest::Body::wrap_stream(body))
    } else {
        request.json(&json!({"workspaceId": workspace, "client": client}))
    };
    let sender = std::sync::Mutex::new(progress);
    send_import(request, move |step| { if let Ok(mut sender) = sender.lock() { let _ = sender.try_send(step); } }, cancel).await
}

#[cfg(not(target_arch = "wasm32"))]
fn invalid_archive() -> UploadAnswer {
    use dsh_experimental_deepseek_chat_import::units::u071c::{DeepseekChatImportResponse, DeepseekChatImportErrorBody, DeepseekChatImportFailureReason};
    UploadAnswer::Response(DeepseekChatImportResponse::Err { error: DeepseekChatImportErrorBody { reason: DeepseekChatImportFailureReason::UnreadableArchive, message: String::new() } })
}

#[cfg(target_arch = "wasm32")]
async fn request_import(
    archive: Option<Archive>, client: Value, workspace: String, mut progress: mpsc::Sender<UploadProgress>, cancel: UploadCancellation,
) -> UploadAnswer {
    use dsh_experimental_deepseek_chat_import::units::u071c::{CANCELLED, CONNECTION_FAILED, NdjsonAnswerParser};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_sys::{XmlHttpRequest, ProgressEvent};
    let result: Result<UploadAnswer, JsValue> = async {
        let xhr = XmlHttpRequest::new()?;
        let upload = xhr.upload()?;
        let mut sender = progress.clone();
        let report = Closure::<dyn FnMut(ProgressEvent)>::new(move |event: ProgressEvent| {
            if event.length_computable() && event.total() > 0.0 {
                let _ = sender.try_send(UploadProgress::Uploading { fraction: event.loaded() / event.total() });
            }
        });
        let path = if archive.is_some() {
            let params = web_sys::UrlSearchParams::new()?;
            params.append("workspaceId", &workspace);
            format!("api/deepseek-chat-import/archive?{}", params.to_string())
        } else { "api/deepseek-chat-import/account".into() };
        xhr.open_with_async("POST", &path, true)?;
        xhr.set_request_header("content-type", if archive.is_some() { "application/octet-stream" } else { "application/json" })?;
        let (tx, rx) = oneshot::channel();
        let mut tx = Some(tx);
        let end = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| { if let Some(tx) = tx.take() { let _ = tx.send(()); } });
        let parser = std::rc::Rc::new(std::cell::RefCell::new(NdjsonAnswerParser::default()));
        let read = {
            let xhr = xhr.clone(); let parser = parser.clone(); let mut parsed: usize = 0;
            move || {
                if let Ok(Some(text)) = xhr.response_text() {
                    let mut parser = parser.borrow_mut();
                    let previous = parser.progress_revision();
                    parser.push_bytes(&text.as_bytes()[parsed.min(text.len())..]);
                    parsed = text.len();
                    if previous != parser.progress_revision() && let Some(step) = parser.progress { let _ = progress.try_send(step); }
                }
            }
        };
        let read = std::rc::Rc::new(std::cell::RefCell::new(read));
        let on_progress = { let read = read.clone(); Closure::<dyn FnMut(ProgressEvent)>::new(move |_| (read.borrow_mut())()) };
        xhr.set_onprogress(Some(on_progress.as_ref().unchecked_ref()));
        xhr.set_onloadend(Some(end.as_ref().unchecked_ref()));
        let sent = if let Some(archive) = archive {
            upload.set_onprogress(Some(report.as_ref().unchecked_ref()));
            xhr.send_with_opt_blob(Some(&archive.file))
        } else { xhr.send_with_opt_str(Some(&json!({"workspaceId":workspace,"client":client}).to_string())) };
        if sent.is_ok() && matches!(futures::future::select(rx, Box::pin(cancel.wait())).await, futures::future::Either::Right(_)) { let _ = xhr.abort(); }
        xhr.set_onprogress(None); xhr.set_onloadend(None); upload.set_onprogress(None);
        sent?;
        if cancel.is_cancelled() { return Ok(UploadAnswer::transport(CANCELLED)); }
        if xhr.status()? != 200 { return Ok(UploadAnswer::transport(format!("HTTP {}",xhr.status()?))); }
        (read.borrow_mut())();
        let answer = parser.borrow_mut().finish();
        Ok(answer)
    }.await;
    result.unwrap_or_else(|_| UploadAnswer::transport(CONNECTION_FAILED))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_zip_extensions_and_browser_mime_only() {
        assert!(zip("history.ZIP", ""));
        assert!(zip("history", "application/x-zip-compressed"));
        assert!(zip("history", "application/zip"));
        assert!(!zip("history.zip.txt", "text/plain"));
    }
    #[test]
    fn closing_invalidates_pending_choices_and_aborts_the_operation() {
        let mut state = ChatImport::default();
        let cancel = UploadCancellation::default();
        state.operation = Some(cancel.clone());
        let before = state.revision;
        state.close();
        assert_ne!(state.revision, before);
        assert!(cancel.is_cancelled());
        assert!(state.operation.is_none());
    }

    #[test]
    fn failed_probe_retries_once_per_general_visit_not_per_paint() {
        let mut state = ChatImport::default();
        let n = state.start_limits(true, Access::Checking).unwrap();
        assert!(state.start_limits(true, Access::Checking).is_none());
        assert!(state.finish_limits(true, n, false));
        for _ in 0..10 {
            assert!(state.start_limits(true, Access::Checking).is_none());
            assert!(state.start_limits(true, Access::Opening).is_none());
        }
        state.reset();
        let retry = state.start_limits(true, Access::Checking).unwrap();
        assert_ne!(retry, n);
        assert!(state.finish_limits(true, retry, true));
        assert_eq!(state.access, Access::Ready);
        assert!(state.start_limits(true, Access::Checking).is_none());
    }

    #[test]
    fn navigation_and_reset_discard_late_dialog_and_probe_answers() {
        let mut state = ChatImport::default();
        let first = state.start_limits(true, Access::Checking).unwrap();
        state.reset();
        let next = state.start_limits(true, Access::Checking).unwrap();
        assert!(!state.finish_limits(true, first, true));
        assert!(state.finish_limits(true, next, true));
        let opening = state.start_limits(true, Access::Opening).unwrap();
        assert!(state.start_limits(true, Access::Opening).is_none());
        assert!(!state.finish_limits(false, opening, true));
        state.reset();
        let reopened = state.start_limits(true, Access::Checking).unwrap();
        assert!(!state.finish_limits(true, opening, true));
        assert_eq!(state.access, Access::Checking);
        assert!(state.finish_limits(true, reopened, true));
    }

    #[test]
    fn hidden_general_never_starts_probe_or_open_even_after_reset() {
        let mut state = ChatImport::default();
        for _ in 0..3 {
            state.reset();
            assert!(state.start_limits(false, Access::Checking).is_none());
            let n = state.start_limits(true, Access::Checking).unwrap();
            assert!(!state.live(false, n));
            assert!(state.finish_limits(true, n, true));
            assert!(state.start_limits(false, Access::Opening).is_none());
        }
    }

    #[test]
    fn external_warning_retains_typed_messages_not_private_diagnostics() {
        let copy = ImportCopy::new("en");
        let fallback = "Try again";
        for reason in [ImportOutcomeReason::TooLarge, ImportOutcomeReason::Unknown,
            ImportOutcomeReason::UploadFailed, ImportOutcomeReason::RequestFailed] {
            let outcome = Outcome::Err { reason, message: "private diagnostic".into(), limit: None };
            let message = notice(&outcome, copy, fallback);
            assert!(message.contains(fallback));
            assert!(!message.contains("private diagnostic"));
        }
        let oversize = preflight_rejection(300, 200).unwrap();
        assert!(notice(&oversize, copy, fallback).contains("200B"));
        assert_eq!(notice(&refused(ImportOutcomeReason::Busy), copy, fallback), copy.t("error.busy"));
    }
}
