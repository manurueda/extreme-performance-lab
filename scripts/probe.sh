set -uo pipefail
work="$(mktemp -d)"
python3 - "$work" <<'P'
import json, os, sys
from datetime import datetime, timezone
root = sys.argv[1]
def at(s): return datetime.fromtimestamp(1796119200+s, timezone.utc).strftime('%Y-%m-%dT%H:%M:%S.')+'%03dZ' % (int(round(s*1000))%1000)
n=[0]
def line(kind, s, **more):
    n[0]+=1; return {**dict(type=kind, uuid='u%d'%n[0], timestamp=at(s), sessionId='s', cwd='/home/ana/big'), **more}
def says(s, i, *blocks): return line('assistant', s, message=dict(id=i, role='assistant', model='claude-opus-5-6', content=list(blocks) or [dict(type='text', text='x'*900)], usage=dict(input_tokens=1, output_tokens=2)))
def result(s, *calls, text=None): return line('user', s, message=dict(role='user', content=[dict(type='tool_result', tool_use_id=c, content='y'*900) for c in calls]+([dict(type='text', text=text)] if text else [])))
def put(p, ls):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p,'w') as f:
        for l in ls: f.write(json.dumps(l)+'\n')
main=[line('user', 0, promptSource='typed', message=dict(role='user', content='go'))]
for i in range(80000):
    c='t%d'%i; main += [says(1+i, 'm%d'%i, dict(type='tool_use', id=c, name='Bash', input={'command':'x'*700})), result(1.5+i, c)]
calls=['a%d'%i for i in range(150)]
ask=says(80010, 'ask', *[dict(type='tool_use', id=c, name='Agent', input={}) for c in calls])
main += [ask]+[result(80010.1, c) for c in calls]+[says(80020, 'end')]
base=root+'/p/-home-ana-big/big'
put(base+'.jsonl', main)
for i, c in enumerate(calls):
    put(base+'/subagents/agent-%d.jsonl'%i, [{**ask,'uuid':'z%d'%i}, result(80010.05, *calls, text='task'), says(80100+i, 'f%d'%i)])
    json.dump(dict(agentType='fork', toolUseId=c, spawnDepth=1), open(base+'/subagents/agent-%d.meta.json'%i,'w'))
P
cargo --config .github/cargo.toml build --release -p cc-past --locked 2>&1 | tail -1
du -sm "$work/p"
for what in "list" "show big --json"; do /usr/bin/time -f "$what: %e s %M KB" ./target/release/cc-past $what --from "$work/p" --prices crates/cc-past/prices.toml | cut -c1-300; done
