#[cfg(windows)]
fn main() {
    use dsh_sandbox_sandbox_windows_acl::units::u108c::run_runner_native;

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    std::process::exit(run_runner_native(&args) as i32);
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("windows-acl-runner requires Windows");
    std::process::ExitCode::FAILURE
}
