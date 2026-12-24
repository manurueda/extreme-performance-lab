# json-rows | A list of JSON lists

A list of lists, each in a line of its own, two spaces inside. The first one has the names. All are quoted text, with a space after each `,`.

Reading takes spaces and newlines wherever JSON does. A value can also be a number, which is taken as it is spelled, `true` or `false`, which are those words, or `null`, which is empty. A list or an object in the place of a value is refused, and so is a comma too many. Names are always quoted.

```
[
  ["name", "qty", "note"],
  ["pear", "3", "ripe, soft"],
  ["fig", "", "say \"hi\""]
]
```
