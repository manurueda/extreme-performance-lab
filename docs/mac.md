# What only a Mac can prove

Every change is tested on Linux, and what is only for a Mac is compiled and linted there too. That it works, only a Mac can say. Two workflows ask one, when a person starts them:

- [`mac`](../.github/workflows/mac.yml) runs all the tests, before a release.
- [`mac-look`](../.github/workflows/mac-look.yml) asks each program what only a Mac can answer. It opens windows of each terminal, takes pictures of the screen meanwhile, and keeps every answer for somebody to read. [What they said](../results/2026-12-github-mac/README.md).

The last time that all the tests ran was on 25 December 2026, at `5f58c9d`: [all 1,475 passed](https://github.com/manurueda/extreme-performance-lab/actions/runs/51763252486), on macOS 26 with an Apple processor.

Both were worth it, because they found what Linux cannot:

- `cc-host` ended when the hardware did not have some property. Its probe of priorities could take more than an hour, because on a busy Mac the lowest ones hardly get a processor. And Instruments looks for no program in the PATH.
- The shared jobserver of `cc-resources` thought that its pipe was always empty.
- `cc-term` found no terminal at all, and took a shell for a failure if somebody's configuration ended with a condition that was not true. Alacritty sometimes hung up on it, and copies of the Terminal of Apple ended with an error when several started at once.
- `cc-term` took the answer of a terminal that leaves a number out for none, so nothing of the Tern of Stencil was measured. And it opened that one each time with what it remembered of the last ones. They had not lasted, so every third window only offered to bring back the others.
- `cc-disk` never knew whether Spotlight was on, because it asked about a folder and not about its volume.
- When the other side of a socket has gone, a Mac refuses to say who it was, and how long a read may wait cannot be set any more. So a `cc-mcp shim` that met a daemon about to end did not look for the next one, and `cc-term` did not read the last words of a window.
- After a `cc-bench` that was killed, its Claude Code went on in the folder of the session, next to the one that took the session up, and started another server for the turns.

They are virtual machines. They have no battery, no Neural Engine, no efficiency cores, a graphics processor that is not a real one, one way to the network, and somebody else on the same hardware. So an answer there says that a program works, and nothing about how fast a real Mac is.

## What the tests look at there

| Part | What |
|---|---|
| `cc-host` | Processor, memory, energy and heat as the system gives them, performance and efficiency cores, the search on the GPU, priorities |
| `cc-disk` | Whether clones on APFS are recognised as such, their times and permissions, writing without the cache |
| `cc-net` | Echoes without root, Wi-Fi against cable, the default route, certificates of the keychain |
| `cc-cache`, `cc-remote` | Scripts with the shell and tools of macOS, ending groups of processes, locks |
| `cc-resources` | The shared jobserver, who is at the other side of the socket |
| `cc-lab` | Asking at a real terminal, replacing files on APFS |

## What needs a real Mac, and a person

- The Neural Engine, efficiency cores, power modes, energy and heat over time: `cc-host probe neural`, `probe qos`, `probe sustained`.
- `cc-net how` on Wi-Fi, on cable and with a VPN.
- The terminals with a real graphics processor, one window or a hundred: `cc-term probe terminals --open-windows --windows 1,5,10,25,50,100`. It takes the keyboard for some seconds each time.
- A key until the program has it: `cc-term probe keys --open-windows`. It needs the permission of Accessibility, that only a person can give. The machines of GitHub have it, and there it works.
- On a Mac nothing ends the children of a program that is killed with `SIGKILL`. The next `cc-bench run` ends those that a `cc-bench` left. After a `cc-profiler`, look for a `claude` that is still running.
- The temperature, and what the whole machine draws. `cc-host sample` asks its sensors, and the machines of GitHub have none, so nobody has seen it work.
