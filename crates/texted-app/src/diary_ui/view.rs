//! Shared date-panel and navigation-strip geometry and painting.
use super::*;
impl Browser {
    pub fn paint(
        &mut self,
        list: &mut DrawList,
        font: &mut FontEngine,
        size: (usize, usize),
        compact: bool,
        p: &Palette,
    ) {
        if !self.open {
            return;
        }
        let l = Layout::new(size, compact);
        let (w, h) = size;
        list.cells.push(crate::cell_grid::CellCommand::HideCursor);
        draw_box(
            list,
            w,
            h,
            l.card.x,
            l.card.y,
            l.card.w,
            l.card.h,
            p.panel_bg,
            p.panel_border,
        );
        text(
            list,
            font,
            size,
            (l.card.x + l.pad, l.card.y + l.pad),
            if self.conflict {
                "Щоденник: збереження"
            } else {
                "Щоденник"
            },
            p.text,
            l.card.w - 2 * l.pad,
        );
        button(list, font, size, l.close, "x", p, false);
        if self.conflict {
            text(
                list,
                font,
                size,
                (l.list.x, l.query.y),
                "Незбережений текст лишається у вкладці.",
                p.text,
                l.list.w,
            );
            if l.query.y + 2 * l.row <= l.buttons[0].y {
                text(
                    list,
                    font,
                    size,
                    (l.list.x, l.query.y + l.row),
                    "Збережіть копію, підтвердьте заміну",
                    p.status_text,
                    l.list.w,
                );
            }
            if l.query.y + 3 * l.row <= l.buttons[0].y {
                text(
                    list,
                    font,
                    size,
                    (l.list.x, l.query.y + 2 * l.row),
                    "або перечитайте із запитом збереження.",
                    p.status_text,
                    l.list.w,
                );
            }
            for (i, (r, label)) in l
                .buttons
                .into_iter()
                .zip(["Зберегти копію", "Зберегти…", "Перечитати…"])
                .enumerate()
            {
                button(list, font, size, r, label, p, i == self.focus);
            }
            return;
        }
        draw_box(
            list,
            w,
            h,
            l.query.x,
            l.query.y,
            l.query.w,
            l.query.h,
            p.bg,
            p.panel_border,
        );
        let query = if self.query.is_empty() {
            "Пошук збережених записів…"
        } else {
            &self.query
        };
        let chars = (l.query.w.saturating_sub(12) as f32 / font.char_width_px)
            .floor()
            .max(1.) as usize;
        let snap = self.field.buffer.create_snapshot();
        let col = snap.content.byte_to_char(snap.cursor_offset);
        let first = col.saturating_sub(chars - 1);
        let tail: String = query
            .chars()
            .skip(if self.query.is_empty() { 0 } else { first })
            .take(chars)
            .collect();
        if self.field.selection.mode == crate::selection::SelectionMode::Stream {
            let (a, b) = self.field.selection.offsets(&snap);
            let a = snap.content.byte_to_char(a).max(first);
            let b = snap.content.byte_to_char(b).min(first + chars);
            if b > a {
                draw_rect(
                    list,
                    w,
                    h,
                    l.query.x + 6 + ((a - first) as f32 * font.char_width_px) as usize,
                    l.query.y + 2,
                    ((b - a) as f32 * font.char_width_px) as usize,
                    l.query.h.saturating_sub(4),
                    p.selection,
                );
            }
        }
        text(
            list,
            font,
            size,
            (l.query.x + 6, l.query.y + 3),
            &tail,
            if self.query.is_empty() {
                p.status_text
            } else {
                p.text
            },
            l.query.w - 12,
        );
        draw_rect(
            list,
            w,
            h,
            l.query.x + 6 + ((col - first) as f32 * font.char_width_px) as usize,
            l.query.y + 3,
            1,
            l.query.h.saturating_sub(6),
            p.caret,
        );
        let visible = (l.list.h / l.row).max(1);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        }
        if self.selected >= self.scroll + visible {
            self.scroll = self.selected + 1 - visible;
        }
        for (n, row) in self.rows.iter().skip(self.scroll).take(visible).enumerate() {
            let y = l.list.y + n * l.row;
            let selected = self.scroll + n == self.selected;
            if selected {
                draw_rect(list, w, h, l.list.x, y, l.list.w, l.row, p.selection);
            }
            let label = match &row.hit {
                Some(hit) if !compact => format!(
                    "{}  {}:{}  {}",
                    row.entry.day,
                    hit.line + 1,
                    hit.column + 1,
                    hit.excerpt
                ),
                _ => format!(
                    "{}{}   {} B",
                    row.entry.day,
                    if self.current.as_ref() == Some(&row.entry.day) {
                        " *"
                    } else {
                        ""
                    },
                    row.entry.bytes
                ),
            };
            text(
                list,
                font,
                size,
                (l.list.x + 4, y + 3),
                &label,
                p.text,
                l.list.w - 8,
            );
        }
        if self.rows.is_empty() {
            text(
                list,
                font,
                size,
                (l.list.x, l.list.y),
                if self.busy {
                    "Читання щоденника…"
                } else if self.query.is_empty() {
                    "Записів ще немає. Виберіть «Сьогодні»."
                } else if self.next.is_some() {
                    "Збігів немає. «Ще» шукає в давніших записах."
                } else {
                    "Збігів немає."
                },
                p.status_text,
                l.list.w,
            );
        }
        let status = if self.busy {
            "Пошук…"
        } else if !self.error.is_empty() {
            &self.error
        } else {
            "↑↓ · Enter · Tab: дії · Esc"
        };
        if l.show_status {
            text(
                list,
                font,
                size,
                (l.list.x, l.status_y),
                status,
                p.status_text,
                l.list.w,
            );
        }
        for (i, (r, label)) in l
            .buttons
            .into_iter()
            .zip([
                "Сьогодні",
                "Оновити",
                if self.next.is_some() {
                    "Ще"
                } else {
                    "Усе завантажено"
                },
            ])
            .enumerate()
        {
            button(list, font, size, r, label, p, self.focus == i + 1);
        }
    }
}

pub(super) struct Layout {
    pub(super) card: Rect,
    pub(super) close: Rect,
    pub(super) query: Rect,
    pub(super) list: Rect,
    pub(super) buttons: [Rect; 3],
    pub(super) row: usize,
    pub(super) pad: usize,
    pub(super) status_y: usize,
    pub(super) show_status: bool,
}
impl Layout {
    pub(super) fn new((w, h): (usize, usize), compact: bool) -> Self {
        let small = w < 600 || h < 360;
        let pad = if compact {
            5
        } else if small {
            4
        } else {
            14
        };
        let row = if compact {
            16
        } else if small {
            20
        } else {
            30
        };
        let cw = w.saturating_sub(2 * pad).clamp(1, 960);
        let ch = h.saturating_sub(2 * pad).clamp(1, 650);
        let card = Rect {
            x: (w - cw) / 2,
            y: (h - ch) / 2,
            w: cw,
            h: ch,
        };
        let top = card.y + pad;
        let close = Rect {
            x: card.x + card.w.saturating_sub(pad + 20),
            y: top,
            w: 20,
            h: row,
        };
        let query = Rect {
            x: card.x + pad,
            y: top + row,
            w: cw.saturating_sub(2 * pad),
            h: row,
        };
        let bottom = card.y + ch.saturating_sub(pad + row);
        let list_gap = if small { 0 } else { 4 };
        let show_status = ch >= 5 * row + 2 * pad + list_gap;
        let status_y = bottom.saturating_sub(if show_status { row } else { 0 });
        let list = Rect {
            x: query.x,
            y: query.y + row + list_gap,
            w: query.w,
            h: status_y.saturating_sub(query.y + row + list_gap),
        };
        let gap = if compact { 4 } else { 10 };
        let bw = query.w.saturating_sub(2 * gap) / 3;
        let buttons = std::array::from_fn(|i| Rect {
            x: query.x + i * (bw + gap),
            y: bottom,
            w: bw,
            h: row,
        });
        Self {
            card,
            close,
            query,
            list,
            buttons,
            row,
            pad,
            status_y,
            show_status,
        }
    }
}
fn text(
    list: &mut DrawList,
    font: &mut FontEngine,
    size: (usize, usize),
    at: (usize, usize),
    s: &str,
    color: u32,
    max: usize,
) {
    let (x, y) = at;
    font.draw_string(list, x + max, size.1, x, y, s, color);
}
fn button(
    list: &mut DrawList,
    font: &mut FontEngine,
    size: (usize, usize),
    r: Rect,
    label: &str,
    p: &Palette,
    active: bool,
) {
    draw_box(
        list,
        size.0,
        size.1,
        r.x,
        r.y,
        r.w,
        r.h,
        if active { p.selection } else { p.bg },
        p.panel_border,
    );
    text(
        list,
        font,
        size,
        (r.x + 4, r.y + 3),
        label,
        p.text,
        r.w.saturating_sub(8),
    );
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveState {
    Saved,
    Unsaved,
    Saving,
    Conflict,
    Error,
    Loading,
}
impl SaveState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Saved => "Збережено",
            Self::Unsaved => "Не збережено",
            Self::Saving => "Збереження…",
            Self::Conflict => "Конфлікт…",
            Self::Error => "Помилка збереження…",
            Self::Loading => "Відкриття…",
        }
    }
}
pub(crate) fn bar_height(compact: bool) -> usize {
    if compact {
        18
    } else {
        30
    }
}
pub(crate) fn bar_action(g: crate::chrome::Geometry, x: f32, y: f32) -> Option<Action> {
    if g.toolbar == 0 {
        return None;
    }
    let top = g.top + g.inset;
    if y < top as f32 || y >= (top + g.toolbar) as f32 {
        return None;
    }
    let unit = if g.compact {
        30
    } else if g.width < 600 {
        40
    } else {
        70
    };
    let index = x.max(0.) as usize / unit;
    Some(match index {
        0 => Action::Browse,
        1 => Action::Previous,
        2 => Action::Next,
        3 => Action::Today,
        _ => Action::Save,
    })
}
pub(crate) fn paint_bar(
    list: &mut DrawList,
    font: &mut FontEngine,
    g: crate::chrome::Geometry,
    p: &Palette,
    day: &str,
    state: SaveState,
) {
    if g.toolbar == 0 {
        return;
    }
    let y = g.top + g.inset;
    draw_rect(
        list,
        g.width,
        g.height,
        0,
        y,
        g.width,
        g.toolbar,
        p.status_bg,
    );
    let unit = if g.compact {
        30
    } else if g.width < 600 {
        40
    } else {
        70
    };
    for (i, label) in if g.compact || g.width < 600 {
        ["Дні", "<", ">", "Зараз"]
    } else {
        ["Записи", "< Назад", "Далі >", "Сьогодні"]
    }
    .into_iter()
    .enumerate()
    {
        text(
            list,
            font,
            (g.width, g.height),
            (i * unit + 4, y + 3),
            label,
            p.status_text,
            unit.saturating_sub(8),
        );
    }
    let label = if g.width >= 600 {
        format!("{day}   {}", state.label())
    } else {
        state.label().into()
    };
    text(
        list,
        font,
        (g.width, g.height),
        (4 * unit + 4, y + 3),
        &label,
        if matches!(state, SaveState::Conflict | SaveState::Error) {
            p.status_accent
        } else {
            p.text
        },
        g.width.saturating_sub(4 * unit + 8),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_and_native_panels_keep_search_rows_and_actions_separate() {
        for compact in [false, true] {
            for size in [(256, 96), (256, 128), (256, 160), (320, 200), (980, 700)] {
                let l = Layout::new(size, compact);
                assert!(l.card.x + l.card.w <= size.0 && l.card.y + l.card.h <= size.1);
                assert!(l.list.h >= l.row, "{size:?} compact{compact}");
                assert!(l.query.y + l.query.h <= l.list.y);
                assert!(l.list.y + l.list.h <= l.status_y);
                assert!(l.status_y + if l.show_status { l.row } else { 0 } <= l.buttons[0].y);
                for r in l.buttons {
                    assert!(r.x + r.w <= l.card.x + l.card.w && r.y + r.h <= l.card.y + l.card.h);
                }
                let mut browser = Browser::new(Arc::new(|| {}));
                browser.open = true;
                let mut font = FontEngine::new(if compact { 8. } else { 16. });
                let mut draws = DrawList::default();
                let p = crate::appearance::Appearance::default().palette().unwrap();
                browser.paint(&mut draws, &mut font, size, compact, &p);
                assert!(draws.draws.iter().all(|d| d.rect[0] >= 0.
                    && d.rect[1] >= 0.
                    && d.rect[0] + d.rect[2] <= size.0 as f32 + 0.1
                    && d.rect[1] + d.rect[3] <= size.1 as f32 + 0.1));
            }
        }
    }
}
