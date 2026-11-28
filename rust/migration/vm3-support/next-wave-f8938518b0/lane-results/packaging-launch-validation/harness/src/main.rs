mod u014a {
    #[path = "/Users/devin/dsh6-lane-packaging-launch-validation/rust/apps/desktop/src/units/u014a/support.rs"]
    pub mod support;
    #[path = "/Users/devin/dsh6-lane-packaging-launch-validation/rust/apps/desktop/src/units/u014a/windows_sign.rs"]
    pub mod windows_sign;
    #[path = "/Users/devin/dsh6-lane-packaging-launch-validation/rust/apps/desktop/src/units/u014a/electron_builder_config.rs"]
    pub mod electron_builder_config;
}

use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).expect("locale fixture directory");
    let output = std::env::args().nth(2);
    match u014a::electron_builder_config::read_installer_locales(Path::new(&dir)) {
        Ok(locales) => {
            println!("rust-accept");
            if let Some(output) = output {
                std::fs::write(
                    output,
                    u014a::electron_builder_config::render_installer_strings(&locales),
                )
                .expect("write rendered installer strings");
            }
        }
        Err(error) => println!("rust-reject: {error}"),
    }
}
