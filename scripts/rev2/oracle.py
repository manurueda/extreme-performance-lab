"""The numbers of a session, worked out from the words of whoever asked for the program, and without looking at its code.

It is slow and simple: it cuts time at every moment that anything has, and asks of each piece who was at work.
"""


def cut(events):
    """What an agent did, from each message to the next one: (message or None, the lines after it)."""
    parts = [(None, [])]
    for event in events:
        if event[1] == 'message':
            parts.append((event, []))
        else:
            parts[-1][1].append(event)
    return parts


def stretches(events):
    """By the words of the request: from a message to the last line of its work before the next one."""
    out = []
    for message, lines in cut(events):
        work = [line for line in lines if line[1] == 'work']
        if work:
            out.append({'from': message[0] if message else work[0][0], 'until': work[-1][0], 'latest': max(line[0] for line in work),
                        'begun': message[2] if message else None, 'going': lines[-1][1] == 'work' and lines[-1][2]})
    return out


def one_at_a_time(some):
    """And with what the plan adds: nobody does two things at once, and a clock that goes back takes nothing away."""
    out, end = [], 0
    for one in some:
        begin = max(one['from'], end)
        end = max(begin, one['latest'])
        out.append((begin, end, one['begun'], one['going']))
    return out


def numbers(agents):
    spans = [one_at_a_time(stretches(agent['events'])) for agent in agents]
    every = [(f, u) for all in spans for f, u, _, _ in all]
    if every:
        whole = (min(f for f, _ in every), max(u for _, u in every))
    else:
        said = [event[0] for agent in agents for event in agent['events'] if event[1] == 'message']
        if not said:
            return None
        whole = (said[0], said[0])
    moments = sorted({moment for span in every for moment in span})
    at_once, working = {0: 0}, 0
    for a, b in zip(moments, moments[1:]):
        many = sum(1 for f, u in every if f <= a and b <= u)
        at_once[many] = at_once.get(many, 0) + b - a
        working += (b - a) * (many > 0)
    most = max([many for many, ms in at_once.items() if ms] + [0]) or int(bool(every))
    at_once = {many: at_once.get(many, 0) for many in range(most + 1)}
    begins = []
    for event in agents[0]['events']:
        if event[1] == 'message' and event[2] == 'Person':
            begins.append(max(begins[-1:] + [event[0]]))
    rounds = [(a, b) for a, b in zip(begins, begins[1:] + [max([whole[1]] + begins[-1:])])]
    tools = {}
    for agent in agents:
        for call in agent['calls'].values():
            row = tools.setdefault(call['tool'], {'calls': 0, 'failed': 0, 'unfinished': 0, 'total_ms': 0, 'longest_ms': 0})
            row['calls'] += 1
            if call['done'] is None:
                row['unfinished'] += 1
            else:
                took = max(0, call['done'] - call['at'])
                row['failed'] += call['failed']
                row['total_ms'] += took
                row['longest_ms'] = max(row['longest_ms'], took)
    order = sorted(tools, key=lambda name: (-tools[name]['total_ms'], -tools[name]['calls'], name))
    return {'stretches': spans, 'whole': whole, 'total': working, 'at_once': {'most': most, 'ms': at_once}, 'rounds': rounds,
            'tools': [{'tool': name, **tools[name]} for name in order]}
