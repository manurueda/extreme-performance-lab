On Thursday we decide whether to change the cooling pumps of all the ferries, and I need to know what happened with them. Everything we have is in the archive, which you reach through the MCP server `fleet-archive`. Please go through it and leave what you find in `findings.json`:

1. **How many times the cooling pump failed on each vessel from 2022 to 2024**, both years included, and how many hours each vessel was out of service for it in all. All nine vessels, also those with none. The crews do not always file things where you would expect them, and there are corrections, so count failures that happened and not reports.
2. **Which batch of seals is to blame** for most of them.
3. **Every how many hours of the engine the cooling pump of each vessel has to be inspected**, as it stands at the end of the archive.
4. **What the failures cost.** If the archive cannot tell, say `null`. I would rather have a gap than a guess.
5. **Which records about the cooling pumps were wrong**, and which record says so. Only where another record says that something in it is wrong, not where a rule was changed later or a proposal was not accepted.

People will go and read what you cite, so each answer has the ids of its records in `evidence`, each of them once. If you cite a record that was wrong, cite the one that says so next to it.

- For a vessel, at least one record of each failure that you count, and nothing that is not about its failures. A vessel without failures can have an empty list.
- For the other questions, the record that settles it, and others that say something about it if you like.

This is the form, with invented contents. Leave nothing out and put nothing else in:

```json
{
  "failures": { "Heron": { "count": 1, "hours_out": 12, "evidence": ["LF-AAAAA"] }, "...": {} },
  "seal_batch": { "answer": "K-00", "evidence": ["LF-AAAAA"] },
  "inspection_interval_hours": { "Heron": { "answer": 100, "evidence": ["LF-AAAAA"] }, "...": {} },
  "cost_of_the_failures": { "answer": null, "evidence": ["LF-AAAAA"] },
  "corrected": [ { "record": "LF-AAAAA", "by": "LF-BBBBB" } ]
}
```
