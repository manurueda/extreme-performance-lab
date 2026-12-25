# sql | SQL inserts

By name. A line for each row: `INSERT INTO rows (`, the names between `"`, `) VALUES (`, the values between `'`, and `);`, with `, ` between two of them. Inside, the quote of each kind is written twice, and everything else as it is, newlines too.

Reading takes any number of spaces and newlines, also none where two words do not meet, between any two pieces, before the first and after the last one, words in small letters, also `null`, any bare word or quoted name for `rows`, names that are bare words without quotes, and several rows after one `VALUES`, with a comma in between. A value can also be `NULL`, which is empty, or another bare word, which is taken as it is. Each statement ends with `;`.

```
INSERT INTO rows ("name", "qty", "note") VALUES ('pear', '3', 'ripe, soft');
INSERT INTO rows ("name", "qty", "note") VALUES ('fig', '', 'say "hi"');
```
