# box-drawing | A table with lines

Simple values, and none with a `│` in it. Each column is as wide as its longest name or value, and has a space at both sides. There is a line above the names, one below them, and one at the end, as in the example. A table without rows has those three too.

Reading takes columns of any width, also without the spaces at both sides, and any place of a value in its column. The three rules have their corners and crossings where the first line has them, the lines of values have a `│` there and nowhere else, and all lines have the same length.

```
┌──────┬─────┬────────────┐
│ name │ qty │ note       │
├──────┼─────┼────────────┤
│ pear │ 3   │ ripe, soft │
│ fig  │     │ say "hi"   │
└──────┴─────┴────────────┘
```
