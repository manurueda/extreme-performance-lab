# csv | Comma-separated values

The first line has the names, and each of the others is a row. Values are separated by commas.

- **Writing.** A value goes between `"` if it has a comma, a `"` or a newline in it, or if it begins or ends with a space. Inside, a `"` is written twice, and everything else as it is, newlines too.
- **Reading.** Any value can be between quotes. Spaces are part of the value. A `"` in the middle of a value without quotes is refused, and so is anything between the closing quote and the next comma or end of line.

```
name,qty,note
pear,3,"ripe, soft"
fig,,"say ""hi"""
```
