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
| `probe` | Measures the way: `remote.connect` and `remote.round_trip` (`wall_ms`), and `remote.send` (`sent_bytes_per_s`) |

```sh
cc-remote check --tool cargo --tool git
cc-remote run --host mini --input 'src/**' --input Cargo.toml --input Cargo.lock --output target/release/tool -- cargo build --release
cc-remote run --host mini --compare --samples 5 --input . --input '!target' -- cargo test
cc-remote probe --host mini --bytes 10000000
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

## What it cannot know

- Whether what a command makes there is good here beyond the system, the processor and the version of the C library or of macOS. `check` says "may" when it depends.
- What the command reads there that is not an input: the tools of that machine are its own. Compare their versions with `check`.
- The time there by its own clock: all the times are of here, so the command has inside what its last word needed to arrive.
- Names of files with a backslash or a line break cannot go. Links go as the file that they point to.
- It is a clean folder and not a jail: the command runs as that user, and can do what the user can. Use a user of its own there.
