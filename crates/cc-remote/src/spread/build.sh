# Makes one target on another machine. $1 is the name of the folder that is kept there for this workspace, $2 and $3 are
# the workspace and the target folder of whoever asks, and the rest is for Cargo. `run.sh` starts it in runs/ID/work.
unset CDPATH
LC_ALL=C
export LC_ALL
O=$(pwd)/out
M=$(pwd)/m/manifest
N=$(pwd)/w
R=$(cd .. && pwd -P) || exit 1
B=$(cd ../../.. && pwd -P) || exit 1
ID=${R##*/}
KEY=$1
ROOT=$2
TARGET=$3
shift 3
mkdir -p "$O" "$B/targets" || exit 1
if [ "$(uname -s)" != Darwin ] && command -v sha256sum >/dev/null 2>&1; then SUM=sha256sum; else SUM='shasum -a 256'; fi

# Only one run at a time works in that folder. The lock says which one, and it is worth nothing once that run has no
# folder any more. Whoever does not get it does not wait: it works in a folder of its own, from nothing.
T="$B/targets/$KEY"
holds() { [ "$(readlink "$T.lock" 2>/dev/null)" = "$ID" ]; }
take() {
  ln -s "$ID" "$T.lock" 2>/dev/null && return 0
  old=$(readlink "$T.lock" 2>/dev/null)
  if [ -n "$old" ] && [ -d "$B/runs/$old" ]; then return 1; fi
  mv "$T.lock" "$R/tmp/lock" 2>/dev/null
  ln -s "$ID" "$T.lock" 2>/dev/null
}
KEPT=yes
if ! take; then
  KEPT=
  T="$R/tmp/kept"
fi
mkdir -p "$T" && touch "$T" || exit 1
find "$B/targets" -mindepth 1 -maxdepth 1 -type d -mtime +30 -exec rm -rf {} + 2>/dev/null

# The sources go to a place that does not change, and only those that changed are written, with the time of now. So Cargo
# sees what is new, and nothing else.
sync() {
  if [ -f "$T/manifest" ]; then
    mv "$T/manifest" "$T/before" || return 1
    awk 'FNR == NR { now[$0] = 1; next } !($0 in now)' "$M" "$T/before" | cut -b68- | tr '\n' '\0' \
      | (cd "$T/work" && xargs -0 rm -f --) || return 1
    find "$T/work" -mindepth 1 -depth -type d -empty -delete 2>/dev/null
    awk 'FNR == NR { was[$0] = 1; next } !($0 in was)' "$T/before" "$M" | cut -b68- >"$T/todo"
  else
    rm -rf "$T/work"
    mkdir "$T/work" || return 1
    cut -b68- "$M" >"$T/todo"
  fi
  if [ -s "$T/todo" ]; then
    (cd "$N" && tar -cf - -T "$T/todo") | (cd "$T/work" && tar -xmf -) || return 1
  fi
  # Whatever somebody changed or left there shows now.
  (cd "$T/work" && awk '{ print substr($0, 1, 64) "  " substr($0, 68) }' "$M" | $SUM -c) >/dev/null 2>&1 || return 1
  (cd "$T/work" && find . ! -type d | sort) >"$T/is" && cut -b68- "$M" | sort | cmp -s - "$T/is" || return 1
  cp "$M" "$T/manifest"
}
if ! sync; then
  rm -f "$T/manifest"
  sync || { echo "the sources did not get their place" >"$O/said"; exit 75; }
fi

# Places of that machine are not left in what it makes: this puts ours. What a program has asked for with `env!` does not
# change with it, and whoever gets the program looks for that.
cat >"$T/rustc" <<'END'
#!/bin/sh
if [ "$(uname -s)" = Darwin ]; then set -- "$@" "-Clink-arg=-Wl,-oso_prefix,$SPREAD_T/"; fi
exec ${SPREAD_WRAPPER:+"$SPREAD_WRAPPER"} "$@" "--remap-path-prefix=$SPREAD_T/work=$SPREAD_ROOT" \
  "--remap-path-prefix=$SPREAD_T/target=$SPREAD_TARGET"
END
chmod u+x "$T/rustc" || exit 1
SPREAD_T=$T
SPREAD_ROOT=$ROOT
SPREAD_TARGET=$TARGET
SPREAD_WRAPPER=${RUSTC_WRAPPER:-}
RUSTC_WRAPPER=$T/rustc
CARGO_TARGET_DIR=$T/target
CARGO_BUILD_BUILD_DIR=$T/target
export SPREAD_T SPREAD_ROOT SPREAD_TARGET SPREAD_WRAPPER RUSTC_WRAPPER CARGO_TARGET_DIR CARGO_BUILD_BUILD_DIR
(cd "$T/work" && cargo "$@") >"$O/messages" 2>"$O/said" || exit
sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' "$O/messages" | {
  i=0
  while IFS= read -r file; do
    cp "$file" "$O/$i" || exit 1
    i=$((i + 1))
  done
} || exit 75
printf '%s\n' "$T" >"$O/place"
# If somebody else took it for theirs meanwhile, nobody knows whose these programs are.
if [ -n "$KEPT" ]; then
  holds || { echo "somebody else was in the folder" >"$O/said"; exit 75; }
  rm -f "$T.lock"
fi
