//! The box for a backend that failed. A refused credentials file can be set
//! aside from it; every other failure shows its reason.

mod texts;

use std::path::PathBuf;

use dsh::credentials_recovery::{
    CredentialsIssue, default_credentials_path, inspect_credentials_document,
    reset_credentials_document, take_reset_note,
};
use dsh_ui_prelude::Catalog;
use gpui::{AnyWindowHandle, App, AsyncApp, PromptButton, PromptLevel};
use texts::Texts;

/// Show why `failure` says the backend failed, and after a reset of the
/// credentials file, once, that it happened.
pub(crate) fn attend(
    window: AnyWindowHandle,
    failure: futures::channel::oneshot::Receiver<String>,
    runtime: tokio::runtime::Handle,
    cx: &mut App,
) {
    let reset = runtime.clone();
    cx.spawn(async move |cx| {
        // Waits for the backend, so the language of the saved settings has had time to arrive.
        if crate::transport::http("HEAD", "/").await.is_err() {
            return;
        }
        let noted = reset.spawn(async { take_reset_note(&default_credentials_path()).await });
        if noted.await.unwrap_or(false) {
            let texts = texts_now(cx);
            ask(
                window,
                cx,
                PromptLevel::Info,
                texts.was_reset,
                None,
                vec![PromptButton::ok(texts.ok)],
            )
            .await;
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        let Ok(error) = failure.await else {
            return;
        };
        eprintln!("dsh-native: {error}");
        let refused = runtime
            .spawn(async {
                let file = default_credentials_path();
                inspect_credentials_document(&file)
                    .await
                    .map(|issue| (file, issue))
            })
            .await
            .ok()
            .flatten();
        match refused {
            Some((file, issue)) => offer_reset(window, cx, runtime, file, issue).await,
            None => {
                let texts = texts_now(cx);
                let answers = vec![PromptButton::ok(texts.ok)];
                ask(
                    window,
                    cx,
                    PromptLevel::Critical,
                    texts.failed,
                    Some(&error),
                    answers,
                )
                .await;
            }
        }
    })
    .detach();
}

async fn offer_reset(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    runtime: tokio::runtime::Handle,
    file: PathBuf,
    issue: CredentialsIssue,
) {
    loop {
        let texts = texts_now(cx);
        let detail = detail(texts, &file, issue);
        // The first answer takes the Return key, so it is not the reset.
        let answers = vec![
            PromptButton::new(texts.show_file),
            PromptButton::new(texts.reset_and_restart),
            PromptButton::cancel(texts.quit),
        ];
        match ask(
            window,
            cx,
            PromptLevel::Critical,
            texts.invalid,
            Some(&detail),
            answers,
        )
        .await
        {
            Some(0) => {
                let _ = cx.update(|cx| cx.reveal_path(&file));
            }
            Some(1) => {
                if reset_confirmed(window, cx, &runtime, &file).await {
                    let _ = cx.update(|cx| cx.restart());
                    return;
                }
            }
            Some(_) => {
                let _ = cx.update(|cx| cx.quit());
                return;
            }
            // The window is gone.
            None => return,
        }
    }
}

/// Ask before the rename, and again after a failed one. True once the file no
/// longer stops a start.
async fn reset_confirmed(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    runtime: &tokio::runtime::Handle,
    file: &std::path::Path,
) -> bool {
    let texts = texts_now(cx);
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let mut message = texts.question;
    let mut detail = texts.question_detail.replace("{name}", &name);
    let mut yes = texts.confirm;
    loop {
        let answers = vec![PromptButton::cancel(texts.cancel), PromptButton::new(yes)];
        if ask(
            window,
            cx,
            PromptLevel::Warning,
            message,
            Some(&detail),
            answers,
        )
        .await
            != Some(1)
        {
            return false;
        }
        let file = file.to_owned();
        match runtime
            .spawn(async move { reset_credentials_document(&file).await })
            .await
        {
            Ok(Ok(_)) => return true,
            Ok(Err(error)) => detail = error.to_string(),
            Err(error) => detail = error.to_string(),
        }
        message = texts.reset_failed;
        yes = texts.retry;
    }
}

async fn ask(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    level: PromptLevel,
    message: &str,
    detail: Option<&str>,
    answers: Vec<PromptButton>,
) -> Option<usize> {
    let answer = window
        .update(cx, |_, window, cx| {
            window.prompt(level, message, detail, &answers, cx)
        })
        .ok()?;
    answer.await.ok()
}

fn texts_now(cx: &mut AsyncApp) -> &'static Texts {
    let code = cx
        .update(|cx| cx.global::<Catalog>().locale().code())
        .unwrap_or("en");
    texts::texts(code)
}

fn detail(texts: &Texts, file: &std::path::Path, issue: CredentialsIssue) -> String {
    let reason = match issue {
        CredentialsIssue::Syntax { line, column } => texts
            .syntax
            .replace("{line}", &line.to_string())
            .replace("{column}", &column.to_string()),
        CredentialsIssue::Version => texts.version.to_owned(),
        CredentialsIssue::Entry { section } => texts.entry.replace("{section}", section),
        CredentialsIssue::Unversioned { .. } | CredentialsIssue::Content => {
            texts.content.to_owned()
        }
    };
    format!(
        "{} {}\n{} {reason}\n\n{}",
        texts.file,
        file.display(),
        texts.reason,
        texts.advice
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_names_the_file_and_the_place_of_the_error() {
        for code in ["en", "zh", "ja", "es", "fr", "de", "ru", "pt"] {
            let texts = texts::texts(code);
            let file = std::path::Path::new("/made-up/.credentials.yaml");
            let shown = detail(texts, file, CredentialsIssue::Syntax { line: 3, column: 7 });
            assert!(shown.contains("/made-up/.credentials.yaml"), "{code}");
            assert!(shown.contains('3') && shown.contains('7'), "{code}");
            assert!(!shown.contains('{'), "{code}");
            let section = detail(texts, file, CredentialsIssue::Entry { section: "records" });
            assert!(section.contains("records"), "{code}");
            assert!(texts.question_detail.contains("{name}.bak-"), "{code}");
        }
    }
}
