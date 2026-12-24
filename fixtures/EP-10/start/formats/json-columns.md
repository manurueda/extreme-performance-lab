# json-columns | A JSON object of columns

An object with a list for each column, in a line of its own, two spaces inside. Names and values are quoted text, with a space after the `:` and after each `,` of a list. A column without rows is `[]`.

Reading takes spaces and newlines wherever JSON does. A value can also be a number, which is taken as it is spelled, `true` or `false`, which are those words, or `null`, which is empty. A list or an object in the place of a value is refused, and so is a comma too many. Lists of different lengths are refused.

```
{
  "name": ["pear", "fig"],
  "qty": ["3", ""],
  "note": ["ripe, soft", "say \"hi\""]
}
```
