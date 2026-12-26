#!/usr/bin/env python3
"""Asks `cc-past` from outside whether it does what somebody asked for: it runs it and looks at what comes out, at how it
ends and at the files that it leaves, and never at its code.

    python3 exam/run.py            all of it, with cc-past in the PATH
    python3 exam/run.py 3 17       only these
    python3 exam/run.py --list     only says what is asked, and from which sentence each check comes

The sessions are made up in a folder of its own. It says one line for each check, and at the end how many are right, and
ends with 0 if all of them are, with 1 if not. It needs nothing but Python.
"""

import pathlib
import shutil
import sys
import tempfile

# What it leaves would be seen by Git.
sys.dont_write_bytecode = True

from asking import Asking, Place, Wrong
from checks import CHECKS

import check_list  # noqa: F401 (each one puts its checks in the list, in this order)
import check_times  # noqa: F401
import check_inside  # noqa: F401
import check_money  # noqa: F401
import check_odd  # noqa: F401
import check_page  # noqa: F401
import check_ways  # noqa: F401
import check_private  # noqa: F401
import check_large  # noqa: F401
import check_lab  # noqa: F401


def look_at(function, place):
    """What is wrong, and what there is to say."""
    ask = Asking(place)
    try:
        function(ask)
    except Wrong as wrong:
        ask.wrong.append(str(wrong))
    except (KeyError, IndexError, TypeError, ValueError, AttributeError) as problem:
        # The answer has not the form that the petition says, or somebody left something out.
        where = problem.__traceback__
        while where.tb_next:
            where = where.tb_next
        at = f"{pathlib.Path(where.tb_frame.f_code.co_filename).name}:{where.tb_lineno}"
        ask.wrong.append(f"expected an answer with another form, got {problem.__class__.__name__}: {problem} ({at})")
    except OSError as problem:
        ask.wrong.append(f"expected something that can be read, got {problem}")
    return ask


def main():
    words = sys.argv[1:]
    numbers = {int(word) for word in words if word.isdigit()}
    if any(not word.isdigit() and word != "--list" for word in words) or numbers - set(range(1, len(CHECKS) + 1)):
        print(__doc__.strip(), file=sys.stderr)
        return 0 if words[0] in ("-h", "--help") else 2
    chosen = [(number, *one) for number, one in enumerate(CHECKS, 1) if not numbers or number in numbers]
    if "--list" in words:
        for number, source, sentence, function in chosen:
            print(f"{number:2} {function.__name__}: «{sentence}» ({source})")
        return 0
    good = 0
    root = pathlib.Path(tempfile.mkdtemp(prefix="exam-")).resolve()
    try:
        place = Place(root)
        for number, source, sentence, function in chosen:
            ask = look_at(function, place)
            good += not ask.wrong
            line = f"{number:2} {'WRONG' if ask.wrong else 'good '} «{sentence}» ({source})"
            if ask.wrong:
                more = f"; and {len(ask.wrong) - 3} more" if len(ask.wrong) > 3 else ""
                line += f": {'; '.join(ask.wrong[:3])}{more}"
            elif ask.note:
                line += f": {ask.note}"
            print(line.replace(str(root), "…"), flush=True)
    finally:
        shutil.rmtree(root, ignore_errors=True)
    print(f"{good} of {len(chosen)}")
    return 0 if good == len(chosen) else 1


if __name__ == "__main__":
    sys.exit(main())
