//! Live voice: a call with the model behind ChatGPT's voice, which hands work
//! to the agent of a conversation and tells what came of it.
mod call;
pub mod offer;
pub mod questions;
pub mod results;
pub mod store;
pub mod talk;

pub use call::{Said, Setup, Side, Voice, Work};
#[cfg(test)]
pub(crate) use call::tests::{Far, Net1};
