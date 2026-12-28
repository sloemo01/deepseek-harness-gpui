//! Exposes the native release version and the build label the sidebar shows.
//!
//! `DSH_PACKAGE_VERSION` is the version in `rust/VERSION`; `DSH_BUILD_LABEL`
//! appends the short git revision (`<version>-<sha>`), or equals the version
//! when git is unavailable.

use std::process::Command;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        live_capture();
    }
    println!("cargo:rerun-if-changed=../../VERSION");
    println!("cargo:rerun-if-changed=../../../.git/HEAD");
    let version = include_str!("../../VERSION").trim();
    let sha = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|sha| !sha.is_empty());
    let label = match sha {
        Some(sha) => format!("{version}-{sha}"),
        None => version.to_owned(),
    };
    println!("cargo:rustc-env=DSH_PACKAGE_VERSION={version}");
    println!("cargo:rustc-env=DSH_BUILD_LABEL={label}");
}

// A small ARC bridge keeps the Apple SDK types out of shared GPUI code. Use
// the *target* architecture, including when packaging a universal application.
fn live_capture() {
    const SOURCES: [&str; 5] = [
        "src/platform/live_capture.m",
        "src/platform/stop_key.m",
        "src/platform/compact_windows.m",
        "src/platform/screen_glow.m",
        "src/platform/notices.m",
    ];
    for source in SOURCES {
        println!("cargo:rerun-if-changed={source}");
    }
    for key in ["MACOSX_DEPLOYMENT_TARGET", "SDKROOT", "DEVELOPER_DIR"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("unsupported macOS architecture: {other}"),
    };
    // 13.5 is the bundle's minimum OS. Honor a newer explicit deployment target.
    let minimum = std::env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "13.5".into());
    let mut objects = Vec::new();
    for source in SOURCES {
        let name = std::path::Path::new(source).file_stem().unwrap();
        let object = out.join(name).with_extension("o");
        let mut clang = Command::new("xcrun");
        clang.args([
            "--sdk",
            "macosx",
            "clang",
            "-arch",
            arch,
            "-fobjc-arc",
            "-fblocks",
            "-O2",
        ]);
        clang.arg(format!("-mmacosx-version-min={minimum}"));
        let status = clang
            .args(["-c", source, "-o"])
            .arg(&object)
            .status()
            .expect("run xcrun clang");
        assert!(status.success(), "compiling {source} failed");
        objects.push(object);
    }
    let status = Command::new("xcrun")
        .args(["--sdk", "macosx", "libtool", "-static", "-o"])
        .arg(out.join("libdsh_live_capture.a"))
        .args(&objects)
        .status()
        .expect("run xcrun libtool");
    assert!(status.success(), "archiving the native bridges failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=dsh_live_capture");
    println!("cargo:rustc-link-lib=objc");
    // `@available` calls a helper that Rust's standard library also defines, but
    // link-time optimization removes that copy because no Rust code uses it.
    let runtime = Command::new("xcrun")
        .args(["--sdk", "macosx", "clang", "-print-libgcc-file-name"])
        .output()
        .expect("run xcrun clang");
    assert!(runtime.status.success(), "locating the clang runtime failed");
    let runtime = std::path::PathBuf::from(String::from_utf8_lossy(&runtime.stdout).trim());
    println!("cargo:rustc-link-search=native={}", runtime.parent().unwrap().display());
    println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
    for framework in [
        "AppKit",
        "Foundation",
        "CoreGraphics",
        "CoreVideo",
        "CoreMedia",
        "ScreenCaptureKit",
        "QuartzCore",
        "Carbon",
        "ImageIO",
        "UserNotifications",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
