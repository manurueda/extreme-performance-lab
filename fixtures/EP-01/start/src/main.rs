use kv::shell::{self, End, Stop};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(folder), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: kv FOLDER < commands");
        return ExitCode::from(2);
    };
    let mut engine = match kv::Engine::open(Path::new(&folder)) {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("kv: {error}");
            return ExitCode::from(2);
        }
    };
    match shell::run(&mut engine, std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(End::Good) => ExitCode::SUCCESS,
        Ok(End::SomeFailed) => ExitCode::from(1),
        Err(Stop::Database(error)) => {
            eprintln!("kv: {error}");
            ExitCode::from(2)
        }
        Err(Stop::Terminal(error)) => {
            eprintln!("kv: {error}");
            ExitCode::from(2)
        }
    }
}
