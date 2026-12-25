# pocket

Makes small copies of clips, for the vans and their thin lines, and shows them again as large as they were.

```console
$ pocket encode clip.y4m small
$ pocket decode small shown.y4m
$ pocket compare clip.y4m shown.y4m
```

Clips come and go as Y4M with all the samples (`C444`) and the whole range (`XCOLORRANGE=FULL`), as our cameras write it. What is in the small file is in [FORMAT.md](FORMAT.md). All the frames come back, with the header and the times that they had.

`pocket compare` says PSNR in dB and SSIM for each frame against the original, first for light and then for the two planes of colour, and at the end the worst of each.

`pocket sample NAME FRAMES CLIP.y4m` makes a clip with a formula: `bars`, `dusk`, `letters` or `waves`.

## How good it is

The worst frame of each sample, with 48 frames. Measured with 1.6.

| Sample | PSNR: light, blue, red | SSIM: light, blue, red | Bytes |
|---|---|---|---|
| `bars` | 99.00, 32.15, 31.83 | 1.0000, 0.8710, 0.8855 | 19,609 |
| `dusk` | 47.12, 47.28, 47.42 | 0.9821, 0.9882, 0.9886 | 23,575 |
| `letters` | 31.23, 28.45, 27.62 | 0.9948, 0.7879, 0.7164 | 1,069,273 |
| `waves` | 37.63, 32.20, 32.00 | 0.9723, 0.9897, 0.9900 | 206,365 |

## How much work it is

The boxes in the vans have a chip of their own for numbers with a fraction. They use this library with a [`Number`](src/number.rs) that is theirs, and pay for everything that is done with it. So that is what we count, and not seconds: `tests/speed.rs`.
