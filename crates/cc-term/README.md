# cc-term

Terminals, shells and multiplexers: records them, replays the same output to each one, measures how long they take, and has a light renderer that gives a terminal only what changed.

It answers one part of the question of the lab: how much of the time of a task goes in the terminal. Do not expect much of it. A model writes a few kilobytes in a second, and any terminal reads megabytes. Where it can be seen is in many sessions at once, in programs that draw everything again each time, and in shells that start hundreds of times with a long configuration.

## Record, clean, invent

```sh
cc-term record -o session.cast -- claude          # what it writes, with its times
cc-term sanitize session.cast shared.cast         # the same shape, with other letters
cc-term synth -o made.cast --kind session --seed 1 --seconds 60
```

A recording is an [asciicast v2](https://docs.asciinema.org/manual/asciicast/v2/) file, so asciinema plays it too. We add one field to its first line, `cc_term`, that says where the text comes from: `as_it_was`, `replaced` or `invented` with its seed.

- **`record` writes down the text itself**: code, names, and any key that is shown. Only you can read the file. What you type is not recorded, but what the program shows of it is. It ends as the program did.
- **`sanitize`** replaces each letter and each number by another one with the same cells and the same bytes, in the text, in titles and in links. Colours, times, signs and the length of each word stay. The same word is always replaced by the same letters, or a program that draws a line again would look as if it wrote a new one. The key for that is made each time and nobody keeps it. A very common word can be guessed from its length and place, so look at the result before you share it.
- **`synth`** makes the same recording for the same seed on every computer. The kinds are `spinner`, `redraw`, `diff`, `log`, `wide` and `session`, that has a bit of all of them. They look like the session of an agent, and how much there is of each thing is our choice, not a measurement.

## Replay

```sh
cc-term replay made.cast                          # at its own pace
cc-term replay made.cast --max --times 5 --json   # as fast as the terminal takes it
```

What is written waits in the system and in the terminal, so at the end it asks the terminal something and stops the clock when it answers. Then the terminal has read everything, which does not mean that it has drawn it. Questions that the recording has inside are taken out, because nobody waits for their answers now.

## Render

```sh
cc-term render -- claude                          # at most 60 drawings a second, and only what changed
some-program | cc-term render --fps 30 --stats
cc-term render --headless -- some-program         # keeps the screen, draws nothing, prints it as text in the end
```

It is a terminal inside of the terminal. It keeps the screen that the program makes and the one that the terminal has, and sends the difference. What the program does and undoes between two drawings is never sent. Lines that scroll away go to the history of the terminal too, up to `--history` for each drawing.

In the end the screen is the same as without it. The tests compare both on thousands of random programs, cut at any byte, with the engine of Alacritty as the one who says what a terminal shows.

What is different, and what it does not do:

- `CSI 2 J` erases the screen. Some terminals keep what was there in the history, and with this they do not.
- A line that was too long and went on in the next one is two lines for the terminal, if you copy it.
- Pictures (Sixel, Kitty, iTerm2), marks of a prompt (OSC 133) and margins at the sides do not pass. `--stats` says how many times a program asked for them. Of a sequence of colours with more than 7 in it, only the first ones pass.
- Terminals do not agree about some things, such as how wide a family of emoji is. Then it does as Alacritty does.
- When the window changes its size it draws everything again, and the lines are cut and not wrapped again until the program draws.
- It needs time of the processor. `probe render` says how much, and it can be more than what it saves.

## Probes

Each one prints a [`Measure`](../lab-core/src/measure.rs) for each thing with `--json`, and a table without it. Orders are drawn, and the seed is in the answer.

```sh
cc-term probe shells                 # zsh, bash, dash, fish and nushell, with and without configuration
cc-term probe shells --interactive   # and as they start for you
cc-term probe latency                # how long this terminal takes to answer, idle and with output in front
cc-term probe terminals              # what is installed. With --open-windows, it measures each one
cc-term probe terminals --installed --only rio   # opens nothing: ends with 0 if it is here, and with 1 if not
cc-term probe keys                   # the same, and with --open-windows it times a key in each one. Only on a Mac
cc-term probe mux                    # the same output without a multiplexer, in tmux and in Zellij
cc-term probe scale                  # 1, 2, 5, 10, 25, 50, 100… terminals at once, until it is too much
cc-term probe render                 # what the renderer saves and what it costs
```

In real windows, with one or several at once, with our renderer or without it, and in front or hidden:

```sh
cc-term probe terminals --open-windows --only ghostty --ways pass,render
cc-term probe terminals --open-windows --only ghostty,alacritty --seen front,hidden
cc-term probe terminals --open-windows --only ghostty,alacritty --windows 1,5,10,25,50,100
cc-term probe keys --open-windows --only ghostty,alacritty --times 50
```

| Probe | Metrics |
|---|---|
| `term.shells` | `wall_ms`, `user_ms`, `system_ms`, `max_rss_bytes` (only on a Mac: Linux does not tell the memory of such a small program from ours), and `over_direct_ms`: what it took over a program started without any shell in the same round |
| `term.latency` | `round_trip_ms`, for the questions `dsr`, `cursor` and `da1`, with the load `idle` and `busy` (behind 32 KiB of output) |
| `term.replay` | `drain_ms`: from the first byte until the terminal had read the last one. `throughput_bytes_per_s`, `written_bytes`. At its own pace, `late_ms` and `round_trip_ms` |
| `term.terminals` | `start_ms`: from launching it until our program runs inside. `drain_ms`, `throughput_bytes_per_s`, `cpu_ms`, `memory_before_bytes` and `memory_after_bytes` of all its processes, and `gpu_ratio` of the whole machine meanwhile. For the way `render`, `renderer_cpu_ms` and `renderer_memory_bytes` too. And `term.terminals.latency` |
| `term.windows` | The same for so many `windows` at once. `ready_ms`: from the first launch until each one was there, and `all_ready_ms` until the last one was. `drain_ms` and `throughput_bytes_per_s` of each one, and `all_throughput_bytes_per_s` of all together, until the last one had ended. `round_trip_ms`: a question in one window while the others write. `cpu_ms`, `cpu_ratio` of the whole processor, and the memory, of all the `terminal_processes`, each counted once |
| `term.keys` | `key_ms`: from posting a key until our program had read its first byte, with the load `idle` and `busy` |
| `term.mux` | `drain_ms`, `throughput_bytes_per_s`, `outside_bytes`: what came out for the terminal outside. `mux_cpu_ms`, `mux_memory_bytes`. And `term.mux.latency` |
| `term.scale` | For each number of `terminals`: `start_ms`, `ready_ms`, `late_ms_p95` and `round_trip_ms_p50` of each one, `cpu_ratio` of the whole processor, `programs_memory_bytes` |
| `term.render` | For the ways `pass` and `render`: `bytes_in`, `bytes_out`, `terminal_ms`, `render_ms`, `total_ms`, `frames`, `state_bytes` |

What to know before believing them:

- **Shells.** A faster shell does not make the one that Claude Code uses inside faster: that is the one that it chooses. Fish and Nushell do not understand the same scripts as the others.
- **Latency.** It is the way there and back of a question. How long a key takes to get to the program, `probe keys` says. Nobody can see from here how long it takes to reach the screen. Inside of tmux or Zellij, they answer and not the terminal.
- **Terminals.** It opens windows that take the keyboard, so it does nothing without `--open-windows`. On a Mac each terminal is a signed copy with an identifier and a configuration of its own, in a folder that goes away: your windows and settings are not touched. There are two terminals called Tern, and it tells them apart by their identifier. The one of Stencil shares its windows, so it is left out if it is running. It is not a copy, but each time it gets new settings, sessions and logs of its own, and does not bring back yours. Do not open yours meanwhile: macOS can show you ours in its place, and what you open there closes with it. How busy the graphics processor is, is of the whole machine, whoever uses it. On Linux it looks for `ghostty`, `rio` and `alacritty`.
- **Ways.** With `--ways pass,render` each terminal gets the same output as it comes and through our renderer, in windows of its own, taking turns. To know when the terminal has read it all, we ask what only the terminal answers. The renderer answers `dsr` and `cursor` by itself, so of the latencies only `da1` is of the terminal. What it saves in the terminal has to be more than `renderer_cpu_ms`.
- **Hidden.** With `--seen front,hidden` each terminal is measured with its window in front and where nobody sees it, in windows of its own, taking turns, and the label `seen` says which. Without the option nobody looks at the window, and there is no such label.
  - On a Mac the whole application is hidden, as with Command-H. It is only the one that we started, and it should need no permission. Windows that share one process (Alacritty, the Terminal of Apple, the Tern of Stencil) are hidden all together, and with `--windows` so are all the windows of any terminal.
  - Nothing is written before the system says that it is hidden. If it does not in 10 s, or if at the end it is not hidden any more, that is a failure with its reason and not a number. Whether it came back and went again in between, nobody sees.
  - In front is where the system puts a new window. If it is not on the screen at the end, that is a failure. If another application was in front, a note says it, because that one may have covered it.
  - On Linux it needs X11 and `xdotool`, that unmaps the window. **That is not the same as an application that is hidden on a Mac**: nobody tells the terminal, and there is no App Nap. It is there to test our own way through. Without `xdotool`, or under Wayland, the hidden case is left out.
- **Windows.** With `--windows` all of them wait for each other and begin at the same moment. It goes up until a window does not work, one of 20 answers takes longer than `--late-ms`, or the machine gets short of memory, and it says which. The processor is not a sign, because whoever writes as fast as possible uses all of it. Alacritty, the Terminal of Apple and the Tern of Stencil have all of their windows in one process. The others get one process for each, which takes more memory than several windows that a person opens in one. They lie on top of each other, and a terminal may draw less of what nobody can see. Ctrl-C closes all.
- **Keys.** The system posts F13 to the terminal, because hardly anything else does something with it, and our program inside says when it read it, by the same clock. **It is not the time until somebody sees the letter**: that needs a camera or a capture of the screen. It goes only to the process that we started, and only while that has a window on the screen, so the Tern of Stencil is left out. macOS has to allow it in System Settings > Privacy & Security > Accessibility, for the application where you start this. We ask whether it is allowed, and never open the dialog. If it is not, nothing is opened.
- **Multiplexers.** tmux and Zellij get sockets and folders of their own, and never see your sessions. It is the multiplexer that says when it has read everything, and the terminal outside can be behind: that is why it is so fast to write to one that is hidden.
- **What hangs.** Each start has `--limit-seconds`, 60 if nobody says. After that its session is ended, it is a failure in the measure, and the rest goes on. What has only failed is not started again.
- **Zellij** runs with the configuration that it has when nobody gives it one. With `--config` in a folder where it has never run, version 0.46.2 shows its welcome and does not open the layout, so there is nothing to measure. A session that nobody looks at has 50x50 and not the size that we ask for, and the answer says so.
- **Scale.** It says by which sign it stopped: the processor, how late what was written is, or that the system does not give more terminals. On Linux, `programs_memory_bytes` counts what they share once for each one. **These are synthetic sessions and not agents.** An agent builds, searches and waits for a model, and a native subagent of Claude Code does not even have a terminal of its own.
- **Render.** The terminal in this comparison reads and draws nothing, so what a real one saves by drawing less is not there. `probe terminals --open-windows --ways pass,render` says that.

## A window for whole tasks

[`window::Window`](src/window.rs) opens a real terminal, or tmux or Zellij in a terminal of ours, and shows there what somebody else runs. `cc-bench` uses it for whole tasks of Claude Code: `terminal = "ghostty"` in an arm.

```text
Claude Code ── its terminal, ours ── a socket ── our program in the window ── the terminal, or tmux in one of ours
```

- **It is one hop more than in reality.** Each piece goes through a socket and through our program, and a person has neither. It is the same for every terminal. How long it takes alone, nobody has measured.
- **What is written waits for the window.** The next piece is not read until this one has gone, so a slow terminal holds Claude Code as it does in reality. In between there is room for the few kilobytes of the socket, on top of what a terminal holds.
- **Claude Code gets what the window says**: its size when it opened, and the variables that tell which terminal it is. What the window answers and what somebody types there goes to Claude Code.
- **Nobody is left.** Our program ends when whoever opened it does, also if that one was killed, and the window closes with it. A person who opens another window of the same program meanwhile keeps it: ours are only those that were started with something of our folder, and what they start. If we were killed, the Terminal of Apple goes on without a window, and what macOS keeps in `~/Library` for one of our copies stays, until the next copy is opened: that one takes both away.

## For other programs

[`pty::Session`](src/pty.rs) runs a program inside of a terminal that is ours: it leads a session of its own, and when it ends, or when we do, everything in that session does too.

```rust
let mut session = Session::start(Command::new("claude").current_dir(work), Size::USUAL)?;
let mut screen = Screen::new(Size::USUAL);
while let Some(count) = session.read_within(&mut piece, limit)?.filter(|count| *count > 0) {
    screen.feed(&piece[..count]);
    session.write_all(&screen.take_answers())?; // programs ask the terminal things, and wait
}
session.kill()?;
```

[`screen::Screen`](src/screen/mod.rs) keeps what the terminal shows and answers as one would.
