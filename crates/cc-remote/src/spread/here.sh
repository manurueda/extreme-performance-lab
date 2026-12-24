# Cargo on this machine. $1 is the workspace, and the rest is for Cargo.
mkdir -p out || exit 126
OUT=$(pwd)/out
cd "$1" || exit 126
shift
exec cargo "$@" >"$OUT/messages" 2>"$OUT/said"
