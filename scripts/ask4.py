"""Not for the repository. What the terminal and the page say when nobody knows what anything costs, with an invented session."""

import re

from ask import World, person, title, wrote

title("without a table of prices: the terminal, and the page")
world = World("unpriced")
(world.home / "prices.toml").unlink()
world.session("aaaa", [person(0), wrote(1000, "m1"), wrote(2000, "m2", model="claude-haiku-5-5")])
print([line for line in world.ask("show", "aaaa").stdout.splitlines() if line.startswith("cost")])
world.ask("page", "aaaa", "--out", "page.html")
print(re.findall("<dt>Cost</dt>.*?</div>", (world.home / "page.html").read_text()))
