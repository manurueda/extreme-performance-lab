# bencode | Lists in bencode

A text is its number of bytes, `:` and the text as it is. A list is `l`, what is in it, and `e`. The table is a list of rows, the first one with the names, and a row is a list of texts. After the last `e` there is a newline, and nothing else anywhere.

The number has no 0 in front, but for `0` itself. In reading, a value can also be a whole number, `i3e` or `i-20e`, which is taken as it is spelled: digits without a 0 in front, but for `0` itself, and `-0` is refused.

```
ll4:name3:qty4:noteel4:pear1:310:ripe, softel3:fig0:8:say "hi"ee
```
