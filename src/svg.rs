//! One frame as an SVG picture, for the README and for checking colours without a terminal.

use ratatui::buffer::Buffer;
use ratatui::style::Color;
use std::fmt::Write;

const W: f64 = 8.4;
const H: f64 = 17.0;

fn hex(c: Color, default: &str) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => default.into(),
    }
}

/// Renderers collapse plain spaces, so they become no-break spaces.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace(' ', "\u{a0}")
}

/// Expects a buffer drawn in true colour.
pub fn render(b: &Buffer) -> String {
    let (cols, rows) = (b.area.width, b.area.height);
    let (w, h) = (cols as f64 * W, rows as f64 * H);
    let back = hex(b[(0, 0)].bg, "#000000");
    let mut o = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w:.0} {h:.0}\" width=\"{w:.0}\" height=\"{h:.0}\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"{back}\"/>\n\
         <g font-family=\"ui-monospace,Menlo,'DejaVu Sans Mono',monospace\" font-size=\"14\" xml:space=\"preserve\">\n"
    );
    for y in 0..rows {
        let mut x = 0;
        while x < cols {
            let first = &b[(x, y)];
            let (fg, bg) = (first.fg, first.bg);
            // Blocks are drawn as shapes: fonts disagree about their size.
            let shape = matches!(first.symbol(), "█" | "░" | "■" | "●");
            let symbol = first.symbol();
            let start = x;
            let mut text = String::new();
            while x < cols && b[(x, y)].fg == fg && b[(x, y)].bg == bg {
                let s = b[(x, y)].symbol();
                if if shape { s != symbol } else { matches!(s, "█" | "░" | "■" | "●") } {
                    break;
                }
                text += s;
                x += 1;
            }
            let (px, py, n) = (start as f64 * W, y as f64 * H, (x - start) as f64);
            let (fill, bgfill) = (hex(fg, "#ffffff"), hex(bg, &back));
            if bgfill != back {
                let _ = writeln!(o, "<rect x=\"{px:.1}\" y=\"{py:.1}\" width=\"{:.1}\" height=\"{H}\" fill=\"{bgfill}\"/>", n * W);
            }
            match symbol {
                "█" | "░" if shape => {
                    let _ = writeln!(
                        o,
                        "<rect x=\"{px:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"13\" fill=\"{fill}\"{}/>",
                        py + 2.0,
                        n * W,
                        if symbol == "░" { " opacity=\".45\"" } else { "" }
                    );
                }
                "■" => (0..x - start).for_each(|i| {
                    let _ = writeln!(
                        o,
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"6.8\" height=\"6.8\" fill=\"{fill}\"/>",
                        px + i as f64 * W + 0.8,
                        py + 5.0
                    );
                }),
                "●" => {
                    let _ = writeln!(o, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3.4\" fill=\"{fill}\"/>", px + W / 2.0, py + 8.5);
                }
                _ if text.trim().is_empty() => {}
                _ => {
                    let lead = text.chars().take_while(|c| *c == ' ').count() as f64;
                    let word = text.trim();
                    let n = n - lead - text.chars().rev().take_while(|c| *c == ' ').count() as f64;
                    let _ = writeln!(
                        o,
                        "<text x=\"{:.1}\" y=\"{:.1}\" textLength=\"{:.1}\" fill=\"{fill}\">{}</text>",
                        px + lead * W,
                        py + 13.0,
                        n * W,
                        escape(word)
                    );
                }
            }
        }
    }
    o + "</g></svg>\n"
}
