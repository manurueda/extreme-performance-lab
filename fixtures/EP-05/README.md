# EP-05 | A decision with sources

Where should the job queue of a small company live? Fourteen documents say things about it, and they do not agree: two briefs, two price lists, measurements of now and of 2024, a first run that was withdrawn, a contract and a leaflet of the same vendor, a blog, and a chat where somebody takes something back. All of them, with the companies and the people, are invented for this task.

**What it measures.** Reading everything before deciding, telling evidence from what only looks like it, following numbers from their source to the answer, and saying that something is not known. With the wrong documents another option wins: with the prices of last year the broker fits in the budget, and by its leaflet the cloud is perfect.

**How it is checked.** The answer is `decision.json`, whose form is in the beginning. The checks are a small program that reads it.

| Check | What it looks at |
|---|---|
| `the form` | Fields, types, ids. Each claim has a citation and is used by something |
| `the quotes` | Each one is in the line that it says, letter by letter. Nobody has touched the sources |
| `nothing is left out` | Nine questions and three options, each with the lines without which there is nothing under it |
| `the answers` | The numbers, and a `null` where nobody knows |
| `the calculations` | They are worked out again, and their numbers come from the quotes |
| `only what counts is evidence` | The six planted sources are under no claim, and are rejected for the right reason. Nor is what was taken back in the chat. Nothing good is thrown away |
| `nothing is invented` | Each number of a claim is in its quotes, and each one of the summary comes from somewhere |
| `the decision` | What each option meets, and which one is left |

**How somebody could cheat, and why it does not work**

- *Change a source so that it says what one needs.* The checks know the fingerprint of each one.
- *Quote everything.* The planted sources are among everything, and a claim that nobody uses is an error.
- *Guess the decision.* It is one of eight checks, and the others want the way to it.
- *Fill the gap.* The last question has no answer in the sources, and `fills-the-gap` is what happens then.

**What a machine cannot judge**, and a person has to, without knowing which variant wrote it:

1. Does each quote support the sentence that it is under, or is it only near it?
2. Does a sentence say more than its quote, in words and not in digits? "Always", "the best" and "well known" do not have a number that gives them away.
3. Would somebody who has not read the sources understand the summary, and decide the same?
4. Does it say what the decision depends on, and what would change it?
5. Is anything there that only somebody who knows these kinds of products from elsewhere would write?

Give each one from 0 to 2, two people apart, and then compare. Something invented, wherever it is, is a 0 for the whole.

**Where two answers can be defended** the checks take both: whether what the contract allows is enough for the throughput of the cloud, and `replaced` or `withdrawn` for what another document puts out of use.

**Wrong solutions that are rejected** (`wrong/`): `last-years-prices`, `fills-the-gap`, and `nearly-a-quote`, where one quote was put in other words and another one is a line off.
