# asciidoc | A table in AsciiDoc

Simple values. The first and the last line are `|===`. The second one has the names, and an empty line comes after it. Then there is a line for each row. In a line there is a `|` before each value, and a space between a value and the next `|`.

A bar in a value is `\|`. There is no other escape: a value with `\|` in it, or that ends with a backslash, cannot be written.

Reading ignores spaces around values. Rows can be cut into lines in any way, before a `|`: how many columns there are is known from the line with the names, and the values have to come out even. Empty lines after the one that comes after the names are skipped. A table without rows has no empty line.

```
|===
|name |qty |note

|pear |3 |ripe, soft
|fig | |say "hi"
|===
```
