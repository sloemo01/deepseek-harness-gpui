//! Direct extraction of trusted plugin fixture trees from macOS JavaScriptCore.
//! A context has no host capabilities. Execution is synchronous and has no
//! deadline; callers must not run untrusted plugin code in this prototype.

#![cfg(target_os = "macos")]

mod jsc;

pub use jsc::{Evaluation, Runtime};

#[derive(Debug, PartialEq, Eq)]
pub struct Node {
    pub key: String,
    pub kind: Kind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Stack(Vec<Node>),
    Text(String),
    Button { label: String, action: String },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    ContextCreation,
    ScriptTooLarge,
    ScriptException,
    PropertyException,
    InvalidField(&'static str),
    TreeTooLarge,
    DuplicateKey,
}
