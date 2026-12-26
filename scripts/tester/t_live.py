"""A session that goes on while somebody asks: how often a line that is being written is said to be broken.

    t_live.py PROGRAM
"""

import time

import kit
from kit import *

A = "aaaa1111-0000-4000-8000-000000000001"


def writer(path, size, pause, halves):
    """One call to the system for each line, as Node does, and a new file now and then so that it never gets large."""
    n = 0
    while True:
        with open(path + ".new", "wb", buffering=0) as out:
            os.rename(path + ".new", path)
            out.write(File().person(0).text().encode())
            for _ in range(40):
                n += 1
                lines = File().wrote(n, f"m{n}", tokens=(1, 1, 0, 0, 0), tool=(f"t{n}", "Read")).result(n + 0.5, f"t{n}").lines
                out.write((lines[0] + "\n").encode())
                last = (lines[1].replace(f"{SAID} result", "x" * size) + "\n").encode()
                if halves:
                    out.write(last[: len(last) // 2])
                    time.sleep(halves)
                    out.write(last[len(last) // 2 :])
                else:
                    out.write(last)
                time.sleep(pause)


def main():
    kit.PROGRAM = os.path.abspath(sys.argv[1])
    for title, halves, cases in (("each line in one call to the system", 0, ((5_000_000, 0.0), (5_000_000, 0.02), (500_000, 0.005), (5_000, 0.0))),
                                 ("each line in two halves, 1 ms apart", 0.001, ((5_000_000, 0.05), (500_000, 0.05), (5_000, 0.01)))):
        part(title)
        for size, pause in cases:
            world = World()
            path = world.session(A, File().person(0).text())
            other = subprocess.Popen([sys.executable, os.path.abspath(__file__), "write", path, str(size), str(pause), str(halves)])
            runs = wrong = 0
            said = ""
            until = time.time() + float(os.environ.get("ZQ_LIVE", 20))
            while time.time() < until:
                code, out, err = world.ask("list", "--json")
                rows = [json.loads(line) for line in out.splitlines()]
                runs += 1
                if rows and rows[0]["broken_lines"]:
                    wrong += 1
                    said = err.strip()
            other.kill()
            other.wait()
            print(f"  lines of {size:>9,} bytes, {pause * 1000:.0f} ms between them: {wrong} of {runs} answers say that a line is broken. {said}")


if __name__ == "__main__":
    if sys.argv[1] == "write":
        writer(sys.argv[2], int(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5]))
    main()
