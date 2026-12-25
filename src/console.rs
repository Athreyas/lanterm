//! The terminal itself: entering and leaving, and the Linux console's palette and VT switching.

use crate::theme::{Mode, Theme};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::terminal::{disable_raw_mode, enable_raw_mode, size, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::crossterm::{cursor, execute};
use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};
use std::io::{stdout, Stdout, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub type Screen = Terminal<CrosstermBackend<Stdout>>;

static REPAINTED: AtomicBool = AtomicBool::new(false);

/// The VT on screen now, e.g. "tty1".
pub fn active_vt() -> String {
    crate::util::read("/sys/class/tty/tty0/active").trim().to_string()
}

/// The VT this process draws on; None in a terminal emulator or over SSH.
pub fn own_vt() -> Option<String> {
    let name = std::fs::read_link("/proc/self/fd/0").ok()?.file_name()?.to_string_lossy().to_string();
    let digits = name.strip_prefix("tty")?;
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then_some(name)
}

/// Repaint the console's 16 slots. Other terminals keep their own palette.
pub fn paint(theme: &Theme) {
    if theme.mode != Mode::Console {
        return;
    }
    let mut out = stdout();
    for (i, v) in theme.palette.iter().enumerate() {
        let _ = write!(out, "\x1b]P{i:x}{v:06x}");
    }
    let _ = out.flush();
    REPAINTED.store(true, Ordering::Relaxed);
}

pub fn enter(theme: &Theme) -> std::io::Result<Screen> {
    paint(theme);
    enable_raw_mode()?;
    let mut out = stdout();
    execute!(out, EnterAlternateScreen, cursor::Hide)?;
    fresh()
}

/// Clear the screen and start with empty buffers, at the current size.
///
/// ratatui's own `clear` and automatic resize ask the terminal where its cursor is, and fail if no
/// answer comes. A screen that runs for months must not depend on that, so the size is fixed here
/// and the caller starts afresh when `size` changes.
pub fn fresh() -> std::io::Result<Screen> {
    execute!(stdout(), Clear(ClearType::All), cursor::Hide)?;
    empty()
}

/// Empty buffers without clearing, so the next frame writes every cell again and nothing flickers.
pub fn empty() -> std::io::Result<Screen> {
    let (w, h) = size()?;
    Terminal::with_options(CrosstermBackend::new(stdout()), TerminalOptions { viewport: Viewport::Fixed(Rect::new(0, 0, w, h)) })
}

pub fn leave() {
    let mut out = stdout();
    let _ = disable_raw_mode();
    let _ = execute!(out, LeaveAlternateScreen, cursor::Show);
    if REPAINTED.swap(false, Ordering::Relaxed) {
        let _ = write!(out, "\x1b]R");
        let _ = out.flush();
    }
}

/// Becomes true when something asks us to stop, so the palette and the screen can be put back first.
pub fn stop_flag() -> std::io::Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGHUP, signal_hook::consts::SIGINT] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    Ok(stop)
}

/// Put the terminal back before a panic message prints. Collector threads recover on their own,
/// so theirs must not write over the screen.
pub fn restore_on_panic() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().name() == Some("main") {
            leave();
            hook(info);
        }
    }));
}
