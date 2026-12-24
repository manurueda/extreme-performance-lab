#!/bin/sh
# In the place of the C compiler, the archiver and the linker of a Mac, on a machine with Linux: it leaves the files that
# it was asked for, empty. That is enough to check and lint what is only for macOS, because nothing of it is linked. The
# machines with macOS are few, so they are for what has to run on one.
while [ $# -gt 0 ]; do
  case "$1" in
    -o) shift; : > "$1" ;;
    -o*) : > "${1#-o}" ;;
    *.a) : > "$1" ;;
    # That is how build scripts ask which compiler this is.
    -E) echo clang ;;
  esac
  shift
done
