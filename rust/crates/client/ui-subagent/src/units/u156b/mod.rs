//! Migration unit `u156b`: sidebar-chat resource addresses and lifecycle,
//! Session drop-target measurement/tracking, native GPUI drop/chat presentation,
//! locale access, and the Session-scoped subagents-section fold store.
//! The browser build has the addresses only.

#[cfg(not(target_arch = "wasm32"))]
pub mod conversation;
#[cfg(not(target_arch = "wasm32"))]
pub mod geometry;
#[cfg(not(target_arch = "wasm32"))]
pub mod locales;
#[cfg(not(target_arch = "wasm32"))]
pub mod registration;
#[cfg(not(target_arch = "wasm32"))]
pub mod resource;
#[cfg(not(target_arch = "wasm32"))]
pub mod store;
#[cfg(not(target_arch = "wasm32"))]
pub mod view;
pub mod wire;

#[cfg(not(target_arch = "wasm32"))]
pub use conversation::*;
#[cfg(not(target_arch = "wasm32"))]
pub use geometry::*;
#[cfg(not(target_arch = "wasm32"))]
pub use locales::*;
#[cfg(not(target_arch = "wasm32"))]
pub use registration::*;
#[cfg(not(target_arch = "wasm32"))]
pub use resource::*;
#[cfg(not(target_arch = "wasm32"))]
pub use store::*;
#[cfg(not(target_arch = "wasm32"))]
pub use view::*;
pub use wire::*;
