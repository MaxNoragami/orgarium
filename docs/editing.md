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
- **Ranges are picked like a booking**: while the end is picked, the
  band runs from the start to the day under the mouse or cursor; days
  the end can't take stay disabled.
- **The picker warns, it doesn't refuse**: an end before its start
  (`11:30-01:00`) or a deadline at 00:00 (the start of that day, so a day
  earlier than it may read) shows one quiet line; the text stays as written.
- **Markers are one thing**: Backspace at the start of a list item's text
  takes its marker; at the start of a heading's title one star, and the last
  star with its space.
- **Enter** continues the line's kind: the next list marker (an unticked
  box for checklists), code indentation, a blank line after a paragraph.
- **Commands change the least text**: setting a state, priority, tags or a
  date edits only that part of the line; the rest stays as written.
- **Undo** groups a run of typing; every other command is its own step.
