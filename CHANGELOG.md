# Changes

What changes for whoever uses the lab, newest first. The format is that of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Until 1.0, anything can change between 0.x versions.

A change that makes old numbers not comparable with new ones, such as another way to work out a metric, says so in bold.

## [Unreleased]

### Added

- `cc-report table` gives runs, metrics, samples, events and experiments to other programs, as CSV or as JSON lines.
- `cc-remote spread` runs the tests of a workspace in parts, and makes its programs, on several machines at once.
- The first version: sixteen programs that measure, compare and decide, ten tasks with hidden checks, twelve benchmarks and an initial list of experiments. [docs/architecture.md](docs/architecture.md) has the parts, and [docs/coverage.md](docs/coverage.md) what is missing.
- [`pieces/`](pieces): experiments that cost nothing, also the real Claude Code with our provider, and [what came out of them on Linux](results/2026-12-github-linux/README.md). For them, `simulate` and `select` in a command or a probe.

### Fixed

- `cc-bench check` and an arm with `mcp_config` did not find their files if `--lab` was a relative path, and two labs that were both said as `.` shared their sockets.
- `cc-disk worktree add` failed if somebody was making another worktree at that moment, and could leave its branch behind.
- `cc-bench` measured for hours with a program that did not say the number that decides. Now that is a failure.
- `cc-report` judged an experiment by what its file says now. What was written before measuring decides, and the answer says what has changed since.
- `cc-bench` did not notice that somebody had built the program that it measures again, halfway. The runs of the new one are left out, and they say why.
- `cc-mcp proxy` kept in memory whatever a client did not read. Now that has a limit, and such a client is hung up on.

[Unreleased]: https://github.com/manurueda/extreme-performance-lab/commits/main
