#[path = "../defaults_cli.rs"]
pub mod defaults_cli;

fn main() -> std::process::ExitCode {
    defaults_cli::run(defaults_cli::Tool::Write)
}
