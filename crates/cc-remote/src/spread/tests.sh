# One test program. $1 is the folder of its package, $2 the program, and the rest are variables with paths.
unset CDPATH
mkdir -p out || exit 126
HERE=$(pwd)
whole() { case "$1" in /*) printf '%s' "$1" ;; *) printf '%s' "$HERE/$1" ;; esac; }
D=$(whole "$1")
P=$(whole "$2")
shift 2
left=$#
while [ "$left" -gt 0 ]; do
  one=$1
  shift
  left=$((left - 1))
  set -- "$@" "${one%%=*}=$(whole "${one#*=}")"
done
cd "$D" || exit 126
exec env "$@" "$P" >"$HERE/out/said" 2>&1
