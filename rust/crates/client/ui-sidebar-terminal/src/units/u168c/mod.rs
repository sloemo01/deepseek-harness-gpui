//! Migration unit `u168c`: native sidebar terminal.
//!
//! Implements terminal state presentation, exact OSC palette/reset behavior,
//! cursor contrast selection, typed-input classification, shell-menu rows,
//! rename rules, localized copy and a native GPUI terminal body. Process
//! attachment remains behind the terminal-controller capability seam; this unit
//! owns the sidebar-visible behavior rather than a JavaScript xterm wrapper.

pub mod emulator;
pub mod input;
pub mod locales;
pub mod model;
pub mod selection;
pub mod theme;
pub mod view;

pub use emulator::TerminalEmulator;
pub use input::{
    TerminalKeyAction, TerminalKeyInput, TerminalKeyModifiers, bracket_terminal_paste_text,
    evaluate_terminal_key, prepare_terminal_paste_text, terminal_paste_data,
};
pub use model::{
    LaunchShell, SandboxMode, ShellMenuItem, ShellMenuState, TERMINAL_ID, TERMINAL_KIND,
    TYPED_INPUT_WINDOW_MS, TerminalIssue, TerminalLaunchShells, TerminalPhase,
    TerminalProcessState, TerminalScrollFollow, TerminalStatus, TerminalViewState, fit_grid,
    is_typed_input, rename_commit, shell_menu_items, status_locale_key, terminal_row_window,
    terminal_status,
};
pub use selection::{
    TerminalCopyLineEnding, TerminalGridPosition, TerminalSelectionMode, XTERM_WORD_SEPARATOR,
    selection_end_for_length, terminal_cell_in_selection, terminal_line_selection,
    terminal_row_text, terminal_row_trimmed_len, terminal_selection_text, terminal_word_selection,
};
pub use theme::{
    TerminalTheme, XTERM_ANSI_COLORS, color_channels, color_index, cursor_colors,
    ensure_contrast_ratio, luminance, opaque_color, osc_color, resolve_cell_color,
    treat_glyph_as_background_color, xterm_indexed_color,
};
pub use view::{
    TerminalBodyView, terminal_copy, terminal_cursor_colors, terminal_row_styled_text,
    terminal_title_parts, terminal_visible_rows,
};
