#!/usr/bin/env python3
"""Writes the 130 orders of EP-09, and all of them in one file for the check: python3 make.py FOLDER_OF_THE_TASK"""

import random
import sys
from pathlib import Path

CHANCE = random.Random(77)
FIRST = "Ada Bruno Clara Dario Elif Frida Goran Hanna Ivo Jana Karim Lena Milo Nora Oskar Petra Ravi Sina Tomas Ulla".split()
LAST = "Winter Kowalski Moreau Santos Berg Haddad Novak Lund Ferrari Okoye".split()
STREETS = ["Mill Lane", "Harbour Street", "Linden Road", "Station Square", "Upper Meadow", "Tanner's Row"]
WHAT = ["our wedding", "the fiftieth birthday of Grandma", "the opening of our bakery", "the summer party of the choir",
        "the farewell of our teacher", "the christening of Mira", "forty years of the rowing club"]
MONTHS = ["May", "June", "July", "August", "September"]
WRONG = {  # what these orders have in the place of something right
    "009": ("postcode", "4021"), "023": ("for", ""), "037": ("copies", "0"), "058": ("street", None),
    "071": ("postcode", "40 217"), "084": ("copies", "a dozen"), "102": ("copies", "5000"), "119": ("postcode", "4O217"),
}

task = Path(sys.argv[1])
all_of_them = ""
for number in range(1, 131):
    name = f"{number:03}"
    host = f"{CHANCE.choice(FIRST)} {CHANCE.choice(LAST)}"
    fields = {"for": host, "street": f"{CHANCE.choice(STREETS)} {CHANCE.randint(1, 90)}",
              "postcode": f"{CHANCE.randint(0, 99999):05}", "copies": str(CHANCE.choice([1, 12, 25, 40, 80, 150, 500]))}
    if name in WRONG:
        field, value = WRONG[name]
        fields[field] = value
    head = "".join(f"{field}: {value}".rstrip() + "\n" for field, value in fields.items() if value is not None)
    text = (f"You are invited to {CHANCE.choice(WHAT)}.\nOn the {CHANCE.randint(1, 28)} of {CHANCE.choice(MONTHS)}, "
            f"from {CHANCE.randint(10, 20)} o'clock.\nPlease tell {host} whether you come.\n")
    order = f"{head}text:\n{text}"
    (task / "start" / "shop" / "orders" / f"{name}.txt").write_text(order)
    all_of_them += f"=== {name}\n{order}"
(task / "hidden" / "checks" / "orders.txt").write_text(all_of_them)
