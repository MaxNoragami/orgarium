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

## Controls

Every control is a kit component (`crates/kit`): `Button` (quiet or
primary), `Segmented` (radio choices, or tabs between views), `Dropdown`
(a button that opens its choices as a popover anchored under it),
`menu::popover` with `menu::choice` rows, `tooltip::tip`, the calendar and
the clock. Each is named with `probe`, has a role and an accessible label,
is at least 24 px, takes Tab, Enter and Space, shows hover, press and a
focus ring, and shows a chosen item in a soft pastel tint (`chosen` in the
palette, or the item's own chip tint).

Labels are a word or two; what a control does goes in its tooltip (`about`),
which is also its accessible description.

`crates/page/tests/controls.rs` fails when page or app code
(`crates/page/src`, `crates/app/src`) makes an element clickable itself: `StatefulInteractiveElement` (which gives
`on_click`, `tooltip`, `active`), `prelude::*` (which brings it in),
`cursor_pointer`, `on_mouse_down`/`up`/`down_out`, or `on_mouse_event`.

Allowed: `element.rs` and `text/element.rs` may use `on_mouse_event`. They
are the text surface, not controls: a press there lands on a text offset or
a widget's range and is routed through the decoration rules above, so no
kit component applies. `app/src/shell.rs` may use `on_mouse_down`: the
window frame and header drag and resize the window, and the window buttons
stop that press from starting a drag. Nothing else is allowed.

The type dropdown closes on a press outside its list, except on its own
button, whose click toggles it; otherwise the press would close and the
click reopen it.

A focused button owns Enter and Space: its key context binds them to
nothing, so a view's own Enter (the page's new line, the picker's Done)
does not fire on the key press before the button's click on release.

The focus ring is a box shadow, not a border: a probe measures the inside
of its parent's border, so a border would make a 24 px button read as 22.

Controls in an open dropdown are recorded as drawn over the others
(`Controls::over`); the check that controls do not cover each other skips
a pair where only one is in a popover.
