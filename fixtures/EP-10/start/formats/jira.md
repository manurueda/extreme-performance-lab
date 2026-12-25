# jira | A table in a ticket

Simple values. The first line has the names between `||`, also at both ends. Each of the others is a row, with its values between `|`, also at both ends. An empty value is written as one space.

A backslash goes before each `|`, `\`, `{` and `[` of a name or value. Reading takes it before any character, which is then taken as it is, also a space at the beginning or at the end of a value. It ignores all other spaces around values, and those at both ends of a line. An empty value can also be nothing, as the second one of `|3||`.

```
||name||qty||note||
|pear|3|ripe, soft|
|fig| |say "hi"|
```
