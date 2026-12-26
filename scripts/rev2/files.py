"""Writes invented sessions as Claude Code writes the real ones, and reads them again without looking at how cc-past does it.

An agent is a dict: id, parent (an id, or None for the main one), tool (the id of the call that launched it, or None) and
lines, each one (moment in ms, letter, more). Letters: P the person, O an order, N a notice, X another session, C a call,
R its result, A words, S stopped. The `more` of C and R is the id of the call, and that of C can have the name of the tool.
"""
import datetime
import json
import os

START = datetime.datetime(2026, 12, 1, 10, tzinfo=datetime.timezone.utc)
ZERO = int(START.timestamp() * 1000)


def stamp(ms):
    return (START + datetime.timedelta(milliseconds=ms)).isoformat(timespec='milliseconds').replace('+00:00', 'Z')


def moment(text):
    return round((datetime.datetime.fromisoformat(text.replace('Z', '+00:00')) - START) / datetime.timedelta(milliseconds=1))


def line(session, agent, n, at, letter, more, born):
    side = agent['parent'] is not None
    one = {'uuid': f'u-{agent["id"]}-{n}', 'timestamp': stamp(at), 'sessionId': session, 'cwd': '/home/ana/shop', 'isSidechain': side}
    if side:
        one['agentId'] = agent['id']
    if letter in 'CA':
        block = {'type': 'text', 'text': 'words'}
        if letter == 'C':
            block = {'type': 'tool_use', 'id': more['id'], 'name': more.get('tool', 'Agent'), 'input': {}}
        request = more.get('request') or f'msg-{agent["id"]}-{n}'
        message = {'id': request, 'role': 'assistant', 'model': more.get('model', 'claude-opus-5-6'), 'content': [block],
                   'usage': {'input_tokens': 10, 'output_tokens': 100}}
        return {'type': 'assistant', **one, 'message': message}
    one['type'] = 'user'
    if letter == 'R':
        some = [{'type': 'tool_result', 'tool_use_id': id, 'content': 'words', **({'is_error': True} if id in more.get('failed', []) else {})}
                for id in more['ids']]
        return {**one, 'message': {'role': 'user', 'content': some}}
    if letter == 'S':
        return {**one, 'message': {'role': 'user', 'content': [{'type': 'text', 'text': '[Request interrupted by user]'}]}}
    one['message'] = {'role': 'user', 'content': 'words'}
    if letter == 'P':
        one['promptSource'] = 'typed'
    elif letter == 'N':
        one.update(promptSource='system', origin={'kind': 'task-notification'})
    elif letter == 'X':
        one.update(origin={'kind': 'peer'}, isMeta=True)
    elif letter == 'O' and born:
        one['isMeta'] = True
    return one


def write(projects, session, agents, project='-home-ana-shop'):
    folder = os.path.join(projects, project)
    for agent in agents:
        if agent['parent'] is None:
            place, about = folder, None
            path = os.path.join(folder, f'{session}.jsonl')
        else:
            place = os.path.join(folder, session, 'subagents')
            path = os.path.join(place, f'agent-{agent["id"]}.jsonl')
            about = {'agentType': agent.get('kind', 'general-purpose'), 'description': 'an agent'}
            if agent['tool']:
                about['toolUseId'] = agent['tool']
            if agent['parent'] != 'main':
                about['parentAgentId'] = agent['parent']
        os.makedirs(place, exist_ok=True)
        if about and not agent.get('unknown'):
            with open(path.replace('.jsonl', '.meta.json'), 'w') as out:
                json.dump(about, out)
        born = False
        with open(path, 'w') as out:
            for n, (at, letter, more) in enumerate(agent['lines']):
                out.write(json.dumps(line(session, agent, n, at, letter, more, born)) + '\n')
                born = born or letter == 'O'


def of(text, id='main', parent=None, tool=None, **more):
    """`P0 C10=x R40=x A50`, in seconds."""
    lines = []
    for word in text.split():
        word, _, call = word.partition('=')
        # `C10=a/r1 C25=b/r1` are two calls of the same answer.
        call, _, request = call.partition('/')
        ids = call.split('+')
        lines.append((round(float(word[1:]) * 1000), word[0], {'id': ids[0], 'ids': ids, 'request': request and f'msg-{id}-{request}'}))
    return {'id': id, 'parent': parent, 'tool': tool, 'lines': lines, **more}


def read(projects, session, project='-home-ana-shop'):
    """What the files say, by the table of the format. Moments are from START."""
    folder = os.path.join(projects, project)
    found = [('main', os.path.join(folder, f'{session}.jsonl'), {})]
    inside = os.path.join(folder, session, 'subagents')
    for name in sorted(os.listdir(inside)) if os.path.isdir(inside) else []:
        if name.endswith('.jsonl'):
            about = os.path.join(inside, name.replace('.jsonl', '.meta.json'))
            found.append((name[len('agent-'):-len('.jsonl')], os.path.join(inside, name), json.load(open(about)) if os.path.exists(about) else None))
    agents = []
    for id, path, about in found:
        main = id == 'main'
        events, calls, requests, first = [], {}, {}, True
        for text in open(path):
            one = json.loads(text)
            at, message = moment(one['timestamp']), one.get('message') or {}
            content = message.get('content')
            blocks = content if isinstance(content, list) else []
            if one['type'] == 'assistant':
                requests.setdefault(message['id'], at)
                uses = [block for block in blocks if block['type'] == 'tool_use']
                for use in uses:
                    calls.setdefault(use['id'], {'tool': use['name'], 'at': at, 'done': None, 'failed': False})
                events.append((at, 'work', bool(uses), one))
                continue
            if one['type'] != 'user':
                continue
            results = [block for block in blocks if block['type'] == 'tool_result']
            if results:
                for result in results:
                    call = calls.get(result['tool_use_id'])
                    if call and call['done'] is None:
                        call['done'], call['failed'] = at, result.get('is_error') is True
                events.append((at, 'work', True, one))
            elif any(block.get('text', '').startswith('[Request interrupted') for block in blocks):
                events.append((at, 'stopped', None, one))
            elif (one.get('origin') or {}).get('kind') == 'peer':
                events.append((at, 'message', 'Peer', one))
            elif one.get('promptSource') == 'system' and (one.get('origin') or {}).get('kind') == 'task-notification':
                events.append((at, 'message', 'Notice', one))
            elif main and one.get('promptSource') in ('typed', 'queued', 'sdk') and not one.get('isMeta'):
                events.append((at, 'message', 'Person', one))
            elif not main and (first or one.get('isMeta')):
                events.append((at, 'message', 'Agent', one))
                first = False
        agents.append({'id': id, 'about': about, 'events': events, 'calls': calls, 'requests': sorted(requests.values())})
    # The main one is the first. The others go by when something first happened to them, and then by their id.
    agents[1:] = sorted(agents[1:], key=lambda one: (one['events'][0][0] if one['events'] else 1 << 62, one['id']))
    return agents
