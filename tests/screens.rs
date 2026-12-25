//! The real UI on demo data, at many sizes. To accept a changed picture: UPDATE=1 cargo test

use chrono::DateTime;
use lanterm::config::{Config, Glyphs, Look};
use lanterm::model::{Disk, Event, Gpu, Models, Screen, Source, State};
use lanterm::theme::{Mode, Theme, GREEN, RED, SURFACE, YELLOW};
use lanterm::{demo, svg, ui};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn view(config: &str) -> ui::View {
    let now = DateTime::from_timestamp(demo::SNAPSHOT_AT, 0).unwrap().fixed_offset();
    ui::View::new(&Config::parse(config).unwrap(), Theme::default(), now)
}

fn draw(state: &State, v: &ui::View, w: u16, h: u16) -> (String, usize) {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut pages = 0;
    t.draw(|f| pages = ui::draw(f, state, v)).unwrap();
    let b = t.backend().buffer();
    let text = (0..h).map(|y| (0..w).map(|x| b[(x, y)].symbol()).collect::<String>().trim_end().to_string() + "\n").collect();
    (text, pages)
}

fn standard(services: Option<usize>) -> State {
    demo::state(DateTime::from_timestamp(demo::SNAPSHOT_AT, 0).unwrap(), services)
}

#[test]
fn pictures() {
    let ascii = "[display]\nglyphs = \"ascii\"";
    let cases = [
        ("60x40", "", None, 60, 40),
        ("160x45", "", None, 160, 45),
        ("120x33", "", None, 120, 33),
        ("80x24", "", None, 80, 24),
        ("40x15", "", None, 40, 15),
        ("240x67-many", "", Some(120), 240, 67),
        ("120x33-many", "", Some(120), 120, 33),
        ("160x45-cards", "[display]\nview = \"cards\"", None, 160, 45),
        ("160x45-table", "[display]\nview = \"table\"", None, 160, 45),
        ("160x45-terminal", "[display]\nview = \"terminal\"", None, 160, 45),
        ("100x30-ascii", ascii, None, 100, 30),
    ];
    for (name, config, services, w, h) in cases {
        let (got, _) = draw(&standard(services), &view(config), w, h);
        let path = format!("{}/tests/screens/{name}.txt", env!("CARGO_MANIFEST_DIR"));
        if std::env::var_os("UPDATE").is_some() {
            std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
            std::fs::write(&path, &got).unwrap();
        }
        let want = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(got == want, "{name} changed:\n{got}\nIf that is right, run UPDATE=1 cargo test");
    }
}

#[test]
fn every_service_is_shown_in_time_at_any_size_in_every_view() {
    for (look, _) in Look::ALL {
        for services in [1, 24, 150] {
            let state = standard(Some(services));
            for (w, h) in [(24, 10), (40, 12), (60, 20), (80, 24), (100, 60), (120, 33), (160, 45), (240, 67), (400, 120)] {
                let mut v = view("");
                v.look = look;
                let mut all = String::new();
                let (_, pages) = draw(&state, &v, w, h);
                for p in 0..pages {
                    v.page = p;
                    all += &draw(&state, &v, w, h).0;
                }
                // What rolls comes round. Never together with pages.
                if pages == 1 {
                    for at in (0..=services as i64).step_by(3) {
                        v.roll = Some(at);
                        all += &draw(&state, &v, w, h).0;
                    }
                }
                let all = all.to_lowercase();
                for s in state.groups.iter().flat_map(|g| &g.services) {
                    // Long names may be cut on narrow screens, but their start is there.
                    let start: String = s.name.to_lowercase().chars().take(12).collect();
                    assert!(all.contains(&start), "{} missing at {w}x{h} with {services} services, {look:?}", s.name);
                }
            }
        }
    }
}

#[test]
fn only_the_section_that_is_too_long_rolls() {
    let mut state = standard(None);
    let one = state.groups[0].services[0].clone();
    state.groups[2].services = (0..80).map(|i| lanterm::model::Service { name: format!("Worker {i:02}"), ..one.clone() }).collect();
    for (w, h) in [(160, 45), (120, 33)] {
        let mut v = view("");
        let mut frame = |at| {
            v.roll = Some(at);
            draw(&state, &v, w, h)
        };
        let ((a, pages), (b, _)) = (frame(0), frame(1));
        assert_eq!(pages, 1);
        assert!(a.contains("up/down scroll") && a.contains("80"), "{a}");
        // Every other service stays where it is.
        for name in ["Hypervisor", "Certificates", "Film library", "Handbook"] {
            let at = |t: &str| t.lines().position(|l| l.contains(name));
            assert!(at(&a).is_some() && at(&a) == at(&b), "{name}\n{a}");
        }
        assert!(a.contains("Worker 00") && !b.contains("Worker 00") && b.contains("Worker 01"));
    }
    assert!(!draw(&standard(None), &view(""), 160, 45).0.contains("scroll"));
}

#[test]
fn odd_sections_do_not_break_any_view() {
    let one = standard(None).groups[0].clone();
    let with = |sizes: &[usize]| {
        let mut s = standard(None);
        s.groups = sizes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let services = (0..*n).map(|k| lanterm::model::Service { name: format!("s{i}-{k}"), ..one.services[0].clone() }).collect();
                lanterm::model::Group { name: format!("Section {i}"), services, ..one.clone() }
            })
            .collect();
        s
    };
    let long: &[&[usize]] = &[&[1], &[1; 40], &[500], &[12; 25], &[1, 300, 2], &[60, 60, 60, 60]];
    for sizes in long {
        let state = with(sizes);
        for (look, _) in Look::ALL {
            for (w, h) in [(80, 24), (120, 33), (160, 45), (240, 67)] {
                let mut v = view("");
                v.look = look;
                let (_, pages) = draw(&state, &v, w, h);
                let all: String = (0..pages)
                    .map(|p| {
                        v.page = p;
                        draw(&state, &v, w, h).0
                    })
                    .collect::<String>()
                    .to_lowercase();
                // Each section can be seen without waiting, except in the table, which is one list.
                for g in state.groups.iter().filter(|_| look != Look::Table) {
                    assert!(all.contains(&g.name.to_lowercase()), "{} at {w}x{h}, {look:?}, {sizes:?}\n{all}", g.name);
                }
                assert!(all.contains("recent") && all.contains("needs attention"));
            }
        }
    }
}

fn draw_at_many_sizes(state: State) {
    for w in (1..60).chain([79, 80, 119, 160, 500]) {
        for h in (1..40).chain([45, 100, 200]) {
            let mut v = view("");
            draw(&state, &v, w, h);
            v.info = true;
            v.page = 999;
            draw(&state, &v, w, h);
            v.info = false;
            for (look, _) in &Look::ALL[1..] {
                v.look = *look;
                draw(&state, &v, w, h);
            }
        }
    }
}

#[test]
fn no_size_panics_empty() {
    draw_at_many_sizes(State::default());
}

#[test]
fn no_size_panics_standard() {
    draw_at_many_sizes(standard(None));
}

#[test]
fn no_size_panics_odd_data() {
    let mut odd = standard(Some(40));
    odd.groups[0].name = "a very long group name with wide 漢字 that goes on and on and on".into();
    odd.groups[0].services[0].name = "漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字".into();
    odd.groups[1].services[0].track = Default::default();
    odd.disks = (0..20).map(|i| Disk { label: format!("disk-with-long-name-{i}"), used: 5, size: 0 }).collect();
    odd.gpus = (0..9).map(|_| Gpu { util: Some(f64::NAN), ..Default::default() }).collect();
    odd.failed_units = (0..30).map(|i| format!("unit-{i}")).collect();
    odd.models = Models::Unreachable;
    draw_at_many_sizes(odd);
}

#[test]
fn ascii_mode_is_ascii() {
    let mut v = view("");
    v.glyphs = Glyphs::Ascii;
    for (look, _) in Look::ALL {
        v.look = look;
        for (w, h) in [(160, 45), (80, 24), (30, 10)] {
            let (text, _) = draw(&standard(None), &v, w, h);
            assert!(text.is_ascii(), "{text}");
        }
    }
}

#[test]
fn hidden_keys_and_panels() {
    let (text, _) = draw(&standard(None), &view(""), 160, 45);
    assert!(!text.contains("root shell"));
    let (text, _) = draw(
        &standard(None),
        &view("[keys]\nroot_shell = true\n[panels]\norder = [\"storage\"]\nattention = false\nrecent = false"),
        160,
        45,
    );
    assert!(text.contains("root shell") && text.contains("storage"));
    for gone in ["cpu ", "vram", "guest ", "needs attention", "recent", "│"] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
}

/// The demo with other numbers of alerts and recent events.
fn tuned(alerts: usize, recent: usize) -> State {
    let mut s = standard(None);
    demo::tune(&mut s, DateTime::from_timestamp(demo::SNAPSHOT_AT, 0).unwrap(), Some(alerts), Some(recent));
    s
}

/// One frame every 2 s, only the part right of the thin line, split at the "recent" heading.
fn right_side(s: &State, w: u16, h: u16, frames: usize) -> Vec<(Vec<String>, Vec<String>)> {
    let mut v = view("");
    let mut out = Vec::new();
    for _ in 0..frames {
        let text = draw(s, &v, w, h).0;
        let side: Vec<String> = text.lines().filter_map(|l| l.rsplit_once('│')).map(|(_, r)| r.trim().to_string()).collect();
        let at = side.iter().position(|l| l.starts_with("recent")).unwrap();
        out.push((side[..at].to_vec(), side[at..].to_vec()));
        v.now += chrono::Duration::seconds(2);
    }
    out
}

const SIZES: [(u16, u16); 5] = [(160, 45), (120, 33), (100, 30), (80, 24), (240, 67)];

#[test]
fn attention_rolls_only_with_several_alerts_that_do_not_fit() {
    for (w, h) in SIZES {
        for alerts in [0, 1, 2, 24] {
            let f = right_side(&tuned(alerts, 3), w, h, 30);
            assert!(f[0].0[0].starts_with("needs attention"), "{:?}", f[0].0);
            let moves = f.windows(2).all(|f| f[0].0 != f[1].0);
            let still = f.windows(2).all(|f| f[0].0 == f[1].0);
            assert!(if alerts > 2 && h < 60 { moves } else { still }, "{alerts} alerts at {w}x{h}");
            let shown = |t: &str| f.iter().any(|f| f.0.iter().any(|l| l.contains(t)));
            // As high as what it says, with one empty line below, and at most half of the side.
            let high = f[0].0.len();
            assert!(
                high == alerts.max(1) + 1 + if h >= 40 { 2 } else { 1 } || (alerts == 24 && high <= h as usize / 2 + 2),
                "{high} lines, {alerts} at {w}x{h}"
            );
            match alerts {
                0 => assert!(shown("all quiet")),
                1 => assert!(shown("Hypervisor") && shown("1 now")),
                2 => assert!(shown("Hypervisor") && shown("Guests")),
                _ => assert!(shown("Hypervisor") && shown("Sign-in") && shown("Handbook")),
            }
        }
    }
    // What recovered is not an alert. It does not start the rolling, and what does not fit is counted.
    let mut state = tuned(1, 3);
    let at = DateTime::from_timestamp(demo::SNAPSHOT_AT, 0).unwrap();
    state.groups.iter_mut().flat_map(|g| &mut g.services).skip(1).for_each(|s| s.track.last_bad = Some(at));
    let f = right_side(&state, 120, 33, 5);
    assert!(f.windows(2).all(|f| f[0].0 == f[1].0) && f[0].0[1].starts_with("Hypervisor"));
    assert!(f[0].0.iter().any(|l| l.contains("more")), "{:?}", f[0].0);
}

#[test]
fn recent_is_a_list_that_shows_everything() {
    for (w, h) in SIZES {
        for (n, fits) in [(0, true), (2, true), (50, h >= 60)] {
            let state = tuned(1, n);
            let f = right_side(&state, w, h, 120);
            assert_eq!(f.windows(2).all(|f| f[0].1 == f[1].1), fits, "{n} events at {w}x{h}");
            let seen: Vec<String> = f.iter().map(|f| f.1[1..].join(" ")).collect();
            for e in &state.events {
                // Long ones are cut, so look for the first words.
                let start: String = e.text.split(' ').take(2).collect::<Vec<_>>().join(" ");
                assert!(seen.iter().any(|s| s.contains(&start)), "{start} at {w}x{h}");
            }
            assert!(n > 0 || seen[0].contains("nothing yet"));
        }
    }
    // One line up at a time, and newest first.
    let f = right_side(&tuned(0, 50), 120, 33, 3);
    assert_eq!(f[0].1[2..12], f[1].1[1..11]);
    let all = right_side(&tuned(0, 8), 160, 45, 1)[0].1.join(" ");
    assert!(all.find("Sign-in went down") < all.find("Web browser is back"), "{all}");
}

#[test]
fn recent_has_one_line_each_and_folds_the_nightly_backups() {
    let mut s = tuned(0, 0);
    let at = DateTime::from_timestamp(demo::SNAPSHOT_AT, 0).unwrap();
    let mut add = |days: i64, source, text: &str, ok| {
        s.events.push(Event { when: at - chrono::Duration::days(days), source, text: text.into(), ok });
    };
    add(0, Source::Git, "site: Explain how the dashboard on the television gets its colours, and why that was hard", true);
    for day in 1..=9 {
        add(day, Source::Host, "backed up all guests", day != 4);
        add(day, Source::Host, "started web (201)", true);
    }
    for (w, h) in SIZES {
        // All of it, also where it rolls.
        let frames = right_side(&s, w, h, 40);
        let mut lines: Vec<&String> = frames.iter().flat_map(|f| &f.1[1..]).filter(|l| !l.is_empty()).collect();
        lines.sort();
        lines.dedup();
        let count = |t: &str| lines.iter().filter(|l| l.contains(t)).count();
        assert_eq!((count("site: Explain"), count("backed up"), count("started web")), (1, 2, 9), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains("site: Explain") && l.ends_with('…')));
        assert!(lines.iter().any(|l| l.contains("31 Dec backed up all") && (l.ends_with("· 8 days") || l.ends_with("· 8d"))), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains("28 Dec backed up all") && !l.contains("·")), "the failed one stands alone");
        assert_eq!(lines.len(), 12);
    }
}

/// What a TV shows: a Linux console with its 16 slots and a Terminus font.
#[test]
fn the_console_has_only_its_own_glyphs_and_colours() {
    let mut v = view("");
    v.theme.mode = Mode::Console;
    for (w, h) in [(160, 45), (120, 33)] {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| {
            ui::draw(f, &standard(None), &v);
        })
        .unwrap();
        let b = t.backend().buffer();
        // Debian's console fonts have these and no part blocks. A full block would touch the next line.
        let known = "─│━●·°↓↑…";
        let mut used = std::collections::HashMap::new();
        for c in b.content() {
            assert!(c.symbol().is_ascii() || known.contains(c.symbol()), "{} is not in the font", c.symbol());
            assert!(!matches!(c.fg, ratatui::style::Color::Rgb(..) | ratatui::style::Color::Indexed(_)), "{c:?}");
            if c.symbol() == "━" {
                *used.entry(c.fg).or_insert(0) += 1;
            }
        }
        for paint in [GREEN, RED, YELLOW, SURFACE] {
            assert!(used.contains_key(&v.theme.color(paint)), "{paint:?} at {w}x{h}");
        }
    }
}

#[test]
fn bars_of_a_panel_have_the_same_length() {
    for (w, h) in [(160, 45), (120, 33), (240, 67)] {
        let text = draw(&standard(None), &view(""), w, h).0;
        let bar = |label: &str| {
            let l = text.lines().find(|l| l.contains(label)).unwrap_or_else(|| panic!("{label}\n{text}"));
            let l = &l[l.find(label).unwrap()..];
            let from = l.chars().position(|c| c == '━').unwrap();
            (from, l.chars().skip(from).take_while(|c| *c == '━').count())
        };
        assert!(bar("cpu ") == bar("ram ") && bar("util ") == bar("vram "));
        assert!(bar("root ") == bar("fast ") && bar("fast ") == bar("data "));
    }
}

#[test]
fn no_boxes_and_the_right_side_has_only_two_sections() {
    for (w, h) in SIZES {
        let text = draw(&standard(None), &view(""), w, h).0;
        assert!(!text.contains(['╭', '╮', '╰', '╯']));
        let side = &right_side(&standard(None), w, h, 1)[0];
        for other in ["storage", "guest ", "host", "gpu", "━"] {
            assert!(!side.0.iter().chain(&side.1).any(|l| l.contains(other)), "{other} at {w}x{h}");
        }
        assert!(text.contains("guest") && text.contains("fast") && text.contains("root"));
    }
}

#[test]
fn a_narrow_screen_keeps_both_lists_under_the_services() {
    let text = draw(&standard(None), &view(""), 60, 40).0;
    let line = |t: &str| text.lines().position(|l| l.starts_with(t)).unwrap_or_else(|| panic!("{t}\n{text}"));
    assert!(line("core") < line("needs attention") && line("needs attention") < line("recent"));
}

#[test]
fn corner_names_the_screen_and_the_real_host() {
    let mut state = standard(None);
    state.title = "My lab".into();
    let corner = |s: &State, w| draw(s, &view(""), w, 45).0.lines().last().unwrap().to_string();
    assert!(corner(&state, 160).ends_with("TV connected to nimbus"));
    state.screen = Some(Screen::Monitor);
    assert!(corner(&state, 160).ends_with("Monitor connected to nimbus"));
    // No room: the keys stay.
    state.hostname = "a-host-with-a-long-name".into();
    assert!(corner(&state, 40).contains("not visible") && !corner(&state, 40).contains("connected"));
    state.screen = None;
    assert!(!corner(&state, 160).contains("connected"));
}

#[test]
fn the_footer_never_touches_the_corner() {
    let s = standard(None);
    for (look, _) in Look::ALL {
        for w in 24..=220 {
            let mut v = view("");
            v.look = look;
            let (text, _) = draw(&s, &v, w, 40);
            let last = text.lines().last().unwrap();
            if let Some(at) = last.find("TV connected to") {
                assert!(last[..at].ends_with("  "), "{w} columns: {last}");
            }
        }
    }
}

#[test]
fn banner_has_the_name_and_everything_else() {
    for (w, h) in [(160, 45), (120, 33), (160, 24), (80, 24)] {
        let (text, _) = draw(&standard(None), &view(""), w, h);
        let banner = text.lines().take(3).collect::<String>();
        for part in ["Lanterm", "nimbus", "demo", "1 DOWN", "Thu 01 Jan", "17:12"] {
            assert!(banner.contains(part), "{part} at {w}x{h}\n{banner}");
        }
        assert!(w < 120 || banner.contains("● 22 up   ● 1 down   ● 1 pending"));
    }
}

#[test]
fn svg_is_well_formed_enough() {
    let mut t = Terminal::new(TestBackend::new(100, 30)).unwrap();
    let mut state = standard(None);
    state.groups[0].services[0].name = "<b>&".into();
    t.draw(|f| {
        ui::draw(f, &state, &view(""));
    })
    .unwrap();
    let s = svg::render(t.backend().buffer());
    assert!(s.starts_with("<svg") && s.ends_with("</svg>\n") && s.contains("&lt;b&gt;&amp;") && !s.contains("<b>"));
}
