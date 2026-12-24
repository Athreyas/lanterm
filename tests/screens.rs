//! The real UI on demo data, at many sizes. To accept a changed picture: UPDATE=1 cargo test

use chrono::DateTime;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use towerview::config::{Config, Glyphs};
use towerview::model::{Disk, Gpu, Models, State};
use towerview::theme::Theme;
use towerview::{demo, svg, ui};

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
        ("160x45", "", None, 160, 45),
        ("120x33", "", None, 120, 33),
        ("80x24", "", None, 80, 24),
        ("40x15", "", None, 40, 15),
        ("240x67-many", "", Some(120), 240, 67),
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
fn every_service_appears_on_some_page_at_any_size() {
    for services in [1, 24, 150] {
        let state = standard(Some(services));
        for (w, h) in [(24, 10), (40, 12), (60, 20), (80, 24), (100, 60), (120, 33), (160, 45), (240, 67), (400, 120)] {
            let mut v = view("");
            let (mut all, pages) = draw(&state, &v, w, h);
            for p in 1..pages {
                v.page = p;
                all += &draw(&state, &v, w, h).0;
            }
            for s in state.groups.iter().flat_map(|g| &g.services) {
                // Long names may be cut on narrow screens, but their start is there.
                let start: String = s.name.chars().take(12).collect();
                assert!(all.contains(&start), "{} missing at {w}x{h} with {services} services", s.name);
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
    for (w, h) in [(160, 45), (80, 24), (30, 10)] {
        let (text, _) = draw(&standard(None), &v, w, h);
        assert!(text.is_ascii(), "{text}");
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
    for gone in ["● host", "● gpu", "● guests ─", "needs attention", "recent"] {
        assert!(!text.contains(gone), "{gone}\n{text}");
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
