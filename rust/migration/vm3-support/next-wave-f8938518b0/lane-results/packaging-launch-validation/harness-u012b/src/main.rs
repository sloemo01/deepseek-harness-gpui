mod u012b {
    pub mod common {
        pub type Result<T> = anyhow::Result<T>;
    }
    #[path = "/Users/devin/dsh6-lane-packaging-launch-validation/rust/apps/desktop/src/units/u012b/installer_locales.rs"]
    pub mod installer_locales;
}

use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).expect("locale fixture directory");
    let output = std::env::args().nth(2).expect("output path");
    let locales = u012b::installer_locales::read_installer_locales(Path::new(&dir))
        .expect("locale validation");
    std::fs::write(
        output,
        u012b::installer_locales::render_installer_strings(&locales),
    )
    .expect("write rendered installer strings");
    println!("rust-u012b-rendered");
}
