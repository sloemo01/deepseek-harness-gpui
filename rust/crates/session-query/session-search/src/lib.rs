//! Full-text search over stored chats: titles, prompts, answers, thinking and
//! tool calls. Tool results are left out, as in the original's default.
//!
//! Matches `packages/session-search` of the original in what is found, in how
//! matches rank and in the excerpts. The original keeps trigram postings in
//! SQLite; here the searchable text of each chat is kept in one small file
//! ([`cache`]) and read through on every search, newest chat first.

pub mod cache;
pub mod extract;
pub mod matching;
pub mod rank;
pub mod text;

pub use cache::TextCache;
pub use extract::{ChatText, Field, Passage};
pub use matching::{Excerpt, Highlight, Query};
pub use rank::{Hit, Ranking};
