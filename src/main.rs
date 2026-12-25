use chrono::{DateTime, Local, Utc};
use lanterm::config::{self, Config, Look, Quit};
use lanterm::discover::{self, Health, Report};
use lanterm::model::State;
use lanterm::theme::Mode;
use lanterm::{collect, console, demo, history, svg, tv, ui};
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::Terminal;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Like `println!`, but ends quietly when the reader has gone (`lanterm discover | head`).
macro_rules! say {
    () => { say_raw!("\n") };
    ($($a:tt)*) => {
        if writeln!(std::io::stdout(), $($a)*).is_err() {
            std::process::exit(0);
        }
    };
}
macro_rules! say_raw {
    ($($a:tt)*) => {
        if write!(std::io::stdout(), $($a)*).is_err() {
            std::process::exit(0);
        }
    };
}

const HELP: &str = "\
Lanterm: shows what runs on this host

  lanterm                         the dashboard
  lanterm discover                find services and add them to the config file
  lanterm discover --dry-run      only show what was found, and what could not be seen
  lanterm check                   check the config file
  lanterm tv fingerprint [host:port]
                                  show the TV's certificate fingerprint, for the config
  lanterm tv status               check the TV settings: which input is on

Options
  --config FILE                   use this file, not ~/.config/lanterm or /etc/lanterm
  --demo                          made-up data; reads nothing on this host
  --services N  --alerts N  --recent N
                                  with --demo: how many of each
  --view rows|cards|table|terminal
                                  how the services are laid out; the v key changes it too
  --page N                        with --snapshot: which page
  --snapshot WxH                  print one frame and exit
  --format text|svg               with --snapshot
  -V, --version    -h, --help
";

fn demo_state(a: &Args, now: DateTime<Utc>) -> State {
    let mut s = demo::state(now, a.services);
    demo::tune(&mut s, now, a.alerts, a.recent);
    s
}

#[derive(Default)]
struct Args {
    words: Vec<String>,
    config: Option<PathBuf>,
    demo: bool,
    dry_run: bool,
    services: Option<usize>,
    alerts: Option<usize>,
    recent: Option<usize>,
    page: usize,
    view: Option<Look>,
    snapshot: Option<(u16, u16)>,
    svg: bool,
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args::default();
    while let Some(arg) = it.next() {
        let mut value = |what: &str| it.next().ok_or(format!("{arg} needs {what}"));
        match arg.as_str() {
            "--config" => a.config = Some(value("a file")?.into()),
            "--demo" => a.demo = true,
            "--dry-run" => a.dry_run = true,
            "--services" | "--alerts" | "--recent" => {
                let n = value("a number")?.parse().ok().filter(|n| *n <= 5000).ok_or(format!("{arg}: use 0 to 5000"))?;
                *match arg.as_str() {
                    "--services" => &mut a.services,
                    "--alerts" => &mut a.alerts,
                    _ => &mut a.recent,
                } = Some(n);
            }
            "--page" => a.page = value("a number")?.parse::<usize>().ok().filter(|n| *n > 0).ok_or("--page starts at 1")? - 1,
            "--view" => {
                let v = value("a name")?;
                a.view = Some(Look::parse(&v).ok_or(format!("--view {v}: use {}", Look::ALL.map(|(_, n)| n).join(", ")))?);
            }
            "--format" => {
                a.svg = match value("text or svg")?.as_str() {
                    "svg" => true,
                    "text" => false,
                    other => return Err(format!("--format {other}: use text or svg")),
                }
            }
            "--snapshot" => {
                let v = value("a size such as 160x45")?;
                let size = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                a.snapshot = Some(
                    size.filter(|(w, h)| (1..=1000).contains(w) && (1..=500).contains(h))
                        .ok_or(format!("--snapshot {v}: use a size such as 160x45"))?,
                );
            }
            "-h" | "--help" => a.words = vec!["help".into()],
            "-V" | "--version" => a.words = vec!["version".into()],
            s if s.starts_with('-') => return Err(format!("unknown option {s}; see lanterm --help")),
            _ => a.words.push(arg),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lanterm: {}", e.trim_end());
            ExitCode::FAILURE
        }
    }
}

fn run(a: Args) -> Result<(), String> {
    let words: Vec<&str> = a.words.iter().map(String::as_str).collect();
    let path = a.config.clone().or_else(config::find);
    let load = || path.as_deref().map_or(Ok(Config::default()), Config::load);
    match words[..] {
        ["help"] => say_raw!("{HELP}"),
        ["version"] => say!("lanterm {}", env!("CARGO_PKG_VERSION")),
        ["check"] => {
            let p = path.as_ref().ok_or("there is no config file yet; lanterm discover writes one")?;
            let c = Config::load(p)?;
            say!("{}: ok, {} services in {} groups", p.display(), c.service.len(), c.group.len());
        }
        ["discover"] => discover_command(&a)?,
        ["tv", "fingerprint"] => {
            let c = load()?;
            print_fingerprint(&c.tv.as_ref().ok_or("no [tv] in the config; add host:port to the command")?.address)?;
        }
        ["tv", "fingerprint", address] => print_fingerprint(address)?,
        ["tv", "status"] => {
            let c = load()?;
            let t = c.tv.as_ref().ok_or("no [tv] in the config")?;
            let input = tv::input(t).map_err(|e| format!("tv: {e}"))?;
            say!("tv on {} ({input})", tv::label(t, &input));
        }
        [] => {
            // The demo must look the same everywhere, so it ignores this host's config.
            let config = if a.demo && a.config.is_none() { Config::default() } else { load()? };
            match a.snapshot {
                Some(size) => snapshot(&config, &a, size),
                None => dashboard(&config, &a).map_err(|e| e.to_string())?,
            }
        }
        _ => return Err(format!("unknown command \"{}\"; see lanterm --help", words.join(" "))),
    }
    Ok(())
}

fn print_fingerprint(address: &str) -> Result<(), String> {
    say!("fingerprint = \"{}\"", tv::fingerprint(address)?);
    say!("# From {address}. Nothing was sent to it. Put this line under [tv] in the config.");
    say!("# This trusts what answers now, so run it on a network you trust.");
    Ok(())
}

fn print_report(r: &Report) {
    say!("Sources");
    for s in &r.sources {
        match &s.health {
            Health::Seen(t) => say!("  ok       {:<16} {t}", s.name),
            Health::Absent(t) => say!("  -        {:<16} {t}", s.name),
            Health::Limited(t, fix) => say!("  limited  {:<16} {t}\n           {:<16} {fix}", s.name, ""),
        }
    }
    say!("\nServices");
    for f in &r.found {
        say!(
            "  {:<11} {:<14} {:<28} {}{}",
            format!("{:?}", f.status).to_lowercase(),
            f.group,
            f.name,
            f.id,
            if f.guess { "  (name is a guess)" } else { "" }
        );
    }
    if !r.failed_units.is_empty() {
        say!("\nFailed units: {}", r.failed_units.join(", "));
    }
}

fn discover_command(a: &Args) -> Result<(), String> {
    let path = a.config.clone().or_else(config::find).unwrap_or_else(config::default_path);
    let existing = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    // Parse first: a broken file stops here, before anything is read or written.
    let config = existing.as_deref().map_or(Ok(Config::default()), Config::parse).map_err(|e| format!("{}: {e}", path.display()))?;
    let local = discover::local::probe(&config);
    let report = discover::scan(&config, &local);
    print_report(&report);
    let merged = config::merge(existing.as_deref(), &report)?;
    say!();
    let gone: Vec<&str> = config
        .service
        .iter()
        .filter(|s| !s.hide && report.can_see(&s.id))
        .filter(|s| !s.id.split_once(':').is_some_and(|(p, _)| report.off.contains(p)))
        .filter(|s| !report.found.iter().any(|f| f.id == s.id))
        .map(|s| s.id.as_str())
        .collect();
    if !gone.is_empty() {
        say!("In the config but not found (shown as down): {}", gone.join(", "));
    }
    if a.dry_run {
        say!("Dry run: {} new, nothing written to {}", merged.added.len(), path.display());
    } else if existing.is_some() && merged.added.is_empty() {
        say!("Nothing new. {} was not changed.", path.display());
    } else {
        config::write(&path, &merged.text)?;
        say!("Added {} to the end of {}. What was there before did not change.", merged.added.len(), path.display());
    }
    Ok(())
}

fn snapshot(config: &Config, a: &Args, (w, h): (u16, u16)) {
    let (state, now) = if a.demo {
        let at = DateTime::from_timestamp(demo::SNAPSHOT_AT, 0).unwrap_or_default();
        (demo_state(a, at), at.fixed_offset())
    } else {
        (collect::once(config), Local::now().fixed_offset())
    };
    let mut theme = config.theme();
    theme.mode = Mode::Truecolor;
    let mut view = ui::View::new(config, theme, now);
    view.page = a.page;
    view.look = a.view.unwrap_or(view.look);
    let Ok(mut term) = Terminal::new(TestBackend::new(w, h));
    let Ok(_) = term.draw(|f| {
        ui::draw(f, &state, &view);
    });
    let b = term.backend().buffer();
    if a.svg {
        say_raw!("{}", svg::render(b));
    } else {
        for y in 0..h {
            let line: String = (0..w).map(|x| b[(x, y)].symbol()).collect();
            say!("{}", line.trim_end());
        }
    }
}

fn dashboard(config: &Config, a: &Args) -> std::io::Result<()> {
    console::restore_on_panic();
    let shared = if a.demo { collect::Shared::new(State::default()) } else { collect::spawn(config, history::default_path()) };
    let own = console::own_vt();
    let can_quit = match config.keys.quit {
        Quit::Always => true,
        Quit::Remote => own.is_none(),
        Quit::Never => false,
    };
    let theme = config.theme();
    let mut view = ui::View::new(config, theme.clone(), Local::now().fixed_offset());
    view.can_quit = can_quit;
    // The view chosen last time, unless this start or a change of the config says otherwise.
    let chosen = history::default_path().filter(|_| !a.demo).map(|p| p.with_file_name("view"));
    view.look = a.view.unwrap_or_else(|| chosen.as_ref().map_or(view.look, |p| history::remembered_view(p, view.look)));
    // Lines moved by hand. While `held` is set, nothing rolls by itself.
    let mut moved: i64 = 0;
    let mut held: Option<Instant> = None;
    let stop = console::stop_flag()?;
    let mut term = console::enter(&theme)?;
    let mut painted = Instant::now();
    // The clock second on screen. Following the clock keeps the scrolling even.
    let mut drawn: Option<i64> = None;
    let mut turned = Instant::now();
    let mut turn_after = Duration::from_secs(config.display.page_seconds);
    let mut pages = 1;
    let mut visible = true;

    let result = loop {
        if stop.load(Ordering::Relaxed) {
            break Ok(());
        }
        // Back from another VT: repaint the palette and everything else, so nothing is left over.
        if let Some(vt) = &own {
            let v = console::active_vt() == *vt;
            if v && !visible {
                console::paint(&theme);
                term = console::fresh()?;
                drawn = None;
            } else if v && painted.elapsed() >= Duration::from_secs(60) {
                // Something else on the host may have reset the palette. Text on screen keeps its old colours,
                // so write it again too.
                console::paint(&theme);
                term = console::empty()?;
                drawn = None;
                painted = Instant::now();
            }
            visible = v;
        }
        if turned.elapsed() >= turn_after {
            view.page = (view.page + 1) % pages;
            turned = Instant::now();
            turn_after = Duration::from_secs(config.display.page_seconds);
        }
        let now = Local::now().fixed_offset();
        if drawn != Some(now.timestamp()) {
            view.now = now;
            let clock = now.timestamp().div_euclid(ui::SCROLL);
            match (held, view.roll) {
                (Some(t), Some(_)) if t.elapsed() < Duration::from_secs(30) => {}
                // Go on from where it was left.
                (Some(_), Some(at)) => {
                    moved = at - clock;
                    held = None;
                }
                _ => view.roll = Some(clock + moved),
            }
            let state = if a.demo { demo_state(a, Utc::now()) } else { shared.lock().clone() };
            term.draw(|f| pages = ui::draw(f, &state, &view))?;
            view.page %= pages;
            drawn = Some(now.timestamp());
        }
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        let key = match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => k,
            Event::Resize(..) => {
                term = console::fresh()?;
                drawn = None;
                continue;
            }
            _ => continue,
        };
        drawn = None;
        // After a manual turn, stay on that page for a while.
        let mut turn = |by: usize| {
            view.page = (view.page + by) % pages;
            turned = Instant::now();
            turn_after = Duration::from_secs(60);
        };
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                if can_quit {
                    break Ok(());
                }
            }
            KeyCode::Char('q') if can_quit => break Ok(()),
            KeyCode::Right | KeyCode::Char(' ') => turn(1),
            KeyCode::Left => turn(pages - 1),
            KeyCode::Down | KeyCode::Up => {
                let by = if key.code == KeyCode::Down { 1 } else { -1 };
                view.roll = view.roll.map(|r| r + by);
                held = Some(Instant::now());
            }
            KeyCode::Char('v') => {
                view.look = view.look.next();
                view.page = 0;
                if let Some(p) = &chosen {
                    // Only a comfort: a read-only home must not stop the dashboard.
                    let _ = history::remember_view(p, config.display.view, view.look);
                }
            }
            KeyCode::Char('i') => view.info = !view.info,
            KeyCode::Esc => view.info = false,
            KeyCode::Char('r') => term = console::fresh()?,
            KeyCode::Char('s') if config.keys.root_shell && !a.demo => {
                console::leave();
                println!("\r\nroot shell: type exit to return to Lanterm\r\n");
                let _ = Command::new("su").args(["-l", "root"]).status();
                term = console::enter(&theme)?;
            }
            KeyCode::Char(c) if !a.demo => collect::switch_tv(&shared, config, c),
            _ => {}
        }
    };
    console::leave();
    result
}
