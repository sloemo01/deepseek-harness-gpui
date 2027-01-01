//! Recognition while the user speaks. The engine hears each new piece of audio
//! once and says which words are final and which may still change, instead of
//! hearing the recording again and again.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tinyasr::{Event, Models, Options, SAMPLE_RATE, Session, Word};
use tokio::sync::oneshot;

use crate::assets::recognizer_of;
use crate::engine::{EngineError, GUESS, TinyEngine, text};

/// A stream that nobody feeds any more ends after this.
const SILENT: Duration = Duration::from_secs(30);
/// Seconds of speech after which the language is looked up, and how sure the
/// finder must be by then: the first seconds mislead it.
const CHECKS: [(usize, f32); 5] = [(1, 0.85), (2, 0.75), (5, 0.6), (10, 0.6), (20, 0.6)];
/// From here on the language stays.
const SETTLED_SECONDS: usize = 5;

/// A stretch of the recording: 16 kHz, mono.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// Place of the first sample in the recording. Samples that were heard
    /// before are skipped, so a piece can be sent again.
    pub start: usize,
    pub samples: Vec<f32>,
    /// How many final sentences the caller has.
    pub seen: usize,
    /// The recording ends here, and every word is final.
    pub last: bool,
}

/// The words so far, from the first sentence on that the caller does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    /// Final words.
    pub settled: String,
    /// How many final sentences there are.
    pub count: usize,
    /// Words that the next answer replaces.
    pub open: String,
    /// The sample of the recording that the final words reach to.
    pub from: usize,
}

type Answer = oneshot::Sender<Result<Heard, EngineError>>;

/// One dictation, heard on a thread of its own.
pub struct LiveStream {
    pieces: Sender<(Piece, Answer)>,
    thread: JoinHandle<()>,
}

impl LiveStream {
    /// Hear the recording from sample `from` on, in one of `languages`.
    pub fn start(engine: Arc<TinyEngine>, languages: Vec<String>, from: usize) -> Result<Self, EngineError> {
        let (pieces, received) = channel();
        let thread = std::thread::Builder::new()
            .name("dsh-tinyasr".into())
            .spawn(move || Dictation::new(engine, languages, from).run(&received))
            .map_err(|_| EngineError::Stopped)?;
        Ok(Self { pieces, thread })
    }

    pub fn ended(&self) -> bool {
        self.thread.is_finished()
    }

    pub async fn hear(&self, piece: Piece) -> Result<Heard, EngineError> {
        let (answer, heard) = oneshot::channel();
        self.pieces.send((piece, answer)).map_err(|_| EngineError::Stopped)?;
        heard.await.map_err(|_| EngineError::Stopped)?
    }
}

/// The words of a session.
#[derive(Default)]
struct Words {
    settled: Vec<Vec<Word>>,
    open: Vec<Word>,
}

impl Words {
    fn take(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Commit(words) => {
                    self.settled.push(words);
                    self.open.clear();
                }
                Event::Partial { mut open, tail } => {
                    open.extend(tail);
                    self.open = open;
                }
                // Only the paragraph model, which is not used, replaces final words.
                Event::Replace(_) | Event::Eou { .. } => {}
            }
        }
    }

    /// The answer of a session that began at sample `start`. Every word is open
    /// while the language may still change.
    fn answer(&self, seen: usize, sure: bool, start: usize) -> Heard {
        if !sure {
            let all: Vec<Word> = self.settled.iter().flatten().chain(&self.open).cloned().collect();
            return Heard { open: text(&all), from: start, ..Heard::default() };
        }
        let new: Vec<Word> = self.settled.iter().skip(seen).flatten().cloned().collect();
        let end = self.settled.iter().flatten().next_back().map_or(0.0, |word| f64::from(word.end));
        Heard {
            settled: text(&new),
            count: self.settled.len(),
            open: text(&self.open),
            from: start + (end * f64::from(SAMPLE_RATE)) as usize,
        }
    }
}

struct Dictation {
    engine: Arc<TinyEngine>,
    languages: Vec<String>,
    language: String,
    /// Whether the language stays as it is.
    sure: bool,
    checked: usize,
    /// Everything heard so far, until the language is sure.
    audio: Vec<f32>,
    start: usize,
    /// The next sample of the recording.
    next: usize,
}

impl Dictation {
    fn new(engine: Arc<TinyEngine>, languages: Vec<String>, start: usize) -> Self {
        let language = engine.first_guess(&languages);
        let sure = languages.len() < 2;
        Self { engine, languages, language, sure, checked: 0, audio: Vec::new(), start, next: start }
    }

    fn run(mut self, pieces: &Receiver<(Piece, Answer)>) {
        let mut waiting = None;
        loop {
            let models = match self.engine.recognizer(&self.language) {
                Ok(models) => models,
                Err(error) => return refuse(waiting, pieces, error),
            };
            // A piece comes back when the audio is heard again in another language.
            waiting = self.listen(&models, pieces, waiting);
            if waiting.is_none() {
                return;
            }
        }
    }

    fn listen(
        &mut self,
        models: &Models,
        pieces: &Receiver<(Piece, Answer)>,
        mut waiting: Option<(Piece, Answer)>,
    ) -> Option<(Piece, Answer)> {
        let began = Instant::now();
        let options = Options { clock: Some(Box::new(move || began.elapsed().as_secs_f64())), ..Options::default() };
        let code = recognizer_of(&self.language).map_or(self.language.as_str(), |(_, code)| code);
        let mut session = match Session::new(models, code, options) {
            Ok(session) => session,
            Err(reason) => {
                refuse(waiting, pieces, EngineError::Language(reason));
                return None;
            }
        };
        let mut words = Words::default();
        words.take(session.push(&self.audio));
        loop {
            let (mut piece, answer) = match waiting.take() {
                Some(waiting) => waiting,
                None => pieces.recv_timeout(SILENT).ok()?,
            };
            let known = self.next.saturating_sub(piece.start).min(piece.samples.len());
            self.next = self.next.max(piece.start + piece.samples.len());
            let samples = piece.samples.split_off(known);
            if !self.sure {
                self.audio.extend_from_slice(&samples);
                match self.other_language(piece.last) {
                    Ok(None) => {}
                    Ok(Some(language)) => {
                        self.language = language;
                        return Some((piece, answer));
                    }
                    Err(error) => {
                        let _ = answer.send(Err(error));
                        return None;
                    }
                }
            }
            words.take(session.push(&samples));
            if piece.last {
                words.take(session.finish());
                self.engine.remember(&self.language);
                let _ = answer.send(Ok(words.answer(piece.seen, true, self.start)));
                return None;
            }
            let _ = answer.send(Ok(words.answer(piece.seen, self.sure, self.start)));
        }
    }

    /// The language that is spoken, when it is another one than assumed.
    fn other_language(&mut self, last: bool) -> Result<Option<String>, EngineError> {
        let finder = self.engine.finder()?;
        let speech = finder.speech(&self.audio).map_or(self.audio.len(), |speech| speech.len()) / SAMPLE_RATE as usize;
        let due = CHECKS[self.checked..].iter().take_while(|(seconds, _)| speech >= *seconds).count();
        if due == 0 && !last {
            return Ok(None);
        }
        self.checked += due;
        let needed = if last { GUESS } else { CHECKS[self.checked - 1].1 };
        let candidates: Vec<&str> = self.languages.iter().map(String::as_str).collect();
        let found = finder.detect(&self.audio, &candidates).filter(|(_, sure)| *sure >= needed);
        self.sure = last || self.checked == CHECKS.len() || (found.is_some() && speech >= SETTLED_SECONDS);
        Ok(found.map(|(language, _)| language).filter(|language| *language != self.language))
    }
}

/// Answer the piece at hand, or the next one, with `error`.
fn refuse(waiting: Option<(Piece, Answer)>, pieces: &Receiver<(Piece, Answer)>, error: EngineError) {
    if let Some((_, answer)) = waiting.or_else(|| pieces.recv_timeout(SILENT).ok()) {
        let _ = answer.send(Err(error));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str, end: f32) -> Vec<Word> {
        text.split(' ').map(|word| Word { text: word.into(), start: 0.0, end: end.into(), join: false }).collect()
    }

    fn heard(settled: &str, count: usize, open: &str, from: usize) -> Heard {
        Heard { settled: settled.into(), count, open: open.into(), from }
    }

    #[test]
    fn final_words_are_told_until_the_caller_has_them() {
        let mut said = Words::default();
        said.take(vec![Event::Partial { open: words("Hello", 0.5), tail: words("wor", 0.8) }]);
        assert_eq!(said.answer(0, true, 800), heard("", 0, "Hello wor", 800));
        said.take(vec![
            Event::Commit(words("Hello world.", 1.0)),
            Event::Partial { open: words("And", 1.5), tail: Vec::new() },
        ]);
        for _ in 0..2 {
            assert_eq!(said.answer(0, true, 800), heard("Hello world.", 1, "And", 16_800));
        }
        assert_eq!(said.answer(1, true, 800), heard("", 1, "And", 16_800));
    }

    #[test]
    fn every_word_is_open_while_the_language_is_not_sure() {
        let mut said = Words::default();
        said.take(vec![
            Event::Commit(words("Hello.", 1.0)),
            Event::Partial { open: words("And", 1.5), tail: words("so", 1.8) },
        ]);
        assert_eq!(said.answer(0, false, 5), heard("", 0, "Hello. And so", 5));
        assert_eq!(said.answer(0, true, 0), heard("Hello.", 1, "And so", 16_000));
    }

    #[test]
    fn a_language_without_its_files_does_not_load() {
        let root = std::env::temp_dir().join(format!("dsh-tinyasr-none-{}", std::process::id()));
        assert!(matches!(TinyEngine::load(&root, "en"), Err(EngineError::Load { .. })));
        assert!(matches!(TinyEngine::load(&root, "tlh"), Err(EngineError::Language(_))));
    }
}
