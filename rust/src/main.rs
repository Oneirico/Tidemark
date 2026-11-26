//! The entry point; nothing else.
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    tidemark::cli::main(&args)
}
