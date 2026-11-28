//! Migration unit `u161a`: native right sidebar.
//!
//! Implements the right-sidebar service surface in Rust: session-scoped layout
//! state, tab occurrence identity, open/close/focus/split/float/dock behavior,
//! guide protection, geometry clamping, persistence checkpoints, registry claim
//! ranking and a native GPUI shell. Extension page rendering is deliberately a
//! narrow facade; the shell itself owns layout and interaction behavior.

pub mod controller;
pub mod locales;
pub mod model;
pub mod registry;
pub mod view;

pub use controller::{
    PersistenceError, SidebarCommandTarget, SidebarRightController, SidebarRightStore,
    checkpoint_json, restore_checkpoint_json,
};
pub use model::{
    DEFAULT_WIDTH, FLOAT_DEFAULT_HEIGHT, FLOAT_DEFAULT_WIDTH, FLOAT_MIN_HEIGHT, FLOAT_MIN_WIDTH,
    MAX_FLOATING_HEIGHT, MAX_FLOATING_WIDTH, MAX_WIDTH, MIN_SPLIT_RATIO, MIN_WIDTH,
    PERSISTENCE_KEY, SIDEBAR_RIGHT_ID, SidebarPaneKind, SidebarPaneState, SidebarRightLayout,
    SidebarSurface, SidebarTabState, TabLocation, clamp_floating_position, clamp_sidebar_width,
    clamp_split_ratio, close_tab, dock_tab, float_tab, locate_tab, move_floating, occurrence_key,
    open_tab, place_tab, raise_floating, resize_floating, resize_split, same_identity, split_tab,
    tab_identity,
};
pub use registry::{
    RegistryBand, SidebarPageRegistration, SidebarPageRegistry, glob_match, sidebar_command,
};
pub use view::{SidebarRightView, sidebar_copy};
