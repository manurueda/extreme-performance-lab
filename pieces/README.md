# Pieces

A lab inside of the lab, for what costs no money: what a piece takes, such as a multiplexer, a worktree or a server of MCP, and what the real Claude Code does by itself when [our own provider](../crates/cc-sim) answers at once. No model takes part, so nothing here says what a task gains. It says which pieces are worth trying in [whole tasks](../experiments), and which are too small to look at.

| Experiment | What | Line | What decides |
|---|---|---|---|
| [EXP-P01](experiments/EXP-P01.toml) | The same output without a multiplexer, in tmux and in Zellij | terminal | `drain_ms` |
| [EXP-P02](experiments/EXP-P02.toml) | The light renderer, or everything as it comes | terminal | `total_ms` |
| [EXP-P03](experiments/EXP-P03.toml) | More and more terminals at once | terminal | `round_trip_ms_p50` |
| [EXP-P04](experiments/EXP-P04.toml) | Being sure that something is written, and doing several things at once on the disk | filesystem | `latency_ms_p50` |
| [EXP-P05](experiments/EXP-P05.toml) | A copy of a repository, on a volume that can share blocks | filesystem | `wall_ms` |
| [EXP-P06](experiments/EXP-P06.toml) | Worktrees, one alone or several at once | filesystem | `whole_ms` |
| [EXP-P07](experiments/EXP-P07.toml) | A server of MCP that starts for each session, or one that is there | mcp | `start_ms` |
| [EXP-P08](experiments/EXP-P08.toml) | The two ages of the protocol of MCP, with one call and with eight at once | mcp | `call_ms` |
| [EXP-P09](experiments/EXP-P09.toml) | Four builds at once, each on its own or with turns | build | `wall_ms` |
| [EXP-P10](experiments/EXP-P10.toml) | The start of Claude Code, cold and warm | runtime | `wall_ms` |
| [EXP-P11](experiments/EXP-P11.toml) | What measuring costs, with a provider that answers at once | observability | `wall_ms` |
| [EXP-P12](experiments/EXP-P12.toml) | Twenty rounds of a tool, one after another or at once | tools | `tvc_ms` |
| [EXP-P13](experiments/EXP-P13.toml) | More and more agents at once in one session | runtime | `tvc_ms` |
| [EXP-P14](experiments/EXP-P14.toml) | Several sessions at once, each with a server of MCP, or with one that they share | mcp | `tvc_ms` |
| [EXP-P15](experiments/EXP-P15.toml) | Ten files written, with a hook that Claude waits for, or not | runtime | `tvc_ms` |
| [EXP-P16](experiments/EXP-P16.toml) | What Claude Code prints: a stream, text, JSON, a terminal, or the Agent SDK | runtime | `tvc_ms` |
| [EXP-P17](experiments/EXP-P17.toml) | One server of MCP by stdio, by HTTP, and with several processes behind the proxy | mcp | `round_ms` |
| [EXP-P18](experiments/EXP-P18.toml) | A server of MCP as it is, the same one well configured, and one written again in Rust | mcp | `round_ms` |
| [EXP-P20](experiments/EXP-P20.toml) | Without plugins, with one that is empty, and with five that bring something | configuration | `tvc_ms` |
| [EXP-P21](experiments/EXP-P21.toml) | Ten messages to a process that stays, or a new process for each one | runtime | `piece_first_request_ms_p50` |

EXP-P10 to EXP-P16, EXP-P20 and EXP-P21 start Claude Code with our provider. Their results are `simulated`, and `cc-report` never puts them in a table with the others.

## Running them

```console
$ cargo build --release && export PATH="$PWD/target/release:$PATH"
$ pieces/prepare.sh                                    # the servers of MCP, the Agent SDK and a repository to copy
$ cc-bench --lab pieces plan EXP-P12
$ cc-bench --lab pieces run EXP-P12
$ cc-report --lab pieces experiment EXP-P12
$ cc-mcp --lab pieces proxy stop                       # after EXP-P07, EXP-P14, EXP-P17 and EXP-P18
```

The first lines of each file say what it needs. Leave out an arm with `--only`, saying the ones that stay. [`measure.yml`](../.github/workflows/measure.yml) runs all of them on Linux, and [results/](../results) has what came out.

What each number is, is in [the list](../docs/metrics.md) or, for a probe, in the README of its program.
