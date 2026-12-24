# netstring | Texts with their length

A netstring is the number of bytes of a text, `:`, the text as it is, and `,`. Each value is a netstring, and a row is the netstring of its values one after the other, with a newline after it. The first row has the names.

The number has no 0 in front, but for `0` itself. Everything that is not exactly like this is refused; only the last newline can be missing.

```
20:4:name,3:qty,4:note,,
25:4:pear,1:3,10:ripe, soft,,
20:3:fig,0:,8:say "hi",,
```
