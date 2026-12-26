#!/usr/bin/env bash
# For whoever builds the page: prints it, to look at it somewhere else. This file is not for the project.
set -uo pipefail
export CC_PAST_PAGES="$PWD/pages"
cargo --config .github/cargo.toml nextest run -p cc-past --locked -E 'test(it_fits_in_a_telephone)' > probe.txt 2>&1 || tail -n 40 probe.txt
ls -l pages
echo "BEGIN PAGES"
tar -C pages -cJf - . | base64
echo "END PAGES"
