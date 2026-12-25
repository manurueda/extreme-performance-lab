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
cc-host inventory --save              # hardware, heat, watts, shell, tools, disks, network, what else runs. It only looks
```

`watch` writes [events](../lab-core/src/event.rs) of the lab: one `host_sample`, and one `process_sample` for each
program that it follows, with all that the program has started. It ends when those programs have ended.

`programs` of a `process_sample` has the same by program: processor, memory and how many processes. It only has those that
changed since the sample before, so keep the last one of each. `own` is the program itself, and `branch` what the program
started that this one is or comes from. Without a `name` it is the time of processes that ended before anybody saw them use
it, and `waited_by` is who waited for them. All the times add up to `cpu_ms`. After 256 programs, the rest are `(others)`.

`inventory` tells start-up files by name and size and does not open them. Addresses, names of volumes and the name of
whoever is logged in are left out. `--save` keeps it in `private/`, only for its owner.

### Probes

Each one prints [measures](../lab-core/src/measure.rs), a line of JSON each.

```sh
cc-host probe sustained --seconds 600 # the same work for ten minutes: speed, heat, energy, which cores
cc-host probe qos                     # the same work with each priority, at rest and with every processor busy
cc-host probe memory                  # more and more memory, and it stops before the machine suffers
cc-host probe gpu                     # from which size on Metal is faster than the processors at searching
cc-host probe neural                  # from how many pieces on the Neural Engine is faster at ranking them
cc-host probe deep -- cargo check     # a command under samply, sample, xctrace or perf, if one is installed
```

| Probe | What its own numbers are |
|---|---|
| `host.sustained` | `work_per_s`: units of about 0.1 ms of one core. `speed_kept_ratio`: the last quarter of the time against the first. `thermal_level`: 0 to 3, from nominal to critical. `performance_core_ratio`: processor time on performance cores |
| `host.qos` | `work_ms`: a fixed amount of work. `class` is the priority, and `load` is `idle` or `busy`. One that takes more than `--longest-s` is not asked again: with every processor busy, the lowest ones may wait for minutes |
| `host.memory` | `first_touch_bytes_per_s`, `read_all_bytes_per_s`, `taken_bytes`, and after each step `memory_available_bytes` and `swap_used_bytes` of the whole machine. The label `stopped_by` says why it stopped |
| `host.gpu` | `wall_ms` and `searched_bytes_per_s` of each `way` and size. `gpu` has the text already where Metal sees it, and `gpu-with-copy` has not |
| `host.gpu.worth` | `worth_from_bytes`: from that size on, the graphics processor was always faster. If it never was, it is not there |
| `host.neural` | `wall_ms` of one search for each `way` and `count` of pieces, `load_ms`, `energy_mj` of this process, `score_error_ratio`: how far the worst score is from the right one. `planned_on` is where Core ML said that it would run, and `ran_on` is always `unknown` |
| `host.neural.worth` | `worth_from_count`: from that many pieces on, the Neural Engine was always faster than every way with only the processor. If it is not there, a note says why |
| `host.deep` | `wall_ms` and the others of one command, and with root `power_w` from `powermetrics`. The label `profile` is the file |

### The Neural Engine

`probe neural` ranks pieces of code or text by similarity: every piece is a row of numbers, and so is the question. That
is what a search by meaning does after some model has made the rows. The rows here are made up, with ten that have to be
found, so nothing is downloaded and no model comes with the lab. The one that Core ML needs is one matrix and one
multiplication, and is made in memory at run time. It has nothing to do with the inference of Claude, which stays where
it is.

- **Four ways:** our own loop with one thread (`cpu-one`) and with all (`cpu-all`), and the same model in Core ML with
  only the processor (`coreml-cpu`) and with the Neural Engine allowed (`coreml-neural`).
- **The same answer:** each score within 0.01 of the right one, and the same ten pieces in the same order. If not, that
  way has no time.
- **Where it ran:** [`MLComputePlan`](https://developer.apple.com/documentation/coreml/mlcomputeplan-1w21n) says before
  running which device Core ML prefers. [Allowing a device](https://developer.apple.com/documentation/coreml/mlcomputeunits)
  is not using it, and nothing says it afterwards. If the plan does not have all of the work there, the time is not
  called one of the Neural Engine. `neural_footprint_bytes`, if it is there, is memory that the system counts for this
  process and that device: a hint, and no proof.
- **Whether it is worth it:** `repaid_after_count` is after how many searches the time of `load_ms` is won back.
- **Why not the embeddings of the system:**
  [`NLContextualEmbedding`](https://developer.apple.com/documentation/naturallanguage/nlcontextualembedding) can need a
  download, and no option of it says where it runs, so there would be nothing to compare.

It takes macOS 14 for the devices and 14.4 for the plan. Without Core ML or a Neural Engine it says so in a line and ends
with 2. Core ML may keep what it prepares in the caches of the user, and we do not touch that.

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

- **What only the processors of a Mac draw.** Only root may. `power_w` is there what the whole machine draws, with its
  screen, and `energy_mj` is of each process. On Linux `power_w` is only of the processors, and only root may know it.
- **The temperature of every Mac.** It is that of the hottest core. This and `power_w` come from the controller of the
  machine (SMC), which anybody may ask and Apple does not document. A Mac that calls its sensors something else says
  nothing.
- **The energy of processes that began and ended between two looks**, and what a process used between the last look and
  its end. The system adds processor time to the parent, and not energy, nor on a Mac what went to the disks. So these
  are never more than the truth, and can be less.
- **Processes of other users**, on a Mac: they count as processes, without numbers.
- **`energy_mj` of `measure`** is of the first process, without its children.
- **How busy the graphics processor is** is for the whole machine. Nobody says over how long.
- **Where Core ML ran something**, and whether `energy_mj` has the Neural Engine in it. Nobody says.
- **Virtual machines** do not count energy or performance cores.
- **How short of memory Linux is** comes from its pressure numbers with lines of ours: 10 % of the last ten seconds with
  somebody waiting for memory is a warning, and with everybody waiting is critical.
