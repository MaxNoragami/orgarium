.PHONY: check lines

check: lines
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
	cargo test --workspace --all-features --locked

# Every tracked source file stays under 500 lines.
lines:
	@git ls-files -co --exclude-standard '*.rs' '*.el' '*.toml' Makefile | \
	  xargs awk 'FNR == 500 { print FILENAME ": 500+ lines"; bad = 1 } END { exit bad }'
