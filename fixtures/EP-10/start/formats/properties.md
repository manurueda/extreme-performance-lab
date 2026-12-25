# properties | Numbered properties

By name. A line for each value: the number of the row from 1, a `.`, the name, `=`, and the value.

There are tab escapes in names and values, and `\=`, `\:`, `\#` and `\ ` (a space) for those characters. Writing uses `\=`, `\:` and `\ ` for each of those characters in a name, `\ ` for a space that begins a value, and `\#` never.

Reading does not ignore any space. Empty lines, and lines that begin with `#`, are skipped. The lines of different rows can be mixed, and the rows are the numbers from 1, without a gap and without a 0 in front: the first line of row 1 has the first column, and so on.

```
1.name=pear
1.qty=3
1.note=ripe, soft
2.name=fig
2.qty=
2.note=say "hi"
```
