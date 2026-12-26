#!/usr/bin/env bash
RUSTDOCFLAGS="-D warnings -A rustdoc::private-intra-doc-links" cargo doc -q -p cc-past -p lab-core --no-deps --document-private-items --locked && echo "the links are right"
cc-past --help; cc-past cost --help; cc-past list; echo "ended with $?"
