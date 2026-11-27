//! Moving the caret up, down and along rows, over the laid-out page.
use crate::layout::{Bias, PageLayout, row_starts};
use folio_edit::{Editor, Pos};
use gpui::{Pixels, point, px};

impl PageLayout {
    /// Up or Down from `pos`, keeping `goal_x`.
    pub fn vertical(&self, editor: &Editor, pos: Pos, goal_x: Pixels, down: bool) -> Pos {
        let Some((p, h)) = self.caret(pos) else {
            return pos;
        };
        let mut y = if down { p.y + h + px(1.) } else { p.y - px(1.) };
        // Below a block's last text row (chips may sit there): the next
        // block.
        if down
            && let Some(b) = self.block(pos.block)
            && y >= b.top + b.text_bottom()
        {
            y = b.top + b.height + px(1.);
        }
        // Above a block's first text row (a code block's label sits there):
        // the block before.
        if !down
            && let Some(b) = self.block(pos.block)
            && y < b.top + b.lines.first().map_or(px(0.), |l| l.top)
        {
            y = b.top - px(1.);
        }
        if y < px(0.) {
            return Pos::new(pos.block, 0);
        }
        let bias = if down { Bias::After } else { Bias::Before };
        let hit = self.hit(editor, point(goal_x, y), bias);
        if let Some(b) = self.block(hit.block)
            && hit.block != pos.block
        {
            // Entering a block: land on its first or last row at goal_x.
            let row_y = if down {
                b.top
            } else {
                b.top + b.text_bottom() - b.line_height / 2.
            };
            return Pos::new(
                hit.block,
                b.offset_at(point(goal_x - b.left, row_y - b.top)),
            );
        }
        if hit == pos {
            // Already at the edge of this block: on to the next text above
            // or below, past blocks that hold none (results, tables, …).
            let edge = if down {
                Pos::new(pos.block, editor.len(pos.block))
            } else {
                Pos::new(pos.block, 0)
            };
            if edge != pos {
                return edge;
            }
            let next = if down {
                editor.next_editable(pos.block).map(|b| Pos::new(b, 0))
            } else {
                editor
                    .prev_editable(pos.block)
                    .map(|b| Pos::new(b, editor.len(b)))
            };
            return next.unwrap_or(edge);
        }
        // At a wrap, the end of one row is the start of the next and shows
        // on the row above: step to the side that shows on the aimed row.
        if let Some((at, h)) = self.caret(hit) {
            let text = &editor.rich(hit.block).text;
            let step = |forward: bool| {
                let mut o = hit.offset;
                if forward {
                    o += text[o..].chars().next().map_or(0, char::len_utf8);
                } else if o > 0 {
                    o -= text[..o].chars().next_back().map_or(0, char::len_utf8);
                }
                Pos::new(hit.block, o)
            };
            let on_row = |p: Pos| {
                self.caret(p)
                    .is_some_and(|(c, ch)| c.y <= y && y < c.y + ch)
            };
            if at.y + h <= y && on_row(step(true)) {
                return step(true);
            }
            if at.y > y && on_row(step(false)) {
                return step(false);
            }
        }
        hit
    }

    /// Start or end of the visual row containing `pos`.
    pub fn row_edge(&self, pos: Pos, end: bool) -> Pos {
        let Some(b) = self.block(pos.block) else {
            return pos;
        };
        let d = b.display.to_display(pos.offset);
        let (line, local) = b.line_at(d);
        let rows = row_starts(&line.wrapped);
        let row = rows.iter().rposition(|&r| r <= local).unwrap_or(0);
        let edge = if end {
            rows.get(row + 1).copied().unwrap_or(line.wrapped.len())
        } else {
            rows[row]
        };
        Pos::new(pos.block, b.display.to_model(line.start + edge))
    }
}
