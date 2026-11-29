# `make check` runs its parts side by side; clippy builds in its own
# target dir so it doesn't wait on the tests' build.
MAKEFLAGS += -j
.PHONY: check fmt clippy test lines corpus all env look

check: lines fmt clippy test

fmt:
	cargo fmt --all -- --check

clippy:
	CARGO_TARGET_DIR=target/clippy cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

test:
	cargo test --workspace --all-features --locked

# Every tracked source file stays under 500 lines.
lines:
	@git ls-files -co --exclude-standard '*.rs' '*.el' '*.toml' Makefile | \
	  xargs awk 'FNR == 500 { print FILENAME ": 500+ lines"; bad = 1 } END { exit bad }'

# Write and revise real notes (read from ~/notes and ~/uni at test time),
# one test per note, in parallel. Fails until each comes back exactly.
corpus:
	cargo test -p note-page --all-features --test playbooks -- --ignored corpus_

# Everything, including the notes that still fail.
all: check corpus

# Render the notes in crates/page/look/shots to target/look/*.png in a
# private Xvfb display, for a person to look at.
look:
	crates/page/look/look.sh

# The nix-shell environment, captured once to target/devenv.sh, so tools
# run as `source target/devenv.sh && cargo …` without a nix-shell (and its
# temp dir) per command. Temp files go to the big disk.
env:
	mkdir -p /mnt/shared/tmp
	TMPDIR=/mnt/shared/tmp nix-shell --run 'export -p | grep -v -E "^declare -x (PWD|OLDPWD|SHLVL|_|TMPDIR|TMP|TEMP|TEMPDIR|NIX_BUILD_TOP)=" > target/devenv.sh'
	echo 'export TMPDIR=/mnt/shared/tmp' >> target/devenv.sh
