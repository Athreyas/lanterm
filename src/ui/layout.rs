//! Fitting any number of services on any screen.
//!
//! Groups flow down the columns, like text in a newspaper. Three densities are tried (name, history
//! and a gap; name and history; one line). Whole groups are preferred. The roomiest plan that fits on
//! one page wins, with its columns evened out; if none does, the plan with the fewest pages.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub services: usize,
    /// Always one line per service.
    pub compact: bool,
}

/// Services `from..to` of a group; `part` of `parts` when it is split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub group: usize,
    pub from: usize,
    pub to: usize,
    pub part: usize,
    pub parts: usize,
    /// Lines per service: 3, 2 or 1.
    pub density: u16,
}

impl Cell {
    /// With the heading.
    pub fn height(&self) -> u16 {
        1 + lines(self.to - self.from, self.density)
    }
}

pub type Column = Vec<Cell>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub pages: Vec<Vec<Column>>,
}

pub fn columns(width: u16) -> usize {
    ((width / 38).max((width / 30).min(4)) as usize).max(1)
}

fn lines(services: usize, density: u16) -> u16 {
    // At density 3 the last service needs no gap after it.
    (services as u16).saturating_mul(density).saturating_sub((density == 3) as u16)
}

pub fn plan(sizes: &[Size], cols: usize, height: u16) -> Plan {
    let mut best: Option<Plan> = None;
    for (density, split) in [(3, false), (2, false), (2, true), (1, false), (1, true)] {
        let Some(mut all) = flow(sizes, density, split, height) else { continue };
        if all.len() <= cols {
            if !split {
                // The lowest height that still fits makes the columns about even.
                all = (2..height).find_map(|h| flow(sizes, density, split, h).filter(|c| c.len() <= cols)).unwrap_or(all);
            }
            return Plan { pages: vec![all] };
        }
        let pages: Vec<_> = all.chunks(cols).map(<[Column]>::to_vec).collect();
        if best.as_ref().is_none_or(|b| pages.len() < b.pages.len()) {
            best = Some(Plan { pages });
        }
    }
    best.unwrap_or(Plan { pages: vec![vec![]] })
}

/// As many columns as it takes, none higher than `height`. None if that cannot be done.
fn flow(sizes: &[Size], density: u16, split: bool, height: u16) -> Option<Vec<Column>> {
    let mut done: Vec<Column> = Vec::new();
    let mut column: Column = Vec::new();
    let mut used = 0;
    for (group, size) in sizes.iter().enumerate() {
        let density = if size.compact { 1 } else { density };
        let mut from = 0;
        while from < size.services {
            let left = size.services - from;
            // A blank line between groups, and the heading.
            let free = height.saturating_sub(used + (used > 0) as u16 + 1);
            let fits = (1..=left).take_while(|n| lines(*n, density) <= free).last().unwrap_or(0);
            // A lone service under a heading is a poor start for a group that goes on elsewhere.
            if fits == left || (split && (fits > 1 || (fits == 1 && used == 0))) {
                let cell = Cell { group, from, to: from + fits, part: 1, parts: 1, density };
                used += (used > 0) as u16 + cell.height();
                from = cell.to;
                column.push(cell);
            } else if used == 0 {
                return None;
            } else {
                done.push(std::mem::take(&mut column));
                used = 0;
            }
        }
    }
    done.push(column);
    let mut parts = vec![0; sizes.len()];
    for c in done.iter_mut().flatten() {
        parts[c.group] += 1;
        c.part = parts[c.group];
    }
    for c in done.iter_mut().flatten() {
        c.parts = parts[c.group];
    }
    Some(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(n: &[usize]) -> Vec<Size> {
        n.iter().map(|n| Size { services: *n, compact: false }).collect()
    }

    fn need(c: &Column) -> u16 {
        c.iter().map(Cell::height).sum::<u16>() + (c.len() as u16).saturating_sub(1)
    }

    #[test]
    fn the_usual_screen_has_room_and_even_columns() {
        let mut s = sizes(&[3, 4, 5, 3, 3, 3, 3]);
        s[3].compact = true;
        let p = plan(&s, 3, 35);
        assert_eq!((p.pages.len(), p.pages[0].len()), (1, 3));
        for c in p.pages[0].iter().flatten() {
            assert_eq!((c.parts, c.density), (1, if c.group == 3 { 1 } else { 3 }));
        }
        let heights: Vec<u16> = p.pages[0].iter().map(need).collect();
        assert!(heights.iter().max().unwrap() - heights.iter().min().unwrap() < 12, "{heights:?}");
    }

    #[test]
    fn whole_groups_before_gaps() {
        let p = plan(&sizes(&[5, 5, 5, 5, 5, 5]), 3, 30);
        assert_eq!(p.pages.len(), 1);
        assert!(p.pages[0].iter().flatten().all(|c| c.parts == 1 && c.density == 2));
    }

    #[test]
    fn every_service_is_placed_and_every_page_fits() {
        let sets: [&[usize]; 7] = [&[], &[1], &[3, 4, 5, 3, 3, 3, 3], &[200], &[1; 60], &[40, 1, 1, 17], &[7, 90, 2, 2, 33]];
        for set in sets {
            for cols in 1..8 {
                for h in [2, 3, 5, 9, 14, 21, 31, 60, 110] {
                    for compact in [false, true] {
                        let mut s = sizes(set);
                        s.iter_mut().step_by(2).for_each(|s| s.compact = compact);
                        let p = plan(&s, cols, h);
                        let mut seen = vec![0; set.len()];
                        for page in &p.pages {
                            assert!(page.len() <= cols);
                            for column in page {
                                assert!(need(column) <= h, "{set:?} {cols} columns, {h} high");
                                for c in column {
                                    assert_eq!(seen[c.group], c.from, "in order, nothing skipped");
                                    seen[c.group] = c.to;
                                }
                            }
                        }
                        assert_eq!(seen, set);
                    }
                }
            }
        }
    }

    #[test]
    fn bigger_screens_do_not_need_more_pages() {
        let s = sizes(&[20, 30, 8, 14]);
        let pages = |cols, h| plan(&s, cols, h).pages.len();
        assert!(pages(2, 20) >= pages(4, 31) && pages(4, 31) >= pages(8, 80));
        assert_eq!(pages(8, 80), 1);
    }
}
