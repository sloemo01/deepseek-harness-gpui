//! Output space of a summary request inside the summary model's context window.
//!
//! The input is an estimate, so part of the room it leaves stays unused: a
//! quarter of the room, at most 32,768 tokens.

/// Largest part of the room held back for estimate error.
const MARGIN_TOKENS: u64 = 32_768;
/// The margin is one part in this many of the room, up to [`MARGIN_TOKENS`].
const MARGIN_ROOM_SHARE: u64 = 4;

/// The configured cap, or the room minus its margin when that is smaller; `0`
/// when the input fills the window.
pub fn fitted_output_cap(max_tokens: u64, context_window: u64, input_tokens: u64) -> u64 {
    let room = context_window.saturating_sub(input_tokens);
    max_tokens.min(room - MARGIN_TOKENS.min(room.div_ceil(MARGIN_ROOM_SHARE)))
}

/// Largest input whose [`fitted_output_cap`] still reaches `min_summary_tokens`.
pub fn input_budget(min_summary_tokens: u64, context_window: u64) -> u64 {
    let room = if min_summary_tokens <= MARGIN_TOKENS * (MARGIN_ROOM_SHARE - 1) {
        (min_summary_tokens * MARGIN_ROOM_SHARE).div_ceil(MARGIN_ROOM_SHARE - 1)
    } else {
        min_summary_tokens.saturating_add(MARGIN_TOKENS)
    };
    context_window.saturating_sub(room)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_gets_the_room_less_a_margin() {
        for (max, window, input, cap) in [
            (65_536, 1_048_576, 943_718, 65_536),
            (65_536, 131_072, 98_304, 24_576),
            (65_536, 131_072, 98_305, 24_575),
            (8_192, 131_072, 98_304, 8_192),
            (65_536, 131_072, 131_072, 0),
            (65_536, 131_072, 200_000, 0),
        ] {
            assert_eq!(fitted_output_cap(max, window, input), cap, "{max} of {window} after {input}");
        }
    }

    #[test]
    fn the_input_budget_is_the_last_input_that_fits() {
        for (min, window) in [(16_384, 131_072), (16_384, 32_768), (1, 4_096), (98_304, 1_048_576), (98_305, 1_048_576), (200_000, 1_048_576)] {
            let budget = input_budget(min, window);
            assert!(fitted_output_cap(min, window, budget) >= min, "{min} of {window}");
            assert!(fitted_output_cap(min, window, budget + 1) < min, "{min} of {window}");
        }
        assert_eq!(input_budget(16_384, 8_192), 0);
    }
}
