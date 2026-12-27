//! Experimental read aloud (oracle `dsh-read-aloud`, `dsh-text-to-speech`
//! and `dsh-text-to-speech-deepseek`, 0.3.0-rc.3): a finalized assistant reply
//! is reduced to plain text, cut into segments, and each segment is
//! synthesized only when the Client asks for it.

pub(crate) mod deepseek;
pub(crate) mod host;
pub(crate) mod segments;
pub(crate) mod speech_text;
pub(crate) mod voice;

#[cfg(test)]
mod expected_tests;
