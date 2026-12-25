# dictionary | Words and their numbers

The first line says how many words there are. Then comes each word, one in each line, with tab escapes. Then a line for the names and one for each row, with the number of the word of each value, from 0, separated by one space.

Writing puts the words in the order in which they appear, first the names and then row by row, each one once. The empty text is a word like others. Reading takes them in any order, also those that nobody uses. Numbers have no 0 in front, but for `0` itself. One without its word is refused.

```
9
name
qty
note
pear
3
ripe, soft
fig

say "hi"
0 1 2
3 4 5
6 7 8
```
