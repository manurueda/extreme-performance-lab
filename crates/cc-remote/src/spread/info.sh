# Which tools Cargo would use in a folder, and whether something there changes what it makes. The same script runs here
# and there. $1 is the folder of the workspace.
unset CDPATH
mkdir -p out "$1" || exit 1
OUT=$(pwd)/out/info
cd "$1" || exit 1
if [ "$(uname -s)" != Darwin ] && command -v sha256sum >/dev/null 2>&1; then SUM=sha256sum; else SUM='shasum -a 256'; fi
configs() {
  d=$(pwd)
  while [ -n "$d" ]; do
    printf '%s\n' "$d/.cargo/config.toml" "$d/.cargo/config"
    d=${d%/*}
  done
  printf '%s\n' "/.cargo/config.toml" "${CARGO_HOME:-$HOME/.cargo}/config.toml" "${CARGO_HOME:-$HOME/.cargo}/config"
}
# Only the parts that change a program. The others can have secrets, and nothing of them is looked at or said.
parts() {
  configs | while IFS= read -r file; do
    [ ! -f "$file" ] || awk '
      /^[ \t]*(#|$)/ { next }
      /^[ \t]*\[/ { s = $0; gsub(/[ \t]/, "", s); next }
      s ~ /^\[+(build|target|profile|env|unstable)[].]/ {
        if (s == "[build]" && $0 ~ /^[ \t]*(jobs|target-dir|build-dir|rustc-wrapper)[ \t]*=/) next
        print s "|" $0
        next
      }
      s == "" && /^[ \t]*(build|target|profile|env|unstable)[ \t]*[.=]/ { print }' "$file"
  done | LC_ALL=C sort -u
}
{
  printf 'rustc %s\n' "$(rustc -vV 2>/dev/null </dev/null | tr '\n' ';')"
  printf 'cargo %s\n' "$(cargo -V 2>/dev/null </dev/null)"
  printf 'nextest %s\n' "$(cargo-nextest nextest --version 2>/dev/null </dev/null | head -n 1)"
  printf 'config %s\n' "$(parts | $SUM | cut -c1-64)"
  if parts | grep target-cpu=native >/dev/null; then echo 'native yes'; fi
  case "${RUSTFLAGS:-}${CARGO_ENCODED_RUSTFLAGS:-}" in *target-cpu=native*) echo 'native yes' ;; esac
  S=$(rustc --print sysroot 2>/dev/null </dev/null)
  printf 'sysroot %s\n' "$S"
  if [ -d "$S/lib/rustlib/src/rust/library/std" ]; then echo 'source yes'; fi
} >"$OUT"
