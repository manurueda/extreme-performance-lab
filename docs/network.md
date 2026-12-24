# The network: what can be seen from here, and what cannot

Between a task and the model there are many short trips and hardly any bytes. A request is text, so for nearly everybody it is the distance, the number of rounds and the cache of prompts that count, and not how many megabits the line has. This is what we can measure of it, what we cannot, and how not to fool ourselves.

## One request

```mermaid
flowchart LR
  A["prepare<br/>and serialise"] --> B["DNS, TCP, TLS"] --> C["send"] --> D["queue and reading<br/>the prompt"] --> E["first event"] --> F["the rest of<br/>the answer"] --> G["run a tool"] --> A
```

| Part | Who sees it | How |
|---|---|---|
| Preparing and serialising | Nobody from outside | It is in `phase_runtime_ms`, with everything else that Claude Code does by itself |
| DNS, TCP and TLS | [`cc-net`](../crates/cc-net), with connections of its own | It opens a connection to the same server, with no credential, and times each step. The ones that Claude Code opens are not seen |
| Reusing a connection | `cc-net`, for its own | New and reused connections, one after another. What Claude Code reuses is its business |
| Sending | Not on its own | `cc-net` measures the way there and back. The size of a request is not the size of a prompt |
| Queue, and reading the prompt | Nobody | Time to the first event has it all inside: the way there, the queue, the prompt and the way back |
| The first event | Claude Code says it | The time to the first event, in [its telemetry](https://code.claude.com/docs/en/monitoring-usage). That event comes before the first token |
| The rest of the answer | Claude Code, or the stream of `claude -p` | Duration, tokens, and the gaps between [events](https://platform.claude.com/docs/en/build-with-claude/streaming). An event is not a token |
| Where the model ran | The provider, if it says it | Unless somebody asks for a geography, [it can be any](https://platform.claude.com/docs/en/manage-claude/data-residency). The address that answers is only the nearest door |

So `phase_waiting_ms` is one number. Taking the round trip from it leaves the queue and the reading of the prompt together, and that is still not a measure of the queue. We do not publish it as one.

## The queue, guessed from many requests

One request has one time and several unknowns. Many requests of different sizes say more: a prompt with more tokens that the cache does not have takes longer to read, and the network and the queue do not care about its size.

```sh
cc-net probe path api.anthropic.com --rounds 300 > path.jsonl
cc-report waiting EXP-0001 --net path.jsonl
```

| Part | How | What it is |
|---|---|---|
| Reading the prompt | The slope of a line by least squares: time to the first event against the tokens that did not come from the cache | `read_ms_per_1k`, and as a speed, `read_tps` |
| All the rest | Where that line begins | `fixed_ms` |
| The network, at least | The median round trip of `cc-net`. It ends at the nearest door of the provider | `rtt_ms` |
| The queue, and what we cannot name | The rest without the network | `rest_ms`. The queue is not more than this, in the mean, and can be much less |

It is an estimate, with its method, the number of requests and of runs, and an interval for which whole runs are drawn again. It never appears in a run as a phase. There is a line for each model, only with requests that went well the first time and that one source timed.

**It is not valid**, and then there is no number but the reason, with fewer than 30 requests, with sizes that are alike, if the slope can be zero, if the line begins below zero, if one request alone decides it, or if the tokens from the cache go up and down with the others.

And there are things that it cannot see. If large prompts go at the busiest hour, the queue of that hour looks like reading. If the first request of a session is the largest and also opens the connection, that looks like reading too. Take turns, as below, and do not compare lines of different weeks.

## What we do not do

- **Nobody opens TLS.** No proxy with a certificate of ours, no reading of what is authenticated. A simulated provider, [`cc-sim`](../crates/cc-sim), is there for experiments that need to see both ends, and its numbers are marked `simulated`.
- **No credential is read or sent.** An answer of 401 or 404 is as good as any other to time a trip.
- **No limit is avoided.** After a 429 or a 529 we wait what the service says. More accounts, or turning fast mode on, are not experiments of this lab.

## Speeds that look alike

| It is called | It is | It is not |
|---|---|---|
| `tps_active` | Tokens written, for each second in which one agent was writing | The speed of the line |
| `tps_task` | Tokens of all the agents, divided by the whole time of the task | What one agent does |
| `input_tps` | Tokens in front of the model, divided by the time to the first event | How fast we send. Most come from the cache and are never read again |
| RPM, ITPM, OTPM | [Limits of the service](https://platform.claude.com/docs/en/api/rate-limits), for each model and organisation | A speed that somebody promises |

Two things about the limits matter when many agents run. Tokens that are read from the cache do not count towards the ITPM of the API, so a stable prefix gives more room and not only less waiting. And there is a limit on how fast use may grow, so a burst can get a 429 far below the others. Subscriptions have limits of their own, which are others, and what is learnt with one kind of account is not true for the other.

## How to compare two networks

Ethernet with Wi-Fi, with a VPN or without it, one provider of the connection or another, one resolver or another, one city or another:

1. Take turns. The provider is not the same at nine and at noon, so A and B go one after another in the same block, in an order that is drawn. A computer has one way out for everything, so [`cc-net tunnel`](../crates/cc-net) carries each run of Claude Code through the interface of its arm.
2. Measure the trip and the task. `cc-net` says whether the line got better, and a task says whether anybody notices. The second one decides.
3. Keep what failed. A line that loses packets shows it in the slowest tries and in the errors, not in the median.
4. Say who gives the connection. The lab does not ask anybody outside about your address, so `isp` in [`lab.toml`](../lab.toml) has a name of yours for each interface. It goes into every run, and two runs with another one are of two environments unless the experiment says that `isp` [varies](../crates/lab-core/src/experiment.rs), as [EXP-0049](../experiments/EXP-0049.toml) does.
5. Say the place. Two cities are two environments, and an experiment has to say that `network` is what [varies](../crates/lab-core/src/experiment.rs).
6. With a cache that is as warm in one as in the other. If not, that is what is being measured: see [caching.md](caching.md).

## If the line is not the problem

It often is not. [`cc-report limits`](../crates/cc-report) works out the most that a task could gain if a phase took no time. For the network that is less than what it says of `waiting`, because the queue and the reading of the prompt are in there too. If that is 2%, no change of network is worth trying first.

## Official documents

- [Limits of the API](https://platform.claude.com/docs/en/api/rate-limits) and [its errors](https://platform.claude.com/docs/en/api/errors)
- [Streaming](https://platform.claude.com/docs/en/build-with-claude/streaming)
- [Where inference runs](https://platform.claude.com/docs/en/manage-claude/data-residency)
- [Proxies and certificates in Claude Code](https://code.claude.com/docs/en/network-config)
- [What Claude Code says of itself](https://code.claude.com/docs/en/monitoring-usage)
