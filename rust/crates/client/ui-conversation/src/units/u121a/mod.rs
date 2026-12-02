//! Migration unit `u121a` — target-neutral Conversation engine/input/record
//! contracts plus the executable Conversation plugin wiring decisions.

#[cfg(not(target_arch = "wasm32"))]
pub mod apply;
pub mod contract_conversation;
#[cfg(not(target_arch = "wasm32"))]
pub mod contract_input;
pub mod contract_records;
pub mod snapshot;

#[cfg(not(target_arch = "wasm32"))]
pub use apply::*;
pub use contract_conversation::*;
#[cfg(not(target_arch = "wasm32"))]
pub use contract_input::*;
pub use contract_records::*;
pub use snapshot::*;
