# `make check` runs its parts side by side; clippy builds in its own
# target dir so it doesn't wait on the tests' build.
MAKEFLAGS += -j
.PHONY: check fmt clippy test lines corpus docs-fuzz all env look bench windows

check: lines fmt clippy test

fmt:
	cargo fmt --all -- --check

clippy:
	CARGO_TARGET_DIR=$${CARGO_TARGET_DIR:-target}/clippy cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

test:
	cargo test --workspace --all-features --locked

# Clippy for Windows, so code behind cfg(windows) or cfg(unix) is checked
# from Linux too. GPUI needs llvm-rc for its Windows resources; a versioned
# LLVM in /usr/lib is used when llvm-rc is not on PATH.
windows:
	@rustup target list --installed | grep -qx x86_64-pc-windows-msvc || \
	  { echo 'Run: rustup target add x86_64-pc-windows-msvc' >&2; exit 1; }
	@PATH="$$PATH:$$(ls -d /usr/lib/llvm-*/bin 2>/dev/null | sort -V | tail -n 1)"; \
	  command -v llvm-rc >/dev/null || { echo 'Install LLVM so that llvm-rc is on PATH.' >&2; exit 1; }; \
	  CARGO_TARGET_DIR=$${CARGO_TARGET_DIR:-target}/windows cargo clippy --workspace --all-targets \
	    --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings

# Every tracked source file stays under 500 lines.
lines:
	@git ls-files -co --exclude-standard '*.rs' '*.el' '*.toml' Makefile | \
	  xargs awk 'FNR == 500 { print FILENAME ": 500+ lines"; bad = 1 } END { exit bad }'

# Run the opt-in checks over the folders in NOTES_CORPUS.
corpus:
	@test -n "$$NOTES_CORPUS" || { echo 'Set NOTES_CORPUS to one or more folders of Org notes.' >&2; exit 1; }
	cargo test -p org-syntax -p notebook -p note-page -p app --test checks --test corpus --bin orgarium \
		--all-features --locked --no-fail-fast -- --ignored corpus_

# The parser checks over the docs as they are now, and random documents
# cut from them. `make check` cuts from the frozen copy in
# crates/testkit/sources, so editing the docs never changes its inputs.
docs-fuzz:
	cargo test -p org-syntax --test checks --all-features --locked --no-fail-fast -- --ignored docs_

# Typing speed in a release build, as a table, held to strict budgets in
# a frame. Run it on a quiet machine.
bench:
	cargo test --release -p note-page --test text_bench --locked -- --ignored --nocapture

# Everything, including the notes that still fail.
all: check corpus docs-fuzz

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
