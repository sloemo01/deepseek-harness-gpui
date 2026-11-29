//! Terminal OSC palette and cursor contrast logic ported from the TypeScript oracle.

use std::collections::BTreeMap;

pub const ANSI_KEYS: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];
pub const SPECIAL_KEYS: [&str; 3] = ["foreground", "background", "cursor"];

/// Application color overrides layered over DSH defaults. OSC resets remove
/// only the override, never the product defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalTheme {
    pub defaults: BTreeMap<String, String>,
    pub indexed: BTreeMap<u8, String>,
    pub special: BTreeMap<&'static str, String>,
}

/// xterm 6's first sixteen ANSI colors. Program OSC overrides layer on these entries through `TerminalTheme`.
pub const XTERM_ANSI_COLORS: [&str; 16] = [
    "#2e3436", "#cc0000", "#4e9a06", "#c4a000", "#3465a4", "#75507b", "#06989a", "#d3d7cf",
    "#555753", "#ef2929", "#8ae234", "#fce94f", "#729fcf", "#ad7fa8", "#34e2e2", "#eeeeec",
];

/// Resolve the complete xterm 256-color cube/grayscale palette before theme overrides.
pub fn xterm_indexed_color(index: u8) -> String {
    if index < 16 {
        return XTERM_ANSI_COLORS[usize::from(index)].into();
    }
    if index < 232 {
        const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        let value = usize::from(index - 16);
        let red = LEVELS[value / 36];
        let green = LEVELS[(value % 36) / 6];
        let blue = LEVELS[value % 6];
        return format!("#{red:02x}{green:02x}{blue:02x}");
    }
    let level = 8 + u16::from(index - 232) * 10;
    format!("#{level:02x}{level:02x}{level:02x}")
}

impl TerminalTheme {
    /// Resolve one indexed terminal color after OSC 4 overrides.
    pub fn indexed_color(&self, index: u8) -> String {
        self.indexed
            .get(&index)
            .cloned()
            .unwrap_or_else(|| xterm_indexed_color(index))
    }

    /// Resolve the default foreground/background after OSC 10/11 and DSH theme defaults.
    pub fn default_color(&self, foreground: bool) -> Option<String> {
        let key = if foreground {
            "foreground"
        } else {
            "background"
        };
        self.special
            .get(key)
            .or_else(|| self.defaults.get(key))
            .cloned()
    }
}

impl TerminalTheme {
    /// Apply changed DSH colors without replacing application-defined palette entries.
    pub fn update(&mut self, background: &str, foreground: &str) {
        if self.defaults.get("background").map(String::as_str) == Some(background)
            && self.defaults.get("foreground").map(String::as_str) == Some(foreground)
        {
            return;
        }
        for (key, value) in [
            ("background", background),
            ("foreground", foreground),
            ("cursor", foreground),
            ("cursorAccent", background),
            ("selectionBackground", foreground),
            ("selectionForeground", background),
            ("selectionInactiveBackground", foreground),
        ] {
            self.defaults.insert(key.into(), value.into());
        }
    }

    /// Preferred cursor color after the initial DSH update, including OSC 12 overrides.
    pub fn cursor(&self) -> Option<&str> {
        self.special
            .get("cursor")
            .or(self.defaults.get("cursor"))
            .map(String::as_str)
    }

    /// Feed one complete OSC command. Returns whether it mutated the palette.
    pub fn osc(&mut self, code: u16, data: &str) -> bool {
        match code {
            4 => {
                let parts: Vec<_> = data.split(';').collect();
                let mut changed = false;
                for pair in parts.chunks_exact(2) {
                    if let (Some(index), Some(color)) = (color_index(pair[0]), osc_color(pair[1])) {
                        self.indexed.insert(index, color);
                        changed = true;
                    }
                }
                changed
            }
            104 => {
                if data.is_empty() {
                    let changed = !self.indexed.is_empty();
                    self.indexed.clear();
                    changed
                } else {
                    let mut changed = false;
                    for part in data.split(';') {
                        if let Some(index) = color_index(part) {
                            changed |= self.indexed.remove(&index).is_some();
                        }
                    }
                    changed
                }
            }
            10..=12 => {
                let offset = usize::from((code - 10) as u8);
                let mut changed = false;
                for (i, part) in data.split(';').enumerate() {
                    if let (Some(target), Some(color)) =
                        (SPECIAL_KEYS.get(offset + i), osc_color(part))
                    {
                        self.special.insert(*target, color);
                        changed = true;
                    }
                }
                changed
            }
            110..=112 => {
                let key = SPECIAL_KEYS.get(usize::from((code - 110) as u8));
                key.is_some_and(|key| self.special.remove(*key).is_some())
            }
            _ => false,
        }
    }

    /// Effective named palette after special/indexed overrides.
    pub fn effective(&self) -> BTreeMap<String, String> {
        let mut out = self.defaults.clone();
        for (key, value) in &self.special {
            out.insert((*key).into(), value.clone());
        }
        for (index, color) in &self.indexed {
            let name = ANSI_KEYS
                .get(usize::from(*index))
                .map_or_else(|| format!("extended{index}"), |name| (*name).into());
            out.insert(name, color.clone());
        }
        out
    }
}

/// Resolve one cell color to a concrete CSS-like color. `bold` brightens indexed foreground colors 0-7,
/// matching xterm's default bold-color behavior.
pub fn resolve_cell_color(
    color: dsh_api_terminal_controller::units::u004b::types::TerminalCellColor,
    foreground: bool,
    bold: bool,
    theme: &TerminalTheme,
    default_foreground: &str,
    default_background: &str,
) -> String {
    use dsh_api_terminal_controller::units::u004b::types::TerminalCellColor;
    match color {
        TerminalCellColor::Default => theme.default_color(foreground).unwrap_or_else(|| {
            if foreground {
                default_foreground.into()
            } else {
                default_background.into()
            }
        }),
        TerminalCellColor::Indexed { mut index } => {
            if foreground && bold && index < 8 {
                index += 8;
            }
            theme.indexed_color(index)
        }
        TerminalCellColor::Rgb { red, green, blue } => format!("#{red:02x}{green:02x}{blue:02x}"),
    }
}

fn xterm_luminance_channels(red: u8, green: u8, blue: u8) -> f64 {
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
}

fn xterm_contrast_ratio(first: f64, second: f64) -> f64 {
    if first < second {
        (second + 0.05) / (first + 0.05)
    } else {
        (first + 0.05) / (second + 0.05)
    }
}

fn xterm_reduce_luminance(background: [u8; 3], mut foreground: [u8; 3], ratio: f64) -> [u8; 3] {
    let background_luminance =
        xterm_luminance_channels(background[0], background[1], background[2]);
    let mut contrast = xterm_contrast_ratio(
        xterm_luminance_channels(foreground[0], foreground[1], foreground[2]),
        background_luminance,
    );
    while contrast < ratio && foreground.iter().any(|channel| *channel > 0) {
        for channel in &mut foreground {
            *channel = channel.saturating_sub((f64::from(*channel) * 0.1).ceil() as u8);
        }
        contrast = xterm_contrast_ratio(
            xterm_luminance_channels(foreground[0], foreground[1], foreground[2]),
            background_luminance,
        );
    }
    foreground
}

fn xterm_increase_luminance(background: [u8; 3], mut foreground: [u8; 3], ratio: f64) -> [u8; 3] {
    let background_luminance =
        xterm_luminance_channels(background[0], background[1], background[2]);
    let mut contrast = xterm_contrast_ratio(
        xterm_luminance_channels(foreground[0], foreground[1], foreground[2]),
        background_luminance,
    );
    while contrast < ratio && foreground.iter().any(|channel| *channel < 0xff) {
        for channel in &mut foreground {
            let step = (f64::from(255 - *channel) * 0.1).ceil() as u8;
            *channel = channel.saturating_add(step);
        }
        contrast = xterm_contrast_ratio(
            xterm_luminance_channels(foreground[0], foreground[1], foreground[2]),
            background_luminance,
        );
    }
    foreground
}

/// xterm's `rgba.ensureContrastRatio`: adjust the foreground in the direction
/// implied by the existing luminance relationship, falling back to the better
/// opposite direction when black/white is reached first. `None` means the
/// color already satisfies the ratio.
pub fn ensure_contrast_ratio(
    background: [u8; 3],
    foreground: [u8; 3],
    ratio: f64,
) -> Option<[u8; 3]> {
    let background_luminance =
        xterm_luminance_channels(background[0], background[1], background[2]);
    let foreground_luminance =
        xterm_luminance_channels(foreground[0], foreground[1], foreground[2]);
    if xterm_contrast_ratio(background_luminance, foreground_luminance) >= ratio {
        return None;
    }
    let first;
    let second;
    if foreground_luminance < background_luminance {
        first = xterm_reduce_luminance(background, foreground, ratio);
        second = xterm_increase_luminance(background, foreground, ratio);
    } else {
        first = xterm_increase_luminance(background, foreground, ratio);
        second = xterm_reduce_luminance(background, foreground, ratio);
    }
    let first_ratio = xterm_contrast_ratio(
        background_luminance,
        xterm_luminance_channels(first[0], first[1], first[2]),
    );
    if first_ratio >= ratio {
        return Some(first);
    }
    let second_ratio = xterm_contrast_ratio(
        background_luminance,
        xterm_luminance_channels(second[0], second[1], second[2]),
    );
    Some(if first_ratio > second_ratio {
        first
    } else {
        second
    })
}

/// Glyphs xterm excludes from minimum-contrast adjustment because their
/// foreground paint forms connected background geometry.
pub fn treat_glyph_as_background_color(text: &str) -> bool {
    let Some(codepoint) = text.chars().next().map(u32::from) else {
        return false;
    };
    (0xe0a4..=0xe0d6).contains(&codepoint) || (0x2500..=0x259f).contains(&codepoint)
}

pub fn color_index(value: &str) -> Option<u8> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// Parse X11 OSC colors into canonical six-digit hex.
pub fn osc_color(value: &str) -> Option<String> {
    if let Some(rest) = value
        .get(4..)
        .filter(|_| value.as_bytes()[..4].eq_ignore_ascii_case(b"rgb:"))
    {
        let channels: Vec<_> = rest.split('/').collect();
        if channels.len() != 3
            || channels
                .iter()
                .any(|c| c.is_empty() || c.len() > 4 || !c.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return None;
        }
        let width = channels[0].len();
        if channels.iter().any(|c| c.len() != width) {
            return None;
        }
        let max = (1u32 << (width * 4)) - 1;
        let mut out = String::from("#");
        for channel in channels {
            let n = u32::from_str_radix(channel, 16).ok()?;
            out.push_str(&format!("{:02x}", (n * 255 + max / 2) / max));
        }
        return Some(out);
    }
    let hex = value.strip_prefix('#')?;
    if hex.len() % 3 != 0
        || hex.is_empty()
        || hex.len() > 12
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let width = hex.len() / 3;
    let mut out = String::from("#");
    for index in 0..3 {
        let channel = &hex[index * width..(index + 1) * width];
        let padded = format!("{channel:0<2}");
        let n = u32::from_str_radix(&padded[..2], 16).ok()?;
        out.push_str(&format!("{n:02x}"));
    }
    Some(out)
}

/// Parse `rgb(a)` or hex sRGB into channels, alpha included when present.
pub fn color_channels(color: &str) -> Option<[f32; 4]> {
    if let Some(hex) = color.strip_prefix('#') {
        if hex.len() < 6 {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok().map(f32::from);
        return Some([channel(0)?, channel(2)?, channel(4)?, 255.0]);
    }
    let inner = color
        .strip_prefix("rgba(")
        .or_else(|| color.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let values: Vec<f32> = inner
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    if values.len() < 3 {
        return None;
    }
    let alpha = if color.starts_with("rgba(") {
        values.get(3).copied().unwrap_or(1.0) * 255.0
    } else {
        255.0
    };
    Some([values[0], values[1], values[2], alpha])
}

/// Composite an sRGB color over an opaque background.
pub fn opaque_color(color: &str, background: &str) -> String {
    let Some(rgba) = color_channels(color) else {
        return color.into();
    };
    if rgba[3] >= 255.0 {
        return color.into();
    }
    let Some(surface) = color_channels(background) else {
        return color.into();
    };
    let alpha = rgba[3] / 255.0;
    let channels: Vec<_> = (0..3)
        .map(|i| (rgba[i] * alpha + surface[i] * (1.0 - alpha)).round() as u8)
        .collect();
    format!("rgb({}, {}, {})", channels[0], channels[1], channels[2])
}

pub fn luminance(color: &str) -> f32 {
    let Some([r, g, b, _]) = color_channels(color) else {
        return 0.0;
    };
    let linear = |channel: f32| {
        let value = channel / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// Choose cursor fill/accent exactly under the oracle's 3:1 cursor contrast rule.
pub fn cursor_colors(background: &str, preferred: &str) -> (String, String) {
    let background_luminance = luminance(background);
    let preferred_luminance = luminance(preferred);
    let contrast = (background_luminance.max(preferred_luminance) + 0.05)
        / (background_luminance.min(preferred_luminance) + 0.05);
    let fill = if contrast >= 3.0 {
        preferred.to_owned()
    } else if background_luminance > 0.179 {
        "#000000".into()
    } else {
        "#ffffff".into()
    };
    let accent = if luminance(&fill) > 0.179 {
        "#000000"
    } else {
        "#ffffff"
    };
    (fill, accent.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_osc_colors_and_layers_resets() {
        assert_eq!(osc_color("#abc"), Some("#a0b0c0".into()));
        assert_eq!(osc_color("rgb:f/0/8"), Some("#ff0088".into()));
        assert_eq!(osc_color("RGB:FF/00/00"), Some("#ff0000".into()));
        assert_eq!(osc_color("rgb:abc/def/123"), Some("#abde12".into()));
        let mut theme = TerminalTheme::default();
        theme.update("rgb(0, 0, 0)", "rgb(255, 255, 255)");
        assert!(theme.osc(4, "1;rgb:f/0/0"));
        assert_eq!(theme.effective().get("red").unwrap(), "#ff0000");
        assert!(theme.osc(104, "1"));
        assert_ne!(theme.effective().get("red"), Some(&"#ff0000".into()));
        assert!(theme.osc(12, "#fff"));
        assert_eq!(theme.cursor(), Some("#f0f0f0"));
        assert!(theme.osc(112, ""));
        assert_eq!(theme.cursor(), Some("rgb(255, 255, 255)"));
    }

    #[test]
    fn contrast_rule_chooses_visible_cursor() {
        let (fill, accent) = cursor_colors("rgb(255, 255, 255)", "rgb(255, 255, 255)");
        assert_eq!(fill, "#000000");
        assert_eq!(accent, "#ffffff");
    }

    #[test]
    fn indexed_palette_covers_ansi_cube_grayscale_and_osc_overrides() {
        assert_eq!(xterm_indexed_color(1), "#cc0000");
        assert_eq!(xterm_indexed_color(16), "#000000");
        assert_eq!(xterm_indexed_color(21), "#0000ff");
        assert_eq!(xterm_indexed_color(232), "#080808");
        let mut theme = TerminalTheme::default();
        assert!(theme.osc(4, "1;rgb:f/0/0"));
        assert_eq!(theme.indexed_color(1), "#ff0000");
        assert!(theme.osc(104, "1"));
        assert_eq!(theme.indexed_color(1), "#cc0000");
    }

    #[test]
    fn minimum_contrast_matches_xterm_luminance_steps() {
        // xterm increases a dark foreground by ten percent of the remaining
        // white distance until the 4.5:1 oracle ratio is met.
        assert_eq!(
            ensure_contrast_ratio([23, 25, 29], [23, 25, 29], 4.5),
            Some([134, 134, 138])
        );
        assert_eq!(ensure_contrast_ratio([0, 0, 0], [255, 255, 255], 4.5), None);
        assert_eq!(ensure_contrast_ratio([255, 255, 255], [0, 0, 0], 4.5), None);
    }

    #[test]
    fn contrast_exemption_covers_powerline_and_box_glyphs() {
        assert!(treat_glyph_as_background_color("\u{e0b0}"));
        assert!(treat_glyph_as_background_color("\u{2500}"));
        assert!(!treat_glyph_as_background_color("x"));
        assert!(!treat_glyph_as_background_color(""));
    }
}
