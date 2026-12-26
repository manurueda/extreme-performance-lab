"""The last three questions: a sentence that is cut, notices that a filter takes away, and a session with a stub in another folder.

    t_end.py OLD NEW
"""

import kit
from kit import *

OLD, NEW = (os.path.abspath(path) for path in sys.argv[1:3])
A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"


def both(title, ask):
    for name, program in (("old", OLD), ("now", NEW)):
        kit.PROGRAM = program
        print(f"  {title}\n    {name}  {ask()}")


part("what a session has not read, by how many tokens it has")
for tokens in (999_999, 1_000_000, 123_456_789):
    world = World()
    world.session(A, File().person(0).wrote(2, "msg_1", tokens=(tokens, 5, 0, 0, 0)))
    os.symlink("/nowhere", world.write(os.path.join(world.project, A, "subagents", "agent-a1.meta.json"), "{}").replace(".meta.json", ".jsonl"))
    both(f"{tokens:,} tokens", lambda: next((line for line in world.ask("show", A)[1].splitlines() if line.startswith("not read")), None))

part("the notices of a question whose filter leaves nothing, and of the same one without it")
world = World()
world.session(A, small := File().person(0).raw("not json").raw("not json").raw("not json").wrote(5, "msg_1", tokens=(5, 5, 0, 0, 0)))
world.session(B, File().wrote(5, "msg_2", tokens=(5, 5, 0, 0, 0)).wrote(6, "msg_3", tokens=(5, 5, 0, 0, 0)))
for words in (["cost"], ["cost", "--project", "nothing"], ["list", "--until", "2020-01-01"]):
    both(" ".join(words), lambda: world.ask(*words)[2].splitlines())

part("a session that changed of folder: the other one has only lines that are no conversation")
stub = '{"type":"last-prompt","sessionId":"s"}\n{"type":"mode","mode":"default","sessionId":"s"}\n'
for first in (True, False):
    world = World()
    world.session(A, File().person(0).wrote(2, "msg_1", tokens=(5, 5, 0, 0, 0)))
    world.session(A, stub, os.path.join(world.projects, "-home-ana-aaa" if first else "-home-ana-zzz"))
    where = "the stub is in the first folder" if first else "the stub is in the last folder"
    both(f"{where}: requests, project and what it says", lambda: ([(r["requests"], r["project"]) for r in world.json("show", A)], world.ask("show", A)[2].splitlines()))
    both(f"{where}: `list`", lambda: [(r["requests"], r["project"]) for r in world.json("list")])
done()
