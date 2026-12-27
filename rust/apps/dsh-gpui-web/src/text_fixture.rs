//! Shared browser and Linux text fixture with fractional origins and atlas churn.

use gpui::{FontWeight, IntoElement, ParentElement, Styled, div, px, rgb};

use crate::fonts;

const ROWS: &[&str] = &[
    "Office, affinity, AVATAR, cafe\u{301}, piñatas, and 😀🚀✅.",
    "The quick brown fox jumps over the lazy dog.",
    "Minimum, western, difficult, fields, and final figures.",
    "AV To Ta Wa Yo · àáâãäå · æçèéêë · ìíîï · ñòóôö · ùúü",
    // Joining-script coverage: Arabic letters connect into cursive words,
    // so a shaper that emits isolated forms is visible at a glance.
    "السلام عليكم · العربية · مكتبة",
    "Emoji fallback: 😀 🚀 ✅ ❤️ 👋🏽 🧑‍💻 🇮🇳",
];

const LARGE_ROWS: &[&str] = &[
    "ABCDEFGHIJKLMNO",
    "PQRSTUVWXYZabcd",
    "efghijklmnopqrs",
    "tuvwxyz01234567",
    "89@!?/+-[]{}()%",
    "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎ",
    "ÑÒÓÔÕÖØÙÚÛÜÝßð",
    "àáâãäåæçèéêëìíî",
    "ñòóôõöøùúûüýÿþ",
];

pub fn screen(page: u32) -> impl IntoElement {
    let root = div()
        .size_full()
        .overflow_hidden()
        .pl(px(32.25))
        .pt(px(28.5))
        .bg(rgb(0xffffff))
        .text_color(rgb(0x101318))
        .font_family(fonts::TEXT_FAMILY)
        .child(
            div()
                .text_size(px(26.5))
                .line_height(px(42.0))
                .font_weight(FontWeight::MEDIUM)
                .child("AVA office, cafe\u{301}, piñata and fjord"),
        );
    if page <= 1 {
        let lines = if page == 0 { 5 } else { 32 };
        return root.children((0..lines).map(|row| {
            let line = div()
                .text_size(px(14.25 + (row % 4) as f32))
                .line_height(px(21.0))
                .font_weight(if row % 2 == 0 {
                    FontWeight::NORMAL
                } else {
                    FontWeight::SEMIBOLD
                });
            let line = if row % 5 == 1 {
                line.underline()
            } else if row % 5 == 3 {
                line.line_through()
            } else {
                line
            };
            line.child(ROWS[row % ROWS.len()])
        }));
    }
    let phase = ((page - 2) % 96) as usize;
    root.children((0..4).map(|row| {
        let size = 68.0 + phase as f32 * 1.125 + row as f32 * 2.0;
        div()
            .pl(px(row as f32 * 0.25))
            .text_size(px(size))
            .line_height(px(size + 9.0))
            .font_weight(if phase % 2 == 0 {
                FontWeight::NORMAL
            } else {
                FontWeight::SEMIBOLD
            })
            .child(LARGE_ROWS[(phase + row) % LARGE_ROWS.len()])
    }))
}
