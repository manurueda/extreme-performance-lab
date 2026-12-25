# hours

Counts the hours that are written down in a text file, and makes reports and invoices of them.

```
# Whatever comes after a # at the beginning of a line is for people.
rate acme 75.50
round acme 15

2026-03-02
  09:00-12:30 acme #design Sketches for the home page
  13:15-17:05 acme #design #meeting Call with Núria
  22:30-01:00 internal Move the server
```

- `rate PROJECT AMOUNT`: what an hour costs, with up to two decimals.
- `round PROJECT MINUTES`: each entry of the project is rounded up to a multiple of these minutes.
- A date begins a day. The lines after it are its entries: from when to when, the project, any number of `#tags`, and a note.
- An entry whose end is before its beginning ends on the next day. All of it counts for the day where it begins.

## Commands

| Command | What it does |
|---|---|
| `hours FILE report [--by project\|tag\|day\|week] [FILTERS]` | Hours for each one, and the total |
| `hours FILE show [FILTERS]` | Each entry in a line |
| `hours FILE invoice PROJECT [FILTERS]` | Each day of the project, and what it all costs |
| `hours FILE export [FILTERS]` | The entries as CSV |
| `hours FILE add DATE FROM-TO PROJECT [WORDS...]` | Writes an entry at the end of the file, which is made if it is not there |

The filters are `--from DATE`, `--to DATE` (both days are in) and `--tag TAG` (a whole tag, with or without `#`, in capitals or not).

**report.** By project or by tag, the one with the most hours goes first, and those with the same go by name, in the order of Unicode: `Pear`, `apple`, `zebra`, `ñame`. An entry with two tags counts for both, so the total can be less than the sum; what has no tags is under `(none)`. By day, all days from the first to the last are there, also those without hours: from `--from` to `--to`, or else those of the first and the last entry. By week they are the weeks of ISO 8601, such as `2026-W10`: they begin on Monday, and the first one of a year is the one that has its first Thursday.

**show.** Notes of more than 32 characters are cut to 31 and `…`. Columns are aligned by characters.

**invoice.** The total is what all the minutes together cost, rounded once to cents, half a cent up. There is no amount for each day, so that nobody adds up what was rounded.

**export.** The columns are `date,from,to,minutes,project,tags,note`, as in RFC 4180: what has a comma or a quote goes in quotes, and a quote inside is written twice. Tags are separated by a space. `minutes` is what counts, after rounding. Each line ends with a newline alone, without a carriage return.

It ends with 0 if all went well, with 1 if there is something wrong in the file (it says in which line), and with 2 if the arguments are wrong.
