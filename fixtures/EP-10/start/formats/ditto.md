# ditto | Tabs and ditto marks

As `tsv`, but a value that is the same as the one above it, in the row before, is written `"`. Empty values are written empty, also when the one above is empty too, and the names of the columns do not count as a row.

A value that is exactly one `"` is written `\"`, if it is not the same as the one above. Reading takes `\"` for `"` in any place, besides the tab escapes, and a ditto mark below an empty value, which is empty too. A ditto mark in the first row, or as a name, is refused.

The example has a third row, `fig`, empty, `ripe`.

```
name	qty	note
pear	3	ripe, soft
fig		say "hi"
"		ripe
```
