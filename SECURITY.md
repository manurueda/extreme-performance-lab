# Security

## Telling us about a problem

In private, please: [open a report](https://github.com/manurueda/extreme-performance-lab/security/advisories/new) that only the maintainers see. Not in an issue. Say which version, what somebody could do with it, and how to see it happen. If it needs a private key, a prompt or a name of yours, leave that out: we will ask.

This is a small project and nobody is on call. We answer as soon as we can, tell you what we found and when it is mended, and name you in the notes if you want.

Only the last release and `main` get fixes.

If the problem is in Claude Code or in the service and not here, [Anthropic wants to know](https://www.anthropic.com/responsible-disclosure-policy), and we cannot mend it.

## What counts

- Something of a person that is written down or sent and should not be: a prompt, a result, a path, a key, an address.
- A program that listens for others than whoever started it, or a socket that others can open.
- A file outside of the lab that is written or deleted, or a task that reaches outside of its copy.
- A cache that gives somebody what is not theirs, or a wrong result as if it was right.
- A program that changes the configuration of somebody without an approval.
- A run in another machine that gets more than it was sent.

## What the lab trusts

It runs with the permissions of whoever starts it, and it is no sandbox. Experiments, tasks and scenarios have commands in them, so running those of somebody else is running their code. Whoever can write in the folder of your lab can do what you can.

Most experiments with tasks let Claude Code do anything without asking, and a copy of a task does not hold it. With the real provider `cc-bench run` refuses them unless you say `--without-permissions`, each time. Run them in a container, a virtual machine or as a user of its own that has nothing of yours.

The ports of [`deploy/`](deploy) are only of this computer and have no password. Other users of the same computer can look.

[docs/risks.md](docs/risks.md) has what can go wrong and what is there against it.

## What stays on your disk

What the lab measures is in `data/` and `private/`, only for you. Some of it is in plain text and has what your programs printed. `cc-report prune` says what is older than `keep` in `lab.toml`, and deletes it with `--yes`. `cc-report archive --yes` encrypts raw results for whoever `encrypt_to` says. Neither runs by itself. [What each thing is and until when it stays](crates/lab-store#what-is-deleted) also says what is never encrypted.

`cc-past` opens the conversations that Claude Code itself keeps on this computer. It keeps nothing of them and shows nothing that was said, but it does show names: those of your projects, and what each agent was launched for. Say `--no-names` before you give an answer or a page of it to somebody. [What never gets out](crates/cc-past/README.md#what-never-gets-out).

## Releases

They are built on machines of GitHub from a tag, and each archive comes with a proof of that, which anybody can check:

```console
$ gh attestation verify cc-lab-*.tar.gz --repo manurueda/extreme-performance-lab
```
