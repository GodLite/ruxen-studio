// Build/test equivalent of the desktop "agent-local" subcommand.
fn main() {
    std::process::exit(rustudio_core::agent_local::run(
        &std::env::args().skip(1).collect::<Vec<_>>(),
    ));
}
