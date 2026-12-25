//! The one screen, drawn from `State` alone.
//!
//! No bold anywhere: the Linux console shows bold as the bright palette slot, which would change
//! the colour. The Unicode glyphs are those that Debian's console fonts have; these have no part blocks
//! such as "▄".

pub mod layout;

use crate::config::{Config, Glyphs, Look, Panel};
use crate::model::*;
use crate::theme::*;
use chrono::{DateTime, FixedOffset, Utc};
use layout::Plan;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};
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
    /// Where a text was cut.
    more: &'static str,
    border: border::Set<'static>,
}

/// Bars and history are the heavy line: it joins up and leaves space above and below. On the console a full
/// block would touch the next line, "░" is coarse dots, and "■" has gaps.
const UNICODE: Symbols =
    Symbols {
        dot: "●", beat: "━", full: "━", empty: "━", down: "↓", up: "↑", mid: "·", degree: "°C", more: "…", border: border::ROUNDED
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
    more: "..",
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

/// Seconds per line in the lists that roll.
pub const SCROLL: i64 = 2;

/// Empty columns between two columns of text `width` wide in all.
fn gap(width: u16) -> u16 {
    if width >= 110 {
        5
    } else {
        3
    }
}

/// How to draw, as opposed to what.
#[derive(Clone)]
pub struct View {
    pub theme: Theme,
    pub glyphs: Glyphs,
    pub look: Look,
    pub panels: Vec<Panel>,
    pub attention: bool,
    pub recent: bool,
    pub now: DateTime<FixedOffset>,
    /// Page of services; wraps around.
    pub page: usize,
    /// How far what rolls has rolled, in lines. None: it follows the clock.
    pub roll: Option<i64>,
    pub info: bool,
    pub root_shell: bool,
    pub can_quit: bool,
}

impl View {
    pub fn new(config: &Config, theme: Theme, now: DateTime<FixedOffset>) -> Self {
        View {
            theme,
            glyphs: config.display.glyphs,
            look: config.display.view,
            panels: config.panels.order.clone(),
            attention: config.panels.attention,
            recent: config.panels.recent,
            now,
            page: 0,
            roll: None,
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

/// Column `i` of `n`, all equally wide.
fn column(r: Rect, i: usize, n: usize) -> Rect {
    let gap = gap(r.width);
    let width = (r.width + gap) / n.max(1) as u16;
    Rect { x: r.x + i as u16 * width, width: width.saturating_sub(gap), ..r }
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
    let tall = h >= 30;
    // Empty lines between two sections: more than between two services, when there is room.
    let space = if h >= 40 { 2 } else { 1 };
    // Nothing touches the edge of a TV.
    let margin = (w >= 80) as u16;
    let screen = Rect { x: margin, width: w - 2 * margin, ..area };
    let header = if tall { 3 } else { 1 };
    ui.header(f, Rect { height: header, ..screen });
    let mut body = Rect { y: header, height: h - header - space, ..screen };

    // The right side belongs to what is wrong and what happened.
    let has_side = w >= 80 && h >= 12 && (v.attention || v.recent);
    let side = if has_side { (body.width * 27 / 100).clamp(28, 56) } else { 0 };
    let gutter = gap(body.width - side.min(body.width));
    let main = body.width - if has_side { side + gutter } else { 0 };

    // Full panels only when they do not cost a page of services; one line of numbers otherwise.
    let panels = ui.panels(main, space);
    let line = if h >= 8 && !v.panels.is_empty() { 1 + (h >= 20) as u16 } else { 0 };
    let full = tall
        && panels.height > 0
        && body.height >= panels.height + 10
        && (v.look == Look::Table
            || ui.plan(main, body.height - panels.height).pages.len() <= ui.plan(main, body.height - line).pages.len());
    if !full && line > 0 {
        ui.summary(f, Rect { height: 1, ..body });
        body = Rect { y: body.y + line, height: body.height.saturating_sub(line), ..body };
    }
    let mut rest = Rect { width: main, ..body };
    if full {
        ui.stats(f, rest, &panels);
        rest = Rect { y: rest.y + panels.height, height: rest.height - panels.height, ..rest };
    }
    if has_side {
        let x = body.x + main;
        let rule = vec![Line::from(ui.sp(g.border.vertical_left, SURFACE)); body.height as usize];
        f.render_widget(Paragraph::new(rule), Rect { x: x + gutter / 2, width: 1, ..body });
        ui.side(f, Rect { x: x + gutter, width: side, ..body }, space);
    } else {
        ui.below(f, &mut rest);
    }
    let shown = if v.info {
        ui.info(f, rest);
        Shown { page: 0, pages: 1, rolls: false }
    } else if w < 40 || rest.height < 7 {
        ui.compact(f, rest)
    } else if v.look == Look::Table && !s.groups.is_empty() {
        ui.table(f, rest)
    } else {
        ui.services(f, rest)
    };
    ui.footer(f, Rect { y: h - 1, height: 1, ..area }, &shown);
    shown.pages
}

/// What came of the services.
struct Shown {
    page: usize,
    pages: usize,
    rolls: bool,
}

struct Gauge {
    label: String,
    frac: f64,
    value: String,
    color: Paint,
    hot_at: f64,
}

fn gauge(label: &str, frac: f64, value: String, color: Paint, hot_at: f64) -> Gauge {
    Gauge { label: label.into(), frac, value, color, hot_at }
}

/// The stat panels that have something to show, and how they fit.
struct Panels {
    list: Vec<Panel>,
    cols: usize,
    /// Height of one, with the `space` below it.
    each: u16,
    space: u16,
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

    /// A coloured title, and perhaps a word at the right end. No frame: colour and space do that work.
    fn heading(&self, title: &str, accent: Paint, right: Option<(String, Paint)>, width: u16) -> Line<'static> {
        let (title, width) = (title.to_lowercase(), width as usize);
        let right = right.filter(|(t, _)| Span::raw(title.as_str()).width().min(20) + t.chars().count() + 2 <= width);
        let room = width - right.as_ref().map_or(0, |(t, _)| t.chars().count() + 1);
        let mut spans = vec![self.sp(fit(&title, room), accent)];
        spans.extend(right.map(|(t, p)| self.sp(format!(" {t}"), p)));
        Line::from(spans)
    }

    fn section(&self, f: &mut Frame, r: Rect, heading: Line<'static>, mut lines: Vec<Line<'static>>) {
        lines.insert(0, heading);
        f.render_widget(Paragraph::new(lines), r);
    }

    /// Label, bar in its own colour (red only when high), value. All bars of a panel have the same length.
    fn gauges(&self, width: u16, list: Vec<Gauge>) -> Vec<Line<'static>> {
        let room = list.iter().map(|g| g.value.chars().count()).max().unwrap_or(0);
        let bar = (width as usize).saturating_sub(7 + room);
        let line = |g: Gauge| {
            let frac = if g.frac.is_finite() { g.frac.clamp(0.0, 1.0) } else { 0.0 };
            let n = (frac * bar as f64).round() as usize;
            Line::from(vec![
                self.sp(fit(&g.label, 5) + " ", SUBTEXT),
                self.sp(self.g.full.repeat(n), if frac >= g.hot_at { RED } else { g.color }),
                self.sp(self.g.empty.repeat(bar - n), SURFACE),
                self.sp(format!(" {:>room$}", g.value), TEXT),
            ])
        };
        list.into_iter().map(line).collect()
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
            let line = self.g.border.horizontal_top;
            let name = format!(" {NAME} ");
            let rest = (r.width as usize).saturating_sub(name.len() + 1);
            let rule = Line::from(vec![self.sp(line, SURFACE), self.sp(name, SUBTEXT), self.sp(line.repeat(rest), SURFACE)]);
            f.render_widget(Paragraph::new(rule), Rect { height: 1, ..r });
            Rect { y: r.y + 1, height: 1, ..r }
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
        // Without a rule to sit on, the name goes before the date, if there is room to spare.
        let nw = NAME.len() as u16;
        if r.height < 3 && end + nw + rw + 6 <= w {
            f.render_widget(Paragraph::new(self.sp(NAME, SUBTEXT)), Rect { x: inner.x + w - rw - nw - 3, width: nw, ..inner });
        }
    }

    fn panels(&self, width: u16, space: u16) -> Panels {
        let list: Vec<Panel> = self
            .v
            .panels
            .iter()
            .copied()
            .filter(|p| match p {
                Panel::Host => true,
                Panel::Gpu => !self.s.gpus.is_empty() || !matches!(self.s.models, Models::Off),
                Panel::Storage => !self.s.disks.is_empty() || self.s.host.net.is_some(),
                // One line under "host", or a panel of its own when that one is hidden.
                Panel::Guests => self.s.guests.is_some() && !self.v.panels.contains(&Panel::Host),
            })
            .collect();
        if list.is_empty() {
            return Panels { list, cols: 1, each: 0, space, height: 0 };
        }
        let cols = (((width + gap(width)) / (26 + gap(width))) as usize).clamp(1, list.len());
        let want = |p: &Panel| match p {
            Panel::Host => 3 + self.s.guests.is_some() as usize,
            Panel::Guests => 1,
            Panel::Gpu => self.gpu_lines(40).len(),
            Panel::Storage => self.s.disks.len() + self.s.host.net.is_some() as usize,
        };
        // The heading, and empty lines below.
        let each = list.iter().map(want).max().unwrap_or(4).clamp(1, 6) as u16 + 1 + space;
        let rows = list.len().div_ceil(cols) as u16;
        Panels { list, cols, each, space, height: each * rows }
    }

    fn stats(&self, f: &mut Frame, r: Rect, p: &Panels) {
        for (i, panel) in p.list.iter().enumerate() {
            let cell = column(r, i % p.cols, p.cols);
            self.stat(f, Rect { y: r.y + (i / p.cols) as u16 * p.each, height: p.each - p.space, ..cell }, *panel);
        }
    }

    fn stat(&self, f: &mut Frame, r: Rect, p: Panel) {
        let w = r.width;
        let room = r.height.saturating_sub(1) as usize;
        let (heading, lines) = match p {
            Panel::Host => (self.heading("host", MAUVE, Some((self.uptime(), SUBTEXT)), w), self.host(w)),
            Panel::Gpu => {
                let right = match &self.s.gpus[..] {
                    [] => None,
                    [g] => Some((g.name.clone(), SUBTEXT)),
                    many => Some((format!("{} cards", many.len()), SUBTEXT)),
                };
                (self.heading("gpu", GREEN, right, w), self.gpu_lines(w))
            }
            Panel::Storage => (self.heading("storage", PEACH, None, w), self.storage(w, room)),
            Panel::Guests => (self.heading("guests", SKY, None, w), self.guests(w).into_iter().collect()),
        };
        self.section(f, r, heading, self.capped(lines, room));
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

    fn host(&self, w: u16) -> Vec<Line<'static>> {
        let h = &self.s.host;
        let load = if w < 32 { format!("{:.2}", h.load[0]) } else { format!("{:.2}  {:.2}  {:.2}", h.load[0], h.load[1], h.load[2]) };
        let mut load = self.kv("load", load, TEXT);
        if let Some((t, p)) = h.cpu_temp.map(|t| self.temp(t, 80.0)) {
            load.push_span(self.sp(format!("   {t}"), p));
        }
        let ram = format!("{}/{}", size(h.mem_used), size(h.mem_total));
        let mut lines = self.gauges(
            w,
            vec![
                gauge("cpu", h.cpu_pct / 100.0, format!("{:.0}%", h.cpu_pct), BLUE, 0.9),
                gauge("ram", share(h.mem_used, h.mem_total), ram, MAUVE, 0.9),
            ],
        );
        lines.push(load);
        lines.extend(self.guests(w).filter(|_| self.v.panels.contains(&Panel::Guests)));
        lines
    }

    /// All guests in one line, with the names of those that are off if they fit.
    fn guests(&self, w: u16) -> Option<Line<'static>> {
        let list = self.s.guests.as_deref()?;
        let off: Vec<&str> = list.iter().filter(|g| !g.running).map(|g| g.name.as_deref().unwrap_or(&g.id)).collect();
        let count = format!("{}/{}", list.len() - off.len(), list.len());
        let mut line = self.kv("guest", if off.is_empty() { format!("{count} running") } else { count.clone() }, TEXT);
        if !off.is_empty() {
            let names = format!("   {} off", off.join(", "));
            let fits = 6 + count.len() + Span::raw(names.as_str()).width() <= w as usize;
            line.push_span(self.sp(if fits { names } else { format!("   {} off", off.len()) }, YELLOW));
        }
        Some(line)
    }

    fn gpu_lines(&self, w: u16) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        let vram = |g: &Gpu| format!("{}/{}", size(g.mem_used), size(g.mem_total));
        match &self.s.gpus[..] {
            [g] => {
                let util = g.util.map(|u| gauge("util", u / 100.0, format!("{u:.0}%"), GREEN, 0.97));
                let used = (g.mem_total > 0).then(|| gauge("vram", share(g.mem_used, g.mem_total), vram(g), TEAL, 0.97));
                lines.extend(self.gauges(w, util.into_iter().chain(used).collect()));
                let watts = g.power.map(|p| format!("{p:.0} W"));
                match (g.temp.map(|t| self.temp(t, 85.0)), watts) {
                    (Some((t, p)), w) => lines.push(self.kv("temp", format!("{t}   {}", w.unwrap_or_default()), p)),
                    (None, Some(w)) => lines.push(self.kv("power", w, PEACH)),
                    _ => {}
                }
            }
            many => {
                let one = |(i, g): (usize, &Gpu)| {
                    let util = g.util.unwrap_or(0.0);
                    gauge(&format!("gpu{i}"), util / 100.0, format!("{util:.0}%  {}", vram(g)), GREEN, 0.97)
                };
                lines.extend(self.gauges(w, many.iter().enumerate().map(one).collect()));
            }
        }
        match &self.s.models {
            Models::Off => {}
            Models::Unreachable => lines.push(self.kv("model", "server not answering", RED)),
            Models::Loaded(m) if m.is_empty() => lines.push(self.kv("model", "idle", SUBTEXT)),
            Models::Loaded(m) => lines.push(self.kv("model", m.join(", "), GREEN)),
        }
        lines
    }

    fn storage(&self, w: u16, room: usize) -> Vec<Line<'static>> {
        let disks = self
            .s
            .disks
            .iter()
            .map(|d| {
                let frac = share(d.used, d.size);
                let value = if w < 30 { format!("{:.0}%", 100.0 * frac) } else { format!("{:.0}% of {:>5}", 100.0 * frac, size(d.size)) };
                gauge(&d.label, frac, value, PEACH, 0.9)
            })
            .collect();
        let disks = self.gauges(w, disks);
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
        lines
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

    fn plan(&self, width: u16, height: u16) -> Plan {
        let sizes: Vec<usize> = self.s.groups.iter().map(|g| g.services.len()).collect();
        let most = layout::columns(width);
        // Room for a name, the numbers and a bar. More, narrower columns only if that shows everything.
        let wide = |least: u16| (((width + gap(width)) / (least + gap(width))) as usize).clamp(1, most);
        let rows = |cols: usize| vec![(1, false, cols), (1, false, most), (1, true, cols), (1, true, most)];
        let tries = match self.v.look {
            Look::Cards => vec![(3, false, most), (2, false, most), (2, true, most), (1, false, most), (1, true, most)],
            Look::Terminal => rows(wide(32)),
            _ => rows(wide(40)),
        };
        layout::plan(&sizes, &tries, most, height)
    }

    /// Longest service name, within reason.
    fn longest(&self, most: usize) -> usize {
        let names = self.s.groups.iter().flat_map(|g| &g.services).map(|s| Span::raw(s.name.as_str()).width());
        names.max().unwrap_or(0).clamp(14, most)
    }

    fn services(&self, f: &mut Frame, r: Rect) -> Shown {
        if self.s.groups.is_empty() {
            let text = if self.s.services_at.is_none() {
                "looking at this host..."
            } else {
                "no services found; press i to see what could not be read"
            };
            self.section(f, r, self.heading("services", BLUE, None, r.width), vec![Line::from(self.sp(text, SUBTEXT))]);
            return Shown { page: 0, pages: 1, rolls: false };
        }
        let plan = self.plan(r.width, r.height);
        let page = self.v.page % plan.pages.len();
        // In one-line mode names get the room they need; the history takes what is left, equally long everywhere.
        let longest = self.longest(24);
        for (i, cells) in plan.pages[page].iter().enumerate() {
            let area = column(r, i, plan.cols);
            let mut y = r.y;
            for c in cells {
                self.group(f, Rect { y, height: c.height(), ..area }, c, longest);
                y += c.height() + plan.gap;
            }
        }
        let rolls = plan.pages[page].iter().flatten().any(layout::Cell::rolls);
        Shown { page, pages: plan.pages.len(), rolls }
    }

    fn group(&self, f: &mut Frame, r: Rect, c: &layout::Cell, longest: usize) {
        let g = &self.s.groups[c.group];
        let title = if c.parts > 1 { format!("{} {}/{}", g.name, c.part, c.parts) } else { g.name.clone() };
        let down = g.services.iter().filter(|s| s.status == Status::Down).count();
        let shown = &g.services[c.from..c.to];
        let w = r.width as usize;
        let terminal = self.v.look == Look::Terminal;
        let mut lines: Vec<Line> = if terminal {
            shown.iter().map(|s| self.words(s, w)).collect()
        } else {
            shown.iter().flat_map(|s| self.service(s, w, c.density, longest)).collect()
        };
        if c.rolls() {
            lines = self.roll(lines);
        }
        let n = g.services.len();
        let right = if terminal {
            let up = g.services.iter().filter(|s| matches!(s.status, Status::Up | Status::Maintenance)).count();
            Some((format!("active ({up}/{n})"), if down > 0 { RED } else { SUBTEXT }))
        } else {
            match (down, c.rolls()) {
                (0, false) => None,
                (0, true) => Some((n.to_string(), SUBTEXT)),
                (_, false) => Some((format!("{down} down"), RED)),
                (_, true) => Some((format!("{down} down of {n}"), RED)),
            }
        };
        self.section(f, r, self.heading(&title, g.accent, right, r.width), lines);
    }

    /// Like a line from a command: name, state, uptime.
    fn words(&self, s: &Service, w: usize) -> Line<'static> {
        let state = match s.status {
            Status::Up => "up",
            Status::Down => "down",
            Status::Pending => "wait",
            Status::Maintenance => "pause",
            Status::Stopped => "off",
            Status::Unknown => "?",
        };
        let (up, paint) = self.uptime_of(s);
        let up = if matches!(s.status, Status::Stopped | Status::Unknown) { String::new() } else { up };
        // In a narrow column the name matters more than the uptime.
        let numbers = if w < 32 { 0 } else { 6 };
        let mut line = vec![
            self.sp(format!("  {} ", fit(&s.name.to_lowercase(), w.saturating_sub(8 + numbers))), self.name_paint(s)),
            self.sp(format!("{state:<5}"), self.status(s.status)),
        ];
        if numbers > 0 {
            line.push(self.sp(format!("{up:>6}"), paint));
        }
        Line::from(line)
    }

    /// All services in one list. It rolls as a whole.
    fn table(&self, f: &mut Frame, r: Rect) -> Shown {
        let w = r.width as usize;
        let longest = self.longest(30).min(w.saturating_sub(10));
        let left = w - longest - 10;
        let groups = self.s.groups.iter().map(|g| Span::raw(g.name.as_str()).width()).max().unwrap_or(0).clamp(7, 20);
        // The section goes first when it gets narrow, then the history.
        let groups = if left >= groups + 2 { groups + 2 } else { 0 };
        let beats = left - groups;
        let beats = if beats >= 8 { beats - 2 } else { 0 };
        let mut head = vec![self.sp(fit("  service", longest + 4), SUBTEXT)];
        if groups > 0 {
            head.push(self.sp(fit("section", groups), SUBTEXT));
        }
        if beats > 0 {
            head.push(self.sp(fit("last checks", beats + 2), SUBTEXT));
        }
        head.push(self.sp("uptime", SUBTEXT));

        let room = r.height.saturating_sub(1) as usize;
        let count: usize = self.s.groups.iter().map(|g| g.services.len()).sum();
        // A space between sections, if everything still fits.
        let spaced = count + self.s.groups.len().saturating_sub(1) <= room;
        let mut lines: Vec<Line> = Vec::new();
        for g in &self.s.groups {
            if spaced && !lines.is_empty() {
                lines.push(Line::raw(""));
            }
            for s in &g.services {
                let mut line = vec![self.dot(self.status(s.status)), self.sp(fit(&s.name, longest + 2), self.name_paint(s))];
                if groups > 0 {
                    line.push(self.sp(fit(&cut(&g.name.to_lowercase(), groups - 2), groups), g.accent));
                }
                if beats > 0 {
                    let mut strip = self.strip(s, beats);
                    strip.push(Span::raw(" ".repeat(beats + 2 - strip.len())));
                    line.extend(strip);
                }
                let (up, paint) = self.uptime_of(s);
                line.push(self.sp(format!("{up:>6}"), paint));
                lines.push(Line::from(line));
            }
        }
        let rolls = lines.len() > room;
        if rolls {
            lines = self.roll(lines);
        }
        self.section(f, r, Line::from(head), lines);
        Shown { page: 0, pages: 1, rolls }
    }

    fn strip(&self, s: &Service, n: usize) -> Vec<Span<'static>> {
        let b = &s.track.beats;
        b[b.len() - n.min(b.len())..].iter().map(|b| self.sp(self.g.beat, self.status(*b))).collect()
    }

    fn uptime_of(&self, s: &Service) -> (String, Paint) {
        let up = match (s.status, s.track.uptime) {
            (Status::Stopped, _) => "off".into(),
            (Status::Unknown, _) => "?".into(),
            (_, Some(p)) if p >= 0.9995 => "100%".into(),
            (_, Some(p)) => format!("{:.1}%", p * 100.0),
            _ => String::new(),
        };
        (up, if s.track.uptime.is_some_and(|p| p < 0.99) { YELLOW } else { SUBTEXT })
    }

    fn name_paint(&self, s: &Service) -> Paint {
        match s.status {
            Status::Down => RED,
            Status::Stopped | Status::Unknown => SUBTEXT,
            _ => TEXT,
        }
    }

    fn service(&self, s: &Service, w: usize, density: u16, longest: usize) -> Vec<Line<'static>> {
        let (up, up_paint) = self.uptime_of(s);
        let name_paint = self.name_paint(s);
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
    fn compact(&self, f: &mut Frame, r: Rect) -> Shown {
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
        Shown { page, pages, rolls: false }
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

    /// Move the lines up one at a time and let them come round again, after an empty line.
    fn roll(&self, mut lines: Vec<Line<'static>>) -> Vec<Line<'static>> {
        lines.push(Line::raw(""));
        let by = self.v.roll.unwrap_or_else(|| self.v.now.timestamp().div_euclid(SCROLL)).rem_euclid(lines.len() as i64) as usize;
        lines.rotate_left(by);
        lines
    }

    /// The right side: what is wrong above, what happened below.
    fn side(&self, f: &mut Frame, r: Rect, space: u16) {
        let mut low = r;
        if self.v.attention {
            let items = self.attention();
            // As high as its items, up to half of the side. "Recent" gets the rest.
            let own = if self.v.recent { (items.len().max(1) as u16 + 1).min(r.height / 2) } else { r.height };
            self.draw_attention(f, Rect { height: own, ..r }, &items);
            low = Rect { y: r.y + own + space, height: r.height.saturating_sub(own + space), ..r };
        }
        if self.v.recent {
            self.recent(f, low);
        }
    }

    /// On a narrow screen the same two go under the services, if there is something to say and room for it.
    fn below(&self, f: &mut Frame, rest: &mut Rect) {
        let items = self.attention();
        let mut take = |lines: usize, keep: u16| {
            let own = lines.min(3) as u16 + 1;
            (lines > 0 && rest.height > keep + own).then(|| {
                rest.height -= own + 1;
                Rect { y: rest.y + rest.height + 1, height: own, ..*rest }
            })
        };
        let recent = if self.v.recent { take(self.s.events.len(), 14) } else { None };
        let attention = if self.v.attention { take(items.len(), 7) } else { None };
        if let Some(r) = recent {
            self.recent(f, r);
        }
        if let Some(r) = attention {
            self.draw_attention(f, r, &items);
        }
    }

    /// Stands still when it all fits, and with one alert. Otherwise it rolls, so each gets its turn.
    fn draw_attention(&self, f: &mut Frame, r: Rect, items: &[(bool, String, String)]) {
        let bad = items.iter().filter(|i| i.0).count();
        let w = r.width as usize;
        let mut lines: Vec<Line> = items
            .iter()
            .map(|(bad, name, when)| {
                let room = w.saturating_sub(when.chars().count() + 1);
                Line::from(vec![self.sp(fit(name, room) + " ", TEXT), self.sp(when.clone(), if *bad { RED } else { YELLOW })])
            })
            .collect();
        if lines.is_empty() {
            lines = vec![Line::from(self.sp("all quiet", GREEN))];
        }
        let fits = lines.len() < r.height as usize;
        let lines = if bad > 1 && !fits { self.roll(lines) } else { self.capped(lines, r.height.saturating_sub(1) as usize) };
        let right = (bad > 0).then(|| (format!("{bad} now"), RED));
        self.section(f, r, self.heading("needs attention", if bad > 0 { RED } else { YELLOW }, right, r.width), lines);
    }

    /// Everything that happened, newest first, one line each. It rolls when it does not all fit.
    fn recent(&self, f: &mut Frame, r: Rect) {
        let day = |e: &Event| e.when.with_timezone(self.v.now.offset()).date_naive();
        // The same backup night after night is one entry, at its newest date. Failed ones are never folded.
        let routine = |e: &Event| e.ok && e.source == Source::Host && e.text.starts_with("backed up ");
        let mut entries: Vec<Vec<&Event>> = Vec::new();
        for e in &self.s.events {
            match entries.iter_mut().find(|n| routine(e) && routine(n[0]) && n[0].text == e.text) {
                Some(n) => n.push(e),
                None => entries.push(vec![e]),
            }
        }
        let room = (r.width as usize).saturating_sub(9);
        let mut lines: Vec<Line> = Vec::new();
        for same in &entries {
            let e = same[0];
            let when = e.when.with_timezone(self.v.now.offset());
            let stamp = if day(e) == self.v.now.date_naive() { when.format("%H:%M ") } else { when.format("%d %b") }.to_string();
            let paint = match (e.source, e.ok) {
                (_, false) => RED,
                (Source::Git, _) => MAUVE,
                _ => TEAL,
            };
            let mut days: Vec<_> = same.iter().map(|e| day(e)).collect();
            days.dedup();
            let tight = Span::raw(e.text.as_str()).width() + 10 > room;
            let times = match (same.len(), days.len()) {
                (1, _) => String::new(),
                (n, 1) => format!(" {} {n} times", self.g.mid),
                (_, n) if tight => format!(" {} {n}d", self.g.mid),
                (_, n) => format!(" {} {n} days", self.g.mid),
            };
            let text = self.shorten(&e.text, room.saturating_sub(times.chars().count()));
            lines.push(Line::from(vec![
                self.dot(paint),
                self.sp(format!("{stamp} "), SUBTEXT),
                self.sp(text, TEXT),
                self.sp(times, SUBTEXT),
            ]));
        }
        let n = lines.len();
        if n == 0 {
            lines.push(Line::from(self.sp("nothing yet", SUBTEXT)));
        }
        if lines.len() >= r.height as usize {
            lines = self.roll(lines);
        }
        self.section(f, r, self.heading("recent", LAVENDER, (n > 0).then(|| (n.to_string(), SUBTEXT)), r.width), lines);
    }

    /// At most `n` columns, with a mark if something is missing.
    fn shorten(&self, s: &str, n: usize) -> String {
        if Span::raw(s).width() <= n {
            return s.into();
        }
        let more = self.g.more.chars().count();
        fit(s, n.saturating_sub(more)).trim_end().to_string() + &cut(self.g.more, n)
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
        lines.insert(0, self.heading("what Lanterm cannot see", YELLOW, None, r.width));
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), r);
    }

    fn footer(&self, f: &mut Frame, r: Rect, shown: &Shown) {
        let mut keys: Vec<(String, Paint, String)> = Vec::new();
        if shown.pages > 1 {
            keys.push(("arrows".into(), LAVENDER, format!("page {}/{}", shown.page + 1, shown.pages)));
        }
        if shown.rolls {
            keys.push(("up/down".into(), LAVENDER, "scroll".into()));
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
        keys.push(("v".into(), BLUE, format!("view: {}", self.v.look.name())));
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
        let gap = if right.width() > 0 { 2 } else { 0 };
        let mut used = 1 + right.width() + gap;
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
