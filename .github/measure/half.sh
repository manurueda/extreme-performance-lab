#!/usr/bin/env bash
# Makes two machines of this one, for whoever has to measure what another machine gives and has only one. What runs with
# `taskset -c "$HALF"` is of the first, and on the other processors there is a server of SSH that LAB calls `half`. What
# goes from one to the other goes as through a cable of 1 Gbit/s, and needs half a millisecond to go and come back.
#
#   half.sh LAB
#
# They still share the memory, the disk and what the system has read, so it says more than a real machine would.
set -euo pipefail
lab="${1:?which lab}"
at="$(mktemp -d)"

# Two threads of one core take from each other, so they are of the same half.
all="$(lscpu --parse=CPU,CORE | grep -v '^#' | sort -t, -k2,2n -k1,1n | cut -d, -f1)"
many="$(wc -l <<< "$all")"
[ "$many" -ge 4 ] || { echo "with $many processors there are no two halves" >&2; exit 1; }
ours="$(head -n $((many / 2)) <<< "$all" | paste -sd,)" theirs="$(tail -n +$((many / 2 + 1)) <<< "$all" | paste -sd,)"
lscpu --extended=CPU,CORE
echo "HALF=$ours" | tee -a "${GITHUB_ENV:-/dev/null}"

sudo modprobe sch_netem 2> /dev/null ||
  { sudo apt-get install -y -qq "linux-modules-extra-$(uname -r)" > /dev/null; sudo modprobe sch_netem; }
sudo tc qdisc add dev lo root netem delay 250us rate 1gbit limit 100000
ping -c 10 -i 0.2 -q 127.0.0.1 | tail -1

for key in server user; do ssh-keygen -q -t ed25519 -N '' -C "$key" -f "$at/$key"; done
printf '%s\n' 'Port 2222' 'ListenAddress 127.0.0.1' "HostKey $at/server" "AuthorizedKeysFile $at/user.pub" 'PidFile none' \
  'StrictModes no' 'UsePAM no' 'PasswordAuthentication no' 'KbdInteractiveAuthentication no' > "$at/config"
taskset -c "$theirs" setsid nohup /usr/sbin/sshd -D -e -f "$at/config" < /dev/null > /dev/null 2> "$at/log" &
echo "[127.0.0.1]:2222 $(cat "$at/server.pub")" > "$at/known"
cat > "$lab/hosts.toml" <<TOML
[host.half]
address = "127.0.0.1"
port = 2222
identity = "$at/user"
known_hosts = "$at/known"
folder = "$at/kept"
path = ["${CARGO_HOME:-$HOME/.cargo}/bin"]
env = { CARGO_HOME = "${CARGO_HOME:-$HOME/.cargo}", RUSTUP_HOME = "${RUSTUP_HOME:-$HOME/.rustup}" }
TOML
for _ in $(seq 100); do
  (exec 3<> /dev/tcp/127.0.0.1/2222) 2> /dev/null && exit 0
  sleep 0.1
done
cat "$at/log" >&2
exit 1
