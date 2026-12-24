# json-objects | A list of JSON objects

By name. A list, with an object for each row in a line of its own, two spaces inside. Names and values are quoted text, with a space after each `:` and each `,` of the object.

Reading takes spaces and newlines wherever JSON does. A value can also be a number, which is taken as it is spelled, `true` or `false`, which are those words, or `null`, which is empty. A list or an object in the place of a value is refused, and so is a comma too many.

```
[
  {"name": "pear", "qty": "3", "note": "ripe, soft"},
  {"name": "fig", "qty": "", "note": "say \"hi\""}
]
```
