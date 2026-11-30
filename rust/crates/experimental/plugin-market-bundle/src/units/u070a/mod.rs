//! Experimental custom plugin index composition.
//!
//! Runtime rows live in `cordis.patch.yml`; no Rust runtime surface is exported.

pub const NAME: &str = "@deepseek-ai/dsh-experimental-plugin-market-bundle";

pub const PATCHES: &[(&str, &str)] = &[(
    "cordis.patch.yml",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/oracle/cordis.patch.yml"
    )),
)];
