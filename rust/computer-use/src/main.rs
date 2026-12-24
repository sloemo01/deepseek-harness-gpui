//! DSH's computer use program.
//!
//! It links trycua's Cua Driver SDK and answers one JSON request per line on
//! standard input with one JSON line on standard output. DSH starts it as a
//! child, so macOS checks the permissions of DSH, not of this program.

#[cfg(target_os = "macos")]
mod applications;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod park;
#[cfg(target_os = "macos")]
mod stream;

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(macos::main());
}

#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() {
    std::process::exit(windows::main());
}

#[cfg(not(any(target_os = "macos", windows)))]
fn main() {
    eprintln!("dsh-computer-use runs on macOS only");
    std::process::exit(1);
}
