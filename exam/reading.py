"""Reads numbers in what is written for people, however it is written.

Nobody has said how a time looks on the screen or in the page, so `2m 40s`, `2:40`, `160 s`, `2.7 min` and `PT2M40S` are
all the same here. Each one is right if it is as near as its last digit can say.
"""

import itertools
import re

from sessions import stamp, usage

SIZES = {"d": 86_400_000, "h": 3_600_000, "m": 60_000, "s": 1000, "ms": 1}
UNITS = "milliseconds?|ms|days?|d|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s"
PIECE = re.compile(rf"(?<![\d.,:])(\d{{1,3}}(?:,\d{{3}})+|\d+)(?:\.(\d+))?\s?({UNITS})(?![a-zA-Z])", re.IGNORECASE)
CLOCK = re.compile(r"(?<![\d:.])(\d{1,3}):(\d\d)(?::(\d\d))?(?:\.\d{1,3})?(?![\d:])")
AMOUNT = re.compile(r"(?<![\d.,:])([$€]\s?)?(\d{1,3}(?:,\d{3})+|\d+)(?:\.(\d+))?(?![\d:])")
COUNT = re.compile(r"(?<![\d.,:$€])(\d{1,3}(?:,\d{3})+|\d+)(?:\.(\d+))?(?:\s?([kKM])(?![a-zA-Z]))?(?![\d:])")
# When every session begins that has no other time: on the first of December at ten, by UTC.
FIRST_DAY = re.compile(r"(?<!\d)(12[-/.]0?1(?!\d)|0?1[-/.]12(?!\d)|10:00|0?1\.?\s+Dec)|\bDec[a-z]*\.?\s+0?1(?!\d)|\bago\b", re.IGNORECASE)


def number(whole, rest):
    return int(whole.replace(",", "")) + (int(rest) / 10 ** len(rest) if rest else 0)


def lengths(text):
    """Every length of time in a text, in milliseconds, with how far from it the right one may be."""
    total, near, last, end = 0, 0, 0, 0
    for found in PIECE.finditer(text):
        unit = found[3].lower()
        size = SIZES["ms" if unit.startswith(("ms", "milli")) else unit[0]]
        # `1h 05m` is one length, and `5 s 1m` are two.
        if last and size < last and text[end : found.start()] in ("", " ", ", ", " and "):
            total += number(found[1], found[2]) * size
        else:
            if last:
                yield total, near
            total = number(found[1], found[2]) * size
        near, last, end = size / 10 ** len(found[2] or ""), size, found.end()
    if last:
        yield total, near
    for found in CLOCK.finditer(text):
        two = int(found[1]) * 60 + int(found[2])
        if found[3]:
            yield (two * 60 + int(found[3])) * 1000, 1000
        else:
            yield two * 1000, 1000
            yield two * 60_000, 60_000


def says_time(text, ms):
    """Whether a text has this length of time."""
    return any(abs(value - ms) <= near for value, near in lengths(text))


def says_moment(text, at, begins=0):
    """Whether a text has this moment, by the clock of UTC or as the time since the session began. Both in seconds."""
    hour, minute = stamp(at)[11:16].split(":")
    clock = rf"(?<!\d)(?:{hour}|{int(hour)}|{(int(hour) - 1) % 12 + 1}):{minute}(?!\d)"
    return bool(re.search(clock, text)) or says_time(text, (at - begins) * 1000)


def says_tokens(text, requests):
    """Whether a text has the tokens of so many requests, that all use the same. Whoever shows them may put together those
    that go in, those that come out and those of the cache, and write 330,000 as 330k or 0.33M."""
    its = usage()
    kinds = [its["input_tokens"], its["output_tokens"], its["cache_read_input_tokens"], *its["cache_creation"].values()]
    sums = {requests * sum(some) for size in range(1, 6) for some in itertools.combinations(kinds, size)}
    for whole, rest, size in COUNT.findall(text):
        unit = {"": 1, "M": 1_000_000}.get(size, 1000)
        if any(abs(number(whole, rest) * unit - many) <= 0.51 * unit / 10 ** len(rest) for many in sums):
            return True
    return False


def says_money(text, dollars):
    """Whether a text has this much money: a number with a point, or with the sign of money."""
    for sign, whole, rest in AMOUNT.findall(text):
        if (sign or rest) and abs(number(whole, rest) - dollars) <= 0.51 / 10 ** len(rest):
            return True
    return False
