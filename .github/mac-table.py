"""Writes the tables of a page about what the programs said on a Mac, between its marks. It copies and works nothing out.

    mac-table.py README LOOK...

A LOOK is a folder with what `mac-look.sh` left. One that asked only some of the questions fills only their tables, and
the others stay as they were.
"""

import json
import pathlib
import re
import statistics
import sys

page = pathlib.Path(sys.argv[1])
looks = [pathlib.Path(one) for one in sys.argv[2:]]
UNITS = {'ms': 1.0, 's': 1000.0, 'B': 1, 'KB': 1e3, 'MB': 1e6, 'GB': 1e9, 'KiB': 2**10, 'MiB': 2**20, 'GiB': 2**30}

def say(unit, value):
    if unit in ('bytes', 'bytes_per_second'):
        end = '/s' if unit == 'bytes_per_second' else ''
        for name in ('B', 'KiB', 'MiB', 'GiB'):
            if abs(value) < 1023.5:
                return f'{value:.3g} {name}{end}'
            value /= 1024
    if unit == 'ms':
        return f'{value / 1000:.3g} s' if value >= 999.5 else f'{value:.3g} ms'
    if unit == 'ratio':
        return f'{value * 100:.3g}%'
    return f'{value:,.0f}'

def lines(look):
    for name in sorted(look.glob('*.txt')):
        for line in name.read_text(errors='replace').splitlines():
            if line.startswith('{"v":1'):
                yield json.loads(line)

def words(look, name):
    """What cc-term says in words, as {(probe, its labels): {metric: text}}."""
    path, found, at = look / f'{name}.txt', {}, None
    for line in path.read_text(errors='replace').splitlines() if path.exists() else []:
        if line.startswith('term.'):
            parts = re.split(r'\s{2,}', line.strip())
            at = found.setdefault((parts[0], tuple(parts[1:])), {})
        elif at is not None and (hit := re.match(r'^\s{4}([a-z_0-9]+)\s{2,}([\d.,]+)\s?([A-Za-z]*(?:/s)?)', line)):
            value, unit = float(hit[2].replace(',', '')), hit[3]
            per_second = unit.endswith('/s')
            unit = unit.removesuffix('/s')
            kind = 'ms' if unit in ('ms', 's') else 'bytes_per_second' if per_second else 'bytes'
            at[hit[1]] = say(kind, value * UNITS[unit]) if unit in UNITS else f'{value:g}'
    return found

def measured(look, probe, metric, **labels):
    for one in lines(look):
        if one['probe'] == probe and all(one['labels'].get(key) == value for key, value in labels.items()):
            if metric in one['metrics']:
                data = one['metrics'][metric]
                return say(data['unit'], statistics.median(data['samples']))
            if one.get('failures'):
                return ', '.join(one['failures'])
    return None

def said(look, name, probe, metric, *labels):
    for (which, has), metrics in words(look, name).items():
        if which == probe and all(label in has for label in labels):
            return metrics.get(metric)
    return None

def table(head, rows):
    out = ['| ' + ' | '.join(head) + ' |', '|---|' + '---:|' * (len(head) - 1)]
    out += ['| ' + ' | '.join(value or 'not asked' for value in row) + ' |' for row in rows]
    return '\n'.join(out)

names = {'rio': 'Rio', 'ghostty': 'Ghostty', 'alacritty': 'Alacritty', 'tern': 'Tern', 'tern-stencil': "Stencil's Tern", 'apple-terminal': 'Terminal of Apple', 'zellij': 'Zellij'}
versions = {}
# Those that were asked everything, and those that were asked about every terminal.
whole = [look for look in looks if (look / 'inventory.txt').exists()]
asked = [look for look in looks if (look / 'terminals.txt').exists()]
for look in asked:
    for (probe, has) in words(look, 'terminals'):
        if probe == 'term.terminals':
            labels = dict(label.split('=', 1) for label in has)
            versions[labels['terminal']] = labels['version']
rows = []
for one in sorted(versions, key=lambda one: list(names).index(one)):
    def all_of(metric, probe='term.terminals', *more):
        return ' · '.join(said(look, 'terminals', probe, metric, f'terminal={one}', *more) or '–' for look in asked)
    rows.append([f'{names[one]} {versions[one]}', all_of('drain_ms'), all_of('start_ms'), all_of('memory_after_bytes'),
                 all_of('round_trip_ms', 'term.terminals.latency', 'load=idle', 'question=dsr')])
terminals = table(['Terminal', '5 MB of output read', 'Until its window reads', 'Memory after that', 'A question answered'], rows)

rows = []
def row(what, get):
    rows.append([what, *[get(look) for look in whole]])
clone = lambda way, metric: lambda look: measured(look, 'disk.clone', metric, way=way)
row('A clone of a repository on APFS', clone('clone', 'wall_ms'))
row('A copy of it', clone('copy', 'wall_ms'))
row('A worktree of Git', clone('worktree', 'wall_ms'))
row('A worktree with one folder', clone('worktree_sparse', 'wall_ms'))
for many in ('1', '2', '4'):
    row(f'{many} worktree{"s at once" if many != "1" else " with its first `git status`"}', lambda look: measured(look, 'disk.worktree', 'whole_ms', at_once=many))
write = lambda sync: lambda look: measured(look, 'disk.io', 'latency_ms_p50', does='write', order='random', block='4096', depth='1', sync=sync)
row('4 KiB written, without asking for more', write('none'))
row('The same with `fsync`', write('fsync'))
row('The same with `F_FULLFSYNC`', write('full_fsync'))
row('New files that Spotlight has after 20 s, of 3,000', lambda look: measured(look, 'disk.search', 'indexed_files'))
priority = lambda kind, load: lambda look: measured(look, 'host.qos', 'work_ms', **{'class': kind, 'load': load})
row('The same work with the default priority, at rest', priority('default', 'idle'))
row('With `background`, at rest', priority('background', 'idle'))
row('With `taskpolicy -b`, at rest', priority('taskpolicy-background', 'idle'))
row('With the default priority, all processors busy', priority('default', 'busy'))
row('With `background`, all processors busy', priority('background', 'busy'))
row('Speed that is left after 45 s of work', lambda look: measured(look, 'host.sustained', 'speed_kept_ratio'))
search = lambda way: lambda look: measured(look, 'host.gpu', 'searched_bytes_per_s', way=way, bytes='268435456')
row('256 MiB searched by all processors', search('cpu-all'))
row('By one', search('cpu-one'))
row('By the graphics processor', search('gpu'))
row('By the graphics processor, with the copy to it', search('gpu-with-copy'))
mux = lambda which: lambda look: said(look, 'mux', 'term.mux', 'drain_ms', which, 'session=seen')
row('5 MB of output without a multiplexer', mux('mux=none'))
row('Through Zellij', mux('mux=zellij'))
row('Through tmux', mux('mux=tmux'))
for recording, what in (('spinner', 'An animation'), ('session', 'A whole session'), ('diff', 'A long diff')):
    render = lambda way: lambda look: said(look, 'render', 'term.render', 'total_ms', f'recording={recording}', f'way={way}')
    row(f'{what}, as it comes', render('pass'))
    row(f'{what}, through our renderer', render('render'))
shell = lambda which: lambda look: said(look, 'shells', 'term.shells', 'wall_ms', f'shell={which}')
for which, what in (('no shell', 'A program without a shell'), ('dash -c true', 'With dash'), ('bash -c true', 'With bash'), ('zsh -c true', 'With zsh'), ('fish -c true', 'With fish'), ('nu -c ignore', 'With nushell')):
    row(what, shell(which))
row('100 terminals of ours at once, until all are ready', lambda look: said(look, 'scale', 'term.scale', 'ready_ms', 'terminals=100'))
row('To github.com and back', lambda look: measured(look, 'net.path', 'rtt_ms'))
row('A new TLS connection to index.crates.io', lambda look: measured(look, 'net.tls', 'handshake_ms', handshake='full', host='index.crates.io'))
row('The same with a ticket of before', lambda look: measured(look, 'net.tls', 'handshake_ms', handshake='resumed', host='index.crates.io'))
rest = table(['What', 'First', 'Second', 'Third', 'Fourth'][:len(whole) + 1], rows if whole else [])

def last(name):
    """The last look that was asked this."""
    return next((look for look in reversed(looks) if (look / f'{name}.txt').exists()), looks[-1])


def there(look, name, probe):
    """The terminals that said something of this, in our order."""
    all_of_them = {dict(label.split('=', 1) for label in has).get('terminal') for which, has in words(look, name) if which == probe}
    return [one for one in names if one in all_of_them]


look, rows = last('terminals-ways'), []
for one in there(look, 'terminals-ways', 'term.terminals'):
    of = lambda way, metric: said(look, 'terminals-ways', 'term.terminals', metric, f'terminal={one}', f'way={way}')
    rows.append([names[one], of('pass', 'drain_ms'), of('render', 'drain_ms'), of('pass', 'cpu_ms'), of('render', 'cpu_ms'), of('render', 'renderer_cpu_ms')])
ways = table(['Terminal', '5 MB as it comes', 'Through our renderer', 'Processor of the terminal, as it comes', 'Through our renderer', 'Processor of our renderer'], rows)

look, rows = last('windows'), []
for one in there(look, 'windows', 'term.windows'):
    levels = sorted({int(dict(label.split('=', 1) for label in has)['windows']) for which, has in words(look, 'windows') if f'terminal={one}' in has})
    for count in levels:
        of = lambda metric, no='–': said(look, 'windows', 'term.windows', metric, f'terminal={one}', f'windows={count}') or no
        rows.append([f'{names[one]}, {count}', of('all_ready_ms', 'it was too much'), of('all_throughput_bytes_per_s'), of('round_trip_ms'), of('memory_after_bytes'), of('terminal_processes')])
windows = table(['Terminal and windows', 'Until all are there', 'All together read, for each second', 'A question answered meanwhile', 'Memory of all', 'Processes'], rows)

look, rows = last('keys'), []
for one in there(look, 'keys', 'term.keys'):
    of = lambda load: said(look, 'keys', 'term.keys', 'key_ms', f'terminal={one}', f'load={load}')
    rows.append([names[one], of('idle'), of('busy')])
keys = table(['Terminal', 'A key, at rest', 'While it reads'], rows)

look, rows = last('terminals-seen'), []
for one in there(look, 'terminals-seen', 'term.terminals'):
    def both(metric, probe='term.terminals', *more):
        of = lambda seen, *what: said(look, 'terminals-seen', *what, f'terminal={one}', f'seen={seen}')
        has = lambda seen: of(seen, probe, metric, *more) or ('–' if of(seen, 'term.terminals', 'drain_ms') else 'it failed')
        return [has('front'), has('hidden')]
    rows.append([names[one], *both('drain_ms'), *both('cpu_ms'), *both('round_trip_ms', 'term.terminals.latency', 'load=idle', 'question=dsr')])
seen = table(['Terminal', '5 MB read, in front', 'Hidden', 'Processor, in front', 'Hidden', 'A question answered, in front', 'Hidden'], rows)

look, rows = last('whole-task-runs'), []
path = look / 'whole-task-runs.txt'
for run in [json.loads(line) for line in path.read_text().splitlines() if line.startswith('{"arm"')] if path.exists() else []:
    without = 'unknown' if run['terminal'] else 'nothing draws it'
    known = lambda key, unit: say(unit, run[key]['known']) if (run[key] or {}).get('known') is not None else without
    which = run['terminal'] and f"{names.get(run['terminal']['name'], run['terminal']['name'])} {run['terminal']['version']}"
    # Whoever was not accepted has no time.
    time = run['outcome']['is'] if run['tvc_ms'] is None else say('ms', run['tvc_ms'])
    rows.append([which or 'A terminal of ours', time, known('cpu', 'ms'), known('memory', 'bytes')])
whole_task = table(['Where', 'The whole task', 'Processor of the terminal', 'Its memory'], sorted(rows, key=lambda row: row[0].lower()))

text = page.read_text()
for name, new in (('terminals', terminals), ('ways', ways), ('windows', windows), ('keys', keys), ('seen', seen), ('whole-task', whole_task), ('rest', rest)):
    # Only its head: nobody was asked.
    if new.count('\n') < 2:
        continue
    text, count = re.subn(rf'(<!-- {name} -->\n).*?(\n<!-- /{name} -->)', lambda hit: hit[1] + new + hit[2], text, flags=re.S)
    assert count == 1, name
page.write_text(text)
