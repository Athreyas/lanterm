//! Beats and uptime for services that do not come with their own history.

use crate::config::Look;
use crate::model::{Status, Track};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

const BEATS: usize = 120;
const HOURS: i64 = 24;
const FORGET_AFTER: i64 = 7 * 86400;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Record {
    /// (minute, worst status seen in it)
    beats: VecDeque<(i64, Status)>,
    /// (hour, checks up, checks)
    hours: VecDeque<(i64, u32, u32)>,
    /// Start of the bad streak, and whether it was bad at first sight.
    bad_since: Option<(i64, bool)>,
    last_bad: Option<i64>,
    last_seen: i64,
    #[serde(default)]
    seen_up: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct History {
    services: BTreeMap<String, Record>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    WentDown,
    Recovered,
}

fn rank(s: Status) -> u8 {
    match s {
        Status::Down => 5,
        Status::Pending => 4,
        Status::Maintenance => 3,
        Status::Stopped => 2,
        Status::Up => 1,
        Status::Unknown => 0,
    }
}

impl History {
    pub fn load(path: &Path) -> History {
        serde_json::from_str(&crate::util::read(path)).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn seen_up(&self, id: &str) -> bool {
        self.services.get(id).is_some_and(|r| r.seen_up)
    }

    pub fn forget_old(&mut self, now: DateTime<Utc>) {
        self.services.retain(|_, r| now.timestamp() - r.last_seen < FORGET_AFTER);
    }

    /// Note one check. "Unknown" is not evidence, so it leaves no trace.
    pub fn observe(&mut self, id: &str, status: Status, now: DateTime<Utc>) -> Option<Change> {
        if status == Status::Unknown {
            return None;
        }
        let t = now.timestamp();
        let r = self.services.entry(id.to_string()).or_default();
        let first = r.last_seen == 0;
        r.last_seen = t;
        r.seen_up |= status == Status::Up;

        let minute = t.div_euclid(60);
        match r.beats.back_mut() {
            Some((m, s)) if *m == minute => {
                if rank(status) > rank(*s) {
                    *s = status;
                }
            }
            _ => r.beats.push_back((minute, status)),
        }
        while r.beats.len() > BEATS {
            r.beats.pop_front();
        }

        let hour = t.div_euclid(3600);
        // Stopped on purpose and in maintenance do not count for or against uptime.
        if matches!(status, Status::Up | Status::Down | Status::Pending) {
            if r.hours.back().is_none_or(|h| h.0 != hour) {
                r.hours.push_back((hour, 0, 0));
            }
            if let Some(h) = r.hours.back_mut() {
                h.1 += (status == Status::Up) as u32;
                h.2 += 1;
            }
        }
        while r.hours.front().is_some_and(|h| h.0 <= hour - HOURS) {
            r.hours.pop_front();
        }

        if status == Status::Down {
            r.last_bad = Some(t);
        }
        if status.is_bad() {
            let new = r.bad_since.is_none();
            r.bad_since.get_or_insert((t, first));
            (new && !first && status == Status::Down).then_some(Change::WentDown)
        } else {
            let was = r.bad_since.take();
            (was.is_some() && status == Status::Up).then_some(Change::Recovered)
        }
    }

    pub fn track(&self, id: &str) -> Track {
        let Some(r) = self.services.get(id) else { return Track::default() };
        let time = |t: i64| DateTime::from_timestamp(t, 0);
        let (up, all) = r.hours.iter().fold((0u64, 0u64), |a, h| (a.0 + h.1 as u64, a.1 + h.2 as u64));
        Track {
            uptime: (all > 0).then_some(up as f64 / all as f64),
            beats: r.beats.iter().map(|b| b.1).collect(),
            since: r.bad_since.and_then(|(t, open)| Some((time(t)?, open))),
            last_bad: r.last_bad.filter(|t| r.last_seen - t < 86400).and_then(time),
        }
    }
}

/// `$XDG_STATE_HOME/lanterm/history.json`, or `~/.local/state/...`.
pub fn default_path() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    Some(var("XDG_STATE_HOME").or_else(|| Some(var("HOME")?.join(".local/state")))?.join("lanterm/history.json"))
}

/// The view chosen with the "v" key. It counts until the config names another one.
pub fn remembered_view(path: &Path, config: Look) -> Look {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    match text.split_whitespace().map(Look::parse).collect::<Vec<_>>()[..] {
        [Some(was), Some(chosen)] if was == config => chosen,
        _ => config,
    }
}

pub fn remember_view(path: &Path, config: Look, chosen: Look) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("{} {}\n", config.name(), chosen.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_040 + s, 0).unwrap()
    }

    #[test]
    fn a_chosen_view_stays_until_the_config_changes() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("new/view");
        assert_eq!(remembered_view(&p, Look::Rows), Look::Rows);
        remember_view(&p, Look::Rows, Look::Table).unwrap();
        assert_eq!(remembered_view(&p, Look::Rows), Look::Table);
        assert_eq!(remembered_view(&p, Look::Cards), Look::Cards);
        std::fs::write(&p, "nonsense").unwrap();
        assert_eq!(remembered_view(&p, Look::Rows), Look::Rows);
    }

    #[test]
    fn beats_uptime_and_changes() {
        let mut h = History::default();
        assert_eq!(h.observe("a", Status::Up, at(0)), None);
        assert_eq!(h.observe("a", Status::Down, at(15)), Some(Change::WentDown));
        assert_eq!(h.observe("a", Status::Down, at(30)), None);
        assert_eq!(h.observe("a", Status::Unknown, at(45)), None);
        assert!(h.track("a").since.is_some_and(|(t, open)| t == at(15) && !open));
        assert_eq!(h.observe("a", Status::Up, at(60)), Some(Change::Recovered));
        let t = h.track("a");
        assert_eq!(t.beats, [Status::Down, Status::Up]);
        assert_eq!(t.uptime, Some(0.5));
        assert_eq!((t.since, t.last_bad), (None, Some(at(30))));
    }

    #[test]
    fn down_at_first_sight_is_not_an_event() {
        let mut h = History::default();
        assert_eq!(h.observe("a", Status::Down, at(0)), None);
        assert!(h.track("a").since.unwrap().1);
    }

    #[test]
    fn old_hours_leave_the_window_and_files_round_trip() {
        let mut h = History::default();
        h.observe("a", Status::Down, at(0));
        h.observe("a", Status::Up, at(25 * 3600));
        assert_eq!(h.track("a").uptime, Some(1.0));
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x/history.json");
        h.save(&p).unwrap();
        assert_eq!(History::load(&p).track("a"), h.track("a"));
        std::fs::write(&p, "junk").unwrap();
        assert_eq!(History::load(&p).track("a"), Track::default());
        h.forget_old(at(40 * 86400));
        assert!(!h.seen_up("a"));
    }
}
