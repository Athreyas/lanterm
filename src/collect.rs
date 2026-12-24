//! The background threads that keep `State` fresh. A slow source delays only itself.

use crate::arrange::arrange;
use crate::config::Config;
use crate::discover::{self, Local};
use crate::history::History;
use crate::model::{Event, Models, State, Tv, TvInput};
use crate::{feeds, metrics, screen, tv};
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const EVENTS_KEPT: usize = 50;
const SAVE_EVERY: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct Shared(Arc<Mutex<State>>);

impl Shared {
    pub fn new(state: State) -> Self {
        Shared(Arc::new(Mutex::new(state)))
    }

    /// A panic in one collector must not stop the others, so a poisoned lock is still used.
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn initial(config: &Config) -> State {
    State {
        title: config.title(),
        subtitle: crate::util::clean(&config.display.subtitle),
        hostname: crate::util::hostname(),
        screen: screen::find(config, Path::new("/")),
        tv: config.tv.as_ref().map(|t| Tv {
            inputs: t.input.iter().map(|i| TvInput { key: i.key, input: i.input.clone(), label: crate::util::clean(&i.label) }).collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Everything that needs memory between reads of the services.
struct Services {
    config: Config,
    local: Local,
    history: History,
    changes: Vec<Event>,
}

impl Services {
    fn new(config: &Config, history: History) -> Self {
        Services { local: discover::local::probe(config), config: config.clone(), history, changes: Vec::new() }
    }

    /// Returns the update to apply, so the lock is held only for the copy.
    fn read(&mut self) -> impl FnOnce(&mut State, &[Event]) {
        let now = Utc::now();
        let report = discover::scan(&self.config, &self.local);
        let (groups, changes) = arrange(&report, &self.config, &mut self.history, now);
        self.changes.extend(changes);
        let excess = self.changes.len().saturating_sub(EVENTS_KEPT);
        self.changes.drain(..excess);
        let mut notes = report.notes();
        let mut events = self.changes.clone();
        match feeds::proxmox_tasks(&self.config.proxmox, report.guests.as_deref()) {
            Ok(e) => events.extend(e),
            Err(e) => notes.push(format!("proxmox tasks: {e}. Add the sudo rule from the README, or set proxmox.tasks = false.")),
        }
        let models = match self.config.models.as_ref().or(self.local.models.as_ref()) {
            Some(m) if m.enabled => feeds::models(m),
            _ => Models::Off,
        };
        move |s, git| {
            events.extend(git.iter().cloned());
            events.sort_by_key(|e| std::cmp::Reverse(e.when));
            events.truncate(EVENTS_KEPT);
            s.groups = groups;
            s.services_at = Some(now);
            s.failed_units = report.failed_units;
            s.guests = report.guests;
            s.notes = notes;
            s.models = models;
            s.events = events;
        }
    }
}

/// Run `step` for ever, `seconds` apart. A panic skips one round.
fn every(name: &str, seconds: u64, mut step: impl FnMut() + Send + 'static) {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || loop {
        let start = Instant::now();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut step));
        std::thread::sleep(Duration::from_secs(seconds).saturating_sub(start.elapsed()).max(Duration::from_millis(500)));
    });
    drop(spawned);
}

/// Start collecting. `history` is where beats are kept between runs.
pub fn spawn(config: &Config, history: Option<PathBuf>) -> Shared {
    let shared = Shared::new(initial(config));
    let r = &config.refresh;

    let (out, config2) = (shared.clone(), config.clone());
    let mut host = metrics::HostReader::new("/", &config.network.interface);
    every("host", r.host, move || {
        let (h, g, screen) = (host.read(), metrics::gpus(), screen::find(&config2, Path::new("/")));
        let mut s = out.lock();
        s.host = h;
        s.gpus = g;
        s.screen = screen;
    });

    // On its own thread: reading a network file system can hang when its server is away.
    let (out, list) = (shared.clone(), config.storage.disk.clone());
    every("storage", r.storage, move || {
        let d = metrics::disks(&list);
        out.lock().disks = d;
    });

    let git: Arc<Mutex<Vec<Event>>> = Arc::default();
    if !config.github.is_empty() {
        let (out, repos) = (git.clone(), config.github.clone());
        let mut last: Vec<Vec<Event>> = vec![Vec::new(); repos.len()];
        every("github", r.github, move || {
            for (repo, kept) in repos.iter().zip(&mut last) {
                if let Some(e) = feeds::github(repo) {
                    *kept = e;
                }
            }
            if let Ok(mut g) = out.lock() {
                *g = last.concat();
            }
        });
    }

    let (out, config2) = (shared.clone(), config.clone());
    let mut services: Option<Services> = None;
    let mut saved = Instant::now();
    every("services", r.services, move || {
        let s = services.get_or_insert_with(|| Services::new(&config2, history.as_deref().map(History::load).unwrap_or_default()));
        let update = s.read();
        let pushes = git.lock().map(|g| g.clone()).unwrap_or_default();
        update(&mut out.lock(), &pushes);
        if let Some(p) = history.as_ref().filter(|_| saved.elapsed() >= SAVE_EVERY) {
            s.history.forget_old(Utc::now());
            let _ = s.history.save(p);
            saved = Instant::now();
        }
    });

    if let Some(t) = config.tv.clone() {
        let out = shared.clone();
        every("tv", r.tv, move || {
            let now = tv::input(&t);
            let mut s = out.lock();
            // A problem the user can fix is a note; "not answering" just means the TV is off.
            if let Err(e) = &now {
                if e != "not answering" && !s.notes.iter().any(|n| n.starts_with("tv: ")) {
                    s.notes.push(format!("tv: {e}"));
                }
            }
            if let Some(v) = &mut s.tv {
                v.current = now.ok().map(|n| tv::label(&t, &n));
            }
        });
    }
    shared
}

/// Read every source once, for `--snapshot`. Does not switch, save or remember anything.
pub fn once(config: &Config) -> State {
    let mut state = initial(config);
    let mut host = metrics::HostReader::new("/", &config.network.interface);
    host.read();
    std::thread::sleep(Duration::from_millis(500));
    state.host = host.read();
    state.gpus = metrics::gpus();
    state.disks = metrics::disks(&config.storage.disk);
    let git: Vec<Event> = config.github.iter().filter_map(feeds::github).flatten().collect();
    let history = crate::history::default_path().map(|p| History::load(&p)).unwrap_or_default();
    Services::new(config, history).read()(&mut state, &git);
    if let (Some(t), Some(v)) = (&config.tv, &mut state.tv) {
        match tv::input(t) {
            Ok(n) => v.current = Some(tv::label(t, &n)),
            Err(e) => state.notes.push(format!("tv: {e}")),
        }
    }
    state
}

/// Switch the TV on a thread, so a slow TV never freezes the screen. The outcome lands in `note`.
pub fn switch_tv(shared: &Shared, config: &Config, key: char) {
    let Some(t) = config.tv.clone() else { return };
    let Some(input) = t.input.iter().find(|i| i.key == key).cloned() else { return };
    let note = |shared: &Shared, text: String, ok: bool, current: Option<String>| {
        if let Some(v) = &mut shared.lock().tv {
            v.note = Some((text, ok, Utc::now()));
            v.current = current.or(v.current.take());
        }
    };
    note(shared, format!("tv to {}...", input.label), true, None);
    let shared = shared.clone();
    std::thread::spawn(move || match tv::switch(&t, &input.input) {
        Ok(()) => note(&shared, format!("tv on {}", input.label), true, Some(input.label.clone())),
        Err(e) => note(&shared, format!("tv: {e}"), false, None),
    });
}
