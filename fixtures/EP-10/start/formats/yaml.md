# yaml | YAML, a list of maps

By name. A line for each value: the name as quoted text, `: `, and the value as quoted text. The first line of each row begins with `- `, and the others with two spaces.

Reading also takes a name that is a bare word, and a value without quotes that does not begin with `"`: it is the rest of the line, without the spaces at its end, and nothing means empty (then the space after the `:` can be missing). Empty lines, and lines that begin with `#`, are skipped. Other indentation is refused.

```
- "name": "pear"
  "qty": "3"
  "note": "ripe, soft"
- "name": "fig"
  "qty": ""
  "note": "say \"hi\""
```
