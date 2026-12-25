//! Fitting any number of services on any screen.
//!
//! Groups flow down the columns, like text in a newspaper. The first of these that fits wins: whole groups,
//! groups split over columns, sections that each roll in a window of their own, and last, pages. So only a
//! screen with too many groups for a few lines each needs pages, and there nothing rolls.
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
    /// How many are visible at a time. Fewer than there are: they roll.
    pub show: usize,
}

impl Cell {
    /// With the heading.
    pub fn height(&self) -> u16 {
        1 + lines(self.show, self.density)
    }

    pub fn rolls(&self) -> bool {
        self.show < self.to - self.from
    }
}

pub type Column = Vec<Cell>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub pages: Vec<Vec<Column>>,
    /// Empty lines between two groups in a column.
    pub gap: u16,
    /// Columns the width is divided in.
    pub cols: usize,
}

/// One way to try: lines per service, whether groups may be split over columns, and how many columns.
pub type Try = (u16, bool, usize);

pub fn columns(width: u16) -> usize {
    ((width / 38).max((width / 30).min(4)) as usize).max(1)
}

fn lines(services: usize, density: u16) -> u16 {
    // At density 3 the last service needs no gap after it.
    (services as u16).saturating_mul(density).saturating_sub((density == 3) as u16)
}

/// The first of `tries` that shows everything; else sections that roll, else pages, both one line per service
/// in at most `cols` columns.
pub fn plan(sizes: &[usize], tries: &[Try], cols: usize, height: u16) -> Plan {
    for &(density, split, cols) in tries {
        if split {
            if let Some(all) = flow(sizes, density, 1, true, height).filter(|all| all.len() <= cols) {
                return Plan { pages: vec![all], gap: 1, cols };
            }
        } else {
            // Groups stand further apart than services, if that fits.
            for gap in [3, 2, 1] {
                if let Some(page) = balance(sizes, density, gap, cols, height) {
                    return Plan { pages: vec![page], gap, cols };
                }
            }
        }
    }
    if let Some(plan) = rolling(sizes, cols, height) {
        return plan;
    }
    let all = flow(sizes, 1, 1, true, height).unwrap_or_default();
    let pages = if all.is_empty() { vec![vec![]] } else { all.chunks(cols).map(<[Column]>::to_vec).collect() };
    Plan { pages, gap: 1, cols }
}

/// Fewest lines a section that rolls is worth.
const WINDOW: usize = 3;

/// Everything on one page: small groups whole, the others in windows as high as fits, where they roll.
fn rolling(sizes: &[usize], cols: usize, height: u16) -> Option<Plan> {
    let total: usize = sizes.iter().sum();
    // A group with more than a column's share of the services gets several columns.
    let mut pieces: Vec<Cell> = Vec::new();
    for (group, &n) in sizes.iter().enumerate().filter(|(_, n)| **n > 0) {
        let parts = (n * cols / total).clamp(1, cols);
        for p in 0..parts {
            pieces.push(Cell { group, from: n * p / parts, to: n * (p + 1) / parts, part: p + 1, parts, density: 1, show: 0 });
        }
    }
    let windows = |most: usize| -> Vec<usize> { pieces.iter().map(|c| (c.to - c.from).min(most)).collect() };
    let highest = |gap: u16| {
        let fits = |most: usize| balance(&windows(most), 1, gap, cols, height).map(|c| (most, c));
        let mut best = fits(WINDOW)?;
        let (mut low, mut high) = (WINDOW, height as usize);
        while low + 1 < high {
            let mid = (low + high) / 2;
            match fits(mid) {
                Some(b) => (low, best) = (mid, b),
                None => high = mid,
            }
        }
        Some(best)
    };
    // More space between groups, unless that makes the windows small.
    let (gap, (_, mut page)) = highest(2).filter(|(most, _)| *most > 5).map(|b| (2, b)).or_else(|| Some((1, highest(1)?)))?;
    for column in &mut page {
        for c in column.iter_mut() {
            *c = Cell { show: c.show, ..pieces[c.group].clone() };
        }
        // What is left of the column goes to those that roll.
        let mut free = height.saturating_sub(high(column, gap));
        while free > 0 && column.iter().any(Cell::rolls) {
            for c in column.iter_mut().filter(|c| c.rolls()).take(free as usize) {
                c.show += 1;
                free -= 1;
            }
        }
    }
    Some(Plan { pages: vec![page], gap, cols })
}

fn high(c: &Column, gap: u16) -> u16 {
    c.iter().map(Cell::height).sum::<u16>() + (c.len() as u16).saturating_sub(1) * gap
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
        out[c].push(Cell { group: *group, from: 0, to: sizes[*group], part: 1, parts: 1, density, show: sizes[*group] });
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
                let cell = Cell { group, from, to: from + fits, part: 1, parts: 1, density, show: fits };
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

    /// As for cards: three lines per service, then two, then one.
    fn cards(sizes: &[usize], cols: usize, height: u16) -> Plan {
        plan(sizes, &[(3, false, cols), (2, false, cols), (2, true, cols), (1, false, cols), (1, true, cols)], cols, height)
    }

    #[test]
    fn the_usual_screen_has_room_and_even_columns() {
        let p = cards(&[3, 4, 5, 3, 3, 3, 3], 3, 35);
        assert_eq!((p.pages.len(), p.pages[0].len()), (1, 3));
        for c in p.pages[0].iter().flatten() {
            assert_eq!((c.parts, c.density), (1, 3));
        }
        let heights: Vec<u16> = p.pages[0].iter().map(|c| high(c, p.gap)).collect();
        assert!(heights.iter().max().unwrap() - heights.iter().min().unwrap() < 12, "{heights:?}");
    }

    #[test]
    fn twenty_nine_services_leave_no_hole() {
        let sizes = [3, 3, 5, 4, 3, 5, 6];
        let p = cards(&sizes, 3, 32);
        assert_eq!((p.pages.len(), p.pages[0].len(), p.gap), (1, 3, 2));
        let heights: Vec<u16> = p.pages[0].iter().map(|c| high(c, p.gap)).collect();
        assert!(heights.iter().all(|h| (31..=32).contains(h)), "{heights:?}");
        assert!(p.pages[0].iter().all(|c| c.windows(2).all(|c| c[0].group < c[1].group && c[0].density == c[1].density)));
    }

    #[test]
    fn whole_groups_before_gaps() {
        let p = cards(&[5, 5, 5, 5, 5, 5], 3, 30);
        assert_eq!(p.pages.len(), 1);
        assert!(p.pages[0].iter().flatten().all(|c| c.parts == 1 && c.density == 2));
    }

    #[test]
    fn every_service_is_placed_and_every_page_fits() {
        let sets: [&[usize]; 7] = [&[], &[1], &[3, 4, 5, 3, 3, 3, 3], &[200], &[1; 60], &[40, 1, 1, 17], &[7, 90, 2, 2, 33]];
        for set in sets {
            for cols in 1..8 {
                for h in [2, 3, 5, 9, 14, 21, 31, 60, 110] {
                    let p = cards(set, cols, h);
                    let mut seen = vec![0; set.len()];
                    for page in &p.pages {
                        assert!(page.len() <= cols);
                        for column in page {
                            assert!(high(column, p.gap) <= h, "{set:?} {cols} columns, {h} high");
                            for c in column {
                                assert_eq!(seen[c.group], c.from, "in order, nothing skipped");
                                assert!(!c.rolls() || (c.show >= WINDOW && p.pages.len() == 1), "never both");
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
    fn too_many_services_roll_in_their_own_sections() {
        // A long group rolls; the small ones stand still and are whole.
        let p = cards(&[3, 90, 4, 5], 3, 30);
        assert_eq!(p.pages.len(), 1);
        let cells: Vec<&Cell> = p.pages[0].iter().flatten().collect();
        for c in &cells {
            assert_eq!(c.rolls(), c.group == 1, "{c:?}");
        }
        assert!(cells.iter().filter(|c| c.group == 1).count() == 2, "it gets more than one column");
        // Nothing is left empty while something rolls.
        assert!(p.pages[0].iter().all(|c| !c.iter().any(Cell::rolls) || high(c, p.gap) == 30));
        // One very long group uses every column.
        assert_eq!(cards(&[500], 3, 30).pages[0].len(), 3);
        // Too many groups for three lines each: pages.
        assert!(cards(&[9; 60], 3, 30).pages.len() > 1);
    }

    #[test]
    fn bigger_screens_do_not_need_more_pages() {
        let s = [20, 30, 8, 14];
        let pages = |cols, h| cards(&s, cols, h).pages.len();
        assert!(pages(2, 20) >= pages(4, 31) && pages(4, 31) >= pages(8, 80));
        assert_eq!(pages(8, 80), 1);
    }
}
