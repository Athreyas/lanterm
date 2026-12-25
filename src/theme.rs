//! Colours. One palette of 16 named slots, shown four ways: repainted slots on the Linux console,
//! or true colour, 256 or 16 colours elsewhere.

use ratatui::style::Color;
use serde::Deserialize;

/// Slot names in console order, with the default (Catppuccin Mocha-like) values.
pub const SLOTS: [(&str, u32); 16] = [
    ("background", 0x11111b),
    ("red", 0xf38ba8),
    ("green", 0xa6e3a1),
    ("yellow", 0xf9e2af),
    ("blue", 0x89b4fa),
    ("mauve", 0xcba6f7),
    ("teal", 0x94e2d5),
    ("subtext", 0xa6adc8),
    ("surface", 0x45475a),
    ("peach", 0xfab387),
    ("sky", 0x89dceb),
    ("lavender", 0xb4befe),
    ("sapphire", 0x74c7ec),
    ("pink", 0xf5c2e7),
    ("flamingo", 0xf2cdcd),
    ("text", 0xcdd6f4),
];

/// A palette slot, or an exact colour from the config.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Slot(u8),
    Rgb(u32),
}

pub const BG: Paint = Paint::Slot(0);
pub const RED: Paint = Paint::Slot(1);
pub const GREEN: Paint = Paint::Slot(2);
pub const YELLOW: Paint = Paint::Slot(3);
pub const BLUE: Paint = Paint::Slot(4);
pub const MAUVE: Paint = Paint::Slot(5);
pub const TEAL: Paint = Paint::Slot(6);
pub const SUBTEXT: Paint = Paint::Slot(7);
pub const SURFACE: Paint = Paint::Slot(8);
pub const PEACH: Paint = Paint::Slot(9);
pub const SKY: Paint = Paint::Slot(10);
pub const LAVENDER: Paint = Paint::Slot(11);
pub const PINK: Paint = Paint::Slot(13);
pub const TEXT: Paint = Paint::Slot(15);

/// Accents for groups that have no colour in the config.
pub const ACCENTS: [Paint; 8] = [BLUE, TEAL, MAUVE, PEACH, SKY, PINK, LAVENDER, YELLOW];

fn hex(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(h, 16).ok())?
}

impl Paint {
    /// A slot name or `#rrggbb`.
    pub fn parse(s: &str) -> Result<Paint, String> {
        if let Some(v) = hex(s) {
            return Ok(Paint::Rgb(v));
        }
        SLOTS
            .iter()
            .position(|(n, _)| *n == s)
            .map(|i| Paint::Slot(i as u8))
            .ok_or_else(|| format!("unknown colour \"{s}\": use #rrggbb or one of {}", SLOTS.map(|(n, _)| n).join(", ")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Auto,
    /// Linux text console: slots are repainted, so index them.
    #[serde(skip)]
    Console,
    Truecolor,
    #[serde(rename = "256")]
    C256,
    #[serde(rename = "16")]
    C16,
}

impl Mode {
    /// `vt`: drawing on a Linux virtual console. Its 16 slots are all it has, whatever TERM or the config
    /// says: the kernel turns 256 and true colours into the nearest of 8 hues, and pastels into white.
    pub fn detect(self, vt: bool, term: &str, colorterm: &str) -> Mode {
        match self {
            Mode::Auto | Mode::Truecolor | Mode::C256 if vt => Mode::Console,
            Mode::Auto if term == "linux" => Mode::Console,
            Mode::Auto if colorterm.contains("truecolor") || colorterm.contains("24bit") || term.contains("direct") => Mode::Truecolor,
            Mode::Auto if term.contains("256color") => Mode::C256,
            Mode::Auto => Mode::C16,
            m => m,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub palette: [u32; 16],
    pub mode: Mode,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { palette: SLOTS.map(|(_, v)| v), mode: Mode::Truecolor }
    }
}

fn rgb(v: u32) -> (u8, u8, u8) {
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn distance(a: u32, b: u32) -> i32 {
    let ((r, g, b1), (x, y, z)) = (rgb(a), rgb(b));
    let d = |p: u8, q: u8| (p as i32 - q as i32).pow(2);
    d(r, x) + d(g, y) + d(b1, z)
}

/// Nearest entry in the xterm 256-colour cube or grey ramp.
fn xterm256(v: u32) -> u8 {
    const STEP: [u32; 6] = [0, 95, 135, 175, 215, 255];
    let cube = (0..216u32).map(|i| (16 + i, STEP[(i / 36) as usize] << 16 | STEP[(i / 6 % 6) as usize] << 8 | STEP[(i % 6) as usize]));
    let grey = (0..24u32).map(|i| (232 + i, (8 + 10 * i) * 0x010101));
    cube.chain(grey).min_by_key(|(_, c)| distance(*c, v)).map_or(15, |(i, _)| i as u8)
}

const ANSI: [Color; 16] = [
    Color::Black,
    Color::Red,
    Color::Green,
    Color::Yellow,
    Color::Blue,
    Color::Magenta,
    Color::Cyan,
    Color::Gray,
    Color::DarkGray,
    Color::LightRed,
    Color::LightGreen,
    Color::LightYellow,
    Color::LightBlue,
    Color::LightMagenta,
    Color::LightCyan,
    Color::White,
];

/// What a stock 16-colour terminal shows, for matching slots by look rather than by console position.
const STOCK: [Color; 16] = [
    Color::Black,
    Color::LightRed,
    Color::LightGreen,
    Color::LightYellow,
    Color::LightBlue,
    Color::LightMagenta,
    Color::LightCyan,
    Color::Gray,
    Color::DarkGray,
    Color::Yellow,
    Color::Cyan,
    Color::LightBlue,
    Color::Blue,
    Color::Magenta,
    Color::Gray,
    Color::White,
];

impl Theme {
    pub fn value(&self, p: Paint) -> u32 {
        match p {
            Paint::Slot(i) => self.palette[i as usize & 15],
            Paint::Rgb(v) => v,
        }
    }

    pub fn color(&self, p: Paint) -> Color {
        let nearest = |v: u32| (1..16).min_by_key(|i| distance(self.palette[*i], v)).unwrap_or(15);
        match (self.mode, p) {
            (Mode::Console, Paint::Slot(i)) => ANSI[i as usize & 15],
            (Mode::Console, Paint::Rgb(v)) => ANSI[nearest(v)],
            (Mode::C16, Paint::Slot(i)) => STOCK[i as usize & 15],
            (Mode::C16, Paint::Rgb(v)) => STOCK[nearest(v)],
            (Mode::C256, p) => Color::Indexed(xterm256(self.value(p))),
            (_, p) => {
                let (r, g, b) = rgb(self.value(p));
                Color::Rgb(r, g, b)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_hex() {
        assert_eq!(Paint::parse("teal"), Ok(TEAL));
        assert_eq!(Paint::parse("#ff0080"), Ok(Paint::Rgb(0xff0080)));
        assert!(Paint::parse("#ff00").is_err());
        assert!(Paint::parse("#+f0080").is_err());
        assert!(Paint::parse("beige").unwrap_err().contains("lavender"));
    }

    #[test]
    fn picks_a_mode_for_the_terminal() {
        assert_eq!(Mode::Auto.detect(false, "linux", ""), Mode::Console);
        assert_eq!(Mode::Auto.detect(false, "xterm-256color", ""), Mode::C256);
        assert_eq!(Mode::Auto.detect(false, "xterm-256color", "truecolor"), Mode::Truecolor);
        assert_eq!(Mode::Auto.detect(false, "vt220", ""), Mode::C16);
        assert_eq!(Mode::C16.detect(false, "linux", ""), Mode::C16);
    }

    #[test]
    fn a_virtual_console_uses_its_slots_whatever_term_says() {
        for term in ["linux", "xterm-256color", "vt220", ""] {
            for colorterm in ["", "truecolor"] {
                assert_eq!(Mode::Auto.detect(true, term, colorterm), Mode::Console);
                assert_eq!(Mode::Truecolor.detect(true, term, colorterm), Mode::Console);
            }
        }
        assert_eq!(Mode::C16.detect(true, "linux", ""), Mode::C16);
        // Every slot keeps a colour of its own there.
        let theme = Theme { mode: Mode::Console, ..Default::default() };
        let colors: Vec<Color> = (0..16).map(|i| theme.color(Paint::Slot(i))).collect();
        assert!(colors.iter().enumerate().all(|(i, c)| !colors[..i].contains(c)));
    }

    #[test]
    fn nearest_256() {
        assert_eq!(xterm256(0xff0000), 196);
        assert_eq!(xterm256(0x080808), 232);
    }
}
