# cc-remote

Runs tools on other machines, and says when it is worth it. A command goes there with the files that it reads, runs in a folder of its own with a clean environment, and what it makes comes back checked.

It is for tools: compilers, tests, checks. It knows nothing of agents, and Claude Code stays here. It goes through the `ssh` of the system, and nothing has to be installed there: a shell, `tar`, `find`, `xargs`, `sed` and `sha256sum` or `shasum` are enough.

## Which machines

`hosts.toml` in the lab:

```toml
[host.mini]
address = "mini.example"          # or a name in the configuration of ssh
user = "ada"                      # everything from here on can be left out
port = 22
identity = "~/.ssh/mini"          # only ssh reads it
known_hosts = "known_hosts"       # from the folder of the lab. By default, that of ssh
folder = "~/.cache/cc-remote"     # where to work there
path = ["/opt/homebrew/bin"]      # folders with programs, before those of the system
env = { CARGO_HOME = "/Users/ada/.cargo", RUSTUP_HOME = "/Users/ada/.rustup" }
```

## Commands

| Command | What it does |
|---|---|
| `check` | What each machine is, which tools and versions it has (`--tool`), and whether a program that is made there runs here. It ends with 1 if one does not answer or lacks something |
| `run --host H … -- COMMAND` | Runs it there. It ends with what the command ends with |
| `run --host H --compare … -- COMMAND` | Runs it here and there, one after the other, and says what is saved. It ends with 1 if going there is not worth it |
| `spread tests` | Builds the tests of a Cargo workspace once, here, and runs them in parts on several machines. It ends with 1 if some test fails |
| `spread build` | Makes the programs of a workspace, each one whole on one machine, and brings them back checked. It ends with 1 if one does not compile |
| `spread crates` | Builds a workspace here, as `cargo build` does, while other machines make the code of its libraries. It ends with 1 if it does not compile |
| `probe spread` | Measures what sharing gives, as `remote.spread` |
| `probe` | Measures the way: `remote.connect` and `remote.round_trip` (`wall_ms`), and `remote.send` (`sent_bytes_per_s`) |

```sh
cc-remote check --tool cargo --tool git
cc-remote run --host mini --input 'src/**' --input Cargo.toml --input Cargo.lock --output target/release/tool -- cargo build --release
cc-remote run --host mini --compare --samples 5 --input . --input '!target' -- cargo test
cc-remote probe --host mini --bytes 10000000
cc-remote spread tests --host mini --host maxi --compare
cc-remote spread build --host mini --release --to dist
cc-remote spread crates --host mini --release
cc-remote spread crates --host mini --release --check
cc-remote probe spread --what build --samples 5
```

`--input` takes the same patterns as [`cc-cache`](../cc-cache). Put `cc-cache run … -- cc-remote run …` around it and the result is also kept here.

## How it goes

1. We say which contents the command needs, and the other machine says which ones it does not have. Only those are sent. They stay there for the next time, until nobody has used them for 30 days.
2. The files go into a new folder and are compared with what they are here. If something that was kept there is damaged, it is sent again.
3. The command runs with `HOME` and `TMPDIR` of its own, the `PATH` of the system and of `hosts.toml`, and only the variables of `hosts.toml` and of `--env`.
4. What it makes comes back with a hash of each file, and gets its place here only when all of it is right. A link that goes outside of the outputs is not taken.
5. The folder there is deleted. If the connection is cut, or this program dies, the machine there notices, ends the command and deletes the folder. If the machine itself goes down, the next run cleans up.

A command that takes longer than `--timeout` is ended with all that it started.

## What is never done

- An unknown machine is not taken: its key has to be in `known_hosts` (`StrictHostKeyChecking=yes`), and nobody asks.
- Our ssh agent is not lent to the other machine, and no port is forwarded.
- The words of a command are not interpreted on the way. They, and the values of variables, go through standard input and not as arguments of ssh.

## When it is worth it

`--compare` says how long the command takes here and there, and what the way costs with nothing to send. From that it works out from how long a command like this one is worth it, and how much content can be sent before the time saved is gone. Both are estimates, and each one says how it was made. If too little was sent to know how fast the network is, the second one is unknown.

## Several machines at once

`spread` runs in a folder of a Cargo workspace and shares its work among the machines of `--host`, or all of `hosts.toml`, and this one, unless you say `--no-here`: its tests, its programs, or the libraries of one build. Whoever is free takes the next part. If a machine dies, its part goes to another one and it gets no more. Each part has one result, the first and only one that arrives whole. A part that was lost can have run twice, so tests that change something outside of their folder have to stand that. It ends with 2 if a part has no result at all.

It moves tools and never agents.

### Tests

They are built once, here. With [nextest](https://nexte.st) in the same version on every machine, they go in one archive and run in `--parts`, and at the end the tests that ran are compared with the list of those that there are: each one has to be there once. Without it, each test program of Cargo is one part. `--runner` says which way. Examples in the comments run in neither.

The other machines need no Rust, only a system where programs of this one run. What a test was told when it was compiled is of this machine: `env!("CARGO_MANIFEST_DIR")` and `env!("CARGO_BIN_EXE_name")` lead nowhere there. While it runs, `std::env::var` says the right ones. For tests that do the first, `--again-here` runs here again the parts that fail there, and then only that result counts. It says which ones they were.

### Programs

Each machine makes whole programs, and with `--tests` the test programs too. A machine takes part only if:

- `check` says that what is made there runs here (`--perhaps` also takes those that only may),
- `rustc -vV` and `cargo -V` say the same as here, in the workspace, with its `rust-toolchain.toml`,
- the variables and the `config.toml` of Cargo that change what is compiled are the same. Our variables, such as `RUSTFLAGS`, go there. Of that file only a hash of the parts for builds leaves the machine,
- nobody has asked for `target-cpu=native`, which is another thing on each machine.

What comes back is compared with its hash, and the paths of the other machine are changed to ours. If one is still inside, the program asked for it with `env!`, so it would look for a folder that is not here: it is made again here. All of them go to `target/spread/PROFILE`, and what Cargo keeps in `target/` is not touched. Each one is as `cargo build --package P --bin NAME` makes it, which can have fewer features in its libraries than a build of the whole workspace.

Each machine keeps a folder for the workspace, in `targets/`, so the next time it compiles only what changed. It is one run at a time: another one begins from nothing in a folder of its own. It goes when nobody has used it for 30 days. `--cold` neither uses it nor leaves anything. `CARGO_HOME` and `RUSTUP_HOME` have to be in `env` of `hosts.toml`, because a command there has a new `HOME`. Libraries come from the registry, through the other machine, or from what it has with `--offline`.

### Libraries

`spread crates` is for one build that you wait for. Cargo runs here, in its own folder, and at the end everything is there as `cargo build` leaves it: the next one finds nothing to do.

1. Cargo calls this program in the place of rustc. It asks for the libraries in its usual order, those of the registry too.
2. This machine compiles each library until its metadata is done, because that is what the ones that need it wait for. Then it goes on with the next one.
3. What is left of it is its code. Another machine compiles the whole library again, with the same compiler and the same files, and sends back the code. If a processor is free here, this machine makes it too, and the first one counts.
4. The code of another machine gets its place only if it has inside the same metadata as ours, byte for byte. That has a hash of all that the library is, so both have compiled the same thing. If it is not the same, or the machine dies or takes more than a quarter of `--timeout` for one, or something does not compile there, this machine makes it. So errors and warnings are always those of the compiler of here.

`--jobs` says how many things this machine does at once, and without it there is one for each processor. Cargo gets one turn more for each library whose code others can make, and none for build scripts and the compilers of C that they start.

A machine takes part only if:

- `check` says that what is made here runs there, because macros are made here and run there (`--perhaps` also takes those that only may),
- `rustc -vV` says the same as here in the workspace,
- both have the source of the standard library or neither has it (`rustup component add rust-src`): with only one, the same library gets another hash,
- nobody has asked for `target-cpu=native`.

Here it needs Cargo 1.100 or newer, that says which libraries each one needs. With an older one all of it is made here, and it says so.

What only this machine makes, and at the end it says how much there was of each:

- macros, build scripts, programs and tests: they have a linker, or run while others compile,
- libraries with C inside,
- libraries that take less than a quarter of a second until their metadata, that have little code,
- with the profile `dev`, the packages of the workspace, because Cargo builds them in parts and keeps those that did not change. With `CARGO_INCREMENTAL=0` or with `--release` they are shared too,
- whatever has read something that may not leave, and all that needs it.

If you have a `RUSTC_WRAPPER`, such as [`sccache`](https://github.com/mozilla/sccache), it does nothing in this build. For one that is only on another machine, `spread build` uses it.

`--check` makes everything here, from nothing, and has the others make all the libraries again: it compares the code byte for byte, and ends with 1 if one is not the same, or with 2 if nobody was left to compare all of them. What does not compile there is only told, because this machine would make it. Do it once with a new machine. A normal build only looks at the metadata, so it finds what is wrong by accident, and not a machine that wants to deceive you.

### What leaves this machine

- For tests: the programs, and the files of the workspace.
- For programs: the files of the workspace, without the target folder.
- For each library that another machine makes: its sources, also those that Cargo has brought; the metadata of the libraries that it needs; the macros, as programs; and what Cargo and the build scripts tell the compiler.

Files that Git ignores never do, nor those that `--leave-out` names. For libraries this counts too for what is inside of their metadata: if one has read such a file, or a variable of yours that `--env` does not name, neither it nor those that need it go anywhere. A link counts as the file that it leads to: with one to something that stays, the library stays too, and `tests` and `build` say which one it is and do nothing. So does `crates` if it is `rust-toolchain.toml` or `.cargo/config.toml`, because those go first, to ask which tools there are.

Build scripts and macros are programs, and nobody knows what they read by themselves. What they make does go: a macro that puts a key of yours into a library puts it into its metadata. If you have one like that, name the folder of the library with `--leave-out`, and neither it nor those that need it go.

### Whether it was worth it

`--compare` does the same on this machine alone, and for programs and libraries everybody begins from nothing. It says what was saved. For tests and programs also what the way cost, from how much work it would be worth it, and how much could be sent: the work is that of the machine that worked for longest, and all the rest of the time is the way. Without `--compare`, the time of this machine alone is an estimate for tests, from the parts that ran here, and unknown for the others.

With two halves of one machine of GitHub, sharing the libraries took a sixth off a build for release, and nothing off one in `dev`: [what was measured](../../results/2026-12-github-linux/README.md#what-it-says). So ask yours before you keep a machine for it.

`probe spread` prints one measure, `remote.spread`, with the labels `what`, `how` and `hosts`:

| Name | What it is |
|---|---|
| `wall_ms` | From the first question to a machine until the last result. Building the tests, that is the same in both ways, is not in it. With `--who here`, what this machine takes alone |
| `here_ms`, `saved_ms` | What this machine takes alone, and how much less the others make it. Only with `--who both` |
| `way_ms` | Connecting, sending, preparing and bringing back, added up for all the machines, which do it at the same time |
| `sent_bytes`, `received_bytes` | Of all of them |
| `worth_from_ms` | From how much work here it is worth it, as an estimate. It is not there if it never is |
| `machines_lost` | How many could not go on |

## What it cannot know

- Whether what a command makes there is good here beyond the system, the processor and the version of the C library or of macOS. `check` says "may" when it depends.
- What the command reads there that is not an input: the tools of that machine are its own. Compare their versions with `check`.
- The time there by its own clock: all the times are of here, so the command has inside what its last word needed to arrive.
- Whether a program that another machine made was linked with other libraries of the system: their versions are not compared. Nor a path of that machine that a program puts together from pieces.
- Names of files with a backslash or a line break cannot go. Links go as the file that they point to.
- It is a clean folder and not a jail: the command runs as that user, and can do what the user can. Use a user of its own there.
