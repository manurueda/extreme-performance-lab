"""The same invented sessions to several programs, and where their answers differ:
   cruce.py --seeds 1-200 [--front | --plain] a=PROGRAM b=PROGRAM …      only the fields that were asked for are looked at."""
import collections, concurrent.futures, json, os, shutil, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sesiones

LIST = ['project', 'started', 'ended', 'elapsed_ms', 'working_ms', 'waiting_ms', 'rounds', 'agents', 'requests', 'tokens', 'cost_usd', 'cost_known_usd', 'no_price', 'broken_lines']
PARTS = {'by_round': ('n', ['started', 'working_ms', 'requests', 'cost_usd']),
         'by_agent': ('agent', ['name', 'type', 'parent', 'effort', 'models', 'started', 'ended', 'stretches', 'working_ms', 'requests', 'tokens', 'cost_usd', 'tools']),
         'by_tool': ('tool', ['calls', 'failed', 'unfinished', 'total_ms', 'longest_ms'])}
COST = ['sessions', 'requests', 'tokens', 'cost_usd', 'cost_known_usd', 'no_price']


def plain(x):
    if isinstance(x, bool) or x is None: return x
    if isinstance(x, (int, float)): return round(float(x), 6) + 0.0
    if isinstance(x, list): return tuple(sorted((plain(v) for v in x), key=repr))
    if isinstance(x, dict): return tuple(sorted((k, plain(v)) for k, v in x.items() if v not in (0, 0.0)))
    return x


def kind(key): return 'NO TYPE' if key in (None, '', '?', '-', 'unknown', 'none', 'no type', 'untyped', 'other') else key


def run(program, args, home):
    env = {'PATH': os.environ['PATH'], 'HOME': home, 'TZ': 'Europe/Madrid', 'LANG': 'C.UTF-8', 'NO_COLOR': '1'}
    try: r = subprocess.run([program, *args], capture_output=True, text=True, timeout=60, env=env, cwd=home)
    except subprocess.TimeoutExpired: return None, 'hangs'
    if r.returncode != 0: return None, f'ends with {r.returncode}'
    try: return [json.loads(l) for l in r.stdout.splitlines() if l.strip()], None
    except ValueError: return None, 'not JSON'


def answers(program, root, ids, home, way):
    """{(command, thing, field): value}: everything that was asked for, whatever its order."""
    common = ['--from', os.path.join(root, 'projects'), '--prices', os.path.join(root, 'prices.toml'), '--json']; got = {}
    def put(command, thing, it, fields):
        for f in fields: got[command, thing, f] = plain(it[f]) if f in it else 'MISSING'
    said, wrong = run(program, ['list', *common], home); got['list', '', 'answer'] = wrong or len(said)
    for it in said or []: put('list', it.get('session'), it, LIST)
    if said and way != 'odd': got['list', '', 'order'] = tuple(it.get('session') for it in said)
    for ident in ids:
        said, wrong = run(program, ['show', ident, *common], home); got['show', ident, 'answer'] = wrong or len(said)
        for it in (said or [])[:1]:
            put('show', ident, it, LIST)
            for part, (key, fields) in PARTS.items():
                rows = it.get(part) or []; got['show.' + part, ident, 'rows'] = plain([r.get(key) for r in rows])
                for r in rows: put('show.' + part, f'{ident} {r.get(key)}', r, [f for f in fields if f != 'parent' or r.get('name') is not None])
            once = it.get('at_once') or {}; got['show.at_once', ident, 'most'] = plain(once.get('most')); got['show.at_once', ident, 'ms'] = plain(once.get('ms') or {})
            path = it.get('path') or []; got['show.path', ident, 'total'] = plain(sum(p.get('ms') or 0 for p in path))
            share = collections.Counter()
            for p in path: share[p.get('agent')] += p.get('ms') or 0
            if way == 'front': got['show.path', ident, 'by agent'] = plain(dict(share))
    for by in ('day', 'project', 'model', 'agent'):
        said, wrong = run(program, ['cost', '--by', by, *common], home); got['cost ' + by, '', 'answer'] = wrong or 'ok'
        named = kind if by == 'agent' else (lambda k: k)
        got['cost ' + by, '', 'keys'] = plain([named(it.get('key')) for it in said or []])
        for it in said or []: put('cost ' + by, named(it.get('key')), it, COST if way != 'odd' else COST[1:])
    if len(ids) > 1:
        said, wrong = run(program, ['compare', ids[0], ids[1], *common], home); got['compare', '', 'answer'] = wrong or len(said)
        for it in (said or [])[:1]:
            d = it.get('difference') or {}
            for f in ('elapsed_ms', 'working_ms', 'waiting_ms', 'rounds', 'agents', 'requests', 'tokens', 'cost_usd'): got['compare', 'difference', f] = plain(d.get(f, 'MISSING'))
    return got


def one(job):
    seed, way, programs = job; root = tempfile.mkdtemp(prefix='cruce-'); home = os.path.join(root, 'home'); os.makedirs(home)
    try:
        ids = sesiones.make(seed, root, way); return seed, {name: answers(p, root, ids, home, way) for name, p in programs}
    finally: shutil.rmtree(root, ignore_errors=True)


if __name__ == '__main__':
    args = sys.argv[1:]; way = 'front' if '--front' in args else 'plain' if '--plain' in args else 'odd'; args = [a for a in args if a not in ('--front', '--plain')]
    first, last = map(int, args[args.index('--seeds') + 1].split('-')) if '--seeds' in args else (1, 50)
    programs = [a.split('=', 1) for a in args if '=' in a]; names = [n for n, _ in programs]
    wrong = collections.defaultdict(lambda: collections.defaultdict(set)); split = collections.defaultdict(set); shown = {}
    alone = collections.defaultdict(set); clean = collections.Counter(); seeds = list(range(first, last + 1))
    with concurrent.futures.ProcessPoolExecutor() as pool:
        for seed, by in pool.map(one, [(s, way, programs) for s in seeds]):
            hit = set()
            for key in set().union(*by.values()):
                values = {n: by[n].get(key, 'ABSENT') for n in names}; count = collections.Counter(values.values())
                if len(count) == 1: continue
                top, many = count.most_common(1)[0]; field = f'{key[0]}: {key[2]}'
                if many * 2 <= len(names): split[field].add(seed); shown.setdefault(('split', field), (seed, key[1], values)); hit |= set(names); continue
                for n, v in values.items():
                    if v != top: wrong[field][n].add(seed); hit.add(n); shown.setdefault((n, field), (seed, key[1], {n: v, 'the others': top}))
            for n in names: clean[n] += n not in hit
    print(f'{len(seeds)} groups of sessions, {way}')
    print('as the most say, in everything:', ', '.join(f'{n} {clean[n]}' for n in names))
    print('\nfield' + ' ' * 34 + ''.join(f'{n:>9}' for n in names) + '    split')
    for field in sorted(set(wrong) | set(split), key=lambda f: -sum(len(s) for s in wrong[f].values()) - len(split[f])):
        print(f'{field:<39}' + ''.join(f'{len(wrong[field][n]) or "·":>9}' for n in names) + f'{len(split[field]) or "·":>9}')
    print('\none of each'); 
    for (who, field), (seed, thing, values) in sorted(shown.items(), key=lambda it: str(it[0])): print(f'- {who} · {field} · seed {seed} · {str(thing)[-40:]} · {str(values)[:420]}')
