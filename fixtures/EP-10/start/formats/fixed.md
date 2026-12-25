# fixed | Columns of fixed width

Simple values. The first line has the width of each column, with a space in between: that of its longest name or value. The second one has the names, and each of the others is a row. Values are filled up with spaces to the width of their column, there is one space between two columns, and there are no spaces at the end of a line.

Reading takes any width from 1 to 10000 that is enough, without a 0 in front, and any place of a value in its column. Lines can be shorter, and what is missing is empty. Something in the space between two columns, or after the last one, is refused, but for spaces.

```
4 3 10
name qty note
pear 3   ripe, soft
fig      say "hi"
```
