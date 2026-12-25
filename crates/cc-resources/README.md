# cc-resources

It regulates the machine: turns for builds and tests, one jobserver for all of them, and services that are shared. It
knows nothing about agents. Whoever asks gets a turn when there is room, in the order in which they came, whatever
launched them. It is a program and a library, for macOS and Linux.

It listens on a Unix socket in a folder that only its owner can open, and asks the system who is at the other end.

## Turns

```sh
cc-resources run -- cargo build
cc-resources run --cpus 6 --memory 8G --label tests -- cargo nextest run -j 6
cc-resources status          # who has a turn, who waits, and why. Also --json and --prometheus
cc-resources serve           # `run` starts one by itself, that ends after ten minutes without anybody
cc-resources stop
```

`run` waits for its turn, passes on signals, and ends exactly as the command ends. Without a server it starts one, and if
that cannot be, it runs all the same and says so. `--require` refuses instead, and `--patience-s N` gives up after a while.

- `--cpus` is what the command keeps busy **for sure**. For Cargo it is 1, because it asks the jobserver for the rest.
  For something that does not know jobservers, such as tests that run, say how many run at once.
- `--memory` is what it may need. What is promised and not used yet is not given to anybody else.

What the turns leave of the processors is in the jobserver of GNU make, in its form with a named pipe. So several Cargos
share the processors, instead of starting as many compilers as there are processors each. A Cargo keeps the tokens that it
has while it has work for them. If another turn begins meanwhile, there are a few more compilers than processors until the
tokens come back: as many as the new turn has for sure, and with the 1 of a Cargo that is one. What somebody had who died comes back when nobody has a turn.

A turn is given when there are processors and memory, the system is not short of memory, the machine is not slowed down by
heat, there is room on the disk, and the disk is not what everybody waits for. If the first one does not fit, smaller ones may go before it, four times at most. If
nobody has a turn and it is only the machine, the first one goes in after 30 seconds: waiting does not mend what others do.

The disk is too busy when 80% of the last ten seconds went in waiting for it: then one more build would nearly always find
it taken. It only counts while somebody has a turn, because what others do with the disk may never end. `serve
--disk-waiting 0.95` is another limit, and `off` none. Linux says that number in `/proc/pressure/io`, and where the kernel
does not, it is unknown and in nobody's way. A Mac does not say it. There we work it out from how long its operations took
(80% is five at once, on average), and nobody has seen yet on a real Mac how well that tells a busy disk.

A turn is a connection. It ends when the connection closes, so nobody keeps one by dying. A `run` inside of another one
does not wait, because the one above has the turn.

`resources.jsonl` in `data/` has an [event](../lab-core/src/event.rs) when somebody asks, begins and ends. If the variable
`CC_LAB_RUN_ID` is there, they are of that run.

The lab is the one of `--lab`, of `CC_LAB_HOME`, or the nearest one above. If `CC_RESOURCES_LAB` has the folder of another
lab, that one gives the turns and holds the services, and all the rest, such as the logs, stays in the first one. So
`cc-bench` gives each run a lab of its own, and the same turns to those that run at once. `--lab` wins over both.

## Less to read

```sh
cc-resources digest -- cargo test -p lab-core
cc-resources run -- cc-resources digest -- cargo check --workspace
```

All that the command says goes to a file in `data/logs`, only for its owner. What is printed is how it ended, the errors
with their places, the tests that failed and why, and where the file is. It understands the messages of Cargo (and asks
for them), rustc, the tests of Rust, nextest, C compilers, TypeScript, pytest and Go. If a command fails and it does not
understand why, it prints the last lines as they are: a failure is never hidden. It ends as the command ends.

The file is not cleaned of secrets. It is what the command said, and [goes with `cc-report prune`](../lab-store#what-is-deleted).

## What to test

```sh
cc-resources affected                    # against where this work left origin/main, with what has no commit yet
cc-resources affected --base v1.0
cc-resources affected --all              # everything, as before putting it together
```

It prints the commands. The packages are those that the change touches and those that use them, by the graph of Cargo. A
file that is of no package, such as `Cargo.lock`, means everything. A text, such as `README.md`, only means whoever says its
name in their source.

## Services

`services.toml` in the lab:

```toml
[collector]
command = ["otelcol", "--config", "collector.yaml"]
health = { tcp = "127.0.0.1:4318" }   # or { socket = "/path" }, or { command = ["program", "argument"] }
start_ms = 15000                      # how long until it is well
every_ms = 5000                       # how often to look
restarts = 3                          # in ten minutes
linger_ms = 0                         # how long it stays without anybody
```

```sh
cc-resources services with collector -- cc-bench run EXP-0018
cc-resources services list
```

The first one that needs a service starts it, the others find it there, and it ends when the last one goes. What it says
is in `data/services`.

A server in the background, such as the one that `run` starts by itself, does not keep the variables of that session whose names say that they
are secrets, such as `API_TOKEN`, so its services do not have them either: whoever comes later would use them. What a
service needs goes in its `env`, or start the server yourself with `cc-resources serve`, without `--background`.

## What the queue is worth

```sh
cc-resources probe contention --copies 4 --prepare 'rm -rf target-{copy}' -- cargo build --target-dir target-{copy}
```

It runs the copies at once, on their own and with a queue, taking turns, and prints a measure for each way: `wall_ms` until
all have ended, `cpu_all_ms`, `copy_wall_ms` and `queue_ms` of each copy, `memory_pressure_worst` (0 to 2) and
`swap_used_bytes`.

## What builds and agents take from each other

```sh
cc-resources probe beside --builds 2 --agents 4 --agent 'grep -r "fn main" crates > /dev/null' --prepare 'rm -rf target-{copy}' -- cargo build --target-dir target-{copy}
```

Builds alone, agents alone and both at once, with turns for the builds and without them. An agent is any command: a script,
or Claude Code with a provider that is not the real one, as [EXP-P19](../../pieces/experiments/EXP-P19.toml) does. It prints
a measure for each way, `what` is there (`builds`, `agents` or `both`) and with which `queue`, with `wall_ms` until all
have ended, `build_wall_ms`, `agent_wall_ms`, `queue_ms`, and what the machine was like as above. In `both` there is also
what each one takes alone and which share more it took: `build_lost_ratio` and `agent_lost_ratio`.

Inside of the builds it tells the compilers from the linkers: `rustc_ms` and `linker_ms` of each one, `rustc_busy_ms` and
`linker_busy_ms` while there was any, `rustc_linker_ms` while there were both, and `rustc_peak` and `linker_peak`.
[The list](../../docs/metrics.md#builds-beside-agents) says what each one is. For that, this program goes in the place of
rustc, as its `RUSTC_WRAPPER`, and of the linker that rustc would start, and starts the real ones with the same
arguments. What is built is the same, and it works with the stable Rust. What it does not see: a linker with a
`linker-flavor` that is not called through `cc`, such as `rust-lld`, a build script, which is time of the build and of nobody here, and what
another `RUSTC_WRAPPER` would do, because it is not used. The notes are in a temporary folder that goes at the end, and a round where
something failed is not in any number.

## As a library

```rust,no_run
use cc_resources::{Ask, client::Start, lease};
use lab_core::lab::Lab;
use std::process::Command;

let lab = Lab::find(None)?;
let ask = Ask { label: "cargo build".into(), ..Ask::default() };
let mut turn = lease(&lab, &ask, &Start::find(), |ahead, why| eprintln!("{ahead} before: {why}"))?;
let mut command = Command::new("cargo");
turn.prepare(command.arg("build"));
let mut child = command.spawn()?;
turn.started(child.id());
turn.finish(child.wait()?.code());
# Ok::<(), Box<dyn std::error::Error>>(())
```

`client::hold` does the same for a service.

## What it cannot do

- **Regulate who does not ask.** A build that is started without `run` is only seen as less memory.
- **Make a Cargo use fewer compilers at once than one.** Each turn has one processor that nobody can take.
- **The make of a Mac** (3.81) does not know named pipes, and gets no jobserver. From 4.4 on it does.
- **Nextest** takes part while it builds, not while it runs the tests: give it `-j`, and the same to `--cpus`.
- **Tell whose a token is.** If a Cargo is killed while others work, there are fewer to share until nobody has a turn.
- **A `run` that is ended with `SIGKILL`** loses its turn, and cannot tell its command, which goes on.
- **Services of a server that is ended with `SIGKILL`** go on, on a Mac.
