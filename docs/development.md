# Development

## Setup (Ubuntu 24.04, also WSL)

- Rust: `rustup` with clippy and rustfmt (`source ~/.cargo/env`).
- System libraries for GPUI:
  `libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libx11-xcb-dev libxcb1-dev libfontconfig1-dev libfreetype-dev libssl-dev libzstd-dev clang mesa-vulkan-drivers`.
- Running the window: a display (WSLg on WSL) and Vulkan; without a GPU driver use
  lavapipe: `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`.
- Emacs with a recent Org for the oracle tests; `ORG_LISP` points at Org's `lisp/`.
  Without it those tests skip.
- Real notes for `make corpus`: `~/notes` and `~/uni`, or `NOTES_CORPUS=dir1:dir2`.
  Notes are read at test time and never copied into the repo.
- `shell.nix` and `make env` reproduce the same toolchain under Nix.

## Commands

- `make check`: fmt, clippy (`-D warnings`), all tests, file length; in parallel. Must pass
  before every commit.
- `make corpus`: write and revise each real note through the page; fails until each comes
  back exactly.
- `cargo run --bin folio -- NOTE.org`: the app.
- `cargo run -p note-page --example text_page -- NOTE.org`: the new text page alone.
- `--features dev-playback` adds `--play SCRIPT NOTE` and `--write SOURCE NOTE` to the app.

## Conventions

- Code carries one-line doc comments only. Rules and reasons go in `docs/`; a comment that
  justifies a workaround means the design needs fixing.
- Functions at most 80 lines (clippy `too_many_lines`, denied in `crates/text` and
  `crates/page/src/text`), files under 500 lines. Split by concept, not by count.
- Plain names in code (`org-text`, `note-page`, `ui-kit`); the product name appears only as
  the binary and window title until the brand is chosen.
- Controls come from `ui-kit`; page code builds no clickable element of its own.
- Commits: small, plain messages, unsigned on this machine
  (`git -c commit.gpgsign=false commit`), no AI attribution or co-author lines.
- Disk: dev builds keep line tables only; remove agent worktrees once merged.

## Tests

- Unit tests per crate; page tests drive a real GPUI window with the platform's text
  shaping (`crates/page/tests/common`).
- UI rules as tests: arrows and clicks reach every row (`text_page.rs`), copy equals the
  Org (`text_rules.rs`), no layout shift (`text_shift.rs`), contrast (`contrast.rs`),
  controls named, inside the window, at least 24 px and not overlapping.
- Playbooks (`crates/play`, `crates/page/tests/playbooks`): scripted and seeded-human
  writing of notes through real key and mouse events; `FUZZ_SEEDS` sets the number of
  seeds.
- Emacs oracles (`crates/org/tests`): element and object parsing, table alignment.
