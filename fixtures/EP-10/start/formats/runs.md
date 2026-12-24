# runs | Columns of runs

Each line is a column: its name, and then its values from the first row to the last, with tabs in between. Values that are the same and come one after the other are written once: how many, `*`, and the value. Tab escapes, in names too.

Reading takes two runs in a row with the same value. The number is one or more digits, does not begin with 0, and there is no more than a million rows. Columns with a different number of rows are refused.

The example has a third row, `fig`, empty, `ripe`.

```
name	1*pear	2*fig
qty	1*3	2*
note	1*ripe, soft	1*say "hi"	1*ripe
```
