# What only a Mac can prove

Every change is tested on Linux, and what is only for a Mac is compiled and linted there too. That it works, only a Mac can say. The workflow [`mac`](../.github/workflows/mac.yml) runs all the tests on one, when a person asks for it before a release.

The last time was on 24 December 2026, at `1224189`: [all 1,055 tests passed](https://github.com/manurueda/extreme-performance-lab/actions/runs/51658149321), on macOS 26 with an Apple processor. The two times before were worth it, because they found what Linux cannot: `cc-host` ended when the hardware did not have some property, the shared jobserver of `cc-resources` thought that its pipe was always empty, and `cc-term` found no terminal at all.

It is a virtual machine. It has no battery, no fan that we hear, one way to the network, and somebody else on the same hardware. So a test that passes there says that the code works, and nothing about how fast a real Mac is.

## What the tests look at there

| Part | What |
|---|---|
| `cc-host` | Processor, memory, energy and heat as the system gives them, performance and efficiency cores, the search on the GPU, priorities |
| `cc-disk` | Whether clones on APFS are recognised as such, their times and permissions, writing without the cache |
| `cc-net` | Echoes without root, Wi-Fi against cable, the default route, certificates of the keychain |
| `cc-cache`, `cc-remote` | Scripts with the shell and tools of macOS, ending groups of processes, locks |
| `cc-resources` | The shared jobserver, who is at the other side of the socket |
| `cc-lab` | Asking at a real terminal, replacing files on APFS |

## What a person has to look at

- `cc-term probe terminals --open-windows` opens windows, and has never run.
- `cc-term probe terminals --open-windows --windows 1,5` and `cc-term probe keys --open-windows`, for the same reason. The second one needs the permission of Accessibility.
- `cc-net how` on Wi-Fi, on cable and with a VPN.
- `cc-disk probe search`, because Spotlight answers what it likes.
- On a Mac nothing ends the children of a program that is killed with SIGKILL. If you do that to `cc-bench` or `cc-profiler`, look for a `claude` that is still running.
- Without root a Mac says neither the temperature nor what the chip draws, so they are unknown.
