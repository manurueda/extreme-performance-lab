# cc-net

Measures what is between this computer and a server, one step at a time: DNS, TCP, TLS, HTTP, distance and stability. And, on this computer alone, what it costs to write, send, stream and read what the Messages API carries.

**It never sends a credential.** There is no option to give one, an address with a login or with something that looks like a key is refused, and nothing is read from the environment. Most servers answer `401` or `404` to such a request, and they are as far away as if they said yes.

**Nobody knows from here where a model runs.** What answers a connection is the door of the provider. A door that is 8 ms away says nothing about how far the model is behind it, and every measure of a server that is not on this computer says so.

## Commands

Everything that measures prints a [`Measure`](../lab-core/src/measure.rs) for each thing that it looked at, as a line of JSON on standard output, and the same in a few words on standard error. All of them have the labels `host`, `site` (from `lab.toml`, or `--site`), `network` (`wifi`, `ethernet`, `cellular`, `vpn`, `virtual`, `loopback`: the way that the system takes to *that* server) and `family` (`ipv4`, `ipv6`). If `isp` in `lab.toml` has names for whoever gives each connection, there is a label `isp` too, that is `unknown` for an interface without one. Nobody checks those names, and nobody outside is asked.

```sh
cc-net how                                                # which interface, what it is, and the default route
cc-net probe dns api.anthropic.com --resolver system --resolver 9.9.9.9 --family both
cc-net probe tcp api.anthropic.com
cc-net probe tls api.anthropic.com                        # whole, and with a ticket
cc-net probe http https://api.anthropic.com/              # new and used again, HTTP/1.1 and 2
cc-net probe path api.anthropic.com --rounds 300 --every 200ms
cc-net probe route api.anthropic.com                      # every hop, and where they stop answering
cc-net probe stream --events 500 --bytes 4,16,40 --gap 5ms --gather 50ms
cc-net probe upload --sizes 10k,100k,1m                   # to this computer, or give it a server
cc-net compare --what tcp example.com --interface en0 --interface en7 --rounds 50
cc-net watch api.anthropic.com --every 10s --for 8h --out night.jsonl
cc-net tunnel api.anthropic.com --interface en7 -- claude -p "Answer with the word ok."
```

When there are several servers, resolvers, interfaces or families, each round tries every one of them once in an order that is drawn again, so that none of them always gets the good moment. `--seed` draws the same orders again.

| Probe | Its numbers |
|---|---|
| `net.dns` | `resolve_ms`, `addresses` |
| `net.tcp` | `connect_ms` |
| `net.tls` | `handshake_ms`, by `handshake`: `full` or `resumed`. With labels for the version (`tls`), the exchange of keys (`group`) and the HTTP that they agreed on (`alpn`) |
| `net.http` | `connect_ms`, `handshake_ms`, `ttfb_ms` (from sending the request to the beginning of the answer), `total_ms` (with the connection, if it is new) and `answer_bytes` |
| `net.path` | `rtt_ms`, `jitter_ms`, `loss_ratio`, and `stable_ratio`: the part of all tries that came back in no more than 1.5 times the median, or 1 ms more than it |
| `net.route` | `rtt_ms` and `hops` if the server answers, `last_hop`, `silent_hops`, `other_way_ratio`. Its label `route` is the fingerprint of the way, and `reached` says whether the server answers |
| `net.hop` | `hop_ms` of each hop, with its number in `hop`, whether its address is `private`, and the fingerprint of it in `address` |
| `net.stream` | `serialise_ms` and `parse_ms` for each event, `delivery_ms` (from the server to the client), `sent_gap_ms`, `event_gap_ms`, `chunk_gap_ms`, `events_per_chunk`, `first_event_ms` |
| `net.upload` | `serialise_ms`, `gzip_ms`, `connect_ms`, `handshake_ms`, `upload_ms` (from sending to the beginning of the answer), `body_bytes`, `wire_bytes`, and `total_ms`, which has no connection in it |
| `net.compare` | `difference_ms` with the first line, round by round |
| `net.watch`, `net.change` | The ones of `net.path` for each interval, and a line with `from` and `to` when the way out changes |

It ends with 0 if something could be measured, 1 if nothing could, 2 if it was asked wrongly, and 130 after Ctrl-C, when it prints what there was until then.

### A program through one interface

A computer sends everything through one interface, so whole requests cannot take turns between the cable and Wi-Fi. `cc-net tunnel` runs a program with `HTTPS_PROXY`, which Claude Code and most programs know, and carries its connections through the interface that you say. It ends as the program does. Without a program it says its address and goes on, for whoever starts Claude Code in another way.

- It goes to the servers that you name and to no other, and listens on this computer only.
- It does not open TLS. The program speaks with its server, and what goes through is neither read nor kept.
- It adds a step on this computer, some tenths of a millisecond in all, so compare a tunnel with another tunnel. If you have a proxy already, this one does not go through it.
- [EXP-0042](../../experiments/EXP-0042.toml) times the first token this way.

## What to know about the numbers

- **The resolver of the system remembers**, and does not say when it does. A server given with `--resolver` is asked each time.
- **Echoes (`ping`) without root** work on a Mac, and on a Linux where `net.ipv4.ping_group_range` lets them. If they do not work, or the server does not answer them, `probe path` opens connections instead, and `with` says which one it was. A connection whose first packet is lost would try again after one second and look slow, so after 950 ms it counts as lost.
- **A way** (`probe route`) is the same if its label `route` is the same, in another moment or by another `--interface` or `--family`: `cc-net compare --what route example.com --interface en0 --interface en7` puts two next to each other. The fingerprint is made with the key of this lab, so those of two labs cannot be compared, and nobody can find the address from it. A hop that answers in one walk and never in another changes it, so use more `--rounds` if a way has silent hops.
- **The hops are about where you are.** `--addresses` shows them on the screen, and only there: if standard error is not a terminal, it shows none.
- **How the hops are asked** is not the same everywhere, and `with` says it. Linux sends packets of UDP and reads what comes back with `IP_RECVERR`, without root. They always go between the same two ports, because routers may choose by them; if another program has ours, another one is used. A Mac only lets root hear the hops, so there it runs `/usr/sbin/traceroute` or `traceroute6` of the system, with echoes and fixed arguments. `traceroute6` cannot be told which interface, and then it fails and says so.
- **Many servers do not answer** what `probe route` sends, although they are there. After five silent hops in a row it stops.
- **Jitter** is the one of RFC 3550, but of the way there and back, because the clock at the other side is not ours.
- **Our TLS is not that of Claude Code.** It offers the same kinds of keys as a browser, and its own handshake may cost a little more or less. Certificates are always checked, against those that this computer trusts and the ones of `--ca`.
- **HTTP/2 without TLS is not tried**, redirections are not followed, and a proxy in the environment is not used, which is said.
- **`probe stream` has no network and no model in it.** It is what is left when both are perfect. A piece of an answer is not a token.
- **A tunnel** hides what carries it. `vpn` is all that can be said.
- `compare` shows differences and does not say whether they are real. For that there is `cc-report`.

## As a library

`cc_net::sse::Parser` puts events together from pieces cut anywhere, `cc_net::sse::answer` writes those of an answer, `cc_net::near::find` and `cc_net::near::look` say how far a server is right now with a few handshakes, `cc_net::reach::now` and `cc_net::reach::toward` say which way out is used, and `cc_net::plan::run` takes turns.
