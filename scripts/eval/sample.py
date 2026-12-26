"""What somebody sees: every command of one version over the same invented sessions, and pictures of its page.
sample.py PROGRAM FOLDER"""
import glob, json, os, random, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import sesiones
JOBS = ['Read the parser and say what breaks', 'Write the tests of the page', 'Review the pull request', 'Find who else uses this table', 'Measure the start on a slow phone', 'Draw the new empty state',
        'Check the prices against the official page', 'Move the settings to their own file', 'Try it with ten thousand rows', 'Look for words that nobody understands', 'Fix the test that fails on Mondays', 'Plan the migration',
        'Compare the three ways to cache it', 'Read the logs of last night', 'Write what is new for the changelog', 'Look at the page as somebody new']
program, out = sys.argv[1], os.path.abspath(sys.argv[2]); os.makedirs(out, exist_ok=True); root = os.path.join(out, 'data'); home = os.path.join(out, 'home'); os.makedirs(home, exist_ok=True)
# the first seeds that together have a large session, a small one and one with something broken
ids, r = [], random.Random(5)
for seed, way in ((11, 'plain'), (21, 'odd'), (14, 'front')): ids += sesiones.make(seed, root, way)
for path in sorted(glob.glob(root + '/projects/*/*/subagents/*.meta.json')):
    d = json.load(open(path)); d['description'] = r.choice(JOBS); json.dump(d, open(path, 'w'))
agents = lambda i: len(glob.glob(f'{root}/projects/*/{i}/subagents/*.jsonl'))
ids.sort(key=agents); large, middle, small = ids[-1], ids[len(ids) // 2], ids[0]
common = ['--from', root + '/projects', '--prices', root + '/prices.toml']; env = {**os.environ, 'HOME': home, 'TZ': 'Europe/Madrid', 'COLUMNS': '120', 'NO_COLOR': '1'}
said = open(os.path.join(out, 'commands.txt'), 'w')


def run(*args):
    p = subprocess.run([program, *args], env=env, capture_output=True, text=True, errors='replace', timeout=60)
    line = ' '.join(a if a != root + '/projects' else 'SESSIONS' for a in args).replace(root + '/prices.toml', 'PRICES').replace(out, 'OUT')
    said.write(f'\n$ cc-past {line}\n{p.stdout}' + (f'--- stderr\n{p.stderr}' if p.stderr else '') + f'--- ends with {p.returncode}\n'); return p


for args in (['--help'], ['list', '--help'], ['show', '--help'], ['cost', '--help'], ['page', '--help']): run(*args)
run('list', *common); run('list', *common, '--project', 'shop', '--limit', '2'); run('show', large[:8], *common); run('show', small, *common); run('show', middle, *common, '--no-names')
for by in ('day', 'project', 'model', 'agent'): run('cost', '--by', by, *common)
run('compare', small, large, *common); run('page', large, '--out', out + '/page.html', *common); run('page', small, '--out', out + '/small.html', *common); run('page', large, '--out', out + '/no-names.html', '--no-names', *common)
run('list', '--from', root + '/projects'); run('list'); run('show', 'nobody', *common); run('show', *common); run('cost', '--by', 'week', *common); run('list', '--since', 'yesterday-ish', *common); run('list', '--from', '/nowhere')
run('page', large, *common); run('list', '--project', 'nobody', *common); said.close()
from playwright.sync_api import sync_playwright
with sync_playwright() as p:
    b = p.chromium.launch(channel='chrome')
    for name, page, wide, scheme, js in (('page-wide-light', 'page', 1280, 'light', True), ('page-wide-dark', 'page', 1280, 'dark', True), ('page-phone-light', 'page', 390, 'light', True), ('page-phone-dark', 'page', 390, 'dark', False), ('small-wide-light', 'small', 1280, 'light', False)):
        if not os.path.exists(f'{out}/{page}.html'): continue
        c = b.new_context(viewport={'width': wide, 'height': 900}, color_scheme=scheme, java_script_enabled=js, device_scale_factor=1); t = c.new_page(); t.goto(f'file://{out}/{page}.html'); t.wait_for_timeout(300)
        t.screenshot(path=f'{out}/{name}.png', full_page=True, timeout=30000); t.screenshot(path=f'{out}/{name}-first.png'); c.close()
    b.close()
print('large', large, agents(large), 'middle', middle, agents(middle), 'small', small, agents(small)); print(sorted(os.listdir(out)))
