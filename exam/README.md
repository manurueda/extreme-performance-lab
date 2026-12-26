# The exam of `cc-past`

About fifty questions to `cc-past` from outside, as somebody who uses it: they run the program and look at what it says, at how it ends and at the files that it leaves. They never look at its code. Whoever wrote them had only the request for the program, and the program did not exist yet.

```console
$ python3 exam/run.py
```

It wants `cc-past` and `cc-report` in the PATH, and Python 3.11 or later with nothing installed. Each question is one line: its number, whether it is good, the sentence of the request that it comes from, and what was expected and what came out if it is wrong. One that fails does not stop the others, and a program that hangs is wrong. The last line says how many are good, and it ends with 0 if all of them are.

`python3 exam/run.py 3 17` asks only those two, and `python3 exam/run.py --list` says which ones there are.

- **Nothing here was ever said by anybody.** [`sessions.py`](sessions.py) makes up every session in a folder that goes away. Wherever Claude Code keeps what somebody said, or a path, there is a word that begins with `zq`, and none of those may come out anywhere.
- **The numbers were worked out by hand**, and the sum is next to each one. No question asks for the name of a column, for the words of a message, or for what the request leaves open.
- The questions about time and memory make a file of 200 MB. They only mean something with `cargo build --release -p cc-past`, on a machine of GitHub: `scripts/probe.sh` does that.
- The last ones are about what was there before: the other programs, their answers, the experiments and the documents.
