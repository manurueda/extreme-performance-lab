# json-table | One JSON object

One line with an object, that has `columns`, a list of names, and `rows`, a list of lists of values. There is a space after each `:` and each `,`. Without rows it is `"rows": []`.

Reading takes spaces and newlines wherever JSON does. A value can also be a number, which is taken as it is spelled, `true` or `false`, which are those words, or `null`, which is empty. A list or an object in the place of a value is refused, and so is a comma too many. Names are always quoted. `columns` and `rows` can come in any order. If one is missing or comes twice, or there is something else, the text is refused.

```
{"columns": ["name", "qty", "note"], "rows": [["pear", "3", "ripe, soft"], ["fig", "", "say \"hi\""]]}
```
