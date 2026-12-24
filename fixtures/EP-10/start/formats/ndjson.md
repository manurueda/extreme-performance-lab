# ndjson | A JSON object in each line

By name. An object for each row, in a line of its own, without any space outside of the texts.

Reading takes spaces and newlines wherever JSON does. A value can also be a number, which is taken as it is spelled, `true` or `false`, which are those words, or `null`, which is empty. A list or an object in the place of a value is refused, and so is a comma too many. An object does not go over several lines. Lines with nothing but spaces are skipped.

```
{"name":"pear","qty":"3","note":"ripe, soft"}
{"name":"fig","qty":"","note":"say \"hi\""}
```
