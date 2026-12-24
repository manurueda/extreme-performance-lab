# ascii | The separators of ASCII

Between two values there is the character 1F (unit separator), and after each row, also after the last one, the character 1E (record separator). The first row has the names. There is nothing else: no newline at the end, and tabs and newlines are as they are in the values.

A text that does not end with 1E is refused. The example has `␟` for 1F and `␞` for 1E.

```
name␟qty␟note␞pear␟3␟ripe, soft␞fig␟␟say "hi"␞
```
