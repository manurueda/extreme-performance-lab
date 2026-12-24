# reshape

Takes a table from one format to another: `reshape FROM TO < in > out`. `reshape list` says which formats there are.

It ends with 1, and prints nothing, if the text is not a table in that format, or if the table cannot be written in the other one. The reason is on standard error.

What a table is, and what all formats have in common, is in [`formats/README.md`](formats/README.md). Each format has a page of its own there, and a module with the same name in `src/formats`. `pipe` is finished, so it shows how one looks.
