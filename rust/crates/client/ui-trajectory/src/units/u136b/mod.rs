//! Migration unit `u136b`: turn-aware trajectory ledger and inspector.
//!
//! `model.rs` is the platform-neutral exact derivation layer ported from
//! `TrajectoryTable.tsx`; `view.rs` is its native GPUI render adapter.

pub mod model;
#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
mod vector;
#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
pub mod view;

pub use model::{
    DetailTab, DetailTabItem, ParentRecords, ParsedToolSchema, PromptDiffLine, PromptDiffLineKind,
    RecordPresentationValue, RecordState, RequestPurpose, TableRecord, ToolCallTextParts,
    TrajectoryRequestNumber, TrajectoryUsage,
};
#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
pub use view::{
    InspectTarget, RecordTarget, TrajectoryMarkdown, TrajectoryTable, TrajectoryTableEvent,
    TrajectoryTableSnapshot, TrajectoryText,
};

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
