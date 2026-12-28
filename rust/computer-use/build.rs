//! The driver's version, and the link argument its Swift bridge needs.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    // The vendored crates take their version from this workspace.
    let manifest = std::fs::read_to_string("Cargo.toml").expect("Cargo.toml");
    let version = manifest
        .split_once("[workspace.package]")
        .and_then(|(_, rest)| rest.split_once("version = \"")?.1.split('"').next())
        .expect("the workspace's version");
    println!("cargo:rustc-env=DRIVER_VERSION={version}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // Cargo drops the run path a transitive dependency asks for.
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
}
