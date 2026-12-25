# Telemetry over time

What Claude Code and this machine do, live and for weeks: an [OpenTelemetry Collector](collector.yaml), [Jaeger](jaeger.yaml) for traces, [Prometheus](prometheus.yml) for metrics and [Grafana](grafana/dashboards) to look at them.

No measure of the lab needs it. `cc-profiler` and `cc-report` work on files, and the answers of experiments are there. This is for looking while something runs, and for noticing that last week was better.

```console
$ docker compose -f deploy/compose.yaml up -d --wait
```

| Where | What |
|---|---|
| http://127.0.0.1:3000 | Grafana, with the dashboard open |
| http://127.0.0.1:16686 | Jaeger: a line for each request and each tool |
| http://127.0.0.1:9090 | Prometheus, for questions of your own |
| `127.0.0.1:4318`, `127.0.0.1:4317` | Where telemetry comes in, by HTTP and by gRPC |

Claude Code sends nothing until you ask it to, in the terminal where you start it:

```sh
export CLAUDE_CODE_ENABLE_TELEMETRY=1
export CLAUDE_CODE_ENHANCED_TELEMETRY_BETA=1      # traces, that are a beta
export OTEL_METRICS_EXPORTER=otlp OTEL_LOGS_EXPORTER=otlp OTEL_TRACES_EXPORTER=otlp
export OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318
```

[The official document](https://code.claude.com/docs/en/monitoring-usage) has every variable. There is no need to turn on any of those that begin with `OTEL_LOG_`: they send content, and it is thrown away here.

And in another terminal, so that the machine, the builds and the tasks are there too:

```console
$ python3 deploy/feed.py --lab .
```

It asks `cc-host` and `cc-resources`, looks at the runs of the lab, and sends numbers and nothing else.

Claude Code says nothing of builds in its traces. A run of the lab that has ended has them, and this puts it into Jaeger, as the service `cc-lab`:

```console
$ python3 deploy/feed.py --lab . --run last
```

There is a line for the run, for each agent, and for each request, tool, build, wait for a turn and check, as in the timeline of `cc-report run`, which it asks. Only builds that went through `cc-resources` are known. It sends once, and only if you ask, because reading a run takes this computer from whatever is being measured. Sent again it takes its own place. A run with more than 2,000 pieces has the longest ones.

To stop it: `docker compose -f deploy/compose.yaml down`. With `-v`, what it kept goes too.

## What it keeps

- **Of a trace, only what is on a list.** Times, tokens, models, identifiers of sessions and agents, and whether it went well. Any other attribute is deleted before it reaches Jaeger, also those that a new version of Claude Code may bring. Traces stay for a week.
- **Of a run of the lab, times and kinds.** Its number, those of its agents, the models and the tools that Claude Code itself brings. No command, no path, and no name that somebody gave to a build, a check, a server or a type of agent.
- **Of the metrics, sums over all sessions.** They are made again in the Collector with a few labels, so who you are and which session it was never reach Prometheus. They stay for 30 days, or 2 GB.
- **Of the events, nothing.** They are counted and thrown away. From them come the times to the first event and the errors, which Claude Code gives in no metric.

If something looks like an e-mail address in what is left, it is covered. Names of spans are not looked at: those of Claude Code have no content.

The ports are of this computer only and have no password. Whoever has a user in it can look, and send. Containers can go out to the internet, as all of Docker, and these are told not to call home.

## What it shows

[docs/metrics.md](../docs/metrics.md#in-prometheus) says what each metric is. Two things to know before trusting a panel:

- Claude Code reports its metrics once a minute, so rates are means of five minutes. The peaks of one second are in `cc-report`, from the stream.
- p50 and p95 come from a histogram, so they are somewhere between two of its limits. For an answer, use an experiment.

A panel that says nothing means that nobody sends that. Agents, the machine, builds and tasks come through [`feed.py`](feed.py). Active agents are those of the runs that `cc-bench` has going, because Claude Code only says when a subagent has ended.

`cc-profiler` has a page `/metrics` of its own, and can send on what it gets to this Collector. Do not do both with the same Prometheus: the tokens would be there twice.

The Jaeger of Grafana only opens a trace by its number: with this version of Jaeger, [its search does not work](https://github.com/grafana/grafana-jaeger-datasource/issues/87). To search, use Jaeger.

## Checking it

[`check.py`](check.py) sends what Claude Code would send, with secrets planted in it, and looks for them in every place. It asks every panel for its answer too. It is what [GitHub runs](../.github/workflows/stack.yml), and it leaves invented numbers behind, so do not run it on the one that you use.
