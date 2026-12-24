# One part of the tests of an archive. $1 is the workspace, $2 the archive, $3 which part, $4 a profile of nextest.
unset CDPATH
mkdir -p out || exit 126
OUT=$(pwd)/out
W=$(cd "$1" && pwd) || exit 126
case "$2" in /*) A=$2 ;; *) A=$(pwd)/$2 ;; esac
cd "$W" || exit 126
NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 exec cargo-nextest nextest run --archive-file "$A" --workspace-remap "$W" \
  --partition "slice:$3" --no-fail-fast --no-tests pass --color never --message-format libtest-json \
  ${4:+--profile "$4"} >"$OUT/events" 2>"$OUT/said"
