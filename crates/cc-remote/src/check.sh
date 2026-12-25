# What a machine is and what it has. Before this come N and BASE, and TOOLS is a function that gives names to `tool`.
say() { printf '%s %s\n' "$N" "$*"; }
say "system $(uname -s)"
say "machine $(uname -m)"
case "$(uname -s)" in
  Darwin) say "version $(sw_vers -productVersion)" ;;
  Linux)
    say "version $(. /etc/os-release 2>/dev/null && echo "${PRETTY_NAME:-}")"
    say "libc $(getconf GNU_LIBC_VERSION 2>/dev/null)"
    ;;
  *) say "version $(uname -r)" ;;
esac
# Of those that it has, only some can be for us. A Mac has no nproc, and gives all of them.
say "cores $(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null)"
case "$BASE" in
  '~/'*) BASE="$HOME/${BASE#??}" ;;
esac
while [ -n "$BASE" ] && [ ! -d "$BASE" ]; do
  up="${BASE%/*}"
  [ "$up" != "$BASE" ] || up=
  BASE=$up
done
say "free $(df -Pk "${BASE:-$HOME}" 2>/dev/null | awk 'NR == 2 { print $4 * 1024 }')"
for need in tar head find xargs sed awk; do
  command -v "$need" >/dev/null 2>&1 || say "lacks $need"
done
command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 || say "lacks sha256sum"
tool() {
  if command -v "$1" >/dev/null 2>&1; then
    say "tool $1 $("$1" --version </dev/null 2>&1 | head -n 1)"
  else
    say "no-tool $1"
  fi
}
tools
say end
