#[path = "../icons_cli.rs"]
pub mod icons_cli;

fn main() -> std::process::ExitCode {
    icons_cli::run(icons_cli::Tool::Export)
}
