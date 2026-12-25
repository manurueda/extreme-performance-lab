# cc-cache

Results of commands, by the content of everything that they depend on. When several agents build or test the same thing, the first one does the work and the others get what it made: files, output and exit code.

```sh
cc-cache run --input 'src/**' --input Cargo.toml --output target/doc -- cargo doc --no-deps
```

It is also a library: `Cache::run(&Ask, How, &mut Watch)`.

## What enters a key

| What | How |
|---|---|
| The command | Its words, its program (the content of its file) and the folder where it runs |
| Inputs | The content of every file of `--input`, also those that Git does not know, and whether they are programs. `.git` never |
| Commit | The commit and its tree. With `--any-commit` the content of the inputs is enough |
| Tools | For each `--tool`: its file, and what it says of its version. With Cargo or rustc, both of them without asking. On a Mac also the SDK: its place, its version and its build |
| What Cargo starts | The content of the file and where it really is, for `cc`, `ld`, the words of `CC` and `CXX`, each `linker`, `rustc`, `rustdoc` and wrapper of a `.cargo/config.toml` or a variable, and the program of a subcommand, such as `cargo-nextest`. Of a `RUSTC` also the compiler and the standard library that are next to it. **Nobody starts them to ask for their version**, because a script can do anything. Only a C compiler in `/usr/bin` is asked: on a Mac its file is the same whatever Xcode is there |
| Configuration | With Cargo or rustc: `rust-toolchain.toml`, every `.cargo/config.toml` up to the root and in `CARGO_HOME`, and every `Cargo.toml` above |
| Lock files | `Cargo.lock`, `package-lock.json`, `uv.lock`, `go.sum` and others like them, here and up to the root of the repository |
| Variables | `PATH`, `HOME`, the language, the time zone, those of C compilers, those of Cargo if it takes part, and each `--env` |
| The system | Its name, its version and its architecture |

Any change is another key, so nothing is ever out of date. The configuration of other tools is an input: `--input tsconfig.json`.

**A command does not get the variables that are not in the key**, except those that only say where to work or how fast (`TMPDIR`, `CARGO_TARGET_DIR`, `CARGO_HOME`, `CARGO_BUILD_JOBS`…). So it cannot depend on one in silence. If it needs another one, name it with `--env`.

The path of the folder is in the key, because compilers write it into what they make. If yours does not, `--any-folder` lets other worktrees use the result.

## Commands

| Command | What it does |
|---|---|
| `run … -- COMMAND` | Gives the result, or makes it. It ends with what the command ends with |
| `explain … -- COMMAND` | Says whether it is there, and if not, which part of the key changed. It runs nothing, and ends with 1 if it is not there |
| `stats` | Hits, misses, what was not kept and why, and about how much time was saved |
| `gc --max-size 10G --max-age 30` | Makes room: first what nobody has used for that many days, then what was used first. `--dry-run` only says it |
| `on KEY` | Uses a key again that was turned off |
| `probe` | Measures the command alone, a miss and a hit: `cache.command`, `cache.miss`, `cache.hit`, with `wall_ms` |

```sh
cc-cache explain --input src --output out -- make
cc-cache run --input src --output out --any-text --check-every 20 -- make
cc-cache gc --max-size 2G --dry-run
cc-cache probe --samples 50 --files 1000
```

## When it does not keep, and when it does not trust

- If several ask for the same key at once, one works and the others wait. If that one dies, another one goes on.
- If an input changed while the command ran, the result is not kept, also when the input was put back as it was.
- A failure is not kept, unless you say `--keep-failures`. Nor is a command that ran out of time, was stopped, printed more than 64 MiB or did not make one of its outputs.
- Everything is checked when it is read. If something is damaged it is a miss, and nothing in your folder changes.
- One of every 50 hits (`--check-every`) runs again and is compared. If the files, the exit code or the standard output are not the same, that key is turned off and it says so. With `--any-text` the output does not count, for commands that print how long they took.

## What it cannot know

- **Which files a command reads.** You say it. A file that you do not name can change without anybody seeing it, until one of the comparisons finds out. It warns if a pattern has no files, or if there are no patterns.
- **Tools that nobody names and we do not look for.** With Cargo or rustc: a linker that is only in the flags (`-C linker=`, `-fuse-ld=mold`), what a build script or a `runner` starts, libraries of the system, files that a `.cargo/config.toml` includes, and what `--config` says. With any other command: every program apart from its first word. Say `--tool mold`, or `--input` for a file. If a script starts Cargo, `--tool cargo` is what makes us look, and then the program of a subcommand needs a `--tool` too.
- **What a program that nobody named starts or loads.** Of a linker that is a script, a wrapper or a `cargo-something` there is its own file and no more. If it is small and starts another one, as the programs of rustup do, that one can change without anybody seeing it: `--tool` asks for its version. The `cargo`, `rustc` and what else is in a toolchain of rustup are known by what `cargo` and `rustc` say, so one of your own that is built again and says the same is not seen: name it with `RUSTC`.
- What comes from the network, from the clock or from chance.
- Files that were in an output folder before, and that the command does not make now: they stay, as they would if it ran.
- The order between standard output and standard error. It gives first one and then the other.

What a command leaves running when it ends is stopped, because a result has to be whole. A service that has to go on needs to be started apart.

Inside of a run of [`cc-bench`](../cc-bench#the-lab-of-a-run) the lab is an empty one that is only of that run, so the cache is cold when it begins, and shared by the agents in it.

The results are in `data/cache` of the lab, or where `--cache` or `CC_CACHE_DIR` say, and only their owner can open them. They have what the commands made and printed. Variables and commands are there only as fingerprints with a key of that cache, and the command also as text without what looks like a secret.
