//! The one screen, drawn from `State` alone.
//!
//! No bold anywhere: the Linux console shows bold as the bright palette slot, which would change
//! the colour. The Unicode glyphs are those the Terminus console font has.

pub mod layout;

use crate::config::{Config, Glyphs, Panel};
use crate::model::*;
use crate::theme::*;
use chrono::{DateTime, FixedOffset, Utc};
use layout::{Cell, Row};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph, Wrap};
use ratatui::Frame;

struct Symbols {
    dot: &'static str,
    beat: &'static str,
    full: &'static str,
    empty: &'static str,
    down: &'static str,
    up: &'static str,
    mid: &'static str,
    degree: &'static str,
    border: border::Set<'static>,
}

const UNICODE: Symbols =
    Symbols {
        dot: "●", beat: "■", full: "█", empty: "░", down: "↓", up: "↑", mid: "·", degree: "°C", border: border::ROUNDED
    };
const ASCII: Symbols = Symbols {
    dot: "*",
    beat: "=",
    full: "#",
    empty: ".",
    down: "in",
    up: "out",
    mid: "-",
    degree: " C",
    border: border::Set {
        top_left: "+",
        top_right: "+",
        bottom_left: "+",
        bottom_right: "+",
        vertical_left: "|",
        vertical_right: "|",
        horizontal_top: "-",
        horizontal_bottom: "-",
    },
};

const NAME: &str = "Lanterm";

/// Seconds per line in "needs attention".
const SCROLL: i64 = 2;

/// How to draw, as opposed to what.
#[derive(Clone)]
pub struct View {
    pub theme: Theme,
    pub glyphs: Glyphs,
    pub panels: Vec<Panel>,
    pub attention: bool,
    pub recent: bool,
    pub now: DateTime<FixedOffset>,
    /// Page of services; wraps around.
    pub page: usize,
    pub info: bool,
    pub root_shell: bool,
    pub can_quit: bool,
}

impl View {
    pub fn new(config: &Config, theme: Theme, now: DateTime<FixedOffset>) -> Self {
        View {
            theme,
            glyphs: config.display.glyphs,
            panels: config.panels.order.clone(),
            attention: config.panels.attention,
            recent: config.panels.recent,
            now,
            page: 0,
            info: false,
            root_shell: config.keys.root_shell,
            can_quit: true,
        }
    }
}

struct Ui<'a> {
    s: &'a State,
    v: &'a View,
    g: &'static Symbols,
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Pad or cut to exactly `n` columns, counting wide characters as two.
fn fit(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut w = 0;
    for c in s.chars() {
        let cw = Span::raw(c.to_string()).width();
        if w + cw > n {
            break;
        }
        out.push(c);
        w += cw;
    }
    out + &" ".repeat(n - w)
}

fn size(b: u64) -> String {
    let g = b as f64 / 1073741824.0;
    if g >= 1000.0 {
        format!("{:.1}T", g / 1024.0)
    } else if g >= 100.0 {
        format!("{g:.0}G")
    } else {
        format!("{g:.1}G")
    }
}

fn rate(bytes: f64) -> String {
    let b = bytes * 8.0;
    if b >= 1e9 {
        format!("{:.1} Gb/s", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} Mb/s", b / 1e6)
    } else {
        format!("{:.0} kb/s", b / 1e3)
    }
}

/// For narrow panels: bits per second in five columns or fewer.
fn short_rate(bytes: f64) -> String {
    let b = bytes * 8.0;
    if b >= 1e9 {
        format!("{:.1}G", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0}M", b / 1e6)
    } else {
        format!("{:.0}k", b / 1e3)
    }
}

fn share(a: u64, b: u64) -> f64 {
    a as f64 / b.max(1) as f64
}

/// Returns the number of service pages.
pub fn draw(f: &mut Frame, s: &State, v: &View) -> usize {
    let g = if v.glyphs == Glyphs::Ascii { &ASCII } else { &UNICODE };
    let ui = Ui { s, v, g };
    let area = f.area();
    f.render_widget(Block::new().style(Style::new().bg(ui.c(BG)).fg(ui.c(TEXT))), area);
    if area.width < 10 || area.height < 3 {
        let (pill, paint) = ui.pill();
        f.render_widget(Paragraph::new(Span::styled(pill, ui.fg(paint))), area);
        return 1;
    }
    let (w, h) = (area.width, area.height);
    let header = if h >= 30 { 3 } else { 1 };
    let recent = if ui.v.recent && h >= 30 { 3 } else { 0 };
    let panels = ui.panels(w);
    // Full panels only where at least 12 lines are left for services; one line of numbers otherwise.
    let stats =
        if h >= header + recent + 1 + 12 + panels.height && h >= 30 { panels.height } else { (h >= 8 && !panels.list.is_empty()) as u16 };
    let rows = Layout::vertical([
        Constraint::Length(header),
        Constraint::Length(stats),
        Constraint::Min(0),
        Constraint::Length(recent),
        Constraint::Length(1),
    ])
    .split(area);
    ui.header(f, rows[0]);
    if stats > 1 {
        ui.stats(f, rows[1], &panels)
    } else if stats == 1 {
        ui.summary(f, rows[1])
    }
    let (page, pages) = if v.info {
        ui.info(f, rows[2]);
        (0, 1)
    } else if w < 40 || rows[2].height < 7 {
        ui.compact(f, rows[2])
    } else {
        ui.services(f, rows[2])
    };
    if recent > 0 {
        ui.recent(f, rows[3]);
    }
    ui.footer(f, rows[4], page, pages);
    pages
}

/// The stat panels that have something to show, and how they fit.
struct Panels {
    list: Vec<Panel>,
    cols: usize,
    each: u16,
    height: u16,
}

impl Ui<'_> {
    fn c(&self, p: Paint) -> Color {
        self.v.theme.color(p)
    }

    fn fg(&self, p: Paint) -> Style {
        Style::new().fg(self.c(p))
    }

    fn sp(&self, text: impl Into<String>, p: Paint) -> Span<'static> {
        Span::styled(text.into(), self.fg(p))
    }

    fn dot(&self, p: Paint) -> Span<'static> {
        self.sp(format!("{} ", self.g.dot), p)
    }

    fn status(&self, s: Status) -> Paint {
        match s {
            Status::Down => RED,
            Status::Up => GREEN,
            Status::Pending => YELLOW,
            Status::Maintenance => BLUE,
            Status::Stopped => SUBTEXT,
            Status::Unknown => SURFACE,
        }
    }

    fn block(&self) -> Block<'static> {
        Block::bordered().border_set(self.g.border).border_style(self.fg(SURFACE)).padding(Padding::horizontal(1))
    }

    fn panel(&self, title: &str, accent: Paint, right: Option<(String, Paint)>, width: u16) -> Block<'static> {
        let right = right.filter(|(t, _)| t.chars().count() + 10 < width as usize);
        let room = (width as usize).saturating_sub(7 + right.as_ref().map_or(0, |(t, _)| t.chars().count() + 3));
        let b = self.block().title(Line::from(vec![
            self.sp(format!(" {} ", self.g.dot), accent),
            self.sp(format!("{} ", cut(&title.to_lowercase(), room)), accent),
        ]));
        match right {
            Some((t, p)) => b.title(Line::from(self.sp(format!(" {t} "), p)).alignment(Alignment::Right)),
            None => b,
        }
    }

    /// Label, bar in its own colour (red only when high), value.
    fn gauge(&self, label: &str, frac: f64, width: u16, value: String, color: Paint, hot_at: f64) -> Line<'static> {
        let frac = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
        let bar = (width as usize).saturating_sub(7 + value.chars().count());
        let n = (frac * bar as f64).round() as usize;
        Line::from(vec![
            self.sp(fit(label, 5) + " ", SUBTEXT),
            self.sp(self.g.full.repeat(n), if frac >= hot_at { RED } else { color }),
            self.sp(self.g.empty.repeat(bar - n), SURFACE),
            self.sp(format!(" {value}"), TEXT),
        ])
    }

    fn kv(&self, label: &str, value: impl Into<String>, color: Paint) -> Line<'static> {
        Line::from(vec![self.sp(fit(label, 5) + " ", SUBTEXT), self.sp(value, color)])
    }

    fn counts(&self) -> [usize; 5] {
        let mut n = [0; 5];
        for s in self.s.groups.iter().flat_map(|g| &g.services) {
            n[match s.status {
                Status::Up | Status::Maintenance => 0,
                Status::Down => 1,
                Status::Pending => 2,
                Status::Stopped => 3,
                Status::Unknown => 4,
            }] += 1;
        }
        n
    }

    fn age(&self) -> Option<i64> {
        self.s.services_at.map(|t| (self.v.now.with_timezone(&Utc) - t).num_seconds())
    }

    fn pill(&self) -> (String, Paint) {
        let [up, down, pending, _, unknown] = self.counts();
        match self.age() {
            None => (" LOADING ".into(), YELLOW),
            Some(a) if a > 180 => (" STALE ".into(), RED),
            _ if down > 0 => (format!(" {down} DOWN "), RED),
            _ if pending > 0 => (format!(" {pending} CHECKING "), YELLOW),
            _ if unknown > 0 => (format!(" {unknown} UNKNOWN "), YELLOW),
            _ if up == 0 => (" NO SERVICES ".into(), YELLOW),
            _ => (format!(" ALL {up} UP "), GREEN),
        }
    }

    fn header(&self, f: &mut Frame, r: Rect) {
        let [up, down, pending, stopped, _] = self.counts();
        let (pill, paint) = self.pill();
        let inner = if r.height >= 3 {
            let b = self.block().title(self.sp(format!(" {NAME} "), SUBTEXT));
            let i = b.inner(r);
            f.render_widget(b, r);
            i
        } else {
            r
        };
        let mut left = vec![self.sp(cut(&self.s.title, 30), MAUVE), self.sp("  ", SUBTEXT)];
        if !self.s.subtitle.is_empty() && inner.width >= 60 {
            left.push(self.sp(format!("{}  {}  ", self.g.mid, cut(&self.s.subtitle, 30)), SUBTEXT));
        }
        left.push(Span::styled(pill, Style::new().fg(self.c(BG)).bg(self.c(paint))));
        let left = Line::from(left);

        let now = self.v.now;
        let mut right = vec![];
        if inner.width >= 60 {
            right.push(self.sp(now.format("%a %d %b  ").to_string(), SUBTEXT));
        }
        right.push(self.sp(now.format("%H:%M").to_string(), YELLOW));
        if let Some(a) = self.age().filter(|a| *a <= 180 && inner.width >= 100) {
            right.push(self.sp(format!("   {a}s ago"), SUBTEXT));
        }
        let right = Line::from(right);

        let mut mid = vec![
            self.dot(GREEN),
            self.sp(format!("{up} up   "), TEXT),
            self.dot(RED),
            self.sp(format!("{down} down   "), if down > 0 { RED } else { TEXT }),
            self.dot(YELLOW),
            self.sp(format!("{pending} pending"), TEXT),
        ];
        if stopped > 0 {
            mid.extend([self.sp("   ", TEXT), self.dot(SUBTEXT), self.sp(format!("{stopped} off"), TEXT)]);
        }
        let mid = Line::from(mid);
        let (lw, rw, mw, w) = (left.width() as u16, right.width() as u16, mid.width() as u16, inner.width);
        f.render_widget(Paragraph::new(left), inner);
        if lw + rw < w {
            f.render_widget(Paragraph::new(right).alignment(Alignment::Right), inner);
        }
        let x = (w.saturating_sub(mw)) / 2;
        let mut end = lw;
        if x > lw + 2 && x + mw + 2 < w.saturating_sub(rw) {
            f.render_widget(Paragraph::new(mid), Rect { x: inner.x + x, width: mw, ..inner });
            end = x + mw;
        }
        // Without a border to sit on, the name goes before the date, if there is room to spare.
        let nw = NAME.len() as u16;
        if r.height < 3 && end + nw + rw + 6 <= w {
            f.render_widget(Paragraph::new(self.sp(NAME, SUBTEXT)), Rect { x: inner.x + w - rw - nw - 3, width: nw, ..inner });
        }
    }

    fn panels(&self, width: u16) -> Panels {
        let list: Vec<Panel> = self
            .v
            .panels
            .iter()
            .copied()
            .filter(|p| match p {
                Panel::Host => true,
                Panel::Gpu => !self.s.gpus.is_empty() || !matches!(self.s.models, Models::Off),
                Panel::Storage => !self.s.disks.is_empty() || self.s.host.net.is_some(),
                Panel::Guests => self.s.guests.is_some(),
            })
            .collect();
        if list.is_empty() {
            return Panels { list, cols: 1, each: 0, height: 0 };
        }
        let cols = layout::columns(width).min(list.len());
        let want = |p: &Panel| match p {
            Panel::Host | Panel::Guests => 4,
            Panel::Gpu => self.gpu_lines(40).len(),
            Panel::Storage => self.s.disks.len() + 1,
        };
        let each = list.iter().map(want).max().unwrap_or(4).clamp(4, 7) as u16 + 3;
        // One spare line keeps the panels from looking cramped, as long as it is only one row of them.
        let rows = list.len().div_ceil(cols) as u16;
        let each = if rows > 1 { each - 1 } else { each };
        Panels { list, cols, each, height: each * rows }
    }

    fn stats(&self, f: &mut Frame, r: Rect, p: &Panels) {
        for (i, chunk) in p.list.chunks(p.cols).enumerate() {
            let y = r.y + i as u16 * p.each;
            let row = Rect { y, height: p.each, ..r };
            let cells = Layout::horizontal(vec![Constraint::Ratio(1, chunk.len() as u32); chunk.len()]).split(row);
            for (panel, cell) in chunk.iter().zip(cells.iter()) {
                self.stat(f, *cell, *panel);
            }
        }
    }

    fn stat(&self, f: &mut Frame, r: Rect, p: Panel) {
        let w = r.width.saturating_sub(4);
        let room = r.height.saturating_sub(2) as usize;
        let (b, lines) = match p {
            Panel::Host => self.host(r.width, w),
            Panel::Gpu => {
                let right = match &self.s.gpus[..] {
                    [] => None,
                    [g] => Some((g.name.clone(), SUBTEXT)),
                    many => Some((format!("{} cards", many.len()), SUBTEXT)),
                };
                (self.panel("gpu", GREEN, right, r.width), self.gpu_lines(w))
            }
            Panel::Storage => self.storage(r.width, w, room),
            Panel::Guests => self.guests(r.width, room),
        };
        f.render_widget(Paragraph::new(self.capped(lines, room)).block(b), r);
    }

    /// Never drop lines in silence.
    fn capped(&self, mut lines: Vec<Line<'static>>, room: usize) -> Vec<Line<'static>> {
        if lines.len() > room && room > 0 {
            let more = lines.len() - room + 1;
            lines.truncate(room - 1);
            lines.push(Line::from(self.sp(format!("+{more} more"), SUBTEXT)));
        }
        lines
    }

    fn uptime(&self) -> String {
        let u = self.s.host.uptime_s;
        if u >= 86400 {
            format!("up {}d {}h", u / 86400, u % 86400 / 3600)
        } else {
            format!("up {}h {}m", u / 3600, u % 3600 / 60)
        }
    }

    fn temp(&self, t: f64, hot: f64) -> (String, Paint) {
        (format!("{t:.0}{}", self.g.degree), if t >= hot { RED } else { PEACH })
    }

    fn host(&self, width: u16, w: u16) -> (Block<'static>, Vec<Line<'static>>) {
        let h = &self.s.host;
        let mut lines = vec![
            self.gauge("cpu", h.cpu_pct / 100.0, w, format!("{:>3.0}%", h.cpu_pct), BLUE, 0.9),
            self.gauge("ram", share(h.mem_used, h.mem_total), w, format!("{}/{}", size(h.mem_used), size(h.mem_total)), MAUVE, 0.9),
            self.kv("load", format!("{:.2}  {:.2}  {:.2}", h.load[0], h.load[1], h.load[2]), TEXT),
        ];
        if let Some((t, p)) = h.cpu_temp.map(|t| self.temp(t, 80.0)) {
            lines.push(self.kv("temp", t, p));
        }
        (self.panel("host", MAUVE, Some((self.uptime(), SUBTEXT)), width), lines)
    }

    fn gpu_lines(&self, w: u16) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        let vram = |g: &Gpu| format!("{}/{}", size(g.mem_used), size(g.mem_total));
        match &self.s.gpus[..] {
            [g] => {
                if let Some(u) = g.util {
                    lines.push(self.gauge("util", u / 100.0, w, format!("{u:>3.0}%"), GREEN, 0.97));
                }
                if g.mem_total > 0 {
                    lines.push(self.gauge("vram", share(g.mem_used, g.mem_total), w, vram(g), TEAL, 0.97));
                }
                let watts = g.power.map(|p| format!("{p:.0} W"));
                match (g.temp.map(|t| self.temp(t, 85.0)), watts) {
                    (Some((t, p)), w) => lines.push(self.kv("temp", format!("{t}   {}", w.unwrap_or_default()), p)),
                    (None, Some(w)) => lines.push(self.kv("power", w, PEACH)),
                    _ => {}
                }
            }
            many => lines.extend(many.iter().enumerate().map(|(i, g)| {
                let value = format!("{:>3.0}%  {}", g.util.unwrap_or(0.0), vram(g));
                self.gauge(&format!("gpu{i}"), g.util.unwrap_or(0.0) / 100.0, w, value, GREEN, 0.97)
            })),
        }
        match &self.s.models {
            Models::Off => {}
            Models::Unreachable => lines.push(self.kv("model", "server not answering", RED)),
            Models::Loaded(m) if m.is_empty() => lines.push(self.kv("model", "idle", SUBTEXT)),
            Models::Loaded(m) => lines.push(self.kv("model", m.join(", "), GREEN)),
        }
        lines
    }

    fn storage(&self, width: u16, w: u16, room: usize) -> (Block<'static>, Vec<Line<'static>>) {
        let title = if self.s.host.net.is_some() { format!("storage {} network", self.g.mid) } else { "storage".into() };
        let disks = self
            .s
            .disks
            .iter()
            .map(|d| {
                let frac = share(d.used, d.size);
                self.gauge(&d.label, frac, w, format!("{:>3.0}% of {}", 100.0 * frac, size(d.size)), PEACH, 0.9)
            })
            .collect();
        let rate = if w < 36 { short_rate } else { rate };
        let net = self.s.host.net.as_ref().map(|n| {
            Line::from(vec![
                self.sp(fit("net", 6), SUBTEXT),
                self.sp(format!("{} ", self.g.down), SKY),
                self.sp(format!("{:<11}", rate(n.rx)), TEXT),
                self.sp(format!("{} ", self.g.up), PINK),
                self.sp(rate(n.tx), TEXT),
            ])
        });
        // The network line stays when there are many disks.
        let mut lines = self.capped(disks, room.saturating_sub(net.is_some() as usize));
        lines.extend(net);
        (self.panel(&title, PEACH, None, width), lines)
    }

    fn guests(&self, width: u16, room: usize) -> (Block<'static>, Vec<Line<'static>>) {
        let list = self.s.guests.as_deref().unwrap_or_default();
        let running = list.iter().filter(|g| g.running).count();
        let vms = list.iter().filter(|g| g.vm).count();
        let right = (format!("{running}/{} running", list.len()), if running < list.len() { YELLOW } else { SUBTEXT });
        let mut lines = vec![self.kv("kind", format!("{} containers {} {vms} vm", list.len() - vms, self.g.mid), TEXT)];
        let off: Vec<_> = list
            .iter()
            .filter(|g| !g.running)
            .map(|g| self.kv("off", format!("{} {}", g.id, g.name.as_deref().unwrap_or("")), YELLOW))
            .collect();
        if off.is_empty() {
            lines.push(self.kv("state", "all running", GREEN));
        }
        lines.extend(self.capped(off, room.saturating_sub(1)));
        (self.panel("guests", SKY, Some(right), width), lines)
    }

    /// The stat panels in one line, as many as fit.
    fn summary(&self, f: &mut Frame, r: Rect) {
        let s = self.s;
        let h = &s.host;
        let mut items: Vec<(String, String, Paint)> = Vec::new();
        for p in &self.v.panels {
            match p {
                Panel::Host => {
                    let hot = |v: f64| if v >= 0.9 { RED } else { TEXT };
                    let ram = share(h.mem_used, h.mem_total);
                    items.push(("cpu".into(), format!("{:.0}%", h.cpu_pct), hot(h.cpu_pct / 100.0)));
                    items.push(("ram".into(), format!("{:.0}%", 100.0 * ram), hot(ram)));
                }
                Panel::Gpu => items.extend(s.gpus.iter().map(|g| ("gpu".to_string(), format!("{:.0}%", g.util.unwrap_or(0.0)), TEXT))),
                Panel::Storage => items.extend(s.disks.iter().map(|d| {
                    let v = share(d.used, d.size);
                    (d.label.clone(), format!("{:.0}%", 100.0 * v), if v >= 0.9 { RED } else { TEXT })
                })),
                Panel::Guests => items.extend(
                    s.guests
                        .iter()
                        .map(|g| ("guests".to_string(), format!("{}/{}", g.iter().filter(|g| g.running).count(), g.len()), TEXT)),
                ),
            }
        }
        let mut spans = Vec::new();
        let mut used = 0;
        for (label, value, paint) in items {
            let len = label.chars().count() + value.chars().count() + 4;
            if used + len > r.width as usize + 3 {
                break;
            }
            used += len;
            spans.extend([self.sp(format!("{label} "), SUBTEXT), self.sp(format!("{value}   "), paint)]);
        }
        f.render_widget(Paragraph::new(Line::from(spans)), r);
    }

    fn services(&self, f: &mut Frame, r: Rect) -> (usize, usize) {
        if self.s.groups.is_empty() {
            let text = if self.s.services_at.is_none() {
                "looking at this host..."
            } else {
                "no services found; press i to see what could not be read"
            };
            f.render_widget(Paragraph::new(self.sp(text, SUBTEXT)).block(self.panel("services", BLUE, None, r.width)), r);
            return (0, 1);
        }
        let sizes: Vec<usize> = self.s.groups.iter().map(|g| g.services.len()).collect();
        let items = self.attention();
        // On a narrow screen an all-quiet box is a waste of lines.
        let show = self.v.attention && (layout::columns(r.width) > 1 || !items.is_empty());
        let plan = layout::plan(&sizes, show.then_some(items.len()), r.width, r.height);
        let page = self.v.page % plan.pages.len();
        let mut y = r.y;
        for Row { height, cells } in &plan.pages[page] {
            let row = Rect { y, height: *height, ..r };
            y += height;
            let areas = Layout::horizontal(vec![Constraint::Ratio(1, cells.len() as u32); cells.len()]).split(row);
            for (cell, area) in cells.iter().zip(areas.iter()) {
                match cell {
                    Cell::Attention => self.draw_attention(f, *area, &items),
                    Cell::Group { group, from, to, part, parts } => {
                        let title = if *parts > 1 {
                            format!("{} {part}/{parts}", self.s.groups[*group].name)
                        } else {
                            self.s.groups[*group].name.clone()
                        };
                        self.group(f, *area, &self.s.groups[*group], &title, *from..*to, plan.density);
                    }
                }
            }
        }
        (page, plan.pages.len())
    }

    fn group(&self, f: &mut Frame, r: Rect, g: &Group, title: &str, range: std::ops::Range<usize>, density: u16) {
        let down = g.services.iter().filter(|s| s.status == Status::Down).count();
        let right = if down > 0 { (format!("{down} down"), RED) } else { (g.services.len().to_string(), SUBTEXT) };
        let w = r.width.saturating_sub(4) as usize;
        let lines: Vec<Line> = {
            // In one-line mode names get the room they need; the history takes what is left.
            let shown = &g.services[range];
            let longest = shown.iter().map(|s| Span::raw(s.name.as_str()).width()).max().unwrap_or(0).max(14);
            shown.iter().flat_map(|s| self.service(s, w, density, longest)).collect()
        };
        f.render_widget(Paragraph::new(lines).block(self.panel(title, g.accent, Some(right), r.width)), r);
    }

    fn strip(&self, s: &Service, n: usize) -> Vec<Span<'static>> {
        let b = &s.track.beats;
        b[b.len() - n.min(b.len())..].iter().map(|b| self.sp(self.g.beat, self.status(*b))).collect()
    }

    fn service(&self, s: &Service, w: usize, density: u16, longest: usize) -> Vec<Line<'static>> {
        let up = match (s.status, s.track.uptime) {
            (Status::Stopped, _) => "off".into(),
            (Status::Unknown, _) => "?".into(),
            (_, Some(p)) if p >= 0.9995 => "100%".into(),
            (_, Some(p)) => format!("{:.1}%", p * 100.0),
            _ => String::new(),
        };
        let up_paint = if s.track.uptime.is_some_and(|p| p < 0.99) { YELLOW } else { SUBTEXT };
        let name_paint = match s.status {
            Status::Down => RED,
            Status::Stopped | Status::Unknown => SUBTEXT,
            _ => TEXT,
        };
        let beats = if density > 1 { 0 } else { w.saturating_sub(2 + longest + 1 + 7).min(s.track.beats.len()) };
        let name = fit(&s.name, w.saturating_sub(2 + 7 + beats));
        let mut first = vec![self.dot(self.status(s.status)), self.sp(name, name_paint)];
        if density > 1 {
            first.push(self.sp(format!("{up:>7}"), up_paint));
            let mut second = vec![Span::raw("  ")];
            second.extend(self.strip(s, w.saturating_sub(2)));
            let mut lines = vec![Line::from(first), Line::from(second)];
            if density == 3 {
                lines.push(Line::raw(""));
            }
            lines
        } else {
            first.push(self.sp(format!("{up:>6} "), up_paint));
            first.extend(self.strip(s, beats));
            vec![Line::from(first)]
        }
    }

    /// Names in plain columns, for screens with no room for boxes. What is wrong comes first.
    fn compact(&self, f: &mut Frame, r: Rect) -> (usize, usize) {
        let mut all: Vec<&Service> = self.s.groups.iter().flat_map(|g| &g.services).collect();
        all.sort_by_key(|s| !s.status.is_bad());
        let cols = (r.width / 24).max(1) as usize;
        let per_page = (cols * r.height as usize).max(1);
        let pages = all.len().div_ceil(per_page).max(1);
        let page = self.v.page % pages;
        let width = r.width / cols as u16;
        for (i, s) in all.iter().skip(page * per_page).take(per_page).enumerate() {
            let (x, y) = ((i / r.height as usize) as u16 * width, (i % r.height as usize) as u16);
            let paint = if s.status == Status::Down { RED } else { TEXT };
            let line = Line::from(vec![self.dot(self.status(s.status)), self.sp(fit(&s.name, width.saturating_sub(3) as usize), paint)]);
            f.render_widget(Paragraph::new(line), Rect { x: r.x + x, y: r.y + y, width, height: 1 });
        }
        (page, pages)
    }

    fn ago(&self, t: DateTime<Utc>) -> String {
        let s = (self.v.now.with_timezone(&Utc) - t).num_seconds().max(0);
        match s {
            0..90 => "now".into(),
            90..3600 => format!("{}m", s / 60),
            3600..86400 => format!("{}h", s / 3600),
            _ => format!("{}d", s / 86400),
        }
    }

    /// What is wrong now, then what recovered: (bad now, name, when).
    fn attention(&self) -> Vec<(bool, String, String)> {
        // Sorted by: down, failed or pending, recovered; then the newest first.
        let mut items: Vec<(u8, Option<DateTime<Utc>>, String, String)> = Vec::new();
        for s in self.s.groups.iter().flat_map(|g| &g.services) {
            if s.status.is_bad() {
                let what = if s.status == Status::Down { "down" } else { "wait" };
                let when = s.track.since.map(|(t, open)| format!(" {}{}", if open { ">" } else { "" }, self.ago(t))).unwrap_or_default();
                items.push((
                    if s.status == Status::Down { 0 } else { 1 },
                    s.track.since.map(|s| s.0),
                    s.name.clone(),
                    format!("{what}{when}"),
                ));
            } else if let Some(t) = s.track.last_bad {
                items.push((2, Some(t), s.name.clone(), format!("back {}", self.ago(t))));
            }
        }
        items.extend(self.s.failed_units.iter().map(|u| (1, None, u.clone(), "failed unit".into())));
        items.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        items.into_iter().map(|(rank, _, name, when)| (rank < 2, name, when)).collect()
    }

    /// The items move up one line at a time and come round again, so each one gets its turn in any height.
    fn draw_attention(&self, f: &mut Frame, r: Rect, items: &[(bool, String, String)]) {
        let bad = items.iter().filter(|i| i.0).count();
        let right = (bad > 0).then(|| (format!("{bad} now"), RED));
        let b = self.panel("needs attention", if bad > 0 { RED } else { YELLOW }, right, r.width);
        let w = b.inner(r).width as usize;
        let mut lines: Vec<Line> = items
            .iter()
            .map(|(bad, name, when)| {
                let room = w.saturating_sub(when.chars().count() + 1);
                Line::from(vec![self.sp(fit(name, room) + " ", TEXT), self.sp(when.clone(), if *bad { RED } else { YELLOW })])
            })
            .collect();
        if lines.is_empty() {
            lines = vec![Line::from(self.sp("all quiet", GREEN)), Line::from(self.sp("nothing failed in recent checks", SUBTEXT))];
        } else {
            // At least one empty line shows where the list starts again.
            let round = (lines.len() + 1).max(b.inner(r).height as usize);
            lines.resize(round, Line::raw(""));
            lines.rotate_left(self.v.now.timestamp().div_euclid(SCROLL).rem_euclid(round as i64) as usize);
        }
        f.render_widget(Paragraph::new(lines).block(b), r);
    }

    /// One line of activity: as many events as fit, turning to the next few every 6 s.
    fn recent(&self, f: &mut Frame, r: Rect) {
        let n = self.s.events.len();
        let b = self.panel("recent", LAVENDER, (n > 0).then(|| (format!("{n} events"), SUBTEXT)), r.width);
        let w = b.inner(r).width as usize;
        if n == 0 {
            f.render_widget(Paragraph::new(self.sp("nothing yet", SUBTEXT)).block(b), r);
            return;
        }
        let mut pages: Vec<Vec<Span>> = vec![Vec::new()];
        let mut used = 0;
        for e in &self.s.events {
            let when = e.when.with_timezone(self.v.now.offset());
            let stamp = if when.date_naive() == self.v.now.date_naive() { when.format("%H:%M") } else { when.format("%d %b") }.to_string();
            let paint = match (e.source, e.ok) {
                (_, false) => RED,
                (Source::Git, _) => MAUVE,
                _ => TEAL,
            };
            let spans = vec![self.dot(paint), self.sp(format!("{stamp} "), SUBTEXT), self.sp(cut(&e.text, 64), TEXT), Span::raw("    ")];
            let len = spans.iter().map(Span::width).sum::<usize>();
            // The gap after the last event may fall off the edge.
            if used + len > w + 4 && used > 0 {
                pages.push(Vec::new());
                used = 0;
            }
            used += len;
            if let Some(p) = pages.last_mut() {
                p.extend(spans);
            }
        }
        let page = (self.v.now.timestamp() / 6).rem_euclid(pages.len() as i64) as usize;
        f.render_widget(Paragraph::new(Line::from(pages.swap_remove(page))).block(b), r);
    }

    fn info(&self, f: &mut Frame, r: Rect) {
        let mut lines: Vec<Line> = Vec::new();
        if self.s.notes.is_empty() {
            lines.push(Line::from(self.sp("Every source could be read.", GREEN)));
        }
        for n in &self.s.notes {
            lines.push(Line::from(vec![self.dot(YELLOW), self.sp(n.clone(), TEXT)]));
            lines.push(Line::raw(""));
        }
        lines.push(Line::from(self.sp("Run `lanterm discover --dry-run` for the full list. Press i to go back.", SUBTEXT)));
        let b = self.panel("what Lanterm cannot see", YELLOW, None, r.width);
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }).block(b), r);
    }

    fn footer(&self, f: &mut Frame, r: Rect, page: usize, pages: usize) {
        let mut keys: Vec<(String, Paint, String)> = Vec::new();
        if pages > 1 {
            keys.push(("arrows".into(), LAVENDER, format!("page {}/{pages}", page + 1)));
        }
        if !self.s.notes.is_empty() {
            keys.push(("i".into(), YELLOW, format!("{} not visible", self.s.notes.len())));
        }
        // The input that is on now stands out.
        let mut on = None;
        if let Some(tv) = &self.s.tv {
            keys.extend(tv.inputs.iter().map(|i| (i.key.to_string(), SKY, format!("tv: {}", i.label))));
            on = tv.current.as_ref().map(|label| format!("tv: {label}"));
        }
        if self.v.root_shell {
            keys.push(("s".into(), MAUVE, "root shell".into()));
        }
        keys.push(("r".into(), TEAL, "redraw".into()));
        if self.v.can_quit {
            keys.push(("q".into(), PEACH, "quit".into()));
        }
        let note = self.s.tv.as_ref().and_then(|tv| tv.note.as_ref());
        let right = match (note, self.s.screen) {
            (Some((text, ok, at)), _) if (self.v.now.with_timezone(&Utc) - at).num_seconds() < 6 => {
                self.sp(format!("{text}  "), if *ok { GREEN } else { RED })
            }
            (_, Some(screen)) => {
                let kind = if screen == Screen::Tv { "TV" } else { "Monitor" };
                self.sp(format!("{kind} connected to {}  ", cut(&self.s.hostname, 30)), SUBTEXT)
            }
            _ => self.sp("", SUBTEXT),
        };
        // On a narrow screen the first key matters more.
        let first = keys.first().map_or(0, |(k, _, text)| k.chars().count() + text.chars().count() + 1);
        let right = if 1 + first + 2 + right.width() > r.width as usize { self.sp("", SUBTEXT) } else { right };
        // What does not fit is dropped from the end, so page and access hints stay longest.
        let mut spans = vec![Span::raw(" ")];
        let mut used = 1 + right.width();
        for (k, p, text) in keys {
            let len = k.chars().count() + text.chars().count() + 5;
            if used + len > r.width as usize + 4 {
                break;
            }
            used += len;
            let paint = if on.as_ref() == Some(&text) { TEXT } else { SUBTEXT };
            spans.extend([self.sp(k, p), self.sp(format!(" {text}    "), paint)]);
        }
        f.render_widget(Paragraph::new(Line::from(spans)), r);
        if (right.width() as u16) < r.width {
            f.render_widget(Paragraph::new(Line::from(right)).alignment(Alignment::Right), r);
        }
    }
}
