# Deletes what a cold build left. $1 is its name.
[ -n "$1" ] || exit 1
mkdir -p out && cd ../../../targets && rm -rf "./$1" "./$1.lock"
