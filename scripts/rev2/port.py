"""A translation of src/time of cc-past to Python, line by line, to explore. The real program has the last word."""
import bisect

MARGIN = 1000
INSIDE = 16
BIG = 1 << 62


class Agent:
    def __init__(self, id, parent=None, launch=None):
        self.id = id
        self.parent = parent  # id
        self.launch = launch  # (agent, call)
        self.events = []  # (at, what) with what: 'P' 'O' 'N' 'X' 'T' 'A' 'S'
        self.calls = []  # [at, done, tool, failed]


def stretches(agent):
    all_, open_ = [], None
    for at, what in agent.events:
        if what in 'PONX':
            if open_ and open_['worked']:
                all_.append(open_)
            f = max(at, all_[-1]['until']) if all_ else at
            open_ = dict(f=f, until=f, begun=what, going=False, worked=False)
        elif what in 'TA':
            if open_ is None:
                f = max(at, all_[-1]['until']) if all_ else at
                open_ = dict(f=f, until=f, begun=None, going=False, worked=False)
            open_['until'] = max(open_['until'], at)
            open_['going'] = what == 'T'
            open_['worked'] = True
        elif what == 'S':
            if open_:
                open_['going'] = False
    if open_ and open_['worked']:
        all_.append(open_)
    return all_


def union(spans):
    out = []
    for f, u in sorted(s for s in spans if s[0] < s[1]):
        if out and f <= out[-1][1]:
            out[-1][1] = max(out[-1][1], u)
        else:
            out.append([f, u])
    return [tuple(s) for s in out]


def times(agents):
    st = [stretches(a) for a in agents]
    spans = [(s['f'], s['until']) for a in st for s in a]
    if spans:
        whole = (min(s[0] for s in spans), max(s[1] for s in spans))
    else:
        said = [e for a in agents for e in a.events if e[1] in 'PONX']
        if not said:
            return None
        whole = (said[0][0], said[0][0])
    rounds = []
    for at, what in agents[0].events:
        if what == 'P':
            at = max(rounds[-1][0], at) if rounds else at
            if rounds:
                rounds[-1][1] = at
            rounds.append([at, max(at, whole[1])])
    return dict(st=st, whole=whole, work=union(spans), rounds=rounds)


def launched(agents, i):
    l = agents[i].launch
    if l is None or l[0] >= len(agents) or l[1] >= len(agents[l[0]].calls):
        return None
    return agents[l[0]].calls[l[1]]


def waited(call, f, u):
    at, done = call[0], call[1]
    if done is None or not at <= f + MARGIN:
        return None
    before, after = max(done - f, 0), max(u - done, 0)
    if after <= min(before, MARGIN):
        return u
    return done if before > MARGIN else None


def background(agents, t, i):
    call = launched(agents, i)
    if not t['st'][i] or call is None or call[1] is None:
        return None
    first = t['st'][i][0]
    until = waited(call, first['f'], first['until'])
    return until is None or until < first['until']


class Begun:
    def __init__(self, some):
        some = sorted(some)
        self.keys = [s[0] for s in some]
        self.best = []
        longest = (0, -BIG)
        for _, u, place in some:
            longest = max(longest, (u, -place))
            self.best.append((longest[0], -longest[1]))

    def longest(self, at):
        i = bisect.bisect_left(self.keys, at) - 1
        return self.best[i] if i >= 0 else None


def path(agents, t, person_after=False, writing=False, born=False, stats=None):
    """person_after: the correction that I propose for whoever writes after reading the answer."""
    st = t['st']
    n = len(agents)
    places = {}
    for i, a in reversed(list(enumerate(agents))):
        places[a.id] = i
    parents = []
    for a in agents:
        if a.launch and a.launch[0] < n:
            parents.append(a.launch[0])
        elif a.parent is not None:
            parents.append(places.get(a.parent, 0))
        else:
            parents.append(None)
    lst, first = [], []
    waits = [[] for _ in range(n)]
    ended = [[] for _ in range(n)]
    for i in range(n):
        first.append(len(lst))
        call = launched(agents, i)
        for k, s in enumerate(st[i]):
            f, u = s['f'], s['until']
            place = len(lst)
            before = None
            if k:
                before = place - 1 if lst[place - 1]['f'] < f else lst[place - 1]['before']
            w = waited(call, f, u) if call else None
            if w is not None and agents[i].launch:
                since = f
                if writing:
                    # Until the answer with the call has been written, nobody waits.
                    above = agents[agents[i].launch[0]]
                    after = [r for r in above.requests if r > call[0]]
                    later = min(after) if after else BIG
                    since = max([f] + [c[0] for c in above.calls if call[0] <= c[0] < later])
                if since < w or not writing:
                    waits[agents[i].launch[0]].append((since, w, place))
            if parents[i] is not None:
                ended[parents[i]].append(place)
            lst.append(dict(agent=i, f=f, until=u, begun=s['begun'], going=s['going'], before=before, waited=w is not None))
    first.append(len(lst))

    def end(p):
        o = lst[p]
        return (o['until'], o['f'] < o['until'], -p)

    for some in ended:
        some.sort(key=end)
    ended_until = [[lst[p]['until'] for p in some] for some in ended]
    everybody = Begun([(o['f'], o['until'], p) for p, o in enumerate(lst)])
    waits = [Begun(w) for w in waits]

    def last_begun(agent, at):
        own = lst[first[agent]:first[agent + 1]]
        i = bisect.bisect_left([o['f'] for o in own], at) - 1
        return first[agent] + i if i >= 0 else None

    def last_ended(agent, at):
        some, untils = ended[agent], ended_until[agent]
        i = bisect.bisect_right(untils, at) - 1
        if i < 0:
            return None
        last = some[i]
        if lst[last]['f'] < at:
            return last
        i = bisect.bisect_left(untils, at) - 1
        return some[i] if i >= 0 else None

    def cause(p):
        one = lst[p]
        at = one['f']
        b = one['before']
        if b is not None and lst[b]['going']:
            return b
        if one['begun'] == 'N':
            c = [x for x in (b, last_ended(one['agent'], at)) if x is not None]
            if c:
                return max(c, key=end)
        margin = 0 if one['begun'] == 'O' else MARGIN
        if b is not None and (max(at - lst[b]['until'], 0) <= margin or person_after and (one['begun'] == 'P' or one['begun'] == 'X' and not one['waited'])):
            return b
        if parents[one['agent']] is None:
            return None
        if born and b is None:
            call = launched(agents, one['agent'])
            if call is None or at - call[0] > MARGIN:
                brother = last_ended(parents[one['agent']], at)
                if brother is not None and at - lst[brother]['until'] <= MARGIN:
                    return brother
        above = last_begun(parents[one['agent']], at)
        if above is None:
            return None
        asked = one['waited'] or one['begun'] == 'O'
        return above if b is None or asked and lst[above]['until'] >= at else None

    pieces = []
    inside = INSIDE * len(lst)
    todo = [t['whole']]
    steps = 0
    while todo:
        begin, at = todo.pop()
        nxt = None
        while at > begin:
            steps += 1
            if nxt is None:
                l = everybody.longest(at)
                if l is None:
                    break
                place = l[1]
            else:
                place = nxt
            one = lst[place]
            e = min(one['until'], at)
            if nxt is not None and e < at:
                todo.append((max(e, begin), at))
            if e <= begin:
                break
            at = e
            f = max(one['f'], begin)
            other = waits[one['agent']].longest(at)
            if other and min(other[0], at) > f and inside > 0:
                u = min(other[0], at)
                pieces.append((one['agent'], u, at))
                at, nxt, inside = u, other[1], inside - 1
            else:
                pieces.append((one['agent'], f, at))
                at = f
                nxt = cause(place) if f == one['f'] else None
                if writing and nxt is not None and one['before'] is None and lst[nxt]['agent'] == parents[one['agent']]:
                    call = launched(agents, one['agent'])
                    if call and lst[nxt]['f'] <= call[0] < at <= lst[nxt]['until'] and at - call[0] <= MARGIN:
                        c = max(call[0], begin)
                        pieces.append((lst[nxt]['agent'], c, at))
                        at = c
    pieces = sorted((p for p in pieces if p[1] < p[2]), key=lambda p: (p[1], p[2]))
    out = []
    for p in pieces:
        if out and out[-1][0] == p[0] and out[-1][2] == p[1]:
            out[-1] = (p[0], out[-1][1], p[2])
        else:
            out.append(p)
    if stats is not None:
        stats['steps'] = steps
        stats['inside'] = INSIDE * len(lst) - inside
    return out


def plan(agents, t):
    """What the plan says in 7.7, looking at everything each time."""
    n = len(agents)
    places = {}
    for i, a in reversed(list(enumerate(agents))):
        places[a.id] = i
    X = []
    for i, some in enumerate(t['st']):
        for k, s in enumerate(some):
            X.append(dict(agent=i, k=k, f=s['f'], until=s['until'], begun=s['begun'], going=s['going']))
    parent = [a.launch[0] if a.launch else (places.get(a.parent, 0) if a.parent else None) for a in agents]

    def awaited(x):
        c = launched(agents, x['agent'])
        return c and c[1] is not None and c[0] <= x['f'] + MARGIN and x['until'] <= c[1] + MARGIN

    def latest(some, at):
        some = [x for x in some if x['f'] < at]
        return max(some, key=lambda x: (x['until'], -x['agent'])) if some else None

    def ended_(some, at):
        some = [x for x in some if x['until'] <= at and x['f'] < at]
        return max(some, key=lambda x: (x['until'], -x['agent'])) if some else None

    def cause(x):
        b = x['f']
        before = [y for y in X if y['agent'] == x['agent'] and y['k'] < x['k'] and y['f'] < b]
        if before and before[-1]['going']:
            return before[-1]
        if x['begun'] == 'O' or x['begun'] is None and x['k'] == 0:
            up = [y for y in X if y['agent'] == parent[x['agent']] and y['f'] < b <= y['until']]
            return up[-1] if up else None
        if x['begun'] == 'N':
            return ended_([y for y in X if parent[y['agent']] == x['agent']] + before[-1:], b)
        return None

    todo, pieces = [t['whole']], []
    while todo:
        lo, at = todo.pop()
        nxt = None
        while at > lo:
            x = nxt or latest(X, at)
            if x is None:
                break
            end = min(x['until'], at)
            if nxt and end < at:
                todo.append((max(end, lo), at))
            if end <= lo:
                break
            at = end
            floor = max(x['f'], lo)
            w = latest([y for y in X if agents[y['agent']].launch and agents[y['agent']].launch[0] == x['agent'] and awaited(y)], at)
            if w and w['until'] > floor:
                pieces.append((x['agent'], min(w['until'], at), at))
                at, nxt = min(w['until'], at), w
            else:
                pieces.append((x['agent'], floor, at))
                at = floor
                nxt = cause(x) if floor == x['f'] else None
    return sorted((p for p in pieces if p[1] < p[2]), key=lambda p: p[1])


def say(agents, t=None, **more):
    t = t or times(agents)
    return ', '.join(f'{agents[a].id} {f / 1000:g}-{u / 1000:g}' for a, f, u in path(agents, t, **more))


def of(text, id='main', parent=None, launch=None, calls=()):
    a = Agent(id, parent, launch)
    a.events = [(round(float(w[1:]) * 1000), w[0]) for w in text.split()]
    a.calls = [[round(c * 1000), None if d is None else round(d * 1000), 'Agent', False] for c, d in calls]
    return a


if __name__ == '__main__':
    # The seven examples of the plan, to know that the translation is right.
    def check(expected, *agents):
        got = say(agents)
        print('ok ' if got == expected else 'BAD', got, '' if got == expected else f'expected {expected}')

    check('main 0-10, b 10-70, main 70-80', of('P0 T10 T10 T40 T70 A80', calls=[(10, 40), (10, 70)]),
          of('O10 A40', 'a', 'main', (0, 0)), of('O10 A70', 'b', 'main', (0, 1)))
    check('main 0-10, b 10-100, main 100-110', of('P0 T10 T10 T10.5 T10.5 A12 N40 A45 N100 A110', calls=[(10, 10.5), (10, 10.5)]),
          of('O10 A40', 'a', 'main', (0, 0)), of('O10 A100', 'b', 'main', (0, 1)))
    check('main 0-10, x 10-20, z 20-80, x 80-90, main 90-100', of('P0 T10 T90 A100', calls=[(10, 90)]),
          of('O10 T20 T20 T60 T80 A90', 'x', 'main', (0, 0), calls=[(20, 60), (20, 80)]),
          of('O20 A60', 'y', 'x', (1, 0)), of('O20 A80', 'z', 'x', (1, 1)))
    check('main 0-10, a 10-50, main 50-60, main 200-205, a 205-260, main 260-270',
          of('P0 T10 T10.2 A12 N50 A60 P200 T205 T205.2 A210 N260 A270', calls=[(10, 10.2)]),
          of('O10 A50 O205 A260', 'a', 'main', (0, 0)))
    check('main 0-10, a 10-20, main 20-49, a 49-50, main 50-90', of('P0 T10 T10.2 A12 P20 T49 N50 A90', calls=[(10, 10.2)]),
          of('O10 A50', 'a', 'main', (0, 0)))
    check('main 0-10, b 10-100, main 100-299, w 299-300, main 300-400',
          of('P0 T10 T10.2 T11 T11.2 A12 N100 T299 N300 A400', calls=[(10, 10.2), (11, 11.2)]),
          of('O10 A100', 'b', 'main', (0, 0)), of('O11 A300', 'w', 'main', (0, 1)))
    check('main 0-10.1, f 10.1-95, main 95-105', of('P0 T10 T10.1 A12 N95 A105', calls=[(10, 10.1)]),
          of('O10.1 A95', 'f', 'main', (0, 0)))
    check('main 0-10, a 10-30, main 30-100', of('P0 T10 T30 A100', calls=[(10, 30)]), of('O10 A90', 'a', 'main', (0, 0)))
    check('main 0-10, a 10-10.05, b 10.05-70, main 70-80', of('P0 T5 T5.1 T10 P30 T70 A80', calls=[(5, 5.1), (10, 70)]),
          of('O5 A75', 'a', 'main', (0, 0)), of('O10.05 A70', 'b', 'main', (0, 1)))
    check('main 0-10, a 10-30, main 30-40, a 40-70, main 70-80, b 80-90, main 90-100',
          of('P0 T5 T5.1 T10 T70 A80 N90 A100', calls=[(5, 5.1), (10, 70)]),
          of('O5 A95', 'b', 'main', (0, 0)), of('O10 A30 X40 A70', 'a', 'main', (0, 1)))
    check('main 0-5, a 5-24, main 24-40', of('P0 T5 T5.1 A20 P24 A40', calls=[(5, 5.1)]), of('O5 A25', 'a', 'main', (0, 0)))
