# html | A table in HTML

`<table>` and `</table>` are in lines of their own. Between them each row is in a line, two spaces inside, from `<tr>` to `</tr>`, with nothing between its cells. The first one has the names in `<th>`, and the others have the values in `<td>`.

In a cell, `&` is `&amp;`, `<` is `&lt;`, `>` is `&gt;`, and a newline is `<br>`. Everything else is as it is.

Reading takes spaces, tabs and newlines between tags, before the first and after the last one, but not in the text of a cell, where a newline is refused and all others count. Any letter of a tag can be a capital, as in `<Tr>`, and tags have no attributes. Reading also takes `&quot;`, `&#39;`, and any other character by its number, as `&#233;`, `&#xE9;` or `&#xe9;`. Other `&` are refused, and so is a `<` that is not of a tag that belongs there.

```
<table>
  <tr><th>name</th><th>qty</th><th>note</th></tr>
  <tr><td>pear</td><td>3</td><td>ripe, soft</td></tr>
  <tr><td>fig</td><td></td><td>say "hi"</td></tr>
</table>
```
