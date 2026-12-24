# cc-host

The machine: how it is, what it is, what one program costs, and what it can take. It is a program and a library. It
needs no root and changes nothing. macOS on Apple silicon comes first, and Linux has whatever `/proc` and `/sys` say.

What a system does not say, or says only to root, is `unknown` (or not there in JSON). It is never a zero.

## Commands

All of them take `--lab FOLDER` and `--json`.

```sh
cc-host sample                        # how the machine is now, looking for half a second
cc-host watch --every-ms 500 --pid claude=4242 --out events.jsonl
cc-host environment --tools rustc,git # where a run would happen: what has to be the same to compare two of them
cc-host inventory --save              # hardware, shell, tools, disks, network, what else runs. It only looks
```

`watch` writes [events](../lab-core/src/event.rs) of the lab: one `host_sample`, and one `process_sample` for each
program that it follows, with all that the program has started. It ends when those programs have ended.

`inventory` tells start-up files by name and size and does not open them. Addresses, names of volumes and the name of
whoever is logged in are left out. `--save` keeps it in `private/`, only for its owner.

### Probes

Each one prints [measures](../lab-core/src/measure.rs), a line of JSON each.

```sh
cc-host probe sustained --seconds 600 # the same work for ten minutes: speed, heat, energy, which cores
cc-host probe qos                     # the same work with each priority, at rest and with every processor busy
cc-host probe memory                  # more and more memory, and it stops before the machine suffers
cc-host probe gpu                     # from which size on Metal is faster than the processors at searching
cc-host probe deep -- cargo check     # a command under samply, sample, xctrace or perf, if one is installed
```

| Probe | What its own numbers are |
|---|---|
| `host.sustained` | `work_per_s`: units of about 0.1 ms of one core. `speed_kept_ratio`: the last quarter of the time against the first. `thermal_level`: 0 to 3, from nominal to critical. `performance_core_ratio`: processor time on performance cores |
| `host.qos` | `work_ms`: a fixed amount of work. `class` is the priority, and `load` is `idle` or `busy` |
| `host.memory` | `first_touch_bytes_per_s`, `read_all_bytes_per_s`, `taken_bytes`. The label `stopped_by` says why it stopped |
| `host.gpu` | `wall_ms` and `searched_bytes_per_s` of each `way` and size. `gpu` has the text already where Metal sees it, and `gpu-with-copy` has not |
| `host.gpu.worth` | `worth_from_bytes`: from that size on, the graphics processor was always faster. If it never was, it is not there |
| `host.deep` | `wall_ms` and the others of one command, and with root `power_w` from `powermetrics`. The label `profile` is the file |

To compare power modes, choose one in System Settings and run `sustained` in each one: the label `power_mode` says which
it was. The program does not change it.

## As a library

```rust,no_run
use cc_host::{Sampler, TreeSampler, environment, measure};
use std::{process::Command, time::Duration};

let mut machine = Sampler::new(".");
let sample = machine.sample(); // how busy it was since `new`, or since the last sample

let mut tree = TreeSampler::new("claude", 4242);
let all = tree.sample(); // the program and what it has started, without counting anything twice

let mut command = Command::new("cargo");
command.arg("check");
let finished = measure(command, Some(Duration::from_secs(600)))?; // wall, user, system, memory, and how it ended
# Ok::<(), std::io::Error>(())
```

`measure_with` also says the number of the process as soon as it is there. A program that uses either of them calls
`cc_host::guard::install()` at its beginning, so that Ctrl-C ends what it has started too.

## What it cannot know

- **Temperature and power of the chip on a Mac.** Only root may. `thermal` says how hard the system is slowing down.
- **The energy of processes that began and ended between two looks**, and what a process used between the last look and
  its end. The system adds processor time to the parent, and not energy, nor on a Mac what went to the disks. So these
  are never more than the truth, and can be less.
- **Processes of other users**, on a Mac: they count as processes, without numbers.
- **`energy_mj` of `measure`** is of the first process, without its children.
- **How busy the graphics processor is** is for the whole machine. Nobody says over how long.
- **Virtual machines** do not count energy or performance cores.
- **How short of memory Linux is** comes from its pressure numbers with lines of ours: 10 % of the last ten seconds with
  somebody waiting for memory is a warning, and with everybody waiting is critical.
