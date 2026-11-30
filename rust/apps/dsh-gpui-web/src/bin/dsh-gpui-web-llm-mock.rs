//! CLI adapter for the shared keyless model server used by the composer E2E.

use dsh_test_support_llm_mock_server::units::u081b::run_mock_llm_server_bin;

#[tokio::main]
async fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let status =
        run_mock_llm_server_bin(&args, |line| println!("{line}"), |line| eprintln!("{line}")).await;
    std::process::exit(status);
}
