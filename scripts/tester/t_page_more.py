"""More pages: while the clock changes, and a session that is taken up again. t_page_more.py FOLDER"""

from kit import *

TO = os.path.abspath(sys.argv[1])
os.makedirs(TO, exist_ok=True)
A = "aaaa1111-0000-4000-8000-000000000001"
BASE = moment("2026-10-25T00:50:00Z")
world = World()
main = File(BASE).person(0).wrote(12, "m1", tokens=(10, 10, 10, 10, 10), tool=("t1", "Agent")).result(12.5, "t1").wrote(20, "m2").person(400).wrote(500, "m3").notice(701).wrote(1500, "m4").person(1600).wrote(1700, "m5")
world.session(A, main)
world.agent(A, "a1", File(BASE, "a1").task(12.2).wrote(700, "x1", tokens=(10, 10, 10, 10, 10)), meta("zqname one", "t1"))
code, out, err = world.ask("page", A, "--out", os.path.join(TO, "clock.html"), TZ="Europe/Madrid")
print("  clock.html", code, err.strip())
look("show", world.ask("show", A, TZ="Europe/Madrid"))
