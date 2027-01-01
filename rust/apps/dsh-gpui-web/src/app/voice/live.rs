//! Dictation written into the draft while the user speaks.
//!
//! The recording is transcribed again and again from the last settled sample
//! on, and each answer replaces the words of the one before. A pause settles
//! them: the next answer starts after it. A recognizer that hears a dictation
//! piece by piece gets each sample once instead, and says itself which words
//! are final ([`Stream`]). [`Live`] owns which samples to send
//! and which bytes of the draft are still open; it holds no editor and no
//! microphone, so every rule here runs in a test.

use std::ops::Range;

/// Samples per second of the recording.
const RATE: usize = 16_000;
/// New audio that makes another transcription worthwhile.
const STEP: usize = RATE * 3 / 10;
/// Shortest speech sent before its phrase ends: from less the model guesses
/// words, even in another language.
const SHORTEST: usize = RATE * 6 / 10;
/// Silence that ends a phrase, and the shortest phrase it ends.
const PAUSE: usize = RATE * 7 / 10;
const PHRASE: usize = RATE * 3 / 2;
/// Length from which a phrase without a pause is cut at its quietest place.
const LONGEST: usize = RATE * 20;
/// Audio kept before the first word of a phrase.
const LEAD: usize = RATE * 3 / 10;
/// Window over which loudness is measured.
const WINDOW: usize = RATE * 3 / 100;
/// Loudness (RMS) below which a window is silent on any microphone.
const FLOOR: f32 = 0.003;

/// One transcription round. `settle` is done with once its text is written;
/// `open` is heard again in the next round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Round {
    epoch: u64,
    pub settle: Option<Range<usize>>,
    pub open: Option<Range<usize>>,
    /// Where the stream stands once the round is written.
    stream: Option<Stream>,
}

/// Where a dictation stands with a recognizer that hears it piece by piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stream {
    pub name: uuid::Uuid,
    /// Its first sample.
    pub from: usize,
    /// The next sample to send.
    pub next: usize,
    /// Final sentences that are in the draft.
    pub seen: usize,
}

/// The draft after a round: its text, the caret, and the bytes that are new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Write {
    pub text: String,
    pub caret: usize,
    pub fresh: Range<usize>,
}

/// One dictation.
#[derive(Debug)]
pub(super) struct Live {
    /// The draft before the first word.
    original: String,
    /// The draft as last written or last reconciled with the user's edits.
    shown: String,
    /// Open words in `shown`.
    words: Range<usize>,
    /// First sample that is not settled.
    from: usize,
    /// Samples recorded when the last round started.
    asked: usize,
    /// Samples the open words cover.
    covered: usize,
    /// Rounds of another epoch are stale.
    epoch: u64,
    stream: Option<Stream>,
    busy: bool,
    heard: bool,
    edited: bool,
}

impl Live {
    /// Dictation replaces the `selection` of `text`.
    pub(super) fn new(text: &str, selection: Range<usize>) -> Self {
        Self {
            original: text.to_owned(),
            shown: text.to_owned(),
            words: selection,
            from: 0,
            asked: 0,
            covered: 0,
            epoch: 0,
            stream: None,
            busy: false,
            heard: false,
            edited: false,
        }
    }

    /// Whether any word was written.
    pub(super) fn heard(&self) -> bool {
        self.heard
    }

    /// The draft to restore on cancel; `None` once the user typed into it.
    pub(super) fn original(&self) -> Option<&str> {
        (!self.edited).then_some(&*self.original)
    }

    /// The draft before dictation, where undo returns to.
    pub(super) fn before(&self) -> &str {
        &self.original
    }

    /// First sample still needed.
    pub(super) fn from(&self) -> usize {
        self.from
    }

    /// Whether enough new audio arrived for another round.
    pub(super) fn due(&self, recorded: usize) -> bool {
        !self.busy && recorded >= self.asked + STEP
    }

    /// Start a round over `tail`, the samples from [`Self::from`] on. `None`
    /// when they hold no speech.
    pub(super) fn round(&mut self, tail: &[f32]) -> Option<Round> {
        let end = self.from + tail.len();
        self.asked = end;
        let Some(speech) = speech(tail) else {
            // Nothing said since the last phrase: keep only a short lead.
            if self.words.is_empty() || self.covered <= self.from {
                self.from = end.saturating_sub(LEAD).max(self.from);
            }
            return None;
        };
        let from = self.from;
        let round = if tail.len() >= PHRASE && tail.len() - speech.end >= PAUSE {
            Round { epoch: self.epoch, settle: Some(from..end), open: None, stream: None }
        } else if tail.len() >= LONGEST {
            let cut = from + quietest(tail);
            Round { epoch: self.epoch, settle: Some(from..cut), open: Some(cut..end), stream: None }
        } else if speech.len() >= SHORTEST {
            Round { epoch: self.epoch, settle: None, open: Some(from..end), stream: None }
        } else {
            return None;
        };
        self.busy = true;
        Some(round)
    }

    /// Start a round of a stream over `tail`, the samples from [`Self::from`]
    /// on: the ones from the returned `next` on are to be sent. A stream begins
    /// with the first speech, and hears the silence after it too.
    pub(super) fn piece(&mut self, tail: &[f32]) -> Option<(Round, Stream)> {
        let end = self.from + tail.len();
        self.asked = end;
        let quiet = silent(tail);
        let mut stream = self.stream;
        if quiet && self.words.is_empty() {
            // Nothing said since the last sentence: keep only a short lead.
            let sent = stream.map_or(end, |stream| stream.next);
            self.from = end.saturating_sub(LEAD).min(sent).max(self.from);
        }
        if stream.is_none() && !quiet {
            stream = Some(Stream { name: uuid::Uuid::new_v4(), from: self.from, next: self.from, seen: 0 });
            self.stream = stream;
        }
        let stream = stream?;
        self.busy = true;
        Some((Round { epoch: self.epoch, settle: None, open: Some(stream.next..end), stream: Some(stream) }, stream))
    }

    /// `round` with what its answer says: `count` sentences are final, and
    /// their audio ends at sample `from`.
    pub(super) fn answered(round: Round, count: usize, from: usize) -> Round {
        let (Some(stream), Some(sent)) = (round.stream, &round.open) else {
            return round;
        };
        Round {
            settle: (count > stream.seen).then_some(stream.from..from),
            open: Some(from..sent.end),
            stream: Some(Stream { next: sent.end, seen: count, ..stream }),
            ..round
        }
    }

    /// The stream under way, to be told its end.
    pub(super) fn stream(&self) -> Option<Stream> {
        self.stream
    }

    /// The stream of `round` is gone. The next round begins another one with
    /// all the audio that is not settled.
    pub(super) fn broken(&mut self, round: &Round) {
        if !self.stale(round) {
            self.busy = false;
            self.stream = None;
        }
    }

    /// The round failed; the same audio is tried again with the next.
    pub(super) fn failed(&mut self, round: &Round) {
        if !self.stale(round) {
            self.busy = false;
        }
    }

    /// Drop the round under way, so the rest is heard once more in full.
    pub(super) fn interrupt(&mut self) {
        self.epoch += 1;
        self.busy = false;
    }

    /// The round that settles everything still open.
    pub(super) fn last(&self) -> Round {
        Round { epoch: self.epoch, settle: Some(self.from..self.from), open: None, stream: self.stream }
    }

    /// Whether the words of `round` have no place any more.
    pub(super) fn stale(&self, round: &Round) -> bool {
        round.epoch != self.epoch
    }

    /// The draft as last written.
    pub(super) fn shown(&self) -> &str {
        &self.shown
    }

    /// Follow what the user typed since the last write. Typing inside the open
    /// words makes them the user's and dictation goes on at the caret.
    pub(super) fn reconcile(&mut self, text: &str, caret: usize) {
        if text == self.shown {
            return;
        }
        self.edited = true;
        let start = common_prefix(&self.shown, text);
        let tail = common_suffix(&self.shown[start..], &text[start..]);
        let end = self.shown.len() - tail;
        if end <= self.words.start && start < self.words.start {
            let shift = |at: usize| at + text.len() - self.shown.len();
            self.words = shift(self.words.start)..shift(self.words.end);
        } else if start < self.words.end || (start == self.words.end && self.words.is_empty()) {
            let caret = floor_char_boundary(text, caret);
            self.words = caret..caret;
            self.from = self.covered.max(self.from);
            self.interrupt();
            self.stream = None;
        }
        self.shown = text.to_owned();
    }

    /// Write a round's answer. `None` for a stale round or one that changes
    /// nothing.
    pub(super) fn write(&mut self, round: &Round, settled: &str, open: &str, caret: usize) -> Option<Write> {
        if self.stale(round) {
            return None;
        }
        self.busy = false;
        self.stream = round.stream;
        let before = self.shown.clone();
        let old = self.words.clone();
        let mut at = old.clone();
        let mut text = before.clone();
        if let Some(range) = &round.settle {
            let words = joined(&text[..at.start], settled.trim(), &text[at.end..]);
            text.replace_range(at.clone(), &words);
            at = at.start + words.len()..at.start + words.len();
            self.from = range.end;
            self.covered = range.end;
            self.heard |= !words.is_empty();
        }
        if let Some(range) = &round.open {
            let words = joined(&text[..at.start], without_stop(open.trim()), &text[at.end..]);
            text.replace_range(at.clone(), &words);
            at = at.start..at.start + words.len();
            self.covered = range.end;
            self.heard |= !words.is_empty();
        }
        self.words = at.clone();
        self.shown.clone_from(&text);
        if text == before {
            return None;
        }
        let end = at.end;
        let caret = if caret < old.start {
            caret
        } else if caret <= old.end {
            end
        } else {
            caret + text.len() - before.len()
        };
        let start = common_prefix(&before[old.start..], &text[old.start..]) + old.start;
        Some(Write { caret, fresh: start.min(end)..end, text })
    }
}

/// `words` with the spaces that part them from the text around them.
fn joined(before: &str, words: &str, after: &str) -> String {
    let Some(first) = words.chars().next() else {
        return String::new();
    };
    let mut text = String::with_capacity(words.len() + 2);
    if before.chars().next_back().is_some_and(|last| parted(last, first)) {
        text.push(' ');
    }
    text.push_str(words);
    if let (Some(last), Some(next)) = (words.chars().next_back(), after.chars().next())
        && next.is_alphanumeric()
        && parted(last, next)
    {
        text.push(' ');
    }
    text
}

/// Whether a space belongs between two neighbouring characters.
fn parted(last: char, next: char) -> bool {
    !last.is_whitespace()
        && !matches!(last, '(' | '[' | '{' | '"' | '\'' | '/' | '@' | '#')
        && next.is_alphanumeric()
        && !unspaced(last)
        && !unspaced(next)
}

/// Han, kana and full-width punctuation are written without spaces.
fn unspaced(ch: char) -> bool {
    matches!(ch, '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}' | '\u{20000}'..='\u{3FFFF}')
}

/// An open phrase ends with punctuation only because the audio does.
fn without_stop(text: &str) -> &str {
    if text.ends_with("...") {
        return text;
    }
    text.strip_suffix(['.', '?', '!', ',', '。', '？', '！', '，']).unwrap_or(text)
}

/// Bytes from the first to the last window that holds speech.
fn speech(samples: &[f32]) -> Option<Range<usize>> {
    let loud: Vec<f32> = samples.chunks(WINDOW).map(loudness).collect();
    let peak = loud.iter().copied().fold(0.0, f32::max);
    let limit = (peak * 0.12).max(FLOOR);
    let first = loud.iter().position(|level| *level > limit)?;
    let last = loud.iter().rposition(|level| *level > limit)?;
    Some(first * WINDOW..((last + 1) * WINDOW).min(samples.len()))
}

/// Middle of the quietest 0.3 s in the second half of `samples`.
fn quietest(samples: &[f32]) -> usize {
    let start = samples.len() / 2;
    let span = LEAD.min(samples.len() - start);
    (start..=samples.len() - span)
        .step_by(WINDOW)
        .min_by(|a, b| loudness(&samples[*a..*a + span]).total_cmp(&loudness(&samples[*b..*b + span])))
        .unwrap_or(start)
        + span / 2
}

/// Whether `samples` hold no speech worth sending.
pub(super) fn silent(samples: &[f32]) -> bool {
    samples.len() < WINDOW || speech(samples).is_none()
}

fn loudness(samples: &[f32]) -> f32 {
    (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.char_indices()
        .zip(b.chars())
        .find(|((_, a), b)| a != b)
        .map_or(a.len().min(b.len()), |((at, _), _)| at)
}

fn common_suffix(a: &str, b: &str) -> usize {
    a.chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum()
}

fn floor_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|ix| if ix % 2 == 0 { 0.2 } else { -0.2 })
            .collect()
    }

    fn quiet(seconds: f32) -> Vec<f32> {
        vec![0.0005; (seconds * RATE as f32) as usize]
    }

    /// Run one round over `tail` and return the draft it leaves.
    fn hear(live: &mut Live, tail: &[f32], settled: &str, open: &str, caret: usize) -> Write {
        let round = live.round(tail).expect("speech");
        live.write(&round, settled, open, caret).expect("a change")
    }

    #[test]
    fn words_replace_the_ones_before_until_a_pause_settles_them() {
        let mut live = Live::new("", 0..0);
        let first = hear(&mut live, &talk(1.0), "", "Hello.", 0);
        assert_eq!((first.text.as_str(), first.caret, first.fresh), ("Hello", 5, 0..5));
        let next = hear(&mut live, &talk(1.5), "", "Hello world.", 5);
        assert_eq!((next.text.as_str(), next.fresh), ("Hello world", 5..11));
        assert_eq!(live.from(), 0);
        let tail = [talk(1.5), quiet(0.8)].concat();
        let round = live.round(&tail).unwrap();
        assert_eq!(round.open, None);
        assert_eq!(live.write(&round, "Hello world.", "", 11).unwrap().text, "Hello world.");
        assert_eq!(live.from(), tail.len());
        let more = hear(&mut live, &talk(1.0), "", "And more", 12);
        assert_eq!(more.text, "Hello world. And more");
    }

    /// Send the next piece of `tail` and write its answer.
    fn stream(live: &mut Live, tail: &[f32], settled: &str, count: usize, from: usize, open: &str) -> Write {
        let (round, _) = live.piece(tail).expect("a stream");
        let caret = live.shown().len();
        live.write(&Live::answered(round, count, from), settled, open, caret).expect("a change")
    }

    #[test]
    fn a_stream_gets_each_sample_once_and_settles_sentence_by_sentence() {
        let mut live = Live::new("", 0..0);
        assert_eq!(live.piece(&quiet(2.0)), None, "nothing said yet");
        let begin = RATE * 2 - LEAD;
        assert_eq!(live.from(), begin);
        let (round, first) = live.piece(&talk(1.0)).unwrap();
        assert_eq!((first.from, first.next, first.seen), (begin, begin, 0));
        assert!(!live.due(RATE * 10));
        assert_eq!(live.write(&Live::answered(round, 0, begin), "", "Hello.", 0).unwrap().text, "Hello");
        assert_eq!(live.from(), begin, "kept until it is final");

        let (round, next) = live.piece(&talk(2.0)).unwrap();
        assert_eq!((next.name, next.next), (first.name, begin + RATE));
        let write = live.write(&Live::answered(round, 1, begin + RATE), "Hello world.", "And", 5).unwrap();
        assert_eq!(write.text, "Hello world. And");
        assert_eq!(live.from(), begin + RATE);
        let write = stream(&mut live, &talk(2.0), "", 1, begin + RATE, "And more");
        assert_eq!(write.text, "Hello world. And more");
        assert_eq!(live.stream().map(|stream| (stream.next, stream.seen)), Some((begin + RATE * 3, 1)));
    }

    #[test]
    fn the_end_of_a_stream_settles_the_rest_and_drops_the_answer_under_way() {
        let mut live = Live::new("", 0..0);
        stream(&mut live, &talk(1.0), "", 0, 0, "hello wor");
        let (late, _) = live.piece(&talk(1.3)).unwrap();
        live.interrupt();
        let ending = live.stream().unwrap();
        assert_eq!((ending.next, ending.seen), (RATE, 0), "what was not answered is sent again");
        assert_eq!(live.write(&Live::answered(late, 1, 9), "Wrong.", "", 9), None);
        let last = live.last();
        assert_eq!(live.write(&last, "Hello world.", "", 9).unwrap().text, "Hello world.");
    }

    #[test]
    fn a_stream_that_is_gone_or_typed_into_begins_again_without_a_gap() {
        let mut live = Live::new("", 0..0);
        stream(&mut live, &talk(2.0), "One.", 1, RATE, "two");
        let (round, old) = live.piece(&talk(1.5)).unwrap();
        live.broken(&round);
        let (round, new) = live.piece(&talk(2.0)).unwrap();
        assert!(new.name != old.name && (new.from, new.next, new.seen) == (RATE, RATE, 0));
        assert_eq!(live.write(&Live::answered(round, 0, RATE), "", "two three", 8).unwrap().text, "One. two three");

        live.reconcile("One. two tree", 13);
        assert_eq!((live.stream(), live.from()), (None, RATE * 3));
        assert_eq!(stream(&mut live, &talk(1.0), "", 0, RATE * 3, "four").text, "One. two tree four");
    }

    #[test]
    fn a_pause_in_a_stream_does_not_pile_up() {
        let mut live = Live::new("", 0..0);
        stream(&mut live, &talk(1.0), "One.", 1, RATE, "");
        let (round, _) = live.piece(&quiet(1.0)).unwrap();
        assert_eq!(live.from(), RATE, "not sent yet");
        assert_eq!(live.write(&Live::answered(round, 1, RATE), "", "", 4), None);
        live.piece(&quiet(1.3)).unwrap();
        assert_eq!(live.from(), RATE * 2);
    }

    #[test]
    fn a_round_is_due_after_new_audio_and_one_at_a_time() {
        let mut live = Live::new("", 0..0);
        assert!(!live.due(STEP - 1));
        assert!(live.due(STEP));
        assert_eq!(live.round(&talk(0.4)), None, "too short to tell a word");
        assert_eq!(live.from(), 0);
        let round = live.round(&talk(1.0)).unwrap();
        assert!(!live.due(RATE * 5));
        live.failed(&round);
        assert!(!live.due(RATE + STEP - 1));
        assert!(live.due(RATE + STEP));
    }

    #[test]
    fn silence_is_not_sent_and_does_not_pile_up() {
        let mut live = Live::new("", 0..0);
        assert_eq!(live.round(&quiet(10.0)), None);
        assert_eq!(live.from(), RATE * 10 - LEAD);
        assert!(!live.heard());
    }

    #[test]
    fn a_long_phrase_is_cut_where_it_is_quietest() {
        let mut live = Live::new("", 0..0);
        let tail = [talk(14.0), quiet(0.4), talk(6.0)].concat();
        let round = live.round(&tail).unwrap();
        let cut = round.settle.clone().unwrap().end;
        assert!((RATE * 14..RATE * 14 + RATE * 4 / 10).contains(&cut), "{cut}");
        assert_eq!(round.open, Some(cut..tail.len()));
        let write = live.write(&round, "One.", "two", 0).unwrap();
        assert_eq!(write.text, "One. two");
        assert_eq!(live.from(), cut);
        assert_eq!(hear(&mut live, &talk(7.0), "", "two three", 8).text, "One. two three");
    }

    #[test]
    fn it_fits_into_the_text_around_the_caret() {
        let mut live = Live::new("Say now", 3..3);
        let write = hear(&mut live, &talk(1.0), "", "hi there", 3);
        assert_eq!((write.text.as_str(), write.caret), ("Say hi there now", 12));
        let mut live = Live::new("你好", 6..6);
        assert_eq!(hear(&mut live, &talk(1.0), "", "世界。", 6).text, "你好世界");
        let mut live = Live::new("keep this word", 5..9);
        assert_eq!(hear(&mut live, &talk(1.0), "", "that", 9).text, "keep that word");
    }

    #[test]
    fn typing_around_the_open_words_moves_them() {
        let mut live = Live::new("a b", 1..1);
        let write = hear(&mut live, &talk(1.0), "", "one", 1);
        assert_eq!(write.text, "a one b");
        live.reconcile("a one b!", 8);
        live.reconcile("xyz a one b!", 3);
        let write = hear(&mut live, &talk(2.0), "", "one two", 3);
        assert_eq!((write.text.as_str(), write.caret), ("xyz a one two b!", 3));
        assert_eq!(live.original(), None);
    }

    #[test]
    fn typing_inside_the_open_words_keeps_them() {
        let mut live = Live::new("", 0..0);
        hear(&mut live, &talk(1.0), "", "recieve", 0);
        let round = live.round(&talk(2.0)).unwrap();
        live.reconcile("receive", 7);
        assert_eq!(live.write(&round, "", "recieve mail", 7), None, "stale");
        assert_eq!(live.from(), RATE);
        assert_eq!(hear(&mut live, &talk(1.0), "", "mail", 7).text, "receive mail");
    }

    #[test]
    fn deleting_everything_goes_on_from_there() {
        let mut live = Live::new("", 0..0);
        hear(&mut live, &talk(1.0), "", "wrong", 0);
        live.reconcile("", 0);
        assert_eq!(hear(&mut live, &talk(1.0), "", "right", 0).text, "right");
    }

    #[test]
    fn cancel_restores_the_draft_unless_the_user_typed() {
        let mut live = Live::new("draft", 5..5);
        hear(&mut live, &talk(1.0), "", "words", 5);
        assert_eq!(live.original(), Some("draft"));
        assert!(live.heard());
    }
}
