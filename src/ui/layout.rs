//! Fitting any number of services on any screen.
//!
//! Groups flow down the columns, like text in a newspaper. Three densities are tried (name, history
//! and a gap; name and history; one line), the same one for all groups. Whole groups are preferred. The
//! roomiest plan that fits on one page wins; if none does, the plan with the fewest pages.
//!
//! On one page, whole groups may change columns to make the columns about equally high. Each column keeps
//! the order of the config.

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
    /// Empty lines between two groups in a column.
    pub gap: u16,
}

pub fn columns(width: u16) -> usize {
    ((width / 38).max((width / 30).min(4)) as usize).max(1)
}

fn lines(services: usize, density: u16) -> u16 {
    // At density 3 the last service needs no gap after it.
    (services as u16).saturating_mul(density).saturating_sub((density == 3) as u16)
}

pub fn plan(sizes: &[usize], cols: usize, height: u16) -> Plan {
    let mut best: Option<Plan> = None;
    for (density, split) in [(3, false), (2, false), (2, true), (1, false), (1, true)] {
        if !split {
            // Groups stand further apart than services, if that fits.
            for gap in [3, 2, 1] {
                if let Some(page) = balance(sizes, density, gap, cols, height) {
                    return Plan { pages: vec![page], gap };
                }
            }
        }
        let Some(all) = flow(sizes, density, 1, split, height) else { continue };
        if all.len() <= cols {
            return Plan { pages: vec![all], gap: 1 };
        }
        let pages: Vec<_> = all.chunks(cols).map(<[Column]>::to_vec).collect();
        if best.as_ref().is_none_or(|b| pages.len() < b.pages.len()) {
            best = Some(Plan { pages, gap: 1 });
        }
    }
    best.unwrap_or(Plan { pages: vec![vec![]], gap: 1 })
}

/// Whole groups in at most `cols` columns, as even as can be. None if they do not fit.
fn balance(sizes: &[usize], density: u16, gap: u16, cols: usize, height: u16) -> Option<Vec<Column>> {
    struct Search<'a> {
        groups: &'a [(usize, u16)],
        gap: u16,
        cols: usize,
        /// Which column each group is in, on the way and at best, and how high the columns are there.
        at: Vec<usize>,
        best: Option<Vec<usize>>,
        score: (u16, u32),
        steps: usize,
    }
    impl Search<'_> {
        fn go(&mut self, high: &mut Vec<u16>) {
            let Some(&(_, h)) = self.groups.get(self.at.len()) else {
                let score = (high.iter().copied().max().unwrap_or(0), high.iter().map(|h| (*h as u32).pow(2)).sum());
                if score < self.score {
                    self.score = score;
                    self.best = Some(self.at.clone());
                }
                return;
            };
            // Only the first empty column: the others would give the same picture in another order.
            for c in 0..(high.len() + 1).min(self.cols) {
                if self.steps == 0 {
                    return;
                }
                self.steps -= 1;
                let new = c == high.len();
                let was = if new { 0 } else { high[c] };
                let now = was.saturating_add(h).saturating_add(if new { 0 } else { self.gap });
                if now > self.score.0 {
                    continue;
                }
                if new {
                    high.push(now);
                } else {
                    high[c] = now;
                }
                self.at.push(c);
                self.go(high);
                self.at.pop();
                if new {
                    high.pop();
                } else {
                    high[c] = was;
                }
            }
        }
    }
    let groups: Vec<(usize, u16)> =
        sizes.iter().enumerate().filter(|(_, n)| **n > 0).map(|(g, n)| (g, lines(*n, density).saturating_add(1))).collect();
    // In order first, as low as that goes; the search then looks for something more even.
    let even = (2..=height).find_map(|h| flow(sizes, density, gap, false, h).filter(|c| c.len() <= cols).map(|c| (h, c)));
    let top = even.as_ref().map_or(height, |(h, _)| *h);
    // The limit is only reached with very many groups.
    let mut search = Search { groups: &groups, gap, cols, at: Vec::new(), best: None, score: (top, u32::MAX), steps: 20_000 };
    search.go(&mut Vec::new());
    let Some(best) = search.best else { return even.map(|(_, c)| c) };
    let mut out = vec![Column::new(); best.iter().max().map_or(0, |c| c + 1)];
    for ((group, _), c) in groups.iter().zip(best) {
        out[c].push(Cell { group: *group, from: 0, to: sizes[*group], part: 1, parts: 1, density });
    }
    Some(out)
}

/// As many columns as it takes, none higher than `height`. None if that cannot be done.
fn flow(sizes: &[usize], density: u16, gap: u16, split: bool, height: u16) -> Option<Vec<Column>> {
    let mut done: Vec<Column> = Vec::new();
    let mut column: Column = Vec::new();
    let mut used = 0;
    for (group, services) in sizes.iter().enumerate() {
        let mut from = 0;
        while from < *services {
            let left = *services - from;
            let before = if used > 0 { gap } else { 0 };
            // The heading takes a line too.
            let free = height.saturating_sub(used + before + 1);
            let fits = (1..=left).take_while(|n| lines(*n, density) <= free).last().unwrap_or(0);
            // A lone service under a heading is a poor start for a group that goes on elsewhere.
            if fits == left || (split && (fits > 1 || (fits == 1 && used == 0))) {
                let cell = Cell { group, from, to: from + fits, part: 1, parts: 1, density };
                used += before + cell.height();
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

    fn need(c: &Column, gap: u16) -> u16 {
        c.iter().map(Cell::height).sum::<u16>() + (c.len() as u16).saturating_sub(1) * gap
    }

    #[test]
    fn the_usual_screen_has_room_and_even_columns() {
        let p = plan(&[3, 4, 5, 3, 3, 3, 3], 3, 35);
        assert_eq!((p.pages.len(), p.pages[0].len()), (1, 3));
        for c in p.pages[0].iter().flatten() {
            assert_eq!((c.parts, c.density), (1, 3));
        }
        let heights: Vec<u16> = p.pages[0].iter().map(|c| need(c, p.gap)).collect();
        assert!(heights.iter().max().unwrap() - heights.iter().min().unwrap() < 12, "{heights:?}");
    }

    #[test]
    fn twenty_nine_services_leave_no_hole() {
        let sizes = [3, 3, 5, 4, 3, 5, 6];
        let p = plan(&sizes, 3, 32);
        assert_eq!((p.pages.len(), p.pages[0].len(), p.gap), (1, 3, 2));
        let heights: Vec<u16> = p.pages[0].iter().map(|c| need(c, p.gap)).collect();
        assert!(heights.iter().all(|h| (31..=32).contains(h)), "{heights:?}");
        assert!(p.pages[0].iter().all(|c| c.windows(2).all(|c| c[0].group < c[1].group && c[0].density == c[1].density)));
    }

    #[test]
    fn whole_groups_before_gaps() {
        let p = plan(&[5, 5, 5, 5, 5, 5], 3, 30);
        assert_eq!(p.pages.len(), 1);
        assert!(p.pages[0].iter().flatten().all(|c| c.parts == 1 && c.density == 2));
    }

    #[test]
    fn every_service_is_placed_and_every_page_fits() {
        let sets: [&[usize]; 7] = [&[], &[1], &[3, 4, 5, 3, 3, 3, 3], &[200], &[1; 60], &[40, 1, 1, 17], &[7, 90, 2, 2, 33]];
        for set in sets {
            for cols in 1..8 {
                for h in [2, 3, 5, 9, 14, 21, 31, 60, 110] {
                    let p = plan(set, cols, h);
                    let mut seen = vec![0; set.len()];
                    for page in &p.pages {
                        assert!(page.len() <= cols);
                        for column in page {
                            assert!(need(column, p.gap) <= h, "{set:?} {cols} columns, {h} high");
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

    #[test]
    fn bigger_screens_do_not_need_more_pages() {
        let s = [20, 30, 8, 14];
        let pages = |cols, h| plan(&s, cols, h).pages.len();
        assert!(pages(2, 20) >= pages(4, 31) && pages(4, 31) >= pages(8, 80));
        assert_eq!(pages(8, 80), 1);
    }
}
