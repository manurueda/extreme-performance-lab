# python | A list of tuples in Python

A list between `[` and `]`, each in a line of its own, and between them a tuple for each row, four spaces inside, with a comma after it. The first one has the names. Between two values there is `, `. A tuple of one value has a comma after it: `('a',)`.

A text goes between `'`, or between `"` if it has a `'` and no `"` in it. A backslash is `\\`, a newline `\n`, a tab `\t`, and a `'` in a text between `'` is `\'`. Everything else is as it is.

Reading takes both quotes for any text, with `\'` and `\"` in both, any number of spaces and newlines, also none, between any two pieces, and a comma after the last one or none, but `('a')` is not a tuple and is refused.

```
[
    ('name', 'qty', 'note'),
    ('pear', '3', 'ripe, soft'),
    ('fig', '', 'say "hi"'),
]
```
