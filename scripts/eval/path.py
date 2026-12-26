"""De quién dice cada programa que es cada rato, cuando no hay nada de fondo: la primera sesión en que no coinciden, entera."""
import json, os, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import sesiones, cruce
programs = [a.split('=', 1) for a in sys.argv[1:]]; best = None
for seed in range(1, 60):
    root = tempfile.mkdtemp(prefix='path-'); home = root + '/home'; os.makedirs(home)
    for ident in sesiones.make(seed, root, 'front'):
        said = {n: cruce.run(p, ['show', ident, '--from', root + '/projects', '--prices', root + '/prices.toml', '--json'], home)[0][0] for n, p in programs}
        share = {n: cruce.plain({a: sum(x['ms'] for x in s['path'] if x['agent'] == a) for a in {x['agent'] for x in s['path']}}) for n, s in said.items()}
        many = len(next(iter(said.values()))['by_agent'])
        if len(set(share.values())) > 1 and (best is None or many < best[0]): best = (many, seed, ident, said)
if not best: print('path: all say the same'); sys.exit()
many, seed, ident, said = best; print(f'path: seed {seed}, {ident}, {many} agents')
for a in next(iter(said.values()))['by_agent']: print('  agent', a['agent'], 'of', a['parent'], a['started'][11:], a['ended'][11:], a['stretches'])
for n, s in said.items(): print(n, [(x['agent'][:6], x['started'][11:], x['ms']) for x in s['path']][:40])
