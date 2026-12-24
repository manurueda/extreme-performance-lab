use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match hours::cli::run(&arguments) {
        Ok(text) => match std::io::stdout().write_all(text.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            // Whoever was reading has had enough.
            Err(_) => ExitCode::from(1),
        },
        Err(problem) => {
            eprintln!("hours: {problem}");
            ExitCode::from(problem.code())
        }
    }
}
