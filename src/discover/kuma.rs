//! An Uptime Kuma status page: groups, monitors, recent beats and 24 h uptime.

use super::Found;
use crate::config::Kuma;
use crate::model::{Status, Track};
use crate::util::clean;
use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::Value;
use std::time::Duration;

fn status(v: Option<i64>) -> Status {
    match v {
        Some(0) => Status::Down,
        Some(1) => Status::Up,
        Some(2) => Status::Pending,
        Some(3) => Status::Maintenance,
        _ => Status::Unknown,
    }
}

pub fn fetch(k: &Kuma) -> Result<Vec<Found>, String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(6)).build();
    let base = k.url.trim_end_matches('/');
    let get = |path: String| -> Result<Value, String> {
        agent
            .get(&path)
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(c, _) => format!("the status page answered {c}"),
                ureq::Error::Transport(t) => format!("no answer ({})", t.kind()),
            })?
            .into_json()
            .map_err(|_| "the answer is not a status page".to_string())
    };
    let page = get(format!("{base}/api/status-page/{}", k.page))?;
    let beats = get(format!("{base}/api/status-page/heartbeat/{}", k.page))?;
    parse(&page, &beats).ok_or_else(|| "the answer is not a status page".into())
}

fn time(s: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f").ok().map(|n| n.and_utc())
}

fn parse(page: &Value, beats: &Value) -> Option<Vec<Found>> {
    let mut out = Vec::new();
    for g in page["publicGroupList"].as_array()? {
        for m in g["monitorList"].as_array().into_iter().flatten() {
            let Some(id) = m["id"].as_i64() else { continue };
            let raw = clean(m["name"].as_str().unwrap_or("?"));
            let title = m["tags"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|t| t["name"] == "title")
                .and_then(|t| t["value"].as_str())
                .map(clean)
                .filter(|t| !t.is_empty());
            let list: Vec<(Status, Option<DateTime<Utc>>)> = beats["heartbeatList"][id.to_string()]
                .as_array()
                .into_iter()
                .flatten()
                .map(|b| (status(b["status"].as_i64()), b["time"].as_str().and_then(time)))
                .collect();
            let now = list.last().map_or(Status::Unknown, |b| b.0);
            let since = now
                .is_bad()
                .then(|| {
                    let start = list.iter().rposition(|b| b.0 != now).map_or(0, |i| i + 1);
                    list[start].1.map(|t| (t, start == 0))
                })
                .flatten();
            out.push(Found {
                id: format!("kuma:{id}"),
                name: title.unwrap_or_else(|| raw.clone()),
                group: clean(g["name"].as_str().unwrap_or("Monitors")),
                status: now,
                raw,
                track: Some(Track {
                    uptime: beats["uptimeList"][format!("{id}_24")].as_f64(),
                    beats: list.iter().map(|b| b.0).collect(),
                    since,
                    last_bad: list.iter().rev().find(|b| b.0 == Status::Down).and_then(|b| b.1),
                }),
                ..Default::default()
            });
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_groups_beats_and_streaks() {
        let page = json!({"publicGroupList":[{"name":"Core","monitorList":[
            {"id":1,"name":"dns","tags":[{"name":"title","value":"Name server"}]},{"id":2,"name":"web","tags":[]},{"id":3,"name":"new"}]}]});
        let b = |s: i64, m: u32| json!({"status":s,"time":format!("2026-01-01 10:{m:02}:00.123")});
        let beats = json!({"heartbeatList":{"1":[b(1,0),b(0,1),b(0,2)],"2":[b(0,0),b(1,1)]},"uptimeList":{"1_24":0.5}});
        let f = parse(&page, &beats).unwrap();
        assert_eq!((f[0].id.as_str(), f[0].name.as_str(), f[0].status), ("kuma:1", "Name server", Status::Down));
        let t = f[0].track.as_ref().unwrap();
        assert_eq!(t.since.map(|(t, open)| (t.format("%H:%M").to_string(), open)), Some(("10:01".into(), false)));
        assert_eq!(t.uptime, Some(0.5));
        assert!(f[1].track.as_ref().unwrap().last_bad.is_some());
        assert_eq!(f[2].status, Status::Unknown);
        assert!(parse(&json!({"ok":false}), &beats).is_none());
    }
}
