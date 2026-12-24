//! Fitting any number of services on any screen.
//!
//! Groups are cells in a grid. Three densities are tried (name, history and a gap; name and history;
//! one line). Whole groups are preferred; groups that are too tall are split across cells. The roomiest
//! plan that fits on one page wins; if none does, the plan with the fewest pages.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Services `from..to` of a group; `part` of `parts` when it is split.
    Group {
        group: usize,
        from: usize,
        to: usize,
        part: usize,
        parts: usize,
    },
    Attention,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub height: u16,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Lines per service: 3, 2 or 1.
    pub density: u16,
    pub pages: Vec<Vec<Row>>,
}

/// Fewest lines a cell can use: borders and one line.
pub const MIN_HEIGHT: u16 = 3;
const ATTENTION_MIN: u16 = 4;

pub fn columns(width: u16) -> usize {
    ((width / 38).max((width / 30).min(4)) as usize).max(1)
}

fn lines(services: usize, density: u16) -> u16 {
    // At density 3 the last service needs no gap after it.
    (services as u16).saturating_mul(density).saturating_sub((density == 3) as u16)
}

/// `sizes`: services per group. `attention`: lines the attention cell would like, or None to leave it out.
pub fn plan(sizes: &[usize], attention: Option<usize>, width: u16, height: u16) -> Plan {
    let cols = columns(width);
    // On a very short screen the services come first.
    let attention = attention.filter(|_| height >= 9);
    // In one column the attention cell always has a row of its own.
    let room = height - attention.filter(|_| cols == 1).map_or(0, |a| attention_height(a, true));
    let mut best: Option<Plan> = None;
    // Whole groups with their history first; then split groups; one line per service last.
    let whole = [(3, 1), (2, 1)];
    let split = [3, 2, 1].into_iter().flat_map(|d| (1..=6u16).map(move |rows| (d, rows)));
    for (i, (density, rows)) in whole.into_iter().chain(split).enumerate() {
        let cap = (room / rows).max(MIN_HEIGHT) - 2;
        let per_cell = if density == 3 { (cap + 1) / 3 } else { cap / density } as usize;
        if per_cell == 0 || (i < whole.len() && sizes.iter().any(|n| *n > per_cell)) {
            continue;
        }
        let pages = pack(sizes, per_cell, density, attention, cols, height);
        if pages.len() <= 1 {
            return Plan { density, pages };
        }
        if best.as_ref().is_none_or(|b| pages.len() < b.pages.len()) {
            best = Some(Plan { density, pages });
        }
    }
    best.unwrap_or(Plan { density: 1, pages: vec![vec![]] })
}

fn pack(sizes: &[usize], per_cell: usize, density: u16, attention: Option<usize>, cols: usize, height: u16) -> Vec<Vec<Row>> {
    let mut cells = Vec::new();
    for (group, n) in sizes.iter().enumerate() {
        let parts = n.div_ceil(per_cell);
        // Even parts look better than one full cell and a stub.
        let (each, extra) = (n / parts.max(1), n % parts.max(1));
        let mut from = 0;
        for part in 0..parts {
            let to = from + each + (part < extra) as usize;
            cells.push(Cell::Group { group, from, to, part: part + 1, parts });
            from = to;
        }
    }
    let mut pages = Vec::new();
    let mut page: Vec<Cell> = Vec::new();
    for c in cells {
        page.push(c);
        if page.len() > 1 && need(&grid(&page, density, attention, cols)) > height {
            let last = page.pop();
            pages.push(grid(&page, density, attention, cols));
            page = last.into_iter().collect();
        }
    }
    if !page.is_empty() || pages.is_empty() {
        pages.push(grid(&page, density, attention, cols));
    }
    for p in &mut pages {
        stretch(p, height);
    }
    pages
}

/// Beside groups it takes the row's height, so it asks for the minimum there.
fn attention_height(wanted: usize, own_row: bool) -> u16 {
    if own_row {
        (wanted.min(3) as u16 + 2).max(ATTENTION_MIN)
    } else {
        ATTENTION_MIN
    }
}

fn need(rows: &[Row]) -> u16 {
    rows.iter().map(|r| r.height).sum()
}

fn grid(cells: &[Cell], density: u16, attention: Option<usize>, cols: usize) -> Vec<Row> {
    let mut all = cells.to_vec();
    if attention.is_some() {
        all.push(Cell::Attention);
    }
    all.chunks(cols)
        .map(|c| Row {
            height: c
                .iter()
                .map(|c| match c {
                    Cell::Group { from, to, .. } => lines(to - from, density) + 2,
                    Cell::Attention => attention_height(attention.unwrap_or(0), cols == 1),
                })
                .max()
                .unwrap_or(MIN_HEIGHT),
            cells: c.to_vec(),
        })
        .collect()
}

/// Share spare lines between the rows; shrink the last row when even one cell is too tall.
fn stretch(rows: &mut [Row], height: u16) {
    let used = need(rows);
    if rows.is_empty() {
        return;
    }
    if used > height {
        let mut over = used - height;
        for r in rows.iter_mut().rev() {
            let cut = over.min(r.height);
            r.height -= cut;
            over -= cut;
        }
        return;
    }
    let (n, spare) = (rows.len() as u16, height - used);
    for (i, r) in rows.iter_mut().enumerate() {
        r.height += spare / n + ((i as u16) < spare % n) as u16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(p: &Plan, sizes: &[usize]) {
        let mut seen: Vec<usize> = vec![0; sizes.len()];
        for c in p.pages.iter().flatten().flat_map(|r| &r.cells) {
            if let Cell::Group { group, from, to, .. } = c {
                assert_eq!(seen[*group], *from, "in order, nothing skipped");
                seen[*group] = *to;
            }
        }
        assert_eq!(seen, sizes);
    }

    #[test]
    fn the_usual_screen_is_four_by_two() {
        let p = plan(&[3, 4, 5, 3, 3, 3, 3], Some(4), 160, 31);
        assert_eq!((p.density, p.pages.len(), p.pages[0].len()), (3, 1, 2));
        assert_eq!(p.pages[0][1].cells.last(), Some(&Cell::Attention));
    }

    #[test]
    fn whole_groups_before_gaps() {
        let p = plan(&[3, 3, 5, 4, 3, 5, 6], Some(1), 160, 31);
        assert_eq!((p.density, p.pages.len(), p.pages[0].len()), (2, 1, 2));
    }

    #[test]
    fn every_service_is_placed_and_every_page_fits() {
        let sets: [&[usize]; 7] = [&[], &[1], &[3, 4, 5, 3, 3, 3, 3], &[200], &[1; 60], &[40, 1, 1, 17], &[7, 90, 2, 2, 33]];
        for sizes in sets {
            for w in [30, 60, 80, 120, 160, 240, 400] {
                for h in [3, 5, 9, 14, 21, 31, 60, 110] {
                    for a in [None, Some(0), Some(6)] {
                        let p = plan(sizes, a, w, h);
                        covered(&p, sizes);
                        for page in &p.pages {
                            assert!(need(page) <= h, "{sizes:?} {w}x{h}");
                            for r in page.iter().filter(|r| r.cells.iter().any(|c| matches!(c, Cell::Group { .. }))) {
                                for c in &r.cells {
                                    if let Cell::Group { from, to, .. } = c {
                                        assert!(lines(to - from, p.density) + 2 <= r.height, "{sizes:?} {w}x{h}: cut off");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn bigger_screens_do_not_need_more_pages() {
        let sizes = [20, 30, 8, 14];
        let pages = |w, h| plan(&sizes, Some(3), w, h).pages.len();
        assert!(pages(80, 20) >= pages(160, 31) && pages(160, 31) >= pages(320, 80));
        assert_eq!(pages(320, 80), 1);
    }
}
