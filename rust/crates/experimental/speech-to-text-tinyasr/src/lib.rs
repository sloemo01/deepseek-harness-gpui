//! Tiny ASR, Telegram's small speech recognition: which files a language
//! needs, the recognition of a recording, and recognition while the user
//! speaks. The engine itself is the copied crate `vendor/tinyasr`.

pub mod assets;
pub mod engine;
pub mod live;
pub mod packs;
