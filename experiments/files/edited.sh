#!/bin/sh
# A small change in this repository, and the build after it. From its root:
#
#   edited.sh ready COPY new|back        not measured: a copy as it was committed, built, and then the change
#   edited.sh build COPY new|back        what is measured
#
# The change is in the body of one function of lab-core, which nearly all the others use. `new` is one that nobody has
# compiled before. `back` takes such a change out again, as whoever goes back to another branch: what comes out has been
# compiled before. The copies stay in `target/edited` for the next time, and `rm -r target/edited` takes them away.
set -eu
what="${1:?ready or build}"
copy="target/edited/${2:?a name for the copy}"
change="${3:?new or back}"
file=crates/lab-core/src/say.rs

if [ "${RUSTC_WRAPPER:-}" = sccache ]; then
  # Only what these copies compile is in it, and not what somebody has from before.
  export SCCACHE_DIR="$PWD/target/edited/sccache" SCCACHE_SERVER_PORT=4298
fi

# Each copy keeps its own results, whatever somebody has in the environment.
export CARGO_TARGET_DIR="$PWD/$copy/target"
build() { (cd "$copy/source" && cargo build --locked --offline -p cc-bench); }

as_it_was() { git show "HEAD:$file" > "$copy/source/$file"; }

with_a_change() {
  git show "HEAD:$file" | sed "s/{} TiB\"/{} TiB$(date +%s)$$\"/" > "$copy/changed"
  if git show "HEAD:$file" | cmp -s - "$copy/changed"; then
    echo "$file has not the line any more that this changes" >&2
    exit 1
  fi
  # Written now, so it is newer than what was built.
  cat "$copy/changed" > "$copy/source/$file"
}

case "$what $change" in
  "ready new" | "ready back")
    commit="$(git rev-parse HEAD)"
    if [ "$(cat "$copy/commit" 2> /dev/null)" != "$commit" ]; then
      rm -rf "${copy:?}"
      mkdir -p "$copy/source"
      git archive "$commit" | tar -xf - -C "$copy/source"
      # Cargo reads the one of this repository there too, and LLVM does not take the same flag twice.
      rm -rf "${copy:?}/source/.cargo"
      echo "$commit" > "$copy/commit"
    fi
    if [ "$change" = back ]; then
      as_it_was
      build
      with_a_change
      build
      as_it_was
    else
      build
      with_a_change
    fi
    ;;
  "build new" | "build back") build ;;
  *)
    echo "it is ready or build, and new or back" >&2
    exit 2
    ;;
esac
