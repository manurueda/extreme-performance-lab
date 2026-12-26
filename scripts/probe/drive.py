#!/usr/bin/env python3
"""Asks cc-past everything, with invented sessions, and keeps what it answers."""
import hashlib
import json
import os
import shutil
import stat
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gen
import hand

BASE = sys.argv[1]
OUT = os.path.join(BASE, "out")
DATA = os.path.join(BASE, "data")
PRICES = os.path.join(HERE, "prices.toml")
index = []


def run(name, *args, env=None, cwd=None, stdin=None, timeout=120, prog="cc-past"):
    e = {k: v for k, v in os.environ.items() if k not in ("CC_LAB_HOME",)}
    e["TZ"] = "UTC"
    e.update(env or {})
    e = {k: v for k, v in e.items() if v is not None}
    began = time.time()
    try:
        p = subprocess.run([prog, *args], env=e, cwd=cwd or BASE, stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout)
        out, err, code = p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired as x:
        out, err, code = x.stdout or b"", (x.stderr or b"") + b"\nTIMEOUT", -999
    path = os.path.join(OUT, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path + ".out", "wb").write(out)
    if err:
        open(path + ".err", "wb").write(err)
    index.append({"name": name, "args": [prog, *args], "env": {k: v for k, v in (env or {}).items()}, "code": code, "took": round(time.time() - began, 3), "out": len(out), "err": len(err)})
    return out, err, code


def picture(root):
    """What is in a folder: the content, the permissions and the dates of everything."""
    h = hashlib.sha256()
    for base, dirs, files in os.walk(root):
        dirs.sort()
        for f in ["", *sorted(files)]:
            p = os.path.join(base, f) if f else base
            s = os.lstat(p)
            h.update(f"{os.path.relpath(p, root)} {s.st_mode} {s.st_size if f else 0} {s.st_mtime_ns} {s.st_ctime_ns}\n".encode())
    return h.hexdigest()[:16]


def ids(root):
    out = []
    for d in sorted(os.listdir(root)):
        for f in sorted(os.listdir(os.path.join(root, d))):
            if f.endswith(".jsonl"):
                out.append(f[:-6])
    return out


def helps():
    run("help/none")
    run("help/help", "--help")
    run("help/version", "--version")
    for c in ("list", "show", "cost", "compare", "page"):
        run(f"help/{c}", c, "--help")
    run("help/lab", "--help", prog="cc-lab")
    run("help/lab-past", "past", "--help", prog="cc-lab")


def hands():
    root = os.path.join(DATA, "hand")
    for h in sorted(os.listdir(root)):
        f = ["--from", os.path.join(root, h), "--prices", PRICES]
        for z, tag in (("UTC", ""), ("Europe/Madrid", "-madrid")) if h in ("h19", "h29") else (("UTC", ""),):
            env = {"TZ": z}
            run(f"hand/{h}/list{tag}.json", "list", *f, "--json", env=env)
            run(f"hand/{h}/list{tag}.txt", "list", *f, env=env)
            for by in ("day", "project", "model", "agent"):
                run(f"hand/{h}/cost-{by}{tag}.json", "cost", "--by", by, *f, "--json", env=env)
                run(f"hand/{h}/cost-{by}{tag}.txt", "cost", "--by", by, *f, env=env)
        all_ids = ids(os.path.join(root, h))
        for i in all_ids:
            run(f"hand/{h}/show-{i[:4]}.json", "show", i, *f, "--json")
            run(f"hand/{h}/show-{i[:4]}.txt", "show", i, *f)
            run(f"hand/{h}/show-{i[:4]}-nn.txt", "show", i, *f, "--no-names")
            run(f"hand/{h}/show-{i[:4]}-nn.json", "show", i, *f, "--no-names", "--json")
            page = os.path.join(OUT, f"hand/{h}/page-{i[:4]}.html")
            run(f"hand/{h}/page-{i[:4]}", "page", i, "--out", page, *f)
        if len(all_ids) > 1:
            run(f"hand/{h}/compare.json", "compare", all_ids[0], all_ids[1], *f, "--json")
            run(f"hand/{h}/compare.txt", "compare", all_ids[0], all_ids[1], *f)


def days():
    f = ["--from", os.path.join(DATA, "daily"), "--prices", PRICES]
    for z in ("UTC", "Europe/Madrid", "America/New_York", "Asia/Kolkata"):
        env = {"TZ": z}
        t = z.split("/")[-1]
        run(f"daily/{t}/list.json", "list", *f, "--json", env=env)
        run(f"daily/{t}/list.txt", "list", *f, env=env)
        for by in ("day", "project", "model", "agent"):
            run(f"daily/{t}/cost-{by}.json", "cost", "--by", by, *f, "--json", env=env)
            run(f"daily/{t}/cost-{by}.txt", "cost", "--by", by, *f, env=env)
        for tag, extra in {
            "limit5": ["--limit", "5"],
            "limit0": ["--limit", "0"],
            "shop": ["--project", "shop"],
            "SHOP": ["--project", "SHOP"],
            "pj": ["--project", "pj"],
            "none": ["--project", "nothing-like-it"],
            "since": ["--since", "2026-12-10"],
            "until": ["--until", "2026-12-10"],
            "oneday": ["--since", "2026-12-10", "--until", "2026-12-10"],
            "week": ["--since", "2026-12-07", "--until", "2026-12-13"],
            "all": ["--since", "2026-12-01", "--until", "2026-12-20", "--project", "notes", "--limit", "3"],
            "backwards": ["--since", "2026-12-13", "--until", "2026-12-07"],
        }.items():
            run(f"daily/{t}/list-{tag}.json", "list", *f, *extra, "--json", env=env)
            run(f"daily/{t}/list-{tag}.txt", "list", *f, *extra, env=env)
            for by in ("day", "project"):
                run(f"daily/{t}/cost-{by}-{tag}.json", "cost", "--by", by, *f, *extra, "--json", env=env)
                run(f"daily/{t}/cost-{by}-{tag}.txt", "cost", "--by", by, *f, *extra, env=env)
    env = {"TZ": "Europe/Madrid"}
    all_ids = ids(os.path.join(DATA, "daily"))
    for i in all_ids:
        run(f"daily/show/{i[:8]}.json", "show", i[:8], *f, "--json", env=env)
        run(f"daily/show/{i[:8]}.txt", "show", i[:8], *f, env=env)
    for i in all_ids[:6]:
        run(f"daily/show/{i[:8]}-nn.txt", "show", i, *f, "--no-names", env=env)
        run(f"daily/show/{i[:8]}-nn.json", "show", i, *f, "--no-names", "--json", env=env)
        run(f"daily/page/{i[:8]}", "page", i, *f, "--out", os.path.join(OUT, f"daily/page/{i[:8]}.html"), env=env)
        run(f"daily/page/{i[:8]}-nn", "page", i, *f, "--no-names", "--out", os.path.join(OUT, f"daily/page/{i[:8]}-nn.html"), env=env)
    for a, b in ((0, 1), (5, 9), (20, 3)):
        run(f"daily/compare/{a}-{b}.json", "compare", all_ids[a], all_ids[b], *f, "--json", env=env)
        run(f"daily/compare/{a}-{b}.txt", "compare", all_ids[a], all_ids[b], *f, env=env)
        run(f"daily/compare/{a}-{b}-nn.json", "compare", all_ids[a], all_ids[b], *f, "--json", "--no-names", env=env)
        run(f"daily/compare/{a}-{b}-nn.txt", "compare", all_ids[a], all_ids[b], *f, "--no-names", env=env)
    for c, extra in {"list": [], "cost-day": ["--by", "day"], "cost-project": ["--by", "project"], "cost-model": ["--by", "model"], "cost-agent": ["--by", "agent"]}.items():
        run(f"daily/nn/{c}.json", c.split("-")[0], *extra, *f, "--no-names", "--json", env=env)
        run(f"daily/nn/{c}.txt", c.split("-")[0], *extra, *f, "--no-names", env=env)
    run("daily/nn/list-shop.txt", "list", *f, "--no-names", "--project", "shop", env=env)
    run("daily/nn/list-week.json", "list", *f, "--no-names", "--json", "--since", "2026-12-07", env=env)
    for cols in ("60", "80", "120", "200"):
        run(f"daily/cols/list-{cols}.txt", "list", *f, env={**env, "COLUMNS": cols})
    # Without prices, outside of the lab and inside.
    g = f[:2]
    run("daily/noprices/list.txt", "list", *g, env=env)
    run("daily/noprices/list.json", "list", *g, "--json", env=env)
    run("daily/noprices/cost.txt", "cost", "--by", "project", *g, env=env)
    run("daily/noprices/cost.json", "cost", "--by", "project", *g, "--json", env=env)
    run("daily/noprices/show.txt", "show", all_ids[3], *g, env=env)
    lab = os.path.dirname(os.path.dirname(HERE))
    run("daily/labprices/list.txt", "list", *g, env=env, cwd=lab)
    run("daily/labprices/list.json", "list", *g, "--json", env=env, cwd=lab)
    run("daily/labprices/lab-option.json", "list", *g, "--json", "--lab", lab, env=env)
    run("daily/labprices/lab-variable.json", "list", *g, "--json", env={**env, "CC_LAB_HOME": lab})
    run("daily/labprices/lab-past.json", "past", "list", *g, "--json", env=env, cwd=lab, prog="cc-lab")


def big():
    f = ["--from", os.path.join(DATA, "monster"), "--prices", PRICES]
    env = {"TZ": "Europe/Madrid"}
    i = ids(os.path.join(DATA, "monster"))[0]
    run("monster/list.txt", "list", *f, env=env)
    run("monster/show.txt", "show", i, *f, env=env)
    run("monster/show.json", "show", i, *f, "--json", env=env)
    run("monster/show-nn.txt", "show", i, *f, "--no-names", env=env)
    run("monster/show-nn.json", "show", i, *f, "--no-names", "--json", env=env)
    run("monster/page", "page", i, *f, "--out", os.path.join(OUT, "monster/page.html"), env=env)
    run("monster/page-nn", "page", i, *f, "--no-names", "--out", os.path.join(OUT, "monster/page-nn.html"), env=env)


def wrong():
    d = os.path.join(DATA, "daily")
    f = ["--from", d, "--prices", PRICES]
    some = ids(d)[0]
    n = "wrong/"
    run(n + "from-missing", "list", "--from", "/nowhere/zq990001/private")
    run(n + "from-missing-json", "list", "--from", "/nowhere/zq990001/private", "--json")
    run(n + "from-file", "list", "--from", PRICES)
    empty = os.path.join(BASE, "empty")
    os.makedirs(empty, exist_ok=True)
    for c in (["list"], ["list", "--json"], ["cost", "--by", "day"], ["cost", "--by", "day", "--json"], ["show", "abc"]):
        run(n + "empty-" + "-".join(x.strip("-") for x in c), *c, "--from", empty, "--prices", PRICES)
    run(n + "unknown", "show", "ffffffff-not-there", *f)
    run(n + "unknown-json", "show", "ffffffff-not-there", *f, "--json")
    run(n + "no-id", "show", "", *f)
    run(n + "one-letter", "show", some[0], *f)
    run(n + "upper", "show", some.upper(), *f)
    run(n + "path-as-id", "show", os.path.join(d, "x", some + ".jsonl"), *f)
    h28 = ["--from", os.path.join(DATA, "hand", "h28"), "--prices", PRICES]
    run(n + "ambiguous", "show", "abcd", *h28)
    run(n + "ambiguous-json", "show", "abcd", *h28, "--json")
    run(n + "ambiguous-nn", "show", "abcd", *h28, "--no-names")
    run(n + "not-ambiguous", "show", "abcd1", *h28, "--json")
    run(n + "compare-one", "compare", some, *f)
    run(n + "compare-same", "compare", some, some, *f)
    run(n + "compare-same-json", "compare", some, some, *f, "--json")
    run(n + "compare-unknown", "compare", some, "nope", *f)
    run(n + "cost-no-by", "cost", *f)
    run(n + "cost-bad-by", "cost", "--by", "week", *f)
    for k, v in {"text": "yesterday", "impossible": "2026-13-45", "feb30": "2026-02-30", "time": "2026-12-10T10:00:00Z", "short": "2026-12", "slashes": "10/12/2026", "zero": "0000-00-00", "far": "99999-01-01", "empty": ""}.items():
        run(n + f"since-{k}", "list", "--since", v, *f)
    for k, v in {"minus": "-1", "text": "x", "huge": "99999999999999999999999", "zero": "0"}.items():
        run(n + f"limit-{k}", "list", f"--limit={v}", *f)
    pf = os.path.join(BASE, "prices")
    os.makedirs(pf, exist_ok=True)
    for k, v in {
        "broken": "[claude-opus-5-6\ninput = zq990002",
        "missing-field": "[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\n",
        "text": '[claude-opus-5-6]\ninput = "zq990003"\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n',
        "negative": "[claude-opus-5-6]\ninput = -4.0\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n",
        "nan": "[claude-opus-5-6]\ninput = nan\noutput = inf\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n",
        "whole": "[claude-opus-5-6]\ninput = 4\noutput = 20\ncache_read = 0\ncache_write_5m = 5\ncache_write_1h = 8\n",
        "extra": "[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\ncurrency = \"EUR\"\n",
        "empty": "",
        "case": "[Claude-Opus-5-6]\ninput = 4.0\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n",
    }.items():
        p = os.path.join(pf, k + ".toml")
        open(p, "w").write(v)
        run(n + f"prices-{k}", "cost", "--by", "model", "--from", d, "--prices", p, "--json")
    run(n + "prices-missing", "list", "--from", d, "--prices", "/nowhere/zq990004.toml")
    run(n + "prices-folder", "list", "--from", d, "--prices", pf)
    # The page
    target = os.path.join(BASE, "pages")
    os.makedirs(target, exist_ok=True)
    run(n + "page-no-out", "page", some, *f)
    run(n + "page-no-folder", "page", some, *f, "--out", "/nowhere/zq990005/x.html")
    run(n + "page-folder", "page", some, *f, "--out", target)
    kept = os.path.join(target, "mine.html")
    open(kept, "w").write("something of mine")
    run(n + "page-exists", "page", some, *f, "--out", kept)
    index.append({"name": n + "page-exists-after", "size": os.path.getsize(kept)})
    run(n + "page-relative", "page", some, *f, "--out", "relative.html", cwd=target)
    index.append({"name": n + "page-relative-after", "there": os.path.exists(os.path.join(target, "relative.html"))})
    copy = os.path.join(BASE, "copy")
    shutil.copytree(os.path.join(DATA, "hand", "h02"), copy)
    before = picture(copy)
    inside = os.path.join(copy, "x.html")
    run(n + "page-inside", "page", "0201", "--from", copy, "--prices", PRICES, "--out", inside)
    index.append({"name": n + "page-inside-after", "written": os.path.exists(inside), "same": picture(copy) == before})
    if os.path.exists(inside):
        os.remove(inside)
    folder = os.path.join(copy, os.listdir(copy)[0])
    victim = os.path.join(folder, [x for x in os.listdir(folder) if x.endswith(".jsonl")][0])
    size = os.path.getsize(victim)
    run(n + "page-over-session", "page", "0201", "--from", copy, "--prices", PRICES, "--out", victim)
    index.append({"name": n + "page-over-session-after", "size-before": size, "size-after": os.path.getsize(victim)})
    link = os.path.join(target, "link.html")
    os.symlink(victim, link)
    run(n + "page-link-to-session", "page", "0201", "--from", copy, "--prices", PRICES, "--out", link)
    index.append({"name": n + "page-link-to-session-after", "size-before": size, "size-after": os.path.getsize(victim)})
    # What cannot be read
    for what in ("file", "agent", "meta", "subagents", "project", "root"):
        c = os.path.join(BASE, "closed-" + what)
        shutil.copytree(os.path.join(DATA, "hand", "h04"), c)
        shutil.copytree(os.path.join(DATA, "hand", "h02"), c, dirs_exist_ok=True)
        d1 = os.path.join(c, os.listdir(c)[0])
        s1 = "04010000-0000-4000-a000-000000000004"
        victim = {"file": f"{d1}/{s1}.jsonl", "agent": f"{d1}/{s1}/subagents/agent-aaaa000000000001.jsonl", "meta": f"{d1}/{s1}/subagents/agent-aaaa000000000001.meta.json",
                  "subagents": f"{d1}/{s1}/subagents", "project": d1, "root": c}[what]
        os.chmod(victim, 0)
        g = ["--from", c, "--prices", PRICES]
        run(n + f"closed-{what}-list", "list", *g)
        run(n + f"closed-{what}-list-json", "list", *g, "--json")
        run(n + f"closed-{what}-cost-json", "cost", "--by", "project", *g, "--json")
        run(n + f"closed-{what}-show-json", "show", "0401", *g, "--json")
        run(n + f"closed-{what}-show", "show", "0401", *g)
        run(n + f"closed-{what}-list-nn", "list", *g, "--no-names")
        os.chmod(victim, 0o755)
    # Where it reads from when nobody says it
    home = os.path.join(BASE, "home")
    os.makedirs(os.path.join(home, ".claude"))
    shutil.copytree(os.path.join(DATA, "hand", "h02"), os.path.join(home, ".claude", "projects"))
    run(n + "home", "list", "--json", env={"HOME": home})
    run(n + "home-none", "list", "--json", env={"HOME": os.path.join(BASE, "nobody")})
    run(n + "home-unset", "list", "--json", env={"HOME": None})
    other = os.path.join(BASE, "other")
    os.makedirs(other)
    shutil.copytree(os.path.join(DATA, "hand", "h01"), os.path.join(other, "projects"))
    run(n + "home-moved", "list", "--json", env={"HOME": home, "CLAUDE_CONFIG_DIR": other})
    # As in a shell
    sh = f"cc-past list --from {d} --prices {PRICES} | head -1; echo codes ${{PIPESTATUS[*]}}"
    run(n + "pipe-list", "-c", sh, prog="bash")
    run(n + "pipe-json", "-c", sh.replace("--prices", "--json --prices"), prog="bash")
    run(n + "full-disk", "-c", f"cc-past list --from {d} > /dev/full; echo code $?", prog="bash")
    run(n + "closed-out", "-c", f"cc-past list --from {d} >&-; echo code $?", prog="bash")
    run(n + "json-page", "page", some, *f, "--json", "--out", os.path.join(target, "json.html"))
    run(n + "unknown-option", "list", "--nope", *f)
    run(n + "unknown-command", "nope", *f)


def only_reads():
    d = os.path.join(DATA, "daily")
    some = ids(d)[4]
    trace = os.path.join(BASE, "trace")
    if shutil.which("strace"):
        for k, args in {"list": ["list"], "show": ["show", some], "cost": ["cost", "--by", "day"], "compare": ["compare", some, ids(d)[2]], "page": ["page", some, "--out", os.path.join(BASE, "pages", "traced.html")]}.items():
            subprocess.run(["strace", "-f", "-qq", "-e", "trace=file,network,process,desc", "-o", trace, "cc-past", *args, "--from", d, "--prices", PRICES], capture_output=True, cwd=BASE)
            keep = []
            for l in open(trace, errors="replace"):
                if any(w in l for w in ("O_WRONLY", "O_RDWR", "O_CREAT", "unlink", "rename", "mkdir", "rmdir", "socket(", "connect(", "bind(", "chmod", "chown", "utimens", "truncate", "link(", "execve", "fork(")):
                    keep.append(l.strip()[:300])
            index.append({"name": f"trace/{k}", "lines": sum(1 for _ in open(trace, errors="replace")), "writes": keep})


if __name__ == "__main__":
    gen.daily(os.path.join(DATA, "daily"))
    gen.monster(os.path.join(DATA, "monster"))
    hand.everything(os.path.join(DATA, "hand"))
    print("digest", gen.digest(DATA))
    before = picture(DATA)
    for step in (helps, hands, days, big, wrong, only_reads):
        began = time.time()
        try:
            step()
        except Exception as x:
            index.append({"name": "driver/" + step.__name__, "failed": repr(x)})
            print("the driver failed in", step.__name__, repr(x))
        print(step.__name__, round(time.time() - began, 1), "s")
    index.append({"name": "picture", "same": picture(DATA) == before})
    json.dump(index, open(os.path.join(OUT, "index.json"), "w"), indent=1)
    print("asked", len(index))
