"""Plays sessions in which it is known whom everybody waits for, because each piece of work says what made it begin.

Time goes on for everybody at once: an agent in the background works while the main one does something else, the person writes
when they want, and whoever is busy reads a message later. Nothing here looks at how cc-past works it out.
"""
import heapq
import random

EPS = (5, 90)  # what goes between a call and the birth of its agent, and between its end and the result, in ms


class Agent:
    def __init__(self, id, parent, launch, kind):
        self.id, self.parent, self.launch, self.kind = id, parent, launch, kind
        self.lines = []  # (at, letter, more)  P O N X: messages. C: a call. R: a result. A: words. S: stopped
        self.calls = []  # [at, done, tool]
        self.own = []  # pieces of work: (from, until, (agent, moment) that it was waiting for)
        self.alive = 0  # children in the background that have not told yet
        self.queue = []
        self.busy = False
        self.process = None
        self.ended = None
        self.free = []  # children that ended and can be asked for more
        self.behind = None  # whether it was in the background, if it is known


class Play:
    def __init__(self, seed, features):
        self.r = random.Random(seed)
        self.on = features
        self.now, self.heap, self.turn_no = 0, [], 0
        self.agents = []
        self.ends = []
        self.dead = False
        self.left = 40  # how many agents at most

    # --- the clock
    def later(self, at, what):
        self.turn_no += 1
        heapq.heappush(self.heap, (at, self.turn_no, what))

    def step(self, agent, sent=None):
        """Goes on with an agent until it has to wait for the clock or for somebody."""
        try:
            what = agent.process.send(sent)
        except StopIteration:
            return
        if what[0] == 'sleep':
            self.later(self.now + what[1], lambda: self.step(agent))
        elif what[0] == 'join':
            agent.joining = what[1]
        elif what[0] == 'idle':
            agent.waiting = True

    def run(self, until=None):
        while self.heap and not self.dead:
            at, _, what = heapq.heappop(self.heap)
            self.now = at
            what()

    # --- what an agent does
    def line(self, a, letter, at=None, **more):
        a.lines.append((self.now if at is None else at, letter, more))

    def work(self, a, ms):
        """Its own work. The first piece of a turn knows what made it begin; after that, it goes on with what it did."""
        begin = self.now
        yield ('sleep', ms)
        if self.dead:
            return
        a.own.append((begin, self.now, a.why))
        a.why = (a, self.now)

    def some(self, lo, hi):
        return self.r.randint(lo, hi)

    def call(self, a, tool, same=False):
        a.calls.append([self.now, None, tool])
        self.line(a, 'C', call=len(a.calls) - 1, same=same)
        return len(a.calls) - 1

    def result(self, a, call):
        a.calls[call][1] = self.now
        self.line(a, 'R', call=call)

    def launch(self, a, call, depth, tell, kind='general-purpose', known=True, why=None, order=None):
        """Another agent, that is born a bit after the call. `tell(child)` when it has ended."""
        child = Agent(f'{len(self.agents):x}'.rjust(4, 'a'), a, (a, call) if known else None, kind)
        self.agents.append(child)
        child.why = why or (a, self.now)
        child.depth = depth
        child.process = self.life(child, tell)

        def born():
            self.line(child, 'O')
            child.busy = True
            self.step(child)
        self.later(self.now + (order if order is not None else self.some(*EPS)), born)
        return child

    def tell(self, a, letter, why, sent=None):
        """A message for an agent. If it is busy it reads it later."""
        if a.busy:
            a.queue.append((self.now, letter))
        else:
            a.why = why
            self.line(a, letter)
            a.busy = True
            if a.ended is not None:
                a.ended = None
                a.process = self.life(a, a.tell_again)
                self.step(a)
            else:
                self.step(a, 'message')

    def read(self, a, where):
        """Reads what was waiting. It was busy, so what it waited for is itself."""
        read = False
        while a.queue:
            at, letter = a.queue.pop(0)
            if where == 'end' and self.r.random() < 0.5:
                self.line(a, letter, at)  # with the hour when it was sent
            else:
                self.line(a, letter)
            read = True
        return read

    def life(self, a, tell):
        """Everything that an agent does since it is born until it ends."""
        while True:
            yield from self.turn(a)
            if self.dead:
                return
            if self.read(a, 'end'):
                continue
            a.busy = False
            if a.alive == 0 and a is not self.agents[0]:
                break
            yield ('idle',)
            if self.dead:
                return
        a.ended = self.now
        tell(a)

    def turn(self, a):
        depth = getattr(a, 'depth', 0)
        for _ in range(self.some(0, 3 if depth else 5)):
            yield from self.work(a, self.some(300, 20_000))
            if self.dead:
                return
            kinds = ['tool', 'words']
            if depth < 3 and self.left > 0:
                kinds += ['front', 'front', 'back', 'back']
                if 'workflow' in self.on and depth == 0:
                    kinds += ['workflow']
                if 'sent' in self.on:
                    kinds += ['sent', 'sent']
            if 'command' in self.on:
                kinds += ['command']
            if 'again' in self.on:
                kinds += ['again']
            yield from getattr(self, self.r.choice(kinds))(a, depth)
            if self.dead:
                return
            if 'mid' in self.on and a.queue and a.lines[-1][1] == 'R':
                self.read(a, 'mid')
        yield from self.work(a, self.some(300, 15_000))
        if self.dead:
            return
        self.line(a, 'A', end=True)
        self.ends.append(self.now)

    def words(self, a, depth):
        self.line(a, 'A')
        return
        yield

    def tool(self, a, depth):
        call = self.call(a, 'Bash')
        yield from self.work(a, self.some(50, 60_000))
        if not self.dead:
            self.result(a, call)

    def front(self, a, depth):
        """Several at once, and it waits for all of them."""
        many = min(self.r.choice([1, 1, 2, 3, 4]), self.left)
        self.left -= many
        calls, wait = [], []
        a.pending, a.launching = 0, True
        for n in range(many):
            if n and 'written' in self.on:
                # The answer goes on: writing the next call takes a while.
                yield from self.work(a, self.some(1_000, 15_000))
                if self.dead:
                    return
            calls.append(self.call(a, 'Agent', same=n > 0))
            if 'written' in self.on and 'after' not in self.on:
                wait.append(self.start(a, calls[-1], depth))
        for call in calls[len(wait):]:
            # All of them begin when the answer has ended.
            wait.append(self.start(a, call, depth))
        a.launching = False
        if a.pending == 0:
            # All of them ended while it was still writing, so it waited for nobody.
            return
        yield ('join', wait)
        # Here it goes on: the last one has ended, and its result is there.
        a.why = (a.last, a.last.ended)

    def start(self, a, call, depth):
        def tell(child):
            def came():
                if self.dead:
                    return
                self.result(a, call)
                a.free.append(child)
                a.pending -= 1
                a.last = child
                self.settle(a)
            self.later(self.now + self.some(*EPS), came)
        a.pending += 1
        child = self.launch(a, call, depth + 1, tell)
        child.tell_again = self.telling(a)
        child.behind = False
        return child

    def settle(self, a):
        if a.pending == 0 and not a.launching:
            self.later(self.now, lambda: self.step(a))

    def telling(self, a):
        """What happens when one in the background ends: a notice for whoever launched it."""
        def tell(child):
            def came():
                if self.dead:
                    return
                a.alive -= 1
                a.free.append(child)
                self.tell(a, 'N', (child, child.ended))
            self.later(self.now + self.some(*EPS), came)
        return tell

    def back(self, a, depth):
        """One in the background: the result comes at once, and it goes on."""
        self.left -= 1
        call = self.call(a, 'Agent')
        a.alive += 1
        child = self.launch(a, call, depth + 1, self.telling(a))
        child.tell_again = self.telling(a)
        child.behind = True
        yield from self.work(a, self.some(20, 400))
        if not self.dead:
            self.result(a, call)

    def sent(self, a, depth):
        """It begins in front, and somebody sends it to the background: until then whoever launched it only waits."""
        self.left -= 1
        call = self.call(a, 'Agent')
        a.alive += 1
        child = self.launch(a, call, depth + 1, self.telling(a))
        child.tell_again = self.telling(a)
        child.behind = True
        begin = self.now
        yield ('sleep', self.some(1_500, 9_000))
        if self.dead:
            return
        self.result(a, call)
        if child.ended is None or child.ended > self.now:
            # What was needed until here is what the other one had done.
            a.why = (child, self.now)
        else:
            a.why = (child, child.ended)

    def command(self, a, depth):
        """A command in the background. When it ends there is a notice too, and it is of no agent."""
        call = self.call(a, 'Bash')
        why = (a, self.now)
        a.alive += 1

        def came():
            if self.dead:
                return
            a.alive -= 1
            self.tell(a, 'N', why)
        self.later(self.now + self.some(500, 90_000), came)
        yield from self.work(a, self.some(20, 400))
        if not self.dead:
            self.result(a, call)

    def again(self, a, depth):
        """Asks for more to one that had ended."""
        some = [one for one in a.free if one.ended is not None and not one.busy]
        if not some:
            return
        child = self.r.choice(some)
        a.free.remove(child)
        call = self.call(a, 'SendMessage')
        a.alive += 1
        why = (a, self.now)
        child.busy = True  # nobody else asks it meanwhile

        def came():
            if self.dead:
                return
            child.busy = False
            self.tell(child, 'O', why)
        self.later(self.now + self.some(*EPS), came)
        yield from self.work(a, self.some(100, 500))
        if not self.dead:
            self.result(a, call)

    def workflow(self, a, depth):
        """A program launches its agents one after another, and tells when it has ended. Each stage waits for the one before."""
        call = self.call(a, 'Workflow')
        a.alive += 1
        stages = [min(self.some(1, 3), 3) for _ in range(self.some(2, 4))]
        known = 'workflow-known' in self.on

        def stage(n, why):
            if self.dead:
                return
            if n == len(stages):
                a.alive -= 1
                self.tell(a, 'N', why)
                return
            left = [stages[n]]

            def tell(child):
                left[0] -= 1
                if left[0] == 0:
                    self.later(self.now + self.some(*EPS), lambda: stage(n + 1, (child, child.ended)))
            for _ in range(stages[n]):
                self.left -= 1
                child = self.launch(a, call, 3, tell, kind='workflow-subagent', known=known, why=why)
                child.tell_again = self.telling(a)
        stage(0, (a, self.now))
        yield from self.work(a, self.some(20, 400))
        if not self.dead:
            self.result(a, call)

    # --- the person
    def person(self, rounds):
        """Writes again after reading the answer, or before it if they are in a hurry."""
        main = self.agents[0]

        def look():
            if self.dead:
                return
            if self.wrote == rounds:
                if not main.busy and ('closed' in self.on or main.alive == 0):
                    self.dead = True
                    return
                self.later(self.now + 500, look)
                return
            if main.busy:
                if 'hurry' in self.on and self.r.random() < 0.02:
                    self.wrote += 1
                    self.tell(main, 'P', None)
                self.later(self.now + 500, look)
                return
            if main.alive and 'alive' not in self.on:
                self.later(self.now + 500, look)
                return
            # They read the answer, and write.
            wait = self.some(1_500, 120_000)
            turn = len(main.lines)

            def write():
                if self.dead:
                    return
                if main.busy or len(main.lines) != turn:
                    look()
                    return
                self.wrote += 1
                self.tell(main, 'P', (main, main.own[-1][1]))
                self.later(self.now + 500, look)
            self.later(self.now + wait, write)
        self.wrote = 1
        self.later(500, look)


def play(seed, features, rounds=None):
    """The agents of a session and, of each one, what the end needed: (agent, from, until)."""
    p = Play(seed, features)
    main = Agent('main', None, None, 'main')
    main.why = None
    main.busy = True
    p.agents.append(main)
    main.process = p.life(main, None)
    p.line(main, 'P', 0)
    p.later(0, lambda: p.step(main))
    p.person(rounds or p.r.randint(1, 4))
    p.run()
    # Whoever was at work when everything was closed wrote until there.
    need = []
    who, at = max(((a, a.own[-1][1]) for a in p.agents if a.own), key=lambda one: (one[1], -p.agents.index(one[0])))
    last = [a for a in p.agents if a.own and a.own[-1][1] >= at - 100]
    clear = len(last) == 1
    while who is not None:
        own = [piece for piece in who.own if piece[0] < at]
        if not own:
            break
        begin, until, why = own[-1]
        need.append((p.agents.index(who), begin, min(until, at)))
        if why is None:
            break
        who, at = why
    p.ends.sort()
    clear = clear and all(b - a >= 100 for a, b in zip(p.ends, p.ends[1:]))
    return p, need[::-1], clear


def facts(p):
    """The same as port.Agent, for the translation."""
    import port
    out = []
    for a in p.agents:
        one = port.Agent(a.id, a.parent.id if a.parent else None, (p.agents.index(a.launch[0]), a.launch[1]) if a.launch else None)
        letters = {'C': 'T', 'R': 'T'}
        one.events = [(at, letters.get(letter, letter)) for at, letter, _ in a.lines]
        one.calls = [[at, done, tool, False] for at, done, tool in a.calls]
        one.requests = [at for at, letter, more in a.lines if letter == 'A' or letter == 'C' and not more.get('same')]
        out.append(one)
    return out


def missing(need, pieces):
    """What was needed and the path gives to somebody else: (agent, from, until, how much)."""
    out = []
    for a, f, u in need:
        there = sum(max(0, min(u, pu) - max(f, pf)) for pa, pf, pu in pieces if pa == a)
        if there < u - f:
            out.append((a, f, u, u - f - there))
    return out
