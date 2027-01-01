//! Recognition with the real files, which the repository does not hold:
//! `DSH_TINYASR_ROOT` names a data root that DSH downloaded them to, and
//! `DSH_TINYASR_WAVES` recordings (16 kHz, mono, 16 bit) with `:` between them.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use dsh_experimental_speech_to_text_tinyasr::engine::TinyEngine;
use dsh_experimental_speech_to_text_tinyasr::live::{LiveStream, Piece};

fn letters(text: &str) -> String {
    text.chars().filter(|ch| ch.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[tokio::test]
#[ignore = "needs the downloaded files and recordings"]
async fn speech_is_recognized_whole_and_while_it_goes_on() {
    let root = std::env::var("DSH_TINYASR_ROOT").expect("DSH_TINYASR_ROOT");
    let waves = std::env::var("DSH_TINYASR_WAVES").expect("DSH_TINYASR_WAVES");
    let engine = Arc::new(TinyEngine::load(Path::new(&root), "en").unwrap());
    for languages in [vec!["en".to_owned()], vec!["ru".to_owned(), "en".to_owned(), "uk".to_owned()]] {
        for wave in waves.split(':') {
            let bytes = std::fs::read(wave).unwrap();
            let data = bytes.windows(4).position(|name| name == b"data").unwrap() + 8;
            let samples: Vec<f32> =
                bytes[data..].chunks_exact(2).map(|pair| f32::from(i16::from_le_bytes([pair[0], pair[1]])) / 32_768.0).collect();
            let began = Instant::now();
            let whole = engine.transcribe(&samples, &languages).unwrap();
            println!("{wave} {languages:?}\n  whole {:.2}s {whole}", began.elapsed().as_secs_f32());

            // The recording starts a second before the stream, and each piece
            // repeats the one before.
            let (start, step) = (16_000, 4_800);
            let recording = [vec![0.0; start], samples].concat();
            let stream = LiveStream::start(engine.clone(), languages.clone(), start).unwrap();
            let (mut said, mut seen, mut from, mut first, mut slowest) = (String::new(), 0, start, None, 0.0f32);
            for at in (start..recording.len()).step_by(step) {
                let end = (at + step).min(recording.len());
                let asked = Instant::now();
                let heard = stream
                    .hear(Piece {
                        start: (at - step).max(start),
                        samples: recording[(at - step).max(start)..end].to_vec(),
                        seen,
                        last: end == recording.len(),
                    })
                    .await
                    .unwrap();
                slowest = slowest.max(asked.elapsed().as_secs_f32());
                if first.is_none() && !heard.open.is_empty() {
                    first = Some((end - start) as f32 / 16_000.0);
                }
                assert!(heard.from >= from && heard.from <= end && heard.count >= seen);
                (seen, from) = (heard.count, heard.from);
                said = format!("{said} {}", heard.settled);
            }
            println!("  live, first words after {first:?}s, slowest answer {slowest:.2}s, {seen} sentences:{said}");
            let (whole, said) = (letters(&whole), letters(&said));
            assert!(whole.len().abs_diff(said.len()) * 10 <= whole.len(), "{whole}\n{said}");
            assert!(stream.hear(Piece::default()).await.is_err(), "the stream goes on after its end");
        }
    }
}
