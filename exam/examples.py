"""Sessions that more than one check looks at. The numbers of each one are worked out where they are asked."""


def two_rounds(one):
    """Two messages of the person, and a minute between them in which nobody works.

    main  0 ---------- 40 ............ 100 ---------------- 160
    """
    main = one.main
    main.typed(0)
    main.says(4, "m1", "thinking")
    main.says(5, "m1", "Bash:b1")
    main.result(25, "b1")
    main.says(40, "m2", "text")
    main.typed(100, "queued", picture=True)
    main.says(108, "m3", "Read:r1")
    main.result(110, "r1")
    main.says(160, "m4", "text")
    return one


def together(one):
    """The main agent waits for two others at once, and answers another message later.

    main    0 ------------------------------------- 70 ........ 100 ----- 120
    a1b2c3       10 -------------- 40
    b2c3d4       10 -------------------------- 60
    """
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1", "Agent:g2")
    first = one.agent("a1b2c3", "general-purpose", "Look for the slow test", "g1")
    first.task(10)
    first.says(20, "a1", "Read:r1")
    first.result(25, "r1")
    first.says(40, "a2", "text")
    second = one.agent("b2c3d4", "Explore", "Read the old notes", "g2")
    second.task(10)
    second.says(60, "b1", "text")
    main.result(40, "g1")
    main.result(60, "g2")
    main.says(70, "m2", "text")
    main.typed(100)
    main.says(120, "m3", "text")
    return one


def inside(one):
    """An agent that launches two others and waits for them, while the main one waits for it. The one that ends last is the
    first one that it launched, and in `together` it is the other one.

    main    0 ------------------------------------------------- 70
    a1b2c3       10 ------------------------------------- 60
    b2c3d4             20 ------------------- 50
    c3d4e5             20 --------- 35
    """
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1")
    boss = one.agent("a1b2c3", "general-purpose", "Put it together", "g1")
    boss.task(10)
    boss.says(20, "a1", "Agent:g2", "Agent:g3")
    first = one.agent("b2c3d4", "Explore", "Count the files", "g2", parent="a1b2c3")
    first.task(20)
    first.says(50, "b1", "text")
    second = one.agent("c3d4e5", "Explore", "Read the old notes", "g3", parent="a1b2c3")
    second.task(20)
    second.says(35, "c1", "text")
    boss.result(35, "g3")
    boss.result(50, "g2")
    boss.says(60, "a2", "text")
    main.result(60, "g1")
    main.says(70, "m2", "text")
    return one


def behind(one):
    """An agent that works behind: the main one ends, and a notice wakes it up. Later comes that of a command, and then
    another agent goes on when the main one has ended, and nobody waits for it.

    main    0 -- 10 .................... 60 ---- 75 ............ 200 -- 210
    c3d4e5       10 ------------------- 60
    d4e5f6                                                              210 ------- 230
    """
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1")
    main.result(10, "g1")
    main.says(10, "m2", "text")
    agent = one.agent("c3d4e5", "general-purpose", "Try every size", "g1")
    agent.task(10)
    agent.says(30, "c1", "text")
    agent.says(60, "c2", "text")
    main.notice(60)
    main.says(75, "m3", "text")
    main.notice(200)
    main.says(210, "m4", "Agent:g2")
    main.result(210, "g2")
    main.says(210, "m5", "text")
    another = one.agent("d4e5f6", "Explore", "Read the old notes", "g2")
    another.task(210)
    another.says(230, "d1", "text")
    return one


def both_behind(one):
    """Two agents work behind at once when the main one has ended, and each of them waits for another one: a1b2c3 for
    c3d4e5, and b2c3d4 for d4e5f6. The notice of the one that ends first wakes nobody up.

    main    0 -- 10 .................................... 60 -- 70
    a1b2c3       10 ----------------------------------- 60
    b2c3d4       10 ------------------ 40
    c3d4e5               20 ----------------- 50
    d4e5f6            15 --------- 35
    """
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1", "Agent:g2")
    main.result(10, "g1", "g2")
    main.says(10, "m2", "text")
    first = one.agent("a1b2c3", "general-purpose", "Try every size", "g1")
    first.task(10)
    first.says(20, "a1", "Agent:g3")
    first.result(50, "g3")
    first.says(60, "a2", "text")
    second = one.agent("b2c3d4", "Explore", "Read the old notes", "g2")
    second.task(10)
    second.says(15, "b1", "Agent:g4")
    second.result(35, "g4")
    second.says(40, "b2", "text")
    third = one.agent("c3d4e5", "Explore", "Count the files", "g3", parent="a1b2c3")
    third.task(20)
    third.says(50, "c1", "text")
    fourth = one.agent("d4e5f6", "Explore", "Look for the names", "g4", parent="b2c3d4")
    fourth.task(15)
    fourth.says(35, "d1", "text")
    main.notice(40)
    main.notice(60)
    main.says(70, "m3", "text")
    return one


def crossed(one):
    """All of it at once, and nothing begins or ends together: one behind, a message in between, and one in front.

    main    0 --- 8 ........ 20 ------------------------------ 44 ............ 47.6 -- 55
    a1b2c3    5.1 --------------------------------------------------- 47.5
    b2c3d4                       25.3 ---------------- 39.9
    """
    main = one.main
    main.typed(0)
    main.says(5, "m1", "Agent:g1")
    main.result(5.2, "g1")
    main.says(8, "m2", "text")
    behind_it = one.agent("a1b2c3", "general-purpose", "Try every size", "g1")
    behind_it.task(5.1)
    behind_it.says(30, "a1", "text")
    behind_it.says(47.5, "a2", "text")
    main.typed(20, "queued")
    main.says(25, "m3", "Agent:g2")
    in_front = one.agent("b2c3d4", "Explore", "Count the files", "g2")
    in_front.task(25.3)
    in_front.says(39.9, "b1", "text")
    main.result(40, "g2")
    main.says(44, "m4", "text")
    main.notice(47.6)
    main.says(55, "m5", "text")
    return one
