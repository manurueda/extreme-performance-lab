# latex | A tabular in LaTeX

Simple values. The first line is `\begin{tabular}{lll}`, with an `l` for each column, and the last one `\end{tabular}`. Between them there is a line with the names, a line `\hline`, and a line for each row. In a line, there is ` & ` between two values and ` \\` at the end.

`&`, `%`, `$`, `#`, `_`, `{` and `}` have a backslash before them. A backslash is `\textbackslash{}`, `~` is `\textasciitilde{}` and `^` is `\textasciicircum{}`.

Reading ignores spaces around values and at both ends of lines, empty lines wherever they are, also before `\begin` and after `\end`, and lines `\hline` wherever they are between those two. Columns can also be `c` and `r`, and are as many as names. Any of those characters without its escape is refused, and so is any other command.

```
\begin{tabular}{lll}
name & qty & note \\
\hline
pear & 3 & ripe, soft \\
fig &  & say "hi" \\
\end{tabular}
```
