# vertical | One value under the other

By name. For each row a line `*** 1 ***`, with its number from 1, and a line for each value: the name, `: ` and the value. Names have spaces before them, so that all are as long as the longest one. Values have tab escapes. An empty value leaves the `: ` as it is.

Names are simple values, and one with a `:` in it cannot be written. Reading takes any number of spaces before a name, and rows are numbered without a gap and without a 0 in front.

```
*** 1 ***
name: pear
 qty: 3
note: ripe, soft
*** 2 ***
name: fig
 qty: 
note: say "hi"
```
