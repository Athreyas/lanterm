//! Made-up data that moves, for trying Lanterm, for screenshots and for tests.
//! A pure function of the clock: no files, no network, no commands.

use crate::model::*;
use crate::theme::ACCENTS;
use chrono::{DateTime, Duration, Utc};

/// The fixed moment used for `--demo --snapshot`, so the picture never changes by itself.
pub const SNAPSHOT_AT: i64 = 1_767_287_520;

const GROUPS: [(&str, &[&str]); 7] = [
    ("Core", &["Hypervisor", "Guests", "Backups"]),
    ("Network", &["Reverse proxy", "Name server", "Certificates", "Sign-in"]),
    ("AI", &["Language model", "Chat", "Speech", "Image studio", "Notebooks"]),
    ("Storage", &["File server", "Shared folders", "File browser"]),
    ("Monitoring", &["Status page", "Metrics", "Logs"]),
    ("Home", &["Film library", "Smart home", "Web browser"]),
    ("Tools", &["Toolbox", "Desktop", "Handbook"]),
];

/// Smooth, repeatable wobble between 0 and 1.
fn wave(t: f64, period: f64, phase: f64) -> f64 {
    let a = std::f64::consts::TAU * t / period + phase;
    (0.5 + 0.35 * a.sin() + 0.15 * (a * 2.7 + 1.0).sin()).clamp(0.0, 1.0)
}

fn service(id: usize, name: String, now: DateTime<Utc>) -> Service {
    use Status::*;
    let mut beats = vec![Up; 60];
    let mut track = Track { uptime: Some(1.0), ..Default::default() };
    let mut status = Up;
    match id {
        6 => {
            // Fell over a while ago.
            status = Down;
            beats[48..].fill(Down);
            track.uptime = Some(0.952);
            track.since = Some((now - Duration::minutes(12), false));
        }
        17 => {
            status = Pending;
            beats[58..].fill(Pending);
            track.uptime = Some(0.998);
            track.since = Some((now - Duration::seconds(100), false));
        }
        10 => {
            beats[20..24].fill(Down);
            track.uptime = Some(0.989);
            track.last_bad = Some(now - Duration::minutes(37));
        }
        20 => {
            beats[31] = Down;
            track.uptime = Some(0.997);
            track.last_bad = Some(now - Duration::minutes(29));
        }
        _ => {}
    }
    track.beats = beats;
    Service { id: format!("demo:{id}"), name, status, track }
}

/// The first `n` things that happened, newest first. After a few set ones come nightly backups and restarts.
fn events(now: DateTime<Utc>, n: usize) -> Vec<Event> {
    let set = [
        (12, Source::Host, "Sign-in went down", false),
        (29, Source::Host, "Web browser is back", true),
        (64, Source::Git, "site: Add the winter photos", true),
        (410, Source::Host, "backed up all guests", true),
        (415, Source::Host, "started handbook (207)", true),
        (1300, Source::Host, "rebooted desktop (301)", true),
        (1390, Source::Git, "site: Fix the menu on phones, and make the pictures load when they are needed", true),
        (1500, Source::Host, "created sandbox (302)", true),
    ];
    let older = (0..).map(|i: usize| {
        let (guest, id) = [("files", 210), ("handbook", 207), ("notebooks", 208), ("chat", 213), ("tools", 205)][i % 5];
        let text = match i % 3 {
            0 => "backed up all guests".to_string(),
            1 => format!("started {guest} ({id})"),
            _ => format!("stopped {guest} ({id})"),
        };
        (1850 + 1440 * (i as i64 / 3) + 5 * (i as i64 % 3), Source::Host, text, i != 6)
    });
    set.into_iter()
        .map(|(m, s, t, ok)| (m, s, t.to_string(), ok))
        .chain(older)
        .take(n)
        .map(|(m, source, text, ok)| Event { when: now - Duration::minutes(m), source, text, ok })
        .collect()
}

/// Another number of alerts, or of recent events, to see how the screen copes.
pub fn tune(s: &mut State, now: DateTime<Utc>, alerts: Option<usize>, recent: Option<usize>) {
    if let Some(n) = alerts {
        for (i, s) in s.groups.iter_mut().flat_map(|g| &mut g.services).enumerate() {
            s.status = if i < n { Status::Down } else { Status::Up };
            s.track = Track { uptime: Some(1.0), beats: vec![Status::Up; 60], ..Default::default() };
            if i < n {
                s.track.beats[55..].fill(Status::Down);
                s.track.uptime = Some(0.917);
                s.track.since = Some((now - Duration::minutes(5 + i as i64), false));
            }
        }
    }
    if let Some(n) = recent {
        s.events = events(now, n);
    }
}

/// `services`: how many to show; None for the standard screen.
pub fn state(now: DateTime<Utc>, services: Option<usize>) -> State {
    let t = now.timestamp_millis() as f64 / 1000.0;
    let gib = |g: f64| (g * 1073741824.0) as u64;

    let mut groups: Vec<Group> = Vec::new();
    let mut id = 0;
    let base: usize = GROUPS.iter().map(|g| g.1.len()).sum();
    let total = services.unwrap_or(base);
    'all: for round in 0.. {
        for (name, list) in GROUPS {
            if id >= total {
                break 'all;
            }
            // Beyond the standard set, invent uneven groups, some of them long.
            let count = if round == 0 { list.len() } else { 3 + (id * 7) % 19 };
            let mut group = Group {
                name: if round == 0 { name.into() } else { format!("{name} {}", round + 1) },
                accent: ACCENTS[groups.len() % ACCENTS.len()],
                services: Vec::new(),
            };
            for i in 0..count.min(total - id) {
                let label = if round == 0 { list[i].to_string() } else { format!("{} {}", list[i % list.len()], round * 10 + i) };
                group.services.push(service(id, label, now));
                id += 1;
            }
            groups.push(group);
        }
    }

    let guest = |id: u32, name: &str, vm: bool, running: bool| Guest { id: id.to_string(), name: Some(name.into()), vm, running };
    let mut guests: Vec<Guest> = [
        "gateway",
        "names",
        "proxy",
        "backup",
        "tools",
        "bridge",
        "handbook",
        "notebooks",
        "browser",
        "files",
        "sign-in",
        "models",
        "chat",
    ]
    .iter()
    .enumerate()
    .map(|(i, n)| guest(201 + i as u32, n, false, true))
    .collect();
    guests.push(guest(301, "desktop", true, true));
    guests.push(guest(302, "sandbox", true, false));

    State {
        title: "nimbus".into(),
        subtitle: "demo".into(),
        hostname: "nimbus".into(),
        screen: Some(Screen::Tv),
        groups,
        services_at: Some(now - Duration::seconds(now.timestamp().rem_euclid(15))),
        host: Host {
            cpu_pct: 8.0 + 38.0 * wave(t, 47.0, 0.0),
            mem_used: gib(27.0 + 3.0 * wave(t, 300.0, 1.0)),
            mem_total: gib(64.0),
            load: [1.0 + 2.0 * wave(t, 60.0, 0.4), 1.84, 1.62],
            uptime_s: 23 * 86400 + 5 * 3600,
            cpu_temp: Some(46.0 + 9.0 * wave(t, 80.0, 0.0)),
            net: Some(Net { interface: "lan0".into(), rx: 9.0e6 * wave(t, 31.0, 0.0), tx: 1.6e6 * wave(t, 23.0, 2.0) }),
        },
        disks: vec![
            Disk { label: "root".into(), used: gib(31.0), size: gib(94.0) },
            Disk { label: "fast".into(), used: gib(612.0), size: gib(930.0) },
            Disk { label: "data".into(), used: gib(3370.0), size: gib(7450.0) },
        ],
        gpus: vec![Gpu {
            name: "Example 16".into(),
            util: Some(100.0 * wave(t, 37.0, 2.0)),
            mem_used: gib(11.2),
            mem_total: gib(16.0),
            temp: Some(48.0 + 14.0 * wave(t, 90.0, 2.0)),
            power: Some(22.0 + 45.0 * wave(t, 37.0, 2.0)),
        }],
        models: Models::Loaded(vec!["example-9b".into()]),
        guests: Some(guests),
        events: events(now, 37),
        failed_units: vec![],
        notes: vec!["containers: /var/run/docker.sock: no permission. This is what a source that needs more access looks like.".into()],
        tv: Some(Tv {
            inputs: vec![
                TvInput { key: 'a', input: "HDMI-1".into(), label: "player".into() },
                TvInput { key: 'p', input: "HDMI-2".into(), label: "nimbus".into() },
            ],
            current: Some("nimbus".into()),
            note: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_and_large_sets() {
        let now = DateTime::from_timestamp(SNAPSHOT_AT, 0).unwrap();
        let count = |n| state(now, n).groups.iter().map(|g| g.services.len()).sum::<usize>();
        assert_eq!(count(None), 24);
        for n in [0, 1, 7, 24, 25, 150] {
            assert_eq!(count(Some(n)), n);
        }
    }
}
