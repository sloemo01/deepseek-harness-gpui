//! Leptos browser presentation adapters for DeepSeek Harness.
//!
//! Components in this crate render neutral view models and invoke caller-owned
//! callbacks. Product state, transport, persistence, and controller knowledge
//! stay outside it; raw HTML is never interpreted as markup.

#[path = "platform/composer/mod.rs"]
pub mod composer;
#[path = "platform/conversation/mod.rs"]
pub mod conversation;
pub mod markdown;
pub mod platform;
#[path = "platform/primitives/mod.rs"]
pub mod primitives;
#[path = "platform/shell/mod.rs"]
pub mod shell;
pub mod workspace;
