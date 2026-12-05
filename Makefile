# Targets, by when to run them:
#
#   check            before every pull request: lines, fmt, clippy and test
#   check-all        check, test-docs and test-corpus
#   clippy-windows   when code behind cfg(windows) or cfg(unix) changes
#   test-docs        the parser checks over the live docs
#   test-corpus      the checks over real notes in NOTES_CORPUS
#   bench            typing speed, on a quiet machine
#   look             screenshots of the look fixtures, for a person
#   dist             the release package for this OS
#
# `make` alone runs check. Targets run side by side; clippy builds in its
# own target dir so it doesn't wait on the tests' build.
MAKEFLAGS += -j
.PHONY: check lines fmt clippy test check-all clippy-windows test-docs test-corpus bench look dist

check: lines fmt clippy test

# Every tracked source file stays under 500 lines.
lines:
	@git ls-files -co --exclude-standard '*.rs' '*.el' '*.toml' Makefile | \
	  xargs awk 'FNR == 500 { print FILENAME ": 500+ lines"; bad = 1 } END { exit bad }'

fmt:
	cargo fmt --all -- --check

clippy:
	CARGO_TARGET_DIR=$${CARGO_TARGET_DIR:-target}/clippy cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

test:
	cargo test --workspace --all-features --locked

# Everything that checks, including the notes that still fail.
check-all: check test-docs test-corpus

# Clippy for Windows, from Linux. GPUI needs llvm-rc for its Windows
# resources; a versioned LLVM in /usr/lib is used when llvm-rc is not on PATH.
clippy-windows:
	@rustup target list --installed | grep -qx x86_64-pc-windows-msvc || \
	  { echo 'Run: rustup target add x86_64-pc-windows-msvc' >&2; exit 1; }
	@PATH="$$PATH:$$(ls -d /usr/lib/llvm-*/bin 2>/dev/null | sort -V | tail -n 1)"; \
	  command -v llvm-rc >/dev/null || { echo 'Install LLVM so that llvm-rc is on PATH.' >&2; exit 1; }; \
	  CARGO_TARGET_DIR=$${CARGO_TARGET_DIR:-target}/windows cargo clippy --workspace --all-targets \
	    --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings

# The parser checks over the docs as they are now, and random documents
# cut from them.
test-docs:
	cargo test -p org-syntax --test checks --all-features --locked --no-fail-fast -- --ignored docs_

# The opt-in checks over the folders in NOTES_CORPUS.
test-corpus:
	@test -n "$$NOTES_CORPUS" || { echo 'Set NOTES_CORPUS to one or more folders of Org notes.' >&2; exit 1; }
	cargo test -p org-syntax -p notebook -p note-page -p app --test checks --test corpus --bin orgarium \
		--all-features --locked --no-fail-fast -- --ignored corpus_

# Typing speed in a release build, as a table, held to strict budgets in
# a frame.
bench:
	cargo test --release -p note-page --test text_bench --locked -- --ignored --nocapture

# Render the notes in crates/page/look/shots to target/look/*.png in a
# private Xvfb display.
look:
	crates/page/look/look.sh

# The release package for this OS in target/dist: the Linux tarball, or the
# Windows installer. See the script for what each needs.
ifeq ($(OS),Windows_NT)
dist:
	pwsh packaging/windows/dist.ps1
else
dist:
	packaging/linux/dist.sh
endif
