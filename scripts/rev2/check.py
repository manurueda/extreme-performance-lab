"""Compares what cc-past says of invented sessions with who is known to have waited for whom, and with a reading of its own.

    check.py truth MANY LEFT     sessions that are played, with LEFT agents at most
    check.py weird MANY          anything: clocks that go back, results of nobody, work that nobody asked for
    check.py hand                a few by hand, as the program itself says them
"""
import collections
import json
import os
import random
import shutil
import subprocess
import sys
import tempfile

import files
import oracle
import port
import sim

REAL = shutil.which('rev2')
# With what I propose, in the program and in the translation.
MINE = {'person_after': True, 'writing': True, 'born': True} if os.environ.get('BROKEN') == '90' else {}
LETTERS = {'Person': 'P', 'Agent': 'O', 'Notice': 'N', 'Peer': 'X'}


def number(n):
    return f'{n:08x}-0000-4000-8000-000000000000'


def ported(agents):
    """Those of the files, for the translation of the program."""
    places = {agent['id']: place for place, agent in enumerate(agents)}
    out = []
    for place, agent in enumerate(agents):
        about = agent['about']
        parent = None if place == 0 or about is None else about.get('parentAgentId', 'main')
        launch = None
        if about and about.get('toolUseId'):
            for other, one in enumerate(agents):
                if about['toolUseId'] in one['calls']:
                    launch = (other, list(one['calls']).index(about['toolUseId']))
                    break
        one = port.Agent(agent['id'], parent, launch if launch and launch[0] != place else None)
        for at, what, more, _ in agent['events']:
            one.events.append((at, {'work': 'T' if more else 'A', 'stopped': 'S'}.get(what) or LETTERS[more]))
        one.requests = agent['requests']
        one.calls = [[call['at'], call['done'], call['tool'], call['failed']] for call in agent['calls'].values()]
        out.append(one)
    return out, places


def answers(folder, sessions):
    """What the program says of each session. Without it, what the translation does, only to try this script."""
    if REAL:
        said = subprocess.run([REAL, 'paths', folder], capture_output=True, text=True, check=True).stdout
        for text in said.splitlines():
            one = json.loads(text)
            yield one['session'], one
        return
    for session in sessions:
        agents, _ = ported(files.read(folder, session))
        times = port.times(agents)
        if times is None:
            yield session, {'nothing': True}
            continue
        say = {letter: name for name, letter in LETTERS.items()}
        yield session, {
            'whole': [at + files.ZERO for at in times['whole']],
            'work': [[f + files.ZERO, u + files.ZERO] for f, u in times['work']],
            'total': sum(u - f for f, u in times['work']),
            'stretches': [[[s['f'] + files.ZERO, s['until'] + files.ZERO, say.get(s['begun']), s['going']] for s in all] for all in times['st']],
            'rounds': [[f + files.ZERO, u + files.ZERO] for f, u in times['rounds']],
            'path': [[agents[a].id, f + files.ZERO, u + files.ZERO] for a, f, u in port.path(agents, times, **MINE)],
            'agents': [one.id for one in agents], 'at_once': None, 'tools': None,
            'background': [port.background(agents, times, place) for place in range(len(agents))]}


def moved(spans):
    return [(one[0] - files.ZERO, one[1] - files.ZERO, *one[2:]) for one in spans]


def sound(one):
    """What has to be true of any path, whatever happened."""
    pieces = [(id, f - files.ZERO, u - files.ZERO) for id, f, u in one['path']]
    bad = []
    if sum(u - f for _, f, u in pieces) != one['total']:
        bad.append('it does not add up')
    if any(a[2] > b[1] for a, b in zip(pieces, pieces[1:])) or any(f >= u for _, f, u in pieces):
        bad.append('it overlaps, or has something empty')
    if port.union([(f, u) for _, f, u in pieces]) != [tuple(span) for span in moved(one['work'])]:
        bad.append('it is not where somebody worked')
    own = {id: port.union([(f, u) for f, u, *_ in moved(all)]) for id, all in zip(one['agents'], one['stretches'])}
    for id, f, u in pieces:
        if sum(max(0, min(u, b) - max(f, a)) for a, b in own[id]) != u - f:
            bad.append(f'{id} did not work from {f} to {u}')
    return pieces, bad


def truth(many, left):
    print(f'played sessions with {left} agents at most: how many give more than 0.1 s to somebody else, and how much of the time')
    kinds = [set(), {'sent'}, {'hurry', 'mid'}, {'again'}, {'closed'}, {'alive'}, {'alive', 'closed'}, {'written'}, {'written', 'after'},
             {'workflow'}, {'workflow', 'workflow-known'}, {'sent', 'hurry', 'mid', 'again', 'alive', 'written', 'workflow', 'closed'}]
    begin = sim.Play.__init__

    def few(self, *more):
        begin(self, *more)
        self.left = left
    sim.Play.__init__ = few
    for kind in kinds:
        with tempfile.TemporaryDirectory() as folder:
            needs, behind = {}, {}
            for seed in range(many):
                played, need, clear = sim.play(seed, kind)
                if not clear:
                    continue
                agents = []
                for agent in played.agents:
                    lines, request = [], None
                    for n, (at, letter, more) in enumerate(agent.lines):
                        call = more.get('call')
                        id = f'toolu-{agent.id}-{call}'
                        # Several calls of one answer are of the same request.
                        request = request if more.get('same') or letter not in 'CA' else f'msg-{agent.id}-{n}'
                        lines.append((at, letter, {'id': id, 'ids': [id], 'request': request, 'tool': agent.calls[call][2] if call is not None else None}))
                    launch = agent.launch
                    agents.append({'id': agent.id, 'parent': agent.parent and agent.parent.id, 'kind': agent.kind,
                                   'tool': launch and f'toolu-{launch[0].id}-{launch[1]}', 'lines': lines})
                files.write(folder, number(seed), [agent for agent in agents if agent['lines']])
                needs[number(seed)] = [(agents[a]['id'], f, u) for a, f, u in need]
                # In less than a second nobody can tell one from another.
                behind[number(seed)] = {agent.id: agent.behind for agent in played.agents if agent.behind is not None and agent.lines
                                        and agent.calls is not None and agent.launch[0].calls[agent.launch[1]][1] is not None
                                        and next((line[0] for line in agent.lines[1:] if line[1] in 'PONX'), agent.lines[-1][0]) - agent.lines[0][0] > 1500}
            wrong = lost = total = other = unsound = mistaken = asked = 0
            for session, one in answers(folder, needs):
                need = needs[session]
                pieces, bad = sound(one)
                unsound += bool(bad)
                if one['background']:
                    said = dict(zip(one['agents'], one['background']))
                    asked += len(behind[session])
                    mistaken += sum(said[id] != true for id, true in behind[session].items())
                agents, _ = ported(files.read(folder, session))
                same = [(agents[a].id, f, u) for a, f, u in port.path(agents, port.times(agents), **MINE)]
                other += same != pieces
                missed = sum(max(0, m[3]) for m in sim.missing(need, pieces) if m[3] > 100)
                wrong += missed > 0
                lost += missed
                total += sum(u - f for _, f, u in need)
            print(f'  {"+".join(sorted(kind)) or "plain":60} {len(needs):5} sessions, {100 * wrong / len(needs):5.1f} % wrong, {100 * lost / total:5.2f} % of the time;'
                  f' unsound {unsound}, not as in the translation {other}; in the background or not: {mistaken} mistakes in {asked}')
    sim.Play.__init__ = begin


def weird(many):
    r = random.Random(7)
    with tempfile.TemporaryDirectory() as folder:
        for n in range(many):
            agents, calls = [], []
            step = r.choice([1, 250, 1000, 60_000])
            for a in range(r.randint(1, 5)):
                at, own, lines = r.randint(0, 20) * step, [], []
                for k in range(r.randint(0, 14)):
                    at = max(0, at + r.choice([0, 1, 1, 2, 3, 7, 20, -1, -4, -30] if r.random() < 0.3 else [0, 1, 1, 2, 3, 7, 20]) * step)
                    letter = r.choice('PNXCRAAS' if a == 0 else 'ONXCRAAS')
                    if a and letter == 'N' and not any(one[1] == 'O' for one in lines):
                        # The first text of its file is its order, whatever it is.
                        letter = 'O'
                    more = {}
                    if letter == 'C':
                        # Sometimes the same call twice.
                        id = r.choice(own) if own and r.random() < 0.1 else f'toolu-{n}-{a}-{k}'
                        own.append(id)
                        calls.append((a, id))
                        # Before its order, a call to another agent would be what a fork copies.
                        born = a == 0 or any(one[1] == 'O' for one in lines)
                        more = {'id': id, 'tool': r.choice(['Agent', 'Bash', 'Read', 'mcp__shop__pay'][not born:])}
                    elif letter == 'R':
                        ids = r.sample(own, min(len(own), r.randint(1, 3))) or ['toolu-of-nobody']
                        more = {'ids': ids, 'failed': [id for id in ids if r.random() < 0.3]}
                    lines.append((at, letter, more))
                agents.append({'id': 'main' if a == 0 else f'{a:x}' * 4, 'parent': None if a == 0 else 'main', 'tool': None, 'lines': lines})
            for a, agent in enumerate(agents[1:], 1):
                some = [call for call in calls if call[0] != a and not (agents[call[0]]['tool'] or '').startswith(f'toolu-{n}-{a}-')]
                if some and r.random() < 0.8:
                    who, agent['tool'] = r.choice(some)
                    agent['parent'] = agents[who]['id']
                    # Nobody goes round in circles: the reader takes care of that, and not this part.
                    seen, up = {a}, who
                    while up not in seen and agents[up]['tool']:
                        seen.add(up)
                        up = int(agents[up]['tool'].split('-')[2])
                    if up in seen:
                        agent['parent'], agent['tool'] = 'main', None
                agent['unknown'] = r.random() < 0.1
            files.write(folder, number(n), agents)
        found = collections.Counter()
        letters = collections.Counter()
        first = {}
        everything = [number(n) for n in range(many)]
        for session, one in answers(folder, everything):
            read = files.read(folder, session)
            mine = oracle.numbers(read)
            if one.get('nothing') or mine is None:
                found['sessions with nothing'] += 1
                if bool(one.get('nothing')) != (mine is None):
                    first.setdefault('nothing', session)
                    found['BAD nothing'] += 1
                continue
            found['sessions'] += 1
            agents, _ = ported(read)
            pieces, bad = sound(one)
            if bad:
                found['BAD path'] += 1
                first.setdefault('path', (session, bad))
            if pieces != [(agents[a].id, f, u) for a, f, u in port.path(agents, port.times(agents), **MINE)]:
                found['not as in the translation'] += 1
                if found['not as in the translation'] <= 3:
                    print('  not as in the translation:', session, pieces, 'and there', [(agents[a].id, f, u) for a, f, u in port.path(agents, port.times(agents), **MINE)])
            theirs = {'stretches': [moved(all) for all in one['stretches']], 'whole': tuple(at - files.ZERO for at in one['whole']),
                      'total': one['total'], 'rounds': moved(one['rounds']), 'at_once': one['at_once'], 'tools': one['tools']}
            if theirs['at_once']:
                theirs['at_once'] = {'most': one['at_once']['most'], 'ms': {int(many): ms for many, ms in one['at_once']['ms'].items()}}
            for what, value in mine.items():
                if theirs[what] is not None and theirs[what] != value:
                    found[f'BAD {what}'] += 1
                    first.setdefault(what, (session, value, theirs[what]))
            # Where the words of the request and the program are not the same thing.
            for agent, all in zip(read, theirs['stretches']):
                strict = oracle.stretches(agent['events'])
                for a, b in zip(strict, all):
                    letters['stretches'] += 1
                    letters['that begin later than their message'] += b[0] > a['from']
                    letters['that end later than their last line'] += b[1] > a['until']
        print('anything, against a reading of its own:', dict(found))
        print('  and against the words alone:', dict(letters))
        for what, where in first.items():
            print('  first', what, where)


def money():
    """The clock goes back over midnight: the request of the second answer is of the day before."""
    with tempfile.TemporaryDirectory() as folder:
        # At 00:05 the person asks, at 00:10 it answers; the clock goes back; at 23:50 the person asks, at 23:55 it answers.
        files.write(folder, number(1), [files.of('P50700 A51000 P49800 A50100')])
        for words in (['cost', '--by', 'day'], ['cost', '--by', 'day', '--until', '2026-12-01'], ['list', '--until', '2026-12-01']):
            out = subprocess.run(['cc-past', *words, '--json', '--from', folder], capture_output=True, text=True, env={**os.environ, 'TZ': 'UTC'})
            print('R3:', ' '.join(words), '->', [(one.get('key') or one.get('session'), one['requests']) for one in map(json.loads, out.stdout.splitlines())], out.stderr.strip())


def hand():
    everything = [
        ('F1a', 'the main one works an hour, the person answers 0.9 s later, and c is in the background', 'main 0-3600, c 3600-3600.9, main 3600.9-3640.9',
         [files.of('P0 C5=c R5.1=c A3600 P3600.9 A3640.9'), files.of('O5 A3620', 'c', 'main', 'c')]),
        ('F1b', 'the same, and the person answers 1.1 s later', 'main 0-3600, c 3600-3601.1, main 3601.1-3641.1',
         [files.of('P0 C5=c R5.1=c A3600 P3601.1 A3641.1'), files.of('O5 A3620', 'c', 'main', 'c')]),
        ('F1c', 'the same, a minute later', 'main 0-3600, c 3600-3660, main 3660-3700',
         [files.of('P0 C5=c R5.1=c A3600 P3660 A3700'), files.of('O5 A3680', 'c', 'main', 'c')]),
        ('F1d', 'three rounds of ten minutes, and c is there all the time', 'main 0-600, c 600-660, main 660-1260, c 1260-1320, main 1320-1950',
         [files.of('P0 C5=c R5.1=c A600 P660 A1260 P1320 A1950'), files.of('O5 A1930', 'c', 'main', 'c')]),
        ('F1e', 'as F1c, but it is another session that writes', 'main 0-3600, c 3600-3660, main 3660-3700',
         [files.of('P0 C5=c R5.1=c A3600 X3660 A3700'), files.of('O5 A3680', 'c', 'main', 'c')]),
        ('F1f', 'as F1c, but it is a notice of a command that wakes it', 'main 0-3600, c 3600-3660, main 3660-3700',
         [files.of('P0 C5=c R5.1=c A3600 N3660 A3700'), files.of('O5 A3680', 'c', 'main', 'c')]),
        ('F2a', 'a workflow of three, and the person talks to the main one meanwhile', 'main 0-11, a1 11-30, a2 30-60, a3 60-100, main 100-110',
         [files.of('P0 C10=w R10.2=w A12 P20 A50 N100 A110'), files.of('O11 A30', 'a1', 'main'), files.of('O30 A60', 'a2', 'main'), files.of('O60 A100', 'a3', 'main')]),
        ('F2b', 'the same, and their files say that it was that call', 'main 0-11, a1 11-30, a2 30-60, a3 60-100, main 100-110',
         [files.of('P0 C10=w R10.2=w A12 P20 A50 N100 A110'), files.of('O11 A30', 'a1', 'main', 'w'), files.of('O30 A60', 'a2', 'main', 'w'), files.of('O60 A100', 'a3', 'main', 'w')]),
        ('F2c', 'the same, and the main one goes on with its own work', 'main 0-11, a1 11-30, a2 30-60, a3 60-100, main 100-110',
         [files.of('P0 C10=w R10.2=w C20=b R95=b A96 N100 A110'), files.of('O11 A30', 'a1', 'main'), files.of('O30 A60', 'a2', 'main'), files.of('O60 A100', 'a3', 'main')]),
        ('F3', 'one answer with three calls, and each agent begins when its call is written', 'main 0-40, a3 40.1-100, main 100-110',
         [files.of('P0 C10=a/r1 C25=b/r1 C40=c/r1 R80=a R90=b R100=c A110'), files.of('O10.1 A80', 'a1', 'main', 'a'), files.of('O25.1 A90', 'a2', 'main', 'b'), files.of('O40.1 A100', 'a3', 'main', 'c')]),
        ('F4', 'the three calls at once, and each agent is born some milliseconds after another', 'main 0-10, a3 10.09-100, main 100-110',
         [files.of('P0 C10=a/r1 C10=b/r1 C10=c/r1 R80=a R90=b R100=c A110'), files.of('O10.02 A80', 'a1', 'main', 'a'), files.of('O10.05 A90', 'a2', 'main', 'b'), files.of('O10.09 A100', 'a3', 'main', 'c')]),
        ('F5', 'an agent ends and leaves another one at work, and it is the main one that gets the notice', 'main 0-10, a1 10-20, a2 20-100, main 100-110',
         [files.of('P0 C10=x R40=x A45 N100 A110'), files.of('O10 C20=y R20.1=y A40', 'a1', 'main', 'x'), files.of('O20 A100', 'a2', 'a1', 'y')]),
        ('F6', 'the main one waits for a1 (10-40) and for a2, sent to the background at 30', 'main 0-10, a1 10-40, main 40-50',
         [files.of('P0 C10=x/r1 C10=y/r1 R30=y R40=x A50'), files.of('O10 A40', 'a1', 'main', 'x'), files.of('O10 A48', 'a2', 'main', 'y')]),
        ('F7', 'in one answer, an agent (10-40) and a command of its own (10-70)', 'main 0-80',
         [files.of('P0 C10=x/r1 C10=b/r1 R40=x R70=b A80'), files.of('O10 A40', 'a1', 'main', 'x')]),
        ('F8', 'in one answer, two agents (10-40, 10-50) and a command of its own (10-70)', 'main 0-80',
         [files.of('P0 C10=x/r1 C10=y/r1 C10=b/r1 R40=x R50=y R70=b A80'), files.of('O10 A40', 'a1', 'main', 'x'), files.of('O10 A50', 'a2', 'main', 'y')]),
        ('B1', 'an agent in front, and asked for more an hour later', 'main 0-10, a1 10-50, main 50-55, main 3600-3605, a1 3605.1-3660, main 3660-3670, and it was not in the background',
         [files.of('P0 C10=x R50=x A55 P3600 C3605=s R3605.2=s A3610 N3660 A3670'), files.of('O10 A50 O3605.1 A3660', 'a1', 'main', 'x')]),
        ('R1', 'the clock goes back an hour between two answers', 'a round for each one, and the first one has the work of the first answer',
         [files.of('P36000 A36300 P32400 A32700')]),
        ('R2', 'the clock goes back and there is work after it', 'the work is of the second round', [files.of('P100 P50 A60')]),
    ]
    with tempfile.TemporaryDirectory() as folder:
        for n, (_, _, _, agents) in enumerate(everything):
            files.write(folder, number(n + 1), agents)
        for n, (name, what, expected, _) in enumerate(everything):
            print(f'{name}: {what}')
            if name[0] in 'FB':
                print('   expected', expected)
            if REAL:
                out = subprocess.run(['cc-past', 'show', number(n + 1), '--json', '--from', folder], capture_output=True, text=True)
                one = json.loads(out.stdout)
                begin = files.moment(one['started'])
                say = lambda text: files.moment(text) / 1000
                print('   cc-past ', ', '.join(f"{p['agent']} {say(p['started']):g}-{say(p['started']) + p['ms'] / 1000:g}" for p in one['path']))
                if name.startswith('R'):
                    print('   rounds  ', ', '.join(f"{r['n']}: {say(r['started']):g}-{say(r['ended']):g} works {r['working_ms'] / 1000:g} s, {r['requests']} requests" for r in one['by_round']),
                          '| the session works', one['working_ms'] / 1000, 's and has', one['requests'], 'requests')
                if name.startswith('B'):
                    print('   in the background', {a['agent']: a['background'] for a in one['by_agent']})
            else:
                agents, _ = ported(files.read(folder, number(n + 1)))
                print('   ported  ', port.say(agents, **MINE))


if __name__ == '__main__':
    what = sys.argv[1]
    if what == 'truth':
        truth(int(sys.argv[2]), int(sys.argv[3]))
    elif what == 'weird':
        weird(int(sys.argv[2]))
    elif what == 'money':
        money()
    else:
        hand()
