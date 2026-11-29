# Roadmap

## Where things stand

The editor is moving to the source-first architecture (SPEC, Architecture):

- **New**: `org-text` (`crates/text`) holds the note as Org text with decorations, caret
  and editing; `TextPage` (`crates/page/src/text`) draws and edits it, with menus, the date
  picker, checkboxes and tags working on it.
- **Old, to delete**: the block editor `org-edit` (`crates/edit`) and `PageView`
  (`crates/page/src/*.rs` outside `text/`). The app still opens notes in `PageView`. The
  menu and picker are shared between both pages until the switch.
- Parser (`crates/org`): lossless on the corpus, checked against Emacs. A full parse of a
  5000-line note takes about 7 ms, and the text core reparses the whole note on every
  edit.

## Next, in order

1. **Finish the text page**: kit controls (button, segmented, dropdown popover, tooltip)
   with the picker on them and a test against hand-built clickable elements; selection
   mechanics (multi-click word/block, granular drag, context menu, auto-scroll, caret
   blink, clicks land on the nearest row, settings keys revealed without shifting).
2. **Parser speed and robustness**: incremental reparse of the changed blocks only; a
   random-input test (never panics, always round-trips); a typing-latency test on a
   5000-line note in `make check` (SPEC scenario 14); evaluate orgize 0.10 as a
   replacement.
3. **Switch**: the app opens `TextPage`; playbooks, the fuzzer and `make corpus` drive it;
   delete `org-edit` and `PageView`. Report the line count before and after.
4. **Known gaps** (SPEC): tables as a grid, the `@` menu, dynamic blocks, Markdown-style
   `**bold**`, repeating tasks with the logbook, `:ID:` links.
5. **Notebooks and links**: the rebuildable index, `[[` completion, backlinks, following
   links, folder notebooks.
6. **Calendar**: side panel (month and week), agenda checked against `org-agenda`,
   rescheduling by dragging.
7. **Later**: queries, dashboard with the graph ported from graphite, math (RaTeX),
   boards.

## Open decisions

- Caret height: the font's letter height (now) or the full line height.
- A plain click keeps an open reveal when it stays on the same Org line; confirm it feels
  right.
- Triple-click selects the paragraph/block (the selection work decides and records this in
  `docs/editing.md`).
