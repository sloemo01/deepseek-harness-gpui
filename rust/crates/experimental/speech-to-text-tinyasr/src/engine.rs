//! The loaded recognizer. One group of languages is in memory at a time: it
//! takes about 120 MB and a tenth of a second to load.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use tinyasr::lid::Model as Finder;
use tinyasr::{DEFAULT_BEAM, Models, Transcription, Word};

use crate::assets::{path, recognizer_of};
use crate::packs::{LANGUAGE, VOICE};

/// From this probability on, the finder's best guess counts at the end of a
/// recording.
pub(crate) const GUESS: f32 = 0.4;
const THREADS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("Tiny ASR does not recognize {0}")]
    Language(String),
    #[error("{file} cannot be loaded: {reason}")]
    Load { file: String, reason: String },
    #[error("speech recognition has stopped")]
    Stopped,
}

pub struct TinyEngine {
    root: PathBuf,
    recognizer: Mutex<Option<(&'static str, Arc<Models>)>>,
    finder: Mutex<Option<Arc<Finder>>>,
    /// The language heard last, the first guess for the next recording.
    last: Mutex<Option<String>>,
}

fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// A file that does not load is removed, so that it is downloaded again.
fn unusable(file: &Path, reason: &str) -> EngineError {
    let _ = std::fs::remove_file(file);
    EngineError::Load { file: file.display().to_string(), reason: reason.to_owned() }
}

/// The words with the spaces between them.
pub(crate) fn text(words: &[Word]) -> String {
    let mut text = String::new();
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text
}

impl TinyEngine {
    /// The engine over the files below `root`, with the recognizer of
    /// `language` loaded.
    pub fn load(root: &Path, language: &str) -> Result<Self, EngineError> {
        let engine = Self {
            root: root.to_owned(),
            recognizer: Mutex::default(),
            finder: Mutex::default(),
            last: Mutex::default(),
        };
        engine.recognizer(language)?;
        Ok(engine)
    }

    pub(crate) fn recognizer(&self, language: &str) -> Result<Arc<Models>, EngineError> {
        let (pack, _) = recognizer_of(language).ok_or_else(|| EngineError::Language(language.to_owned()))?;
        let mut loaded = locked(&self.recognizer);
        if let Some((_, models)) = loaded.as_ref().filter(|(file, _)| *file == pack.file) {
            return Ok(Arc::clone(models));
        }
        *loaded = None;
        let file = path(&self.root, pack);
        let mut models =
            Models::load_file(&file, path(&self.root, &VOICE)).map_err(|reason| unusable(&file, reason))?;
        models.set_threads(THREADS);
        let models = Arc::new(models);
        *loaded = Some((pack.file, Arc::clone(&models)));
        Ok(models)
    }

    pub(crate) fn finder(&self) -> Result<Arc<Finder>, EngineError> {
        let mut loaded = locked(&self.finder);
        if let Some(finder) = loaded.as_ref() {
            return Ok(Arc::clone(finder));
        }
        let (file, voice) = (path(&self.root, &LANGUAGE), path(&self.root, &VOICE));
        let mut finder = Finder::from_file(&file).map_err(|reason| unusable(&file, reason))?;
        let bytes = std::fs::read(&voice).map_err(|error| unusable(&voice, &error.to_string()))?;
        finder.set_vad(&bytes).map_err(|reason| unusable(&voice, reason))?;
        finder.set_threads(THREADS);
        Ok(Arc::clone(loaded.insert(Arc::new(finder))))
    }

    /// The language to begin with: the one heard last, or else the first.
    pub(crate) fn first_guess(&self, languages: &[String]) -> String {
        let last = locked(&self.last).clone().filter(|last| languages.contains(last));
        last.or_else(|| languages.first().cloned()).unwrap_or_default()
    }

    pub(crate) fn remember(&self, language: &str) {
        *locked(&self.last) = Some(language.to_owned());
    }

    /// The text of a whole recording in one of `languages`: 16 kHz, mono.
    pub fn transcribe(&self, samples: &[f32], languages: &[String]) -> Result<String, EngineError> {
        let mut language = self.first_guess(languages);
        if languages.len() > 1 {
            let candidates: Vec<&str> = languages.iter().map(String::as_str).collect();
            if let Some((found, _)) = self.finder()?.detect(samples, &candidates).filter(|(_, sure)| *sure >= GUESS) {
                language = found;
            }
        }
        let models = self.recognizer(&language)?;
        let code = recognizer_of(&language).map_or(language.as_str(), |(_, code)| code);
        let mut recording = Transcription::new(&models, code, DEFAULT_BEAM).map_err(EngineError::Language)?;
        recording.push(samples);
        recording.finish();
        let words: Vec<Word> = recording.flatten().collect();
        self.remember(&language);
        Ok(text(&words))
    }
}
