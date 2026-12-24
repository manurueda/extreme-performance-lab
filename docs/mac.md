# What only a Mac can prove

Every change is tested on Linux, and what is only for a Mac is compiled and linted there too. That it works, only a Mac can say. The workflow [`mac`](../.github/workflows/mac.yml) runs all the tests on one, when a person asks for it before a release.

It has happened once, on 24 December 2026, before several parts were finished: 392 of 398 tests passed. The six that failed were all of `cc-host`, which ended when the hardware did not have some property. That is mended, and **no Mac has confirmed it yet**.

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
- `cc-net how` on Wi-Fi, on cable and with a VPN.
- `cc-disk probe search`, because Spotlight answers what it likes.
- On a Mac nothing ends the children of a program that is killed with SIGKILL. If you do that to `cc-bench` or `cc-profiler`, look for a `claude` that is still running.
- Without root a Mac says neither the temperature nor what the chip draws, so they are unknown.
