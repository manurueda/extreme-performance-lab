"""Breaks one rule after another on purpose, and says which tests notice. `BROKEN=n` breaks the rule n."""
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import time

RULES = {
    1: 'of two messages in a row, the stretch begins with the first', 2: 'an answer does not end what was going on', 3: 'stopping it does not end what was going on',
    4: 'stopping it closes the stretch', 5: 'only what the person writes waits for the stretch before', 6: 'a stretch ends in its last line, also if the clock went back',
    7: 'if nobody worked, only the main agent said something', 8: 'a message of another session is a round', 9: 'the last round may end before it begins',
    10: 'a moment on the border is of the round before', 11: 'a round may begin before the one before it',
    12: 'at once: nobody, if it took no time', 13: 'at once: what begins goes before what ends',
    14: 'tools: one without a result can have failed', 15: 'tools: the longest is the last one', 16: 'tools: calls do not count for the order', 17: 'tools: names backwards',
    20: 'path: margin of 0.5 s', 21: 'path: margin of 1.4 s', 22: 'path: 1 way in for each stretch', 23: 'path: no limit', 24: 'path: 4 ways in for each stretch',
    25: 'path: what is left can begin before its beginning', 26: 'path: waits also for one that ended where it begins', 27: 'path: waited for, whenever the call was',
    28: 'path: one that ends as soon as it is launched was waited for', 29: 'path: one sent to the background was not waited for', 30: 'path: one sent to the background was waited for to its end',
    31: 'path: the id of the parent goes before the call', 32: 'path: a parent without a file is nobody', 33: 'path: the stretch before, also if it began at once',
    34: 'path: a message in the middle of its work began it', 35: 'path: after a notice, only its children', 36: 'path: after a notice, only itself',
    37: 'path: an order of another agent has a margin too', 38: 'path: nobody has a margin', 39: 'path: whoever launched it, only if it went on', 40: 'path: whoever asked, also if it had ended',
    41: 'path: that it was waited for does not count', 42: 'path: that an agent asked does not count', 43: 'path: whoever began at that moment launched it',
    44: 'path: one that took no time told', 45: 'path: if the last one took no time, nobody told', 46: 'path: of two that end at once, time does not count', 47: 'path: of two that end at once, the last agent',
    48: 'path: of two that go on until the same moment, the last to begin', 49: 'background: by its last stretch', 50: 'background: without a result, yes',
    53: 'path: the person wrote because of the last answer, whenever it was (what I propose)', 55: 'path: anybody is like a notice',
    60: 'days: what took no time does not count', 61: 'days: the last line does not count', 63: 'days: every day begins at 00:00', 64: 'days: a day before 1970 that the zone cannot tell never ends',
    65: 'days: the end of a period is inside',
    71: 'names: a model of any region', 72: 'names: a tool with a capital is of Claude Code', 73: 'names: one of MCP is just another one', 74: 'names: a session keeps its name',
    75: 'names: whoever launched it keeps its name', 76: 'names: the agent of a file that says a name keeps its own', 77: 'names: the models of an agent keep theirs', 78: 'names: those of a round too',
    79: 'names: and the files of a group', 80: 'names: one without a file can have the number of another one',
}


def programs():
    out = subprocess.run(['cargo', '--config', '.github/cargo.toml', 'test', '-p', 'cc-past', '--locked', '--no-run', '--message-format=json',
                          '--test', 'times', '--test', 'path', '--test', 'names'], capture_output=True, text=True, check=True).stdout
    found = [json.loads(line) for line in out.splitlines() if line.startswith('{')]
    return [one['executable'] for one in found if one.get('executable') and one.get('profile', {}).get('test')]


def noticed(n, all, turn=0):
    env = {**os.environ, 'BROKEN': str(n), 'PROPTEST_DISABLE_FAILURE_PERSISTENCE': '1', 'PROPTEST_MAX_SHRINK_ITERS': '30', 'NO_COLOR': '1'}
    said = []
    for program in all:
        try:
            # One that never ends would take all the memory of the machine first.
            out = subprocess.run(['bash', '-c', 'ulimit -v 4000000; exec "$0" "$@"', program, '--test-threads', '2'], env=env, capture_output=True, text=True, timeout=120, cwd='crates/cc-past')
        except subprocess.TimeoutExpired:
            said.append('(it does not end)')
            continue
        said += re.findall(r'^test (\S+) \.\.\. FAILED', out.stdout, re.M)
        if out.returncode and not re.search(r'FAILED', out.stdout):
            said.append(f'(ends with {out.returncode})')
    return said


def main():
    begin, limit = time.time(), float(sys.argv[1]) * 60
    all = programs()
    print(len(all), 'programs of tests', flush=True)
    print('as it is:', noticed(0, all) or 'everything passes', f'in {time.time() - begin:.0f} s', flush=True)
    # Their own simulation, with a person who takes three seconds to answer in the place of 0.3.
    print('with all that I propose:', noticed(90, all), flush=True)
    for n, what in ((0, 'as it is'), (53, 'and what the person writes comes from the last answer'), (90, 'and all that I propose')):
        os.environ['NEXT'] = '3000'
        print(f'the person takes 3 s, {what}:', [noticed(n, [one for one in all if '/path-' in one]) for _ in range(3)], flush=True)
    del os.environ['NEXT']
    quiet = []
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        waiting = {n: pool.submit(lambda n=n: None if time.time() - begin > limit else noticed(n, all)) for n in RULES}
        for n, one in waiting.items():
            tests = one.result()
            if tests is None:
                print(f'{n:3} {RULES[n]}: there was no time', flush=True)
            elif tests:
                print(f'{n:3} {RULES[n]}: {len(tests)}: {", ".join(tests[:4])}', flush=True)
            else:
                quiet.append(n)
                print(f'{n:3} {RULES[n]}: NOBODY NOTICES', flush=True)
        # A random test can have been lucky.
        again = {(n, turn): pool.submit(lambda n=n: None if time.time() - begin > limit else noticed(n, all)) for n in quiet for turn in (1, 2)}
        for n in quiet:
            print(f'again {n:3}: {[again[n, turn].result() for turn in (1, 2)]}', flush=True)


main()
