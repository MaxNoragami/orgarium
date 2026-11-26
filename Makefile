# `make check` runs its parts side by side; clippy builds in its own
# target dir so it doesn't wait on the tests' build.
MAKEFLAGS += -j
.PHONY: check fmt clippy test lines corpus all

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
	cargo test -p folio-page --all-features --test playbooks -- --ignored corpus_

# Everything, including the notes that still fail.
all: check corpus
