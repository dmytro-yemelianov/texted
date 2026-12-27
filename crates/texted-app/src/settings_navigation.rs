//! Two-level settings navigation. Section IDs stay internal to the appearance UI;
//! grouping and layout never change the persisted appearance model.
use super::{
    Rect, ARCHIVE_TAB, DESIGN_TAB, FLOURISH_TAB, INITIAL_TAB, LACE_TAB, MOTION_TAB, ORN_TAB,
    PALETTE_TAB, STYLE_TAB, WRITING_TAB,
};

pub(super) struct Group {
    pub name: &'static str,
    pub sections: &'static [usize],
}
pub(super) const GROUPS: [Group; 3] = [
    Group {
        name: "Редактор",
        sections: &[PALETTE_TAB, STYLE_TAB, WRITING_TAB, INITIAL_TAB, DESIGN_TAB],
    },
    Group {
        name: "Екран",
        sections: &[2, 3, 4, 5, 13],
    },
    Group {
        name: "Орнаменти",
        sections: &[LACE_TAB, ORN_TAB, FLOURISH_TAB, ARCHIVE_TAB, MOTION_TAB],
    },
];
pub(super) fn group_of(section: usize) -> usize {
    GROUPS
        .iter()
        .position(|g| g.sections.contains(&section))
        .expect("each settings section belongs to a group")
}
pub(super) fn order() -> impl Iterator<Item = usize> {
    GROUPS.iter().flat_map(|g| g.sections.iter().copied())
}
pub(super) enum Strip {
    Titles(Vec<Rect>),
    Pager {
        back: Rect,
        title: Rect,
        forward: Rect,
    },
}

pub(super) fn strip(panel: Rect, compact: bool, root: bool, names: &[&str]) -> Strip {
    let cell = if compact { 8 } else { 9 };
    let pad = if compact { 8 } else { 16 };
    let start = panel.x + pad;
    let end = panel.x + panel.w.saturating_sub(if root { 28 } else { pad });
    let room = end.saturating_sub(start);
    let at = |x, w| Rect {
        x,
        y: panel.y
            + match (compact, root) {
                (true, true) => 2,
                (true, false) => 18,
                (false, true) => 8,
                (false, false) => 40,
            },
        w,
        h: if compact { 16 } else { 28 },
    };
    for gap in [if compact { 16 } else { 24 }, cell] {
        let widths = names.iter().map(|name| name.chars().count() * cell + gap);
        if widths.clone().sum::<usize>().saturating_sub(gap) <= room {
            let mut x = start;
            let last = names.len() - 1;
            return Strip::Titles(
                widths
                    .enumerate()
                    .map(|(i, w)| {
                        let r = at(x, if i == last { w - gap } else { w });
                        x += w;
                        r
                    })
                    .collect(),
            );
        }
    }
    let arrow = (2 * cell).min(room / 3);
    let title = names
        .iter()
        .map(|s| s.chars().count() * cell)
        .max()
        .unwrap_or(0)
        .min(room.saturating_sub(2 * arrow));
    Strip::Pager {
        back: at(start, arrow),
        title: at(start + arrow, title),
        forward: at(start + arrow + title, arrow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_partition_sections_and_both_navigation_rows_fit() {
        let mut sections = order().collect::<Vec<_>>();
        sections.sort_unstable();
        assert_eq!(sections, (0..super::super::TABS.len()).collect::<Vec<_>>());
        assert!(GROUPS
            .iter()
            .all(|g| !g.sections.is_empty() && g.sections.len() <= 5));
        for compact in [false, true] {
            for width in [152, 304, 688, 880] {
                let panel = Rect {
                    x: 8,
                    y: 16,
                    w: width,
                    h: 600,
                };
                for group in &GROUPS {
                    for root in [false, true] {
                        let names = if root {
                            GROUPS.iter().map(|g| g.name).collect::<Vec<_>>()
                        } else {
                            group
                                .sections
                                .iter()
                                .map(|&s| super::super::TABS[s].name)
                                .collect()
                        };
                        let rects = match strip(panel, compact, root, &names) {
                            Strip::Titles(r) => r,
                            Strip::Pager {
                                back,
                                title,
                                forward,
                            } => vec![back, title, forward],
                        };
                        for r in &rects {
                            assert!(
                                r.x >= panel.x
                                    && r.x + r.w
                                        <= panel.x + panel.w
                                            - if root {
                                                28
                                            } else if compact {
                                                8
                                            } else {
                                                16
                                            }
                            );
                        }
                        assert!(rects.windows(2).all(|r| r[0].x + r[0].w <= r[1].x));
                        assert!(rects
                            .iter()
                            .all(|r| r.y + r.h <= panel.y + if compact { 34 } else { 68 }));
                    }
                }
            }
        }
    }
}
