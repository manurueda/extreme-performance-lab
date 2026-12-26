"""A few sessions like those of a real week, and what each command says of them."""
import os
import random
import subprocess
import sys

import check
import world

root = os.path.join(sys.argv[1], "projects")
made = world.World(root, 11)
rng = made.rng
begin = 1764576000000  # 2025-12-01T08:00:00Z
all_ = []
for at, (cwd, many) in enumerate([("/home/ana/shop", 6), ("/home/ana/shop-api", 3), ("/srv/work/garden", 9), ("/home/ana/shop", 2)]):
    name = "%08x-1111-4111-8111-%012x" % (rng.randrange(1 << 32), rng.randrange(1 << 48))
    life = world.Life(made, os.path.join(root, world.folder_of(cwd)), name, cwd, begin + at * 29 * 3600 * 1000, True, 2)
    life.rounds(many)
    for agent, words in zip(life.agents, ["Look for the slow test", "Write the new form", "Review the change to the prices", "Read how orders are paid", "Move the images", "Find who calls the old address"] * 40):
        life.metas[agent]["description"] = words
    life.write()
    all_.append(life)
prices = os.path.join(sys.argv[1], "prices.toml")
check.table(prices, check.PRICES)
less = dict(check.PRICES)
less.pop("claude-haiku-5-5")
some = os.path.join(sys.argv[1], "some.toml")
check.table(some, less)
best = max(all_, key=lambda life: len(life.agents))
for ask in (["list"], ["list", "--no-names", "--limit", "2"], ["show", all_[3].session[:8]], ["show", best.session[:8], "--no-names"], ["cost"], ["cost", "--by", "project"], ["cost", "--by", "model"], ["cost", "--by", "agent"],
            ["compare", all_[0].session[:8], all_[3].session[:8]], ["--help"], ["list", "--help"], ["page", "--help"]):
    told = [] if "--help" in ask else ["--from", root, "--prices", prices]
    code, out, err = check.run(*ask, *told)
    print("\n$ cc-past " + " ".join(ask) + "   # %d" % code)
    text = (out + ("--- standard error\n" + err if err else "")).splitlines()
    print("\n".join(text[:70] + (["… %d lines more" % (len(text) - 70)] if len(text) > 70 else [])))
code, out, err = check.run("list", "--from", root, "--prices", some)
print("\n$ cc-past list, with a model without price\n" + out + err)
# Pages of several kinds, for shots.py: a small one, one with many agents, and one of days with waits and without prices.
pages = os.path.join(sys.argv[1], "pages")
os.makedirs(pages, exist_ok=True)
for life, name, more in ((all_[3], "small", ["--prices", prices]), (best, "large", ["--prices", some]), (best, "nameless", ["--prices", prices, "--no-names"])):
    print(check.run("page", life.session, "--from", root, "--out", os.path.join(pages, name + ".html"), *more))
crowd = world.Life(made, os.path.join(root, world.folder_of("/home/ana/crowd")), "cccc0000-1111-4111-8111-000000000150", "/home/ana/crowd", begin, False, 3)
while len(crowd.agents) < 150:
    crowd.rounds(1)
crowd.write()
print(len(crowd.agents), "agents:", check.run("page", crowd.session, "--from", root, "--prices", prices, "--out", os.path.join(pages, "crowd.html")))
for one in sorted(os.listdir(pages)):
    print(one, os.path.getsize(os.path.join(pages, one)), "bytes")
