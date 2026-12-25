//! Apply the config to what was found: names, groups, order, hiding, and what counts as down.

use crate::config::{Config, Service as Entry};
use crate::discover::{Found, Report};
use crate::history::{Change, History};
use crate::model::{Event, Group, Service, Source, Status};
use crate::theme::{Paint, ACCENTS};
use crate::util::clean;
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

pub fn arrange(report: &Report, config: &Config, history: &mut History, now: DateTime<Utc>) -> (Vec<Group>, Vec<Event>) {
    let by_id: HashMap<&str, &Found> = report.found.iter().map(|f| (f.id.as_str(), f)).collect();
    let listed: HashSet<&str> = config.service.iter().map(|s| s.id.as_str()).collect();
    let mut rows: Vec<(String, Service)> = Vec::new();
    let mut events = Vec::new();

    let mut add = |id: &str, entry: Option<&Entry>, found: Option<&Found>| {
        let own = |f: fn(&Entry) -> &String| entry.map(f).map(|s| clean(s)).filter(|s| !s.is_empty());
        let name = own(|e| &e.name).or(found.map(|f| f.name.clone())).unwrap_or_else(|| clean(id));
        let group = own(|e| &e.group).or(found.map(|f| f.group.clone())).unwrap_or_else(|| "Services".into());
        // Not listed yet: stopped is fine until we have seen it run.
        let optional = entry.map_or_else(|| !history.seen_up(id), |e| e.optional);
        let status = match found.map(|f| f.status) {
            Some(Status::Stopped) if !optional => Status::Down,
            Some(s) => s,
            None if !report.can_see(id) => Status::Unknown,
            None if optional => Status::Stopped,
            None => Status::Down,
        };
        let track = match found.and_then(|f| f.track.clone()) {
            Some(t) => t,
            None => {
                let change = history.observe(id, status, now);
                if let Some(c) = change {
                    let (what, ok) = if c == Change::WentDown { ("went down", false) } else { ("is back", true) };
                    events.push(Event { when: now, source: Source::Host, text: format!("{name} {what}"), ok });
                }
                history.track(id)
            }
        };
        rows.push((group, Service { id: id.into(), name, status, track }));
    };
    for e in config.service.iter().filter(|e| !e.hide) {
        let found = by_id.get(e.id.as_str()).copied();
        let off = e.id.split_once(':').is_some_and(|(p, _)| report.off.contains(p));
        if found.is_some() || !off {
            add(&e.id, Some(e), found);
        }
    }
    if config.discovery.show_new {
        // Without root, the port of a listed service cannot be told from a new one. Once there is a
        // list, a bare number is more likely that, so only `discover` offers it.
        let bare = |f: &Found| f.nameless && !listed.is_empty();
        for f in report.found.iter().filter(|f| !listed.contains(f.id.as_str()) && !bare(f)) {
            add(&f.id, None, Some(f));
        }
    }

    let mut groups: Vec<Group> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    for g in &config.group {
        place.insert(clean(&g.name), groups.len());
        let accent = Paint::parse(&g.color).unwrap_or(ACCENTS[groups.len() % ACCENTS.len()]);
        groups.push(Group { name: clean(&g.name), accent, services: Vec::new() });
    }
    for (name, service) in rows {
        let i = *place.entry(name.clone()).or_insert_with(|| {
            groups.push(Group { name, accent: ACCENTS[groups.len() % ACCENTS.len()], services: Vec::new() });
            groups.len() - 1
        });
        groups[i].services.push(service);
    }
    let hidden: HashSet<String> = config.group.iter().filter(|g| g.hide).map(|g| clean(&g.name)).collect();
    groups.retain(|g| !g.services.is_empty() && !hidden.contains(&g.name));
    for g in &mut groups {
        if let Some(own) = config.group.iter().find(|c| !c.title.is_empty() && clean(&c.name) == g.name) {
            g.name = clean(&own.title);
        }
    }
    (groups, events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str, status: Status) -> Found {
        Found { id: id.into(), name: id.to_uppercase(), group: "Found".into(), status, ..Default::default() }
    }

    fn run(config: &str, report: &Report, h: &mut History) -> Vec<Group> {
        arrange(report, &Config::parse(config).unwrap(), h, DateTime::from_timestamp(1_700_000_000, 0).unwrap()).0
    }

    fn flat(g: &[Group]) -> Vec<(String, Vec<(String, Status)>)> {
        g.iter().map(|g| (g.name.clone(), g.services.iter().map(|s| (s.name.clone(), s.status)).collect())).collect()
    }

    #[test]
    fn names_groups_order_and_hiding() {
        let r = Report {
            found: vec![found("unit:a", Status::Up), found("unit:b", Status::Up), found("unit:c", Status::Up), found("unit:d", Status::Up)],
            ..Default::default()
        };
        let c = "[[group]]\nname=\"Second\"\ncolor=\"pink\"\n[[group]]\nname=\"First\"\n\
                 [[service]]\nid=\"unit:c\"\ngroup=\"First\"\n[[service]]\nid=\"unit:a\"\nname=\"Bee\"\ngroup=\"Second\"\n\
                 [[service]]\nid=\"unit:b\"\nhide=true\n";
        let g = run(c, &r, &mut History::default());
        let up = Status::Up;
        assert_eq!(
            flat(&g),
            [
                ("Second".into(), vec![("Bee".into(), up)]),
                ("First".into(), vec![("UNIT:C".into(), up)]),
                ("Found".into(), vec![("UNIT:D".into(), up)]),
            ]
        );
        assert_eq!(g[0].accent, crate::theme::PINK);
        let g = run(&format!("[discovery]\nshow_new=false\n{c}"), &r, &mut History::default());
        assert_eq!(g.len(), 2);
    }

    #[test]
    fn a_title_renames_a_section_and_hiding_goes_by_name() {
        let r = Report { found: vec![found("unit:a", Status::Up)], ..Default::default() };
        let g = run("[[group]]\nname=\"Found\"\ntitle=\"My things\"\n", &r, &mut History::default());
        assert_eq!((g.len(), g[0].name.as_str()), (1, "My things"));
        assert!(run("[[group]]\nname=\"Found\"\ntitle=\"My things\"\nhide=true\n", &r, &mut History::default()).is_empty());
    }

    #[test]
    fn bare_ports_show_only_until_there_is_a_list() {
        let port = Found { nameless: true, ..found("port:7070", Status::Up) };
        let r = Report { found: vec![port, found("unit:a", Status::Up)], ..Default::default() };
        assert_eq!(run("", &r, &mut History::default())[0].services.len(), 2);
        assert_eq!(run("[[service]]\nid=\"unit:a\"", &r, &mut History::default())[0].services.len(), 1);
    }

    #[test]
    fn missing_stopped_and_unreadable() {
        let c = "[[service]]\nid=\"unit:gone\"\n[[service]]\nid=\"container:x\"\n[[service]]\nid=\"port:1\"\n\
                 [[service]]\nid=\"unit:off\"\n[[service]]\nid=\"unit:may\"\noptional=true\n";
        let r = Report {
            found: vec![found("unit:off", Status::Stopped), found("unit:may", Status::Stopped), found("unit:new", Status::Stopped)],
            blind: ["container"].into(),
            off: ["port"].into(),
            ..Default::default()
        };
        let mut h = History::default();
        let got: Vec<Status> = run(c, &r, &mut h).iter().flat_map(|g| g.services.iter().map(|s| s.status)).collect::<Vec<_>>();
        assert!(got.contains(&Status::Unknown));
        let status = |id: &str, h: &mut History, r: &Report| {
            run(c, r, h).iter().flat_map(|g| g.services.clone()).find(|s| s.id == id).map(|s| s.status)
        };
        assert_eq!(status("unit:gone", &mut h, &r), Some(Status::Down));
        assert_eq!(status("container:x", &mut h, &r), Some(Status::Unknown));
        assert_eq!(status("port:1", &mut h, &r), None);
        assert_eq!(status("unit:off", &mut h, &r), Some(Status::Down));
        assert_eq!(status("unit:may", &mut h, &r), Some(Status::Stopped));
        assert_eq!(status("unit:new", &mut h, &r), Some(Status::Stopped));
        // Once seen running, stopping is news.
        let up = Report { found: vec![found("unit:new", Status::Up)], ..Default::default() };
        run(c, &up, &mut h);
        assert_eq!(status("unit:new", &mut h, &r), Some(Status::Down));
    }
}
