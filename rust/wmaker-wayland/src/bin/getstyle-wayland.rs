#[path = "../style_cli.rs"]
pub mod style_cli;

fn main() -> std::process::ExitCode {
    style_cli::run(style_cli::Tool::Get)
}
