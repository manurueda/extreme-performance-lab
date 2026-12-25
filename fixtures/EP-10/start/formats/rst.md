# rst | A grid of reStructuredText

Simple values. Each column is as wide as its longest name or value, and has a space at both sides. Lines of values begin and end with `|`, and have one between columns. There is a rule before the names, between any two rows and at the end: `+` where the bars are, and `-` everywhere else. The one after the names has `=` and not `-`, also in a table without rows, where it is the last line.

Reading takes columns of any width, also without the spaces at both sides, and any place of a value in its column. The places of the `+` in the first line say where columns begin and end: there every line has a `+` or a `|`, so a value can have bars in it. All lines have the same length. Without a line with `=` right after the names, or with a second one, the text is refused, and so are two lines of values without a rule in between.

```
+------+-----+------------+
| name | qty | note       |
+======+=====+============+
| pear | 3   | ripe, soft |
+------+-----+------------+
| fig  |     | say "hi"   |
+------+-----+------------+
```
