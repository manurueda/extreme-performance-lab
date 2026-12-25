# query | The query of an address

By name. A line for each row, with `name=value` for each column and `&` in between. In both, letters from `a` to `z` and `A` to `Z`, digits, `-`, `.`, `_` and `~` are as they are, a space is `+`, and every other byte of the UTF-8 text is `%` and two hexadecimal digits in capitals.

Reading takes small letters in the digits, a `%` where nobody needs it (`%31` is `1`), and any other character as it is, such as `é` or `/`, but no space. A `%` without its two digits, bytes that are not UTF-8, and a field without `=` or with two of them are refused.

```
name=pear&qty=3&note=ripe%2C+soft
name=fig&qty=&note=say+%22hi%22
```
