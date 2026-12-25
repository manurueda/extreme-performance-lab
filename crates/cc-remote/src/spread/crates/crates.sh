# Compiles one library on another machine. $1 is how many threads it has, $2 the folder where Cargo starts the compiler on
# the machine of whoever asks, $3 how many folders come now that some path goes through, and the rest are variables, the
# compiler and its words. The files of that machine are in `r`, each one with its whole path, and what it needs of other
# libraries is in `d`. @ROOT@ in a word stands for the folder where both are. `run.sh` starts it in runs/ID/work.
unset CDPATH
ROOT=$(pwd -P)
OUT=$ROOT/out
FOLDER=$ROOT/r$2
THREADS=$1
left=$3
shift 3
while [ "$left" -gt 0 ]; do
  mkdir -p "$ROOT/r$1" || exit 126
  shift
  left=$((left - 1))
done
mkdir -p "$OUT" "$FOLDER" && cd "$FOLDER" || exit 126
# A space in the name of the pipe would end it, so nobody says in which folder it is.
mkfifo ../cc-remote-threads && exec 3<>../cc-remote-threads || exit 126
# The compiler has one thread, and takes the others out of this pipe.
while [ "$THREADS" -gt 1 ]; do
  printf + >&3
  THREADS=$((THREADS - 1))
done
left=$#
while [ "$left" -gt 0 ]; do
  one=$1
  shift
  left=$((left - 1))
  case "$one" in *@ROOT@*) one=${one%%@ROOT@*}$ROOT${one#*@ROOT@} ;; esac
  set -- "$@" "$one"
done
# The compiler reads these by itself, and does not say so in the metadata. Those of whoever asks are among the words.
unset RUSTC_BOOTSTRAP MACOSX_DEPLOYMENT_TARGET IPHONEOS_DEPLOYMENT_TARGET TVOS_DEPLOYMENT_TARGET \
  WATCHOS_DEPLOYMENT_TARGET XROS_DEPLOYMENT_TARGET
env CARGO_MAKEFLAGS='-j --jobserver-auth=fifo:../cc-remote-threads' "$@" --out-dir "$OUT" 2>"$OUT/said" || exit
# Whoever asks has made these two.
rm -f "${OUT:?}"/*.rmeta "${OUT:?}"/*.d
printf '%s\n' "$ROOT" >"$OUT/place"
