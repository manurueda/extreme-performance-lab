# ini | Sections of settings

By name. For each row a section, `[1]`, `[2]` and so on, and in it a line for each column: name, ` = ` and value. An empty value leaves nothing after ` = `, and the space stays. There is an empty line between two rows.

Values have tab escapes, and `\s` for a space: writing uses it for a space at the beginning and for one at the end, one for each side at most. A value that is one space is `\s`. Names have no escapes: they are simple values, and one with a `=`, or that begins with `[`, `;` or `#`, cannot be written.

Reading ignores spaces around names and values, empty lines, and lines that begin with `;` or `#`. Sections are numbered from 1, without a gap and without a 0 in front, and something before the first one is refused.

```
[1]
name = pear
qty = 3
note = ripe, soft

[2]
name = fig
qty = 
note = say "hi"
```
