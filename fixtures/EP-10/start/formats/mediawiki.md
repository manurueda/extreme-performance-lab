# mediawiki | A table in a wiki

Simple values, and none with a `|` or a `!` in it. The first line is `{|` and the last one `|}`. Between them there is a line `! ` with the names, with ` !! ` in between, and for each row a line `|-` and a line `| ` with the values, with ` || ` in between.

Reading takes the names or the values of a row in several lines, each beginning with `!` or `|`, and more than one in some of them. Something after `{|` in the first line, or after `|-`, is refused, but for spaces. Spaces around values and at both ends of lines do not count. A `|` or a `!` in a value is refused here too.

```
{|
! name !! qty !! note
|-
| pear || 3 || ripe, soft
|-
| fig ||  || say "hi"
|}
```
