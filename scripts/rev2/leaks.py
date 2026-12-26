"""Puts a name of somebody in every place of the files, and looks for it in all that cc-past says with --no-names."""
import json
import os
import subprocess
import sys
import tempfile

import files

WORDS = ['acme', 'cafe', 'ada', 'beef', '5550123']
OWN = '5f3c2a1b-7c1d-4e0a-9b1e-2d3c4b5a6f70'


def put(folder, session, project, agents, model='claude-opus-5-6', effort=None):
    files.write(folder, session, agents, f'-home-ana-{project}')
    for place, _, names in os.walk(os.path.join(folder, f'-home-ana-{project}')):
        for name in names:
            path = os.path.join(place, name)
            if name.endswith('.jsonl') and session in path:
                lines = [json.loads(text) for text in open(path)]
                for one in lines:
                    one['cwd'] = f'/home/ana/{project}'
                    if one['type'] == 'assistant':
                        one['message']['model'] = model
                        if effort:
                            one['effort'] = effort
                open(path, 'w').write(''.join(json.dumps(one) + '\n' for one in lines))


def about(folder, project, session, id, **more):
    path = os.path.join(folder, f'-home-ana-{project}', session, 'subagents', f'agent-{id}.meta.json')
    one = json.load(open(path))
    one.update(more)
    json.dump(one, open(path, 'w'))


def main():
    folder = tempfile.mkdtemp()
    plain = lambda: [files.of('P0 A10 P20 A30')]
    # Each case by itself, so that it is known which one says it.
    cases = {}

    def case(name, words, make):
        place = os.path.join(folder, str(len(cases)))
        os.makedirs(place)
        make(place)
        cases[name] = (place, words)

    show = lambda session: [['show', session], ['show', session, '--json']]
    many = [['list'], ['list', '--json']] + [['cost', '--by', by, *more] for by in ('day', 'project', 'model', 'agent') for more in ([], ['--json'])]

    def named(place):
        put(place, 'acme-before', 'acme-shop', plain())
        put(place, 'acme-after', 'acme-shop', plain())
    case('two sessions that somebody called something', many + show('acme-before') + show('acme') + [['compare', 'acme-before', 'acme-after']], named)

    def empty(place):
        put(place, 'acme-empty', 'acme-shop', [files.of('')])
        put(place, OWN, 'acme-shop', plain())
    case('one with nothing in it', many + show('acme-empty') + [['page', 'acme-empty', '--out', 'x.html']], empty)

    def locked(place):
        put(place, 'acme-locked', 'acme-shop', plain())
        os.chmod(os.path.join(place, '-home-ana-acme-shop', 'acme-locked.jsonl'), 0)
        put(place, OWN, 'acme-shop', plain())
    case('one that cannot be read', many + show('acme-locked'), locked)

    def twice(place):
        put(place, 'acme-both', 'acme-shop', plain())
        put(place, 'acme-both', 'acme-garden', plain())
    case('one in two folders', many + show('acme-both'), twice)

    for id in ('cafe', 'dead-beef', 'ada-5550123', '5550123'):
        case(f'a session called {id}', many + show(id), lambda place, id=id: put(place, id, 'shop', plain()))

    def agents(place):
        some = [files.of('P0 C10=x C11=y R40=x R41=y A50'), files.of('O10 A40', 'aacme-fixer-0123abcd', 'main', 'x'), files.of('O11 A41', 'cafe', 'main', 'y'),
                files.of('O12 A30', 'ada', 'aacme-fixer-0123abcd', None), files.of('O12 A31', 'a1b2c3', 'acme-gone', None)]
        put(place, OWN, 'acme-shop', some, effort='acme')
        about(place, 'acme-shop', OWN, 'cafe', agentType='acme-reviewer', description='look at acme')
    case('agents with names', many + show(OWN), agents)

    for model in ('acme-llm', 'claude-acme-prod', 'claude-opus-5-6-acme-tuned', 'eu.anthropic.claude-acme-v1:0', 'claude-opus-5-6[acme]'):
        case(f'the model {model}', many + show(OWN), lambda place, model=model: put(place, OWN, 'shop', plain(), model=model))

    def tools(place):
        one = files.of('P0 C1=a R2=a C3=b R4=b C5=c R6=c C7=d R8=d A9')
        for (_, letter, more), tool in zip([line for line in one['lines'] if line[1] == 'C'], ('AcmeDeploy', 'mcp__acme__pay', 'acme_deploy', 'Acme')):
            more['tool'] = tool
        put(place, OWN, 'shop', [one])
    case('tools of somebody', many + show(OWN), tools)

    out = os.path.join(folder, 'page.html')
    for name, (place, all) in cases.items():
        said = {}
        page = [['page', words[1], '--out', out] for words in all if words[0] == 'show' and len(words) == 2]
        for words in all + page:
            if 'x.html' in words:
                words = [out if word == 'x.html' else word for word in words]
            if os.path.exists(out):
                os.remove(out)
            done = subprocess.run(['cc-past', *words, '--no-names', '--from', place], capture_output=True, text=True)
            texts = {'stdout': done.stdout, 'stderr': done.stderr}
            if os.path.exists(out):
                texts['the page'] = open(out).read()
            for where, text in texts.items():
                for line in text.splitlines():
                    if any(word in line.lower() for word in WORDS):
                        at = min(line.lower().index(word) for word in WORDS if word in line.lower())
                        said.setdefault((where, line[max(0, at - 60):at + 60]), []).append(' '.join(words[:3] if words[0] == 'cost' else words[:2]))
        print(f'{name}:', 'nothing' if not said else '')
        for (where, line), words in list(said.items())[:6]:
            print(f'   {where} of `{words[0]}`{f" and {len(words) - 1} more" if len(words) > 1 else ""}: {line}')
    for place, _, names in os.walk(folder):
        for name in names:
            os.chmod(os.path.join(place, name), 0o600)


main()
