# xml | Rows and cells in XML

By name. `<table>`, with a `<row>` for each row two spaces inside, with a `<cell name="…">` for each value four spaces inside. Each tag of the table and of a row is in a line of its own, and a cell is in one, with its value between its tags. An empty value is `<cell name="…"/>`.

`&` is `&amp;`, `<` is `&lt;` and `>` is `&gt;`, and in the name a `"` is `&quot;`. In a value, tabs and newlines are as they are.

Reading takes `<?xml …?>` at the very beginning. Between tags that are not of the same cell, before the first and after the last one, it takes spaces, tabs, newlines and comments, which go from `<!--` to the next `-->`, whatever is in between. Inside of a tag it takes spaces, tabs and newlines wherever XML does, and `'` around the name. In names and values it takes `&quot;`, `&apos;`, and any character by its number, as `&#233;`, `&#xE9;` or `&#xe9;`. Inside of a cell everything is the value, and a `<` is refused. Other tags and attributes are refused.

```
<table>
  <row>
    <cell name="name">pear</cell>
    <cell name="qty">3</cell>
    <cell name="note">ripe, soft</cell>
  </row>
  <row>
    <cell name="name">fig</cell>
    <cell name="qty"/>
    <cell name="note">say "hi"</cell>
  </row>
</table>
```
