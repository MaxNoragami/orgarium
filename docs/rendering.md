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

A new kind of block is a new decoration; caret, click and selection rules
stay the same for all.

## Holding still

- A concealed line keeps its row: a fence (`#+begin_quote`, `#+end_src`)
  away from the caret is a blank row, so revealing it moves nothing below.
- Menus and pickers are drawn over the page and change no block.
- The one growth allowed is a revealed source wrapping onto another row of
  its own block. Checked by `crates/page/tests/text_shift.rs`.
