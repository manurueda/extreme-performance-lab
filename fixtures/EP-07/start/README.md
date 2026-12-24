# dayplan

Reads bookings and says what stands out. One booking for each line: the resource, when it begins and ends in minutes, how much power it draws, and what it is for.

```
3 540 600 1200 Weekly planning
```

`dayplan [--window N] FILE` prints the report, and `-` reads standard input. What each part of the report means is written over the fields of `Report` in `src/report.rs`.

The library works for any clock: whoever uses it says what a moment is through `Moment`, and it can do nothing with moments but compare them and take one from another.
