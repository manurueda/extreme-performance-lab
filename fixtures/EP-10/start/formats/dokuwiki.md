# dokuwiki | A table in another wiki

Simple values. The first line has the names, `^ ` before each one and ` ^` at the end, and each of the others is a row in the same way with `|`: there is one space at both sides of each value.

A name or a value with a `|` or a `^` in it goes between `%%` and `%%`, as it is. One that has `%%` in it cannot be written.

Reading ignores spaces around values and at both ends of a line, and takes `%%` around any value. What is between them is taken as it is, but it has to be a simple value too. `%%` in the middle of a value is refused, and so is one without its pair.

```
^ name ^ qty ^ note ^
| pear | 3 | ripe, soft |
| fig |  | say "hi" |
```
