# lab-stats

The arithmetic of the lab, and nothing else: no files, no clock, no network. The same numbers in give the same numbers out on every machine, because whatever is drawn is drawn from a seed.

| Module | What it answers |
|---|---|
| `rng` | xoshiro256++ from a seed. The order of an experiment is only written in its seed, so this never changes |
| `describe` | What some samples look like: median, quarters, deviations, and which ones are far from the rest. p95 from 20 samples and p99 from 100; with fewer it says so instead |
| `interval` | How sure a number is. Bootstrap, by percentiles or corrected (BCa), of whole blocks; Wilson for a rate, Newcombe for the difference of two |
| `compare` | One arm against another, task by task: how many times better, the restricted mean time to success, and what an accepted task costs |
| `decide` | Adopt, reject or not enough, by the thresholds of the experiment, with every reason and number |
| `design` | The order of the runs, the arms of a factorial, and how many blocks are needed, from a pilot |
| `effects` | What each factor of a factorial does, and what two of them do together that each alone does not |
| `model` | Amdahl's law and its limit, and which limit of an account binds with so many agents |
| `waiting` | What the time to the first event is made of, as an estimate from many requests: reading the prompt, and what does not depend on its size. It says what makes it not valid |

## An answer

```rust
use lab_stats::{Bootstrap, decide};

let verdict = decide(&baseline, &candidate, &experiment.metrics, &experiment.decision, &Bootstrap::default())?;
println!("{}", verdict.answer);
for reason in &verdict.reasons {
    println!("{:?}: {}", reason.holds, reason.why);
}
```

To adopt, all of this has to hold:

- There are 5 blocks or more, both arms did the same tasks, and every accepted run says the metric.
- **Quality.** The whole interval of the difference between the rates of accepted work is above minus the margin.
- **Critical checks.** The candidate fails none that the baseline passes in the same task. They are those that the experiment names, and those that each task calls critical.
- **Improvement.** The whole interval is beyond what was asked. If it is not sure, the answer says about how many blocks would show it.
- **Failures.** If any run failed, the time with the failures inside is also better, with its whole interval. So failing fast does not help.
- **Cost.** An accepted task does not cost more than was allowed, with its whole interval. If it is a task and nobody knows its cost, that is not enough.

One of them that surely does not hold is a rejection. One that is not sure is not enough.

## How the numbers are made

- **A ratio over 1 is better**, whatever the metric. `Comparison::improvement` turns it into a part of the baseline.
- **Tasks are strata and blocks are drawn.** Every task counts the same, and the interval speaks about these tasks, not about others that nobody ran.
- **Medians get plain percentiles** and what is a mean gets the corrected interval, because the correction does not work for a median.
- **`Bootstrap::default()`** draws 10,000 times, always from the same seed, for an interval of 95%.
- **Restricted mean time to success** is the area under the curve of Kaplan and Meier until the shortest horizon of both arms. What was delivered and is wrong takes the whole horizon.
- **The wait for the first event** is a line by least squares, because its parts are those of the mean: a queue that is long now and then counts. With five runs or more, whole runs are drawn for the interval. There is no estimate with fewer than 30 requests, if their sizes are alike, if the slope can be zero, if one request decides it, or if the cached tokens go along with the others.
- **To show that quality is not worse takes many runs.** With a margin of 5% and arms that never fail, 73 of each. `design::runs_to_show_quality` says it before anybody pays for them.

## What it cannot know

- Whether two runs can be compared. Whoever makes the records says it in their `problems`, and here those runs are counted and left out.
- Whether somebody looked at the results before writing the thresholds, or tried twenty candidates and shows one. For many at once there is `interval::shared_confidence`.
- With 5 to 10 blocks, the intervals of a bootstrap are somewhat narrower than they should be. A result that only just passes deserves more blocks.
- Runs of one task are treated as independent when it counts how many were accepted. If a whole block fails because the service was down, that is less certain than it looks.
