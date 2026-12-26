"""Invented sessions of Claude Code, at random but always the same for a seed: sesiones.make(seed, folder)."""
import json, os, random, datetime, uuid

MODELS = ['claude-opus-5-6', 'claude-sonnet-5-6', 'claude-haiku-5-5', 'claude-new-9']  # the last one has no price
PRICES = '''[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-sonnet-5-6]
input = 3.0
output = 15.0
cache_read = 0.3
cache_write_5m = 3.75
cache_write_1h = 6.0

[claude-haiku-5-5]
input = 1.0
output = 5.0
cache_read = 0.1
cache_write_5m = 1.25
cache_write_1h = 2.0
'''
TOOLS = ['Bash', 'Read', 'Edit', 'Grep', 'Write', 'WebFetch']
KINDS = ['general-purpose', 'Explore', 'Plan', None]


def stamp(ms):
    t = datetime.datetime.fromtimestamp(ms // 1000, datetime.timezone.utc)
    return t.strftime('%Y-%m-%dT%H:%M:%S.') + f'{ms % 1000:03d}Z'


class Writer:
    """One file: an agent, with its lines in the order in which they were written."""
    def __init__(self, world, session, cwd, agent=None, effort='medium'):
        self.effort = effort; self.w, self.r, self.session, self.cwd, self.agent, self.lines = world, world.r, session, cwd, agent, []

    def line(self, kind, ms, **more):
        it = {'type': kind, 'uuid': self.w.id('u'), 'timestamp': stamp(ms), 'sessionId': self.session, 'cwd': self.cwd,
              'isSidechain': self.agent is not None, 'version': '2.1.358'}
        if self.agent: it['agentId'] = self.agent
        it.update(more); self.lines.append(json.dumps(it, ensure_ascii=False)); return it

    def noise(self, ms):
        r = self.r
        if r.random() < .25: self.lines.append(json.dumps({'type': r.choice(['queue-operation', 'mode', 'last-prompt', 'custom-title']), 'sessionId': self.session, 'text': 'secret words'}))
        if r.random() < .15: self.line('attachment', ms, attachment={'type': 'file', 'content': 'secret words'})
        if r.random() < .10: self.line('system', ms, subtype=r.choice(['turn_duration', 'informational', 'stop_hook_summary']), content='secret words')


class World:
    def __init__(self, seed, way='odd'):
        self.r, self.n, self.odd, self.behind = random.Random(seed), 0, way == 'odd', way != 'front'
        self.broken = 0

    def id(self, prefix):
        self.n += 1; return f'{prefix}_{self.n:06d}'

    def answer(self, w, ms, model, uses):
        """One answer of the model: one line for each block, all with the same id and usage. Returns when its last line is."""
        r = self.r; mid = self.id('msg'); five, hour = r.choice([0, r.randint(1, 5000)]), r.choice([0, r.randint(1, 9000)])
        usage = {'input_tokens': r.randint(1, 900), 'output_tokens': r.randint(1, 4000), 'cache_read_input_tokens': r.randint(0, 90000), 'cache_creation_input_tokens': five + hour}
        if r.random() < .85: usage['cache_creation'] = {'ephemeral_5m_input_tokens': five, 'ephemeral_1h_input_tokens': hour}
        blocks = [{'type': 'thinking', 'thinking': 'secret words'}] if r.random() < .5 else []
        if r.random() < .6 or not uses: blocks.append({'type': 'text', 'text': 'secret words'})
        blocks += uses
        for i, block in enumerate(blocks):
            if i: ms += r.randint(0, 1500)
            shown = dict(usage)
            if self.odd and i < len(blocks) - 1 and r.random() < .1: shown['output_tokens'] = max(1, usage['output_tokens'] // 2)
            w.line('assistant', ms, effort=w.effort, requestId=self.id('req'), message={'id': mid, 'type': 'message', 'role': 'assistant', 'model': model, 'content': [block],
                   'stop_reason': 'tool_use' if uses else 'end_turn', 'usage': shown})
        return ms

    def result(self, w, ms, ids, failed=False):
        content = [{'type': 'tool_result', 'tool_use_id': i, 'content': 'secret words', **({'is_error': True} if failed else {})} for i in ids]
        w.line('user', ms, message={'role': 'user', 'content': content}, toolUseResult={'stdout': 'secret words'})

    def work(self, w, ms, model, depth, folder, later):
        """What an agent does with one message. Returns when it ends. `later`: notices that will come, (ms, agent)."""
        r = self.r; ms += r.randint(200, 6000)
        for step in range(r.randint(1, 4)):
            w.noise(ms); what = r.random()
            if what < .55 or depth >= 2:                       # ordinary tools, one or several at once
                uses = [{'type': 'tool_use', 'id': self.id('toolu'), 'name': r.choice(TOOLS), 'input': {'command': 'secret words'}} for _ in range(r.choice([1, 1, 1, 2, 3]))]
                ms = self.answer(w, ms, model, uses); ids = [u['id'] for u in uses]
                if self.odd and r.random() < .06: ids = ids[:-1]     # one never ends
                if len(ids) > 1 and r.random() < .4:
                    end = ms + r.randint(10, 9000); self.result(w, end, ids, r.random() < .2); ms = end
                else:
                    ends = sorted(ms + r.randint(10, 20000) for _ in ids); r.shuffle(ids)
                    for i, end in zip(ids, ends): self.result(w, end, [i], r.random() < .2); ms = end
            else:                                              # agents, in front or behind
                behind = self.behind and r.random() < .5; many = r.choice([1, 1, 2, 3]); uses, born = [], []
                for _ in range(many):
                    use = self.id('toolu'); uses.append({'type': 'tool_use', 'id': use, 'name': 'Agent', 'input': {'prompt': 'secret words', 'run_in_background': behind}}); born.append(use)
                ms = self.answer(w, ms, model, uses); ends = []
                for use in born:
                    start = ms + r.randint(5, 400); agent, end = self.agent(w, start, depth + 1, folder, use); ends.append((end, use, agent))
                if behind:
                    self.result(w, ms + r.randint(400, 600), born); ms += 600
                    later += [(end + r.randint(5, 900), agent) for end, use, agent in ends]
                else:
                    for end, use, agent in sorted(ends): self.result(w, end + r.randint(1, 50), [use]); ms = end + 50
            ms += r.randint(100, 8000)
        return self.answer(w, ms, model, [])

    def agent(self, parent, ms, depth, folder, use):
        r = self.r; ident = 'a' + uuid.UUID(int=r.getrandbits(128)).hex[:16]; w = Writer(self, parent.session, parent.cwd, ident, r.choice(['low', 'medium', 'max']))
        model = r.choice(MODELS[:3]) if r.random() < .93 else MODELS[3]; later = []
        w.line('user', ms, message={'role': 'user', 'content': 'secret words'})
        end = self.work(w, ms, model, depth, folder, later)
        while later:                                           # its own agents behind: each notice wakes it up
            later.sort(); at, who = later.pop(0); at = max(at, end + 20)
            w.line('user', at, isMeta=True, promptSource='system', origin={'kind': 'task-notification'}, message={'role': 'user', 'content': 'secret words'}); end = self.work(w, at, model, 2, folder, later)
        first = end
        if self.behind and r.random() < .15:                   # somebody writes to it again
            at = end + r.randint(5000, 400000); w.line('user', at, isMeta=True, message={'role': 'user', 'content': 'The coordinator sent a message while you were working: secret words'})
            self.work(w, at, model, 2, folder, [])
        path = os.path.join(folder, 'subagents'); os.makedirs(path, exist_ok=True)
        open(os.path.join(path, f'agent-{ident}.jsonl'), 'w').write('\n'.join(w.lines) + '\n')
        meta = {'agentType': r.choice(KINDS), 'description': f'Job {self.id("d")}', 'toolUseId': use, 'spawnDepth': depth, 'model': model, 'effort': w.effort}
        if parent.agent: meta['parentAgentId'] = parent.agent
        if meta['agentType'] is None: del meta['agentType']
        if not (self.odd and r.random() < .05): json.dump(meta, open(os.path.join(path, f'agent-{ident}.meta.json'), 'w'))
        return ident, first

    def session(self, root, project, ms, copied=None):
        r = self.r; ident = str(uuid.UUID(int=r.getrandbits(128), version=4)); home = os.path.join(root, 'projects', '-home-ana-' + project.replace('/', '-')); os.makedirs(home, exist_ok=True)
        folder = os.path.join(home, ident); w = Writer(self, ident, '/home/ana/' + project); model = r.choice(MODELS) if r.random() < .3 else MODELS[0]
        for l in copied or []:
            try: w.lines.append(json.dumps({**json.loads(l), 'sessionId': ident}, ensure_ascii=False))
            except ValueError: w.lines.append(l)
        for _ in range(r.randint(1, 4)):
            if self.odd and r.random() < .2: w.line('user', ms, isMeta=True, message={'role': 'user', 'content': '<command-name>/model</command-name>'}); ms += 500
            w.line('user', ms, promptSource=r.choice(['typed', 'typed', 'queued', 'sdk']), message={'role': 'user', 'content': 'secret words' if r.random() < .8 else [{'type': 'text', 'text': 'secret words'}]})
            later = []; end = self.work(w, ms, model, 0, folder, later)
            while later:
                later.sort(); at, who = later.pop(0); at = max(at, end + 20)
                w.line('user', at, promptSource='system', origin={'kind': 'task-notification'}, message={'role': 'user', 'content': 'secret words'}); end = self.work(w, at, model, 2, folder, later)
            if self.odd and r.random() < .12: end += 300; w.line('assistant', end, isApiErrorMessage=True, message={'id': self.id('msg'), 'role': 'assistant', 'model': '<synthetic>', 'content': [{'type': 'text', 'text': 'API Error'}], 'usage': {'input_tokens': 0, 'output_tokens': 0}})
            if self.odd and r.random() < .12: w.line('user', end + 100, message={'role': 'user', 'content': [{'type': 'text', 'text': '[Request interrupted by user]'}]})
            if self.odd and r.random() < .12: w.line('system', end + 200, subtype='compact_boundary', compactMetadata={'trigger': 'auto'}); w.line('user', end + 210, isCompactSummary=True, isVisibleInTranscriptOnly=True, message={'role': 'user', 'content': 'secret words'})
            if self.odd and r.random() < .1: w.lines.append('{"type":"assistant","uuid":"u_cut","mess'); self.broken += 1
            ms = end + r.randint(3000, 3_000_000)
        text = '\n'.join(w.lines) + '\n'
        if self.odd and r.random() < .15: text += '{"type":"assistant","uuid":"u_half","timest'
        open(os.path.join(home, ident + '.jsonl'), 'w').write(text)
        return ident, w.lines, ms


def make(seed, root, way='odd'):
    """Writes the sessions under `root`/projects and the prices in `root`/prices.toml. Returns their ids."""
    world = World(seed, way); r = world.r; odd = world.odd; before = None; ms = 1_796_000_000_000 + r.randint(0, 5 * 86_400_000); ids = []; last = None
    os.makedirs(root, exist_ok=True); open(os.path.join(root, 'prices.toml'), 'w').write(PRICES)
    for _ in range(r.randint(1, 3)):
        project = r.choice(['shop', 'blog', 'team/app']); copied = None
        if odd and last and r.random() < .3: copied = last[:r.randint(1, len(last))]; project = before
        before = project
        ident, last, end = world.session(root, project, ms, copied); ids.append(ident); ms = end + r.randint(60_000, 90_000_000)
    return ids


if __name__ == '__main__':
    import sys
    print(make(int(sys.argv[1]), sys.argv[2]))
