//! How long it takes until a session can use a server: started from nothing, and through the proxy.

use crate::client::{Client, Options, Problem, ms};
use crate::config::{Server, Transport};
use lab_core::measure::{Measure, Unit};
use std::path::PathBuf;
use std::time::Instant;

/// How to reach the server.
#[derive(Debug, Clone)]
pub enum Way {
    /// As it is written down.
    Alone,
    /// Through our shim, whose program and arguments these are.
    Proxy(PathBuf, Vec<String>),
}

/// Starts a server so many times, asks for its tools, and ends it. The age is found out before, so that it is not in the
/// time.
pub async fn start(server: &Server, way: &Way, repeats: usize, options: &Options) -> Result<Measure, Problem> {
    let mut server = server.clone();
    let via = match way {
        Way::Alone => "alone",
        Way::Proxy(program, args) => {
            let Transport::Stdio { env, folder, .. } = &server.transport else {
                return Err(Problem::Invalid("only servers that are programs can be shared".to_owned()));
            };
            server.transport = Transport::Stdio {
                command: program.to_string_lossy().into_owned(),
                args: args.clone(),
                env: env.clone(),
                folder: folder.clone(),
            };
            "proxy"
        }
    };
    let first = Client::connect(&server, options).await?;
    let options = Options { era: Some(first.hello.era), ..options.clone() };
    let mut measure = Measure::new("mcp.start")
        .label("server", &server.name)
        .label("transport", server.transport.kind())
        .label("era", first.hello.era.name())
        .label("version", &first.hello.version)
        .label("via", via);
    first.close().await;
    for _ in 0..repeats {
        let started = Instant::now();
        let client = match Client::connect(&server, &options).await {
            Ok(client) => client,
            Err(problem) => {
                measure.failed(problem.kind());
                continue;
            }
        };
        let listing = Instant::now();
        match client.tools().await {
            Ok(tools) => {
                measure.sample("ready_ms", Unit::Ms, client.hello.ready_ms);
                measure.sample("list_ms", Unit::Ms, ms(listing));
                measure.sample("start_ms", Unit::Ms, ms(started));
                measure.sample("tools", Unit::Count, tools.tools.len() as f64);
            }
            Err(problem) => measure.failed(problem.kind()),
        }
        client.close().await;
    }
    Ok(measure)
}
