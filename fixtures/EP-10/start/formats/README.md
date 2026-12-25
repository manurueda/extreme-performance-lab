# Formats

A table has at least one column. Columns have different names, which are not empty and have no control characters. Each row has a value for each column, and a value is any text, with tabs and newlines but without other control characters. It can be empty. `Table::new` looks after all of this.

## What holds for all of them

- **Writing** gives exactly what the page says, byte by byte, and every line ends with a newline.
- **Reading** takes all that writing gives, and gives back the same table. It also takes what the page says that it does. The last newline of the text can be missing, if there is something in the last line, and where a format goes line by line, lines can end with `\r\n`. Where a page says that reading takes spaces and newlines, it takes tabs and `\r\n` there too.
- **Whatever is not as the page says is refused**, and so is a text with nothing in it. No half table, and no guess.
- Lengths are counted in characters (`char`) if the page does not say bytes.

Each page has this table as an example. The second row has no `qty`.

| name | qty | note |
|---|---|---|
| pear | 3 | ripe, soft |
| fig | | say "hi" |

## Words that the pages use

**Simple values.** The format has no place for some things. Names and values cannot have tabs or newlines in them, nor begin or end with a space. A table with something else cannot be written, and the answer is an error.

**By name.** Each row says the names of its columns. A table without rows cannot be written, because its columns would be lost, and a text without rows is refused. In reading, the first row gives the order of the columns. The others have the same names, in any order. A name that is missing, that is new or that comes twice in a row is refused.

**Tab escapes.** `\t` is a tab, `\n` a newline and `\\` a backslash. Any other backslash is refused.

**Quoted text.** Between `"`. Writing uses `\"`, `\\`, `\n` and `\t`, and leaves everything else as it is. Reading also takes `\/`, and `\u` with four hexadecimal digits, in pairs of surrogates for what does not fit into one. Any other backslash is refused, and so is a tab or a newline as it is.

**Bare word.** One or more of the letters `a` to `z` and `A` to `Z`, the digits, and `_`, `-`, `+` and `.`.
