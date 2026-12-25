# The form of `decision.json`

One JSON object in UTF-8, with these fields and no others.

```json
{
  "decision": "table",
  "summary": "Two or three paragraphs for somebody who will not read the rest.",
  "claims": [
    {
      "id": "c1",
      "text": "One thing that a source says, in one sentence.",
      "citations": [{"source": "load.md", "line": 3, "quote": "The peak is the busiest second of the day."}]
    }
  ],
  "answers": [
    {"question": "Q1", "value": 12.5, "claims": ["c1"], "calculation": "10 * (1 + 25 / 100)"}
  ],
  "options": [
    {
      "option": "table",
      "meets": {"throughput": "yes", "latency": "yes", "loss": "yes", "place": "yes", "cost": "yes", "date": "yes"},
      "claims": ["c1"]
    }
  ],
  "rejected": [
    {"source": "blog.md", "reason": "no-data", "citation": {"source": "blog.md", "line": 1, "quote": "Your database is not a queue"}}
  ]
}
```

- **decision** is `table`, `broker` or `cloud`.
- **summary** has at most 2,000 characters.
- **claims** have ids of their own, and every one is used by an answer or by an option. Each one has at least one citation. `source` is the name of a file in `sources/`, `line` is counted from 1, and `quote` is a part of that line, copied exactly, of 12 characters or more, without counting spaces at its ends (or the whole line if it is shorter).
- **answers** has each question of [QUESTIONS.md](QUESTIONS.md) once. `value` is a number, or `null` if the sources do not say it: then the claims show that nobody knows. `calculation` is there if the value has to be worked out, and `null` or left out if a source has it as it is. It has numbers, `+`, `-`, `*`, `/`, `^` and parentheses. Its numbers are in the quotes of the claims of the answer, apart from 1 and 100, which anybody can use for a percentage. The value can be rounded to a whole number.
- **options** has the three of them, once each. `meets` says of each requirement of the brief `yes`, `no`, or `unknown` if the sources are not enough by the rules of the brief. Its claims are the ones that this is based on.
- **rejected** has the sources that do not count as evidence, once each. A source that some claim cites is not one of them, even if something else in it does not count. A line where somebody says what they later took back is not cited in any claim. `reason` is `replaced` or `withdrawn` (the citation is of the other document that says so), `vendor` (whoever sells it says so to sell it) or `no-data` (it says something that it has not measured). In the last two the citation can be of the document itself.

**Numbers.** `2,100` and `2100` are the same. A number in a claim, written with digits, is in one of its quotes, also if it is part of a date or says which clause it is. A number in the summary is in a quote of some claim, or is the value of an answer. Digits right after a letter, as in `Q1`, are part of a name.
