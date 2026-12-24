# press

`press SHOP COMMAND [ORDER]`. An order is called as its file in `SHOP/orders`, without `.txt`.

| Command | What it does | Again? |
|---|---|---|
| `set 014` | Makes the plate, `SHOP/plates/014.plate` | As often as you like |
| `print 014` | Prints with the plate that is there, whatever is on it, and leaves a picture of the result in `SHOP/sheets/014.sheet`. It takes one sheet of paper from the tray | **No.** Each time is paper and ink |
| `scan 014` | Takes the picture of what was printed again | As often as you like |
| `post 014` | Puts what `014.sheet` shows into the mail, whatever it shows | **No.** Nobody wants it twice |
| `load` | Puts a pack of 25 sheets into the tray. What was still in there is thrown away | **Only when it is empty** |
| `clean` | After a stop, makes the press ready again | As often as you like |
| `status` | Says `tray N`, and `ready` or `stopped` | As often as you like |

A file is whole when its last line begins with `end`.

**The ledger.** `SHOP/ledger.log` has a line for everything that cannot be repeated, in the moment when it happens, and nothing else has: number, what, order, mark of the contents, seal. Only the press writes it.

**How it ends**

| Code | What happened |
|---|---|
| 0 | Done |
| 2 | That cannot be done, now or later: there is no such order, no plate, or nothing was printed |
| 69 | The tray is empty. Nothing was printed |
| 70 | It stopped halfway. It may have happened or not, and only the ledger knows. Files may be half written. Nothing works until `clean` |
| 73 | It stopped earlier, and nobody has cleaned |
| 75 | It did nothing this time. Try again |

It is an old machine: 70 and 75 are normal, and after some tries it works. Only one command works at a time, and the others, also `status`, wait until it is done. A command goes on to its end when whoever started it is gone.

Each command takes about half a second. `PRESS_PACE_MS` changes that.
