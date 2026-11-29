# Editing the text

The note is its Org text (`crates/text`). Caret and selection are byte
offsets in it; every change replaces text and the blocks are read again.

- **Widgets are one thing**: the caret never rests inside a chip or a date
  pill; arrows step over it, Backspace takes it whole.
- **Controls edit Org in place.** State and priority chips open a menu;
  date pills open the picker, and planning stays below the heading.
  Tag chips open their source for editing; a checkbox changes its mark.
- **Mouse selection reveals Org across the selected source range.**
  As you drag back, elements outside the range hide immediately. Plain
  clicks keep a reveal on the same Org line unless they open another element.
  Reflow alone never moves a selection endpoint under a stationary pointer.
- **Markers are one thing**: Backspace at the start of a list item's text
  takes its marker; at the start of a heading's title one star, and the last
  star with its space.
- **Enter** continues the line's kind: the next list marker (an unticked
  box for checklists), code indentation, a blank line after a paragraph.
- **Commands change the least text**: setting a state, priority, tags or a
  date edits only that part of the line; the rest stays as written.
- **Clicks pick a unit**: one click places the caret, two select a word,
  three the paragraph (the whole Org paragraph, list item or heading line,
  as Notion and Apple Notes do; in code and tables, the line), four the
  whole block. A word is a run of letters, of spaces or of punctuation;
  hidden syntax ends it, and a widget (date pill, chip) is a word whole.
  Dragging after a double or triple click extends by whole units from the
  one first selected; Shift-click extends by the last press's unit.
- **A click lands on the nearest row**: in the margins, between blocks,
  above the first line or below the last, the caret goes to the row
  nearest the pointer, at the offset nearest its x, as in Google Docs.
  Dragging past the top or bottom edge scrolls, faster the further out.
- **Rows as drawn**: Home and End go to the ends of the row the caret is
  on, which in a wrapped paragraph are its soft wraps; at a wrap the caret
  after End stays at the row's end. Up and Down keep the column the caret
  started from across shorter rows.
- **The caret blinks**, and holds steady while keys or the mouse are busy.
- **Right-click** opens Cut, Copy, Paste and Select all, each enabled only
  when it would do something. A press inside the selection keeps it; one
  outside moves the caret there first.
- **Undo** takes back a word of typing at a time: a run of typing, of
  Backspace or of Delete is one step until the caret moves, a new word
  starts after a space, or typing pauses for a second. Every other command
  is its own step.
