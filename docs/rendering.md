# Drawing the text

The page draws decorations computed from the text (`crates/text/src/deco.rs`):

- **Style**: a range in a face (emphasis, heading level, code).
- **Conceal**: hidden while the caret is outside its element, shown as text
  (or as a label, like a setting's key or a code block's language) once the
  caret is in or beside it.
- **Widget**: drawn as one thing (state, priority, tag, date, planning item,
  checkbox, math); a click opens its control.
- **Block widget**: a whole block drawn as a component (table, figure,
  query result); its edits write its text.

A setting's or the title's `#+key:` opens to the left of its value, in
the settings' key column (or the margin, for the title), so the value
stays exactly where it was drawn while the caret is away.

A new kind of block is a new decoration; caret, click and selection rules
stay the same for all.
