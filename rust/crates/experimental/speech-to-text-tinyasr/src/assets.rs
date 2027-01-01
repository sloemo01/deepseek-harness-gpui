//! The files of Tiny ASR: one recognizer for a group of languages and two
//! small helpers, each checked against its digest as it is downloaded.

use std::path::{Path, PathBuf};

use dsh_experimental_speech_to_text_sensevoice::assets::{AssetError, DownloadProgress, fetch_gzip};

use crate::packs::{LANGUAGE, PACKS, Pack, REVISION, VOICE};

/// Where the files are downloaded from.
pub const ORIGIN: &str = "https://huggingface.co";

/// The recognizer of `language` and its own code for it. A code with more
/// parts than any recognizer knows, such as `zh-Hant-TW`, and a plain one that
/// is known only in variants, such as `zh`, find the nearest.
pub fn recognizer_of(language: &str) -> Option<(&'static Pack, &'static str)> {
    let codes = || PACKS.iter().flat_map(|pack| pack.languages.iter().map(move |code| (pack, *code)));
    let mut asked = language.replace('_', "-");
    loop {
        if let Some(found) = codes().find(|(_, code)| code.eq_ignore_ascii_case(&asked)) {
            return Some(found);
        }
        match asked.rfind('-') {
            Some(at) => asked.truncate(at),
            None => break,
        }
    }
    codes().find(|(_, code)| code.split_once('-').is_some_and(|(base, _)| base.eq_ignore_ascii_case(&asked)))
}

pub(crate) fn path(root: &Path, pack: &Pack) -> PathBuf {
    root.join(&REVISION[..12]).join(pack.file)
}

/// Bytes that the files for `languages` take to download.
pub fn download_bytes(languages: &[String]) -> u64 {
    let mut packs: Vec<&Pack> = languages.iter().filter_map(|language| needed(language)).flatten().collect();
    packs.sort_by_key(|pack| pack.file);
    packs.dedup();
    packs.iter().map(|pack| pack.bytes).sum()
}

fn needed(language: &str) -> Option<[&'static Pack; 3]> {
    Some([&VOICE, &LANGUAGE, recognizer_of(language)?.0])
}

/// Whether every file that `language` needs is there.
pub fn installed(root: &Path, language: &str) -> bool {
    needed(language).is_some_and(|packs| packs.iter().all(|pack| path(root, pack).is_file()))
}

/// Download from `origin` what `language` still needs.
///
/// # Errors
/// Returns the first failed download, verification or filesystem step.
pub async fn ensure(
    root: &Path,
    origin: &str,
    language: &str,
    report: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<(), AssetError> {
    let client = reqwest::Client::new();
    for pack in needed(language).into_iter().flatten() {
        let file = path(root, pack);
        if !file.is_file() {
            let url = format!(
                "{}/TelegramMessenger/TinyASR/resolve/{REVISION}/models/{}.gz",
                origin.trim_end_matches('/'),
                pack.file
            );
            fetch_gzip(&client, &url, &file, pack.sha256, pack.file, report).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_finds_its_recognizer() {
        let of = |language| recognizer_of(language).map(|(pack, code)| (pack.file, code));
        assert_eq!(of("en"), Some(("en-ru-uk.tzf", "en")));
        assert_eq!(of("en-IN"), Some(("en-ru-uk.tzf", "en")));
        assert_eq!(of("pt_BR"), Some(("en-es-it-pt.tzf", "pt")));
        assert_eq!(of("zh"), Some(("zh.tzf", "zh-Hans")));
        assert_eq!(of("zh-Hant-TW"), Some(("zh.tzf", "zh-Hant")));
        assert_eq!(of("no"), Some(("nl-sv-no-da-is-af.tzf", "no-Bokmål")));
        assert_eq!(of("auto"), None);
        assert_eq!(of("tlh"), None);
    }

    #[test]
    fn every_language_of_the_menu_is_recognized() {
        for code in crate::packs::LANGUAGES {
            assert!(recognizer_of(code).is_some(), "{code}");
        }
    }

    #[test]
    fn every_language_is_in_one_recognizer() {
        let mut codes: Vec<_> = PACKS.iter().flat_map(|pack| pack.languages).collect();
        let all = codes.len();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), all);
        assert!(PACKS.iter().chain([&VOICE, &LANGUAGE]).all(|pack| pack.sha256.len() == 64 && pack.bytes > 0));
    }

    #[test]
    fn a_language_is_installed_with_its_helpers() {
        let root = std::env::temp_dir().join(format!("dsh-tinyasr-files-{}", std::process::id()));
        assert!(!installed(&root, "en"));
        for pack in [&VOICE, &LANGUAGE, recognizer_of("en").unwrap().0] {
            assert!(!installed(&root, "en"));
            let file = path(&root, pack);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"x").unwrap();
        }
        assert!(installed(&root, "en") && installed(&root, "ru") && !installed(&root, "fr"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
