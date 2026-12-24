# What runs on the other machine. Before this come its variables: N, the word that begins every line of ours; ID, the
# name of the run; BASE, the folder for all of it; META, how large what we send first is; LIMIT, how many seconds the
# command has. It has to work with dash, bash 3.2 and busybox.
umask 077
say() { printf '%s %s\n' "$N" "$*"; }
fail() { say "fail $*"; exit 1; }
G=
R=
clean() {
  [ -z "$G" ] || kill -s KILL -- "-$G" 2>/dev/null
  [ -n "$R" ] || return 0
  cd "$BASE" || return 0
  # A command can take away its own permission to delete.
  rm -rf "./$R" 2>/dev/null || { chmod -R u+rwx "./$R"; rm -rf "./$R"; } 2>/dev/null
}
trap clean EXIT
trap 'exit 1' HUP INT TERM PIPE

case "$BASE" in
  '') BASE="${XDG_CACHE_HOME:-$HOME/.cache}/cc-remote" ;;
  '~/'*) BASE="$HOME/${BASE#??}" ;;
esac
mkdir -p "$BASE/blobs" "$BASE/runs" && cd "$BASE" && BASE=$(pwd) || fail "the folder $BASE cannot be made"
for tool in tar head find xargs sed; do
  command -v "$tool" >/dev/null 2>&1 || fail "there is no $tool"
done
if [ "$(uname -s)" != Darwin ] && command -v sha256sum >/dev/null 2>&1; then SUM=sha256sum
elif command -v shasum >/dev/null 2>&1; then SUM='shasum -a 256'
else fail "there is no sha256sum and no shasum"; fi

# What others left when the machine went down. Whoever is alive has a number that answers.
for old in runs/*; do
  [ -f "$old/pid" ] || continue
  kill -0 "$(cat "$old/pid")" 2>/dev/null || rm -rf "./$old"
done
# Content that nobody has used for a month.
find blobs -mindepth 1 -maxdepth 1 -type d -mtime +30 -exec rm -rf {} + 2>/dev/null

# It gets its place with its number already in it, so nobody takes it for something that was left.
R="new.$ID"
mkdir "$R" "$R/meta" "$R/up" "$R/work" "$R/home" "$R/tmp" && echo "$$" >"$R/pid" || fail "the run has no folder"
mv "$R" "runs/$ID" || fail "the run has no place"
R="runs/$ID"

say ready
head -c "$META" | tar -xf - -C "$R/meta" || fail "what was sent first did not arrive"
sed 's,^,blobs/,' "$R/meta/list" | xargs touch -c 2>/dev/null
while read -r id; do
  [ -d "blobs/$id" ] || printf '%s\n' "$id"
done <"$R/meta/list" >"$R/missing"
missing=$(($(wc -l <"$R/missing")))
say "missing $missing"
cat "$R/missing"

if [ "$missing" -gt 0 ]; then
  IFS= read -r size || fail "nothing was sent"
  head -c "$size" | tar -xf - -C "$R/up" || fail "the files did not arrive"
  (cd "$R/up" && $SUM -c sums) >/dev/null 2>&1 || fail "the files did not arrive as they were: did somebody change them?"
  rm "$R/up/sums"
  # If somebody else brought the same one meanwhile, that one stays.
  (cd "$R/up" && ls | xargs sh -c 'mv "$@" ../../../blobs/' sh) >/dev/null 2>&1
fi

(cd "$R/work" && B="$BASE/blobs" && . ../meta/prepare) >/dev/null 2>&1 || W=wrong
if [ -s "$R/meta/sums" ]; then
  (cd "$R/work" && $SUM -c ../meta/sums) >/dev/null 2>&1 || W=wrong
fi
if [ -n "${W:-}" ]; then
  sed 's,^,blobs/,' "$R/meta/list" | xargs rm -rf
  say damaged
  exit 1
fi

# From here on nobody sends anything. When our standard input ends, whoever asked is not there any more.
# What this shell itself says of its jobs is of no use to them: only the command has the standard error.
exec 3<&0 4>&2 </dev/null 2>/dev/null
say start
if command -v setsid >/dev/null 2>&1; then
  setsid env -i /bin/sh "$BASE/$R/meta/run" "$BASE/$R" 2>&4 3<&- 4>&- &
else
  set -m
  env -i /bin/sh "$BASE/$R/meta/run" "$BASE/$R" 2>&4 3<&- 4>&- &
fi
G=$!
exec 4>&-
stop() {
  kill -s TERM -- "-$G"
  sleep 2
  kill -s KILL -- "-$G"
}
(cat <&3; : >"$R/cut"; stop) >/dev/null 2>&1 &
C=$!
(
  # In small steps, so that nothing of this stays for long once it is of no use.
  i=0
  while [ "$i" -lt "$LIMIT" ]; do
    sleep 1
    i=$((i + 1))
  done
  : >"$R/late"
  stop
) >/dev/null 2>&1 3<&- &
T=$!
wait "$G"
code=$?
kill -s KILL -- "-$G" 2>/dev/null
G=
kill "$T" "$C" 2>/dev/null
[ ! -e "$R/cut" ] || exit 1
late=in-time
[ ! -e "$R/late" ] || late=late
say "done $code $late"

cd "$R/work" || fail "the command deleted its own folder"
set --
. ../meta/outputs
left=$#
while [ "$left" -gt 0 ]; do
  one=$1
  shift
  left=$((left - 1))
  if [ -e "$one" ] || [ -L "$one" ]; then set -- "$@" "$one"; fi
done
: >../sums
if [ "$#" -gt 0 ]; then find "$@" -type f -exec $SUM {} + >../sums; fi
COPYFILE_DISABLE=1 tar -cf - -C .. sums -C work "$@"
