#!/usr/bin/env bash
# Asks the programs what only a Mac can answer, and leaves every answer in a file for a person to look at. A program that
# fails is said, and the rest goes on.
#
#   mac-look.sh OUT            everything
#   mac-look.sh OUT NAME...    only the questions with these names
set -uo pipefail
out="${1:?where to}"
shift
only=" $* "
mkdir -p "$out"

ask() { # NAME SECONDS COMMAND...
  local name="$1" limit="$2" began=$SECONDS code
  shift 2
  [[ "$only" == "  " || "$only" == *" $name "* ]] || return 0
  echo "::group::$name: $*"
  # macOS has no `timeout`, and an alarm goes on when another program takes the place of this one.
  perl -e 'alarm shift; exec @ARGV or die "$ARGV[0]: $!\n"' "$limit" "$@" > "$out/$name.txt" 2> "$out/$name.err.txt"
  code=$?
  head -c 7000 "$out/$name.txt"
  echo
  head -c 3000 "$out/$name.err.txt"
  echo "::endgroup::"
  echo "$name ended with $code after $((SECONDS - began)) s" | tee -a "$out/summary.txt"
}

mkdir -p "$HOME/look"
repository="$HOME/look/repository"
git clone --quiet --no-local . "$repository"

# The machine.
ask sample 30 cc-host sample
ask environment 60 cc-host environment --tools rustc,cargo,git,node,zsh,tmux
ask inventory 120 cc-host inventory
ask audit-machine 120 cc-audit machine
ask audit-claude 60 cc-audit claude --project .
ask how 30 cc-net how
ask gpu 300 cc-host probe gpu
ask neural 600 cc-host probe neural
ask qos 300 cc-host probe qos
ask sustained 120 cc-host probe sustained --seconds 45
ask memory 300 cc-host probe memory
# A command of some seconds, with each of the profilers that a Mac can have.
for one in sample samply xctrace; do
  ask "deep-$one" 300 cc-host probe deep --with "$one" --out "$HOME/look/$one" -- \
    cc-host probe work --units 100000 --class default
  { ls -la "$HOME/look/$one"; head -60 "$HOME/look/$one/sample.txt"; } >> "$out/deep-$one.txt" 2> /dev/null
done

# The disk.
ask io 300 cc-disk probe io "$HOME/look" --size 256m --rounds 5
ask clone 600 cc-disk probe clone "$repository" --rounds 5
ask worktrees 600 cc-disk probe worktree "$repository" --at-once 1,2,4 --rounds 5
ask search 180 cc-disk probe search "$HOME/look" --files 3000 --watch 20s
cp -cR "$repository" "$HOME/look/clone"
ask space 60 cc-disk space "$repository" "$HOME/look/clone"

# The network, that here is the one of a data centre.
ask path 180 cc-net probe path github.com --rounds 100 --every 100ms
ask route 180 cc-net probe route github.com --rounds 3
ask tls 120 cc-net probe tls github.com
ask tls-crates 120 cc-net probe tls index.crates.io

# Shells, multiplexers and terminals.
ask shells 300 cc-term probe shells
ask shells-interactive 300 cc-term probe shells --interactive --rounds 20
ask mux 600 cc-term probe mux --rounds 3
ask scale 600 cc-term probe scale --until 100 --seconds 5
ask render 300 cc-term probe render
ask terminals-here 60 cc-term probe terminals
# What is on the screen while they are there, to see that each one draws and that nothing asks a question.
(for shot in 1 2 3 4 5 6 7 8 9 10 11 12; do sleep 7; screencapture -x -t jpg "$out/screen-$(printf %02d "$shot").jpg" 2> /dev/null; done) &
shots=$!
ask terminals 1500 cc-term probe terminals --open-windows --rounds 3
# Somebody opens their Tern of Stencil while ours is measured, and it has to be there when ours has gone. Ours are those
# that were told something of a folder of ours.
somebody_opens_theirs() {
  local app=/Applications/Tern.app probe before left=0
  theirs() { pgrep -fl "^$app" | grep -v /cc-term- | cut -d' ' -f1; }
  cc-term probe terminals --open-windows --only tern-stencil --rounds 1 & probe=$!
  until pgrep -f "^$app.*/cc-term-" > /dev/null; do kill -0 "$probe" || return 3; sleep 0.1; done
  /usr/bin/open -n "$app"
  sleep 3
  before="$(theirs)"
  echo "while ours is there, theirs are: ${before:-none}"
  ps -Ao pid,ppid,command | grep -E "$app|cc-term inside" | grep -v grep
  wait "$probe"
  echo "when ours has ended with $?:"
  pgrep -fl "^$app"
  echo "a link to it in the home: $(find ~/bin ~/.local/bin -name tern 2> /dev/null || true)"
  find ~/Library/Logs -ipath '*tern*' -type f -exec tail -n 25 {} + 2> /dev/null | cut -c1-300
  for one in $before; do if kill -0 "$one"; then kill "$one"; else left=1; fi; done
  # What stays behind of theirs would keep ours closed in the questions that come later.
  sleep 2
  pkill -f "^$app"
  [ -n "$before" ] && [ "$left" = 0 ]
}
export -f somebody_opens_theirs
ask tern-of-its-owner 300 bash -c somebody_opens_theirs
# Whoever is killed leaves a copy of the Terminal of Apple, and the next one takes it away.
one_is_killed() {
  local probe
  left() { find ~/Library/Preferences ~/Library/Saved\ Application\ State -maxdepth 1 -name 'cc-term.bench.*'; pgrep -fl Bench.app/; }
  cc-term probe terminals --open-windows --only apple-terminal --rounds 1 & probe=$!
  until pgrep -f Bench.app/Contents/MacOS > /dev/null; do kill -0 "$probe" || return 3; sleep 0.1; done
  sleep 2
  kill -9 "$probe"
  wait "$probe"
  sleep 2
  echo "left by the one who was killed:"
  left
  cc-term probe terminals --open-windows --only apple-terminal --rounds 1 || return 4
  echo "left after the next one:"
  [ -z "$(left | tee /dev/stderr)" ]
}
export -f one_is_killed
ask one-is-killed 300 bash -c one_is_killed
# Our renderer in a real window, several windows at once, and a key.
ask terminals-ways 300 cc-term probe terminals --open-windows --only ghostty,apple-terminal --ways pass,render --rounds 2
# Whether an application really hides, and who is in front. Whoever asks for `terminals` asks for this too.
[[ "$only" == *" terminals "* ]] && only+="terminals-seen "
ask terminals-seen 600 cc-term probe terminals --open-windows --seen front,hidden --rounds 1
kill "$shots" 2> /dev/null
wait "$shots" 2> /dev/null
(for shot in $(seq -w 1 30); do sleep 9; screencapture -x -t jpg "$out/windows-$shot.jpg" 2> /dev/null; done) &
shots=$!
ask windows 1800 cc-term probe terminals --open-windows --windows 1,5,10 --rounds 1
ask keys 300 cc-term probe keys --open-windows --only ghostty,alacritty,apple-terminal --rounds 1 --times 30
kill "$shots" 2> /dev/null
wait "$shots" 2> /dev/null
# The real Claude Code with a task of nothing and our provider, once in each terminal and multiplexer that is here:
# EXP-P25 as it is written, but once and with all of its arms. Without a login and without a cent.
if [[ -n "${CC_LOOK_CLAUDE:-}" && ("$only" == "  " || "$only" == *" whole-task "*) ]]; then
  mkdir -p "$HOME/look/pieces"
  cp -R pieces/. "$HOME/look/pieces"
  rm -rf "$HOME/look/pieces/data"
  sed -e 's/^blocks = .*/blocks = 1/' -e 's/^warmup = .*/warmup = 0/' -e '/^if_asked = true$/d' \
    pieces/experiments/EXP-P25.toml > "$HOME/look/pieces/experiments/EXP-P25.toml"
  (for shot in $(seq -w 1 30); do sleep 5; screencapture -x -t jpg "$out/whole-task-$shot.jpg" 2> /dev/null; done) &
  shots=$!
  PATH="$CC_LOOK_CLAUDE:$PATH" ask whole-task 1500 cc-bench --lab "$HOME/look/pieces" --json run EXP-P25
  kill "$shots" 2> /dev/null
  wait "$shots" 2> /dev/null
  # What each run ended with, its metrics, and what was said of its window.
  for run in "$HOME/look/pieces/data/runs"/*/; do
    [ -f "$run/run.json" ] || continue
    jq -c '{arm, outcome, tvc_ms, terminal: .environment.claude.terminal, cpu: .metrics.terminal_cpu_ms,
      memory: .metrics.terminal_memory_bytes, problems}' "$run/run.json"
    grep '"kind":"note"' "$run/events.jsonl"
  done | tee "$out/whole-task-runs.txt"
  # What only the processes of a Mac say: who used what, in which kind of core, and the memory that is compressed.
  jq -c '.metrics | with_entries(select(.key | test("^(itself|compilers|mcp|others)_|^cpu_|compressed|page_faults")))' \
    "$HOME/look/pieces/data/runs"/*/run.json | head -3 | tee "$out/whole-task-programs.txt"
  cc-report --lab "$HOME/look/pieces" run last | head -120 | tee -a "$out/whole-task-programs.txt"
fi
ps -Ao pid,ppid,etime,command | grep -E 'Bench.app|Tern.app|cc-term|cc-host|cc-bench|tmux|zellij' | grep -v grep > "$out/left-behind.txt"
rm -rf "$HOME/look"
echo
cat "$out/summary.txt"
