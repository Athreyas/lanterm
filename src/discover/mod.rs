//! Finding what runs on this host. Read-only, this host only; see DESIGN.md.

pub mod catalog;
pub mod containers;
pub mod guests;
pub mod kuma;
pub mod local;
pub mod ports;
pub mod systemd;

use crate::config::{Config, Kuma, ModelServer, Panel};
use crate::model::{Guest, Status, Track};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// One service as discovered, before names and groups from the config are applied.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub group: String,
    pub status: Status,
    /// The name comes from a port number alone.
    pub guess: bool,
    /// Only a port number is known.
    pub nameless: bool,
    /// What the source itself calls it; used to tell two services with one name apart.
    pub raw: String,
    /// History from the source, when it keeps its own.
    pub track: Option<Track>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    /// Read, with a count or other detail.
    Seen(String),
    /// Not on this host, or turned off. Nothing to fix.
    Absent(String),
    /// There, but not fully visible: the problem, and what would fix it.
    Limited(String, String),
}

#[derive(Clone, Debug)]
pub struct SourceReport {
    pub name: &'static str,
    pub health: Health,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub found: Vec<Found>,
    pub sources: Vec<SourceReport>,
    /// Id prefixes that could not be read, so a missing service is unknown and not down.
    pub blind: HashSet<&'static str>,
    /// Id prefixes of sources that are turned off or not on this host: their services are left out.
    pub off: HashSet<&'static str>,
    pub guests: Option<Vec<Guest>>,
    pub failed_units: Vec<String>,
    /// Recognised on 127.0.0.1, for the config.
    pub kuma: Option<Kuma>,
    pub models: Option<ModelServer>,
}

impl Report {
    pub fn notes(&self) -> Vec<String> {
        self.sources
            .iter()
            .filter_map(|s| match &s.health {
                Health::Limited(what, fix) => Some(format!("{}: {what}. {fix}", s.name)),
                _ => None,
            })
            .collect()
    }

    fn source(&mut self, name: &'static str, health: Health) {
        self.sources.push(SourceReport { name, health });
    }

    /// Is a service from this id's source known to be gone, rather than just not visible?
    pub fn can_see(&self, id: &str) -> bool {
        id.split_once(':').is_some_and(|(prefix, _)| !self.blind.contains(prefix))
    }
}

/// What the local probes recognised. Probing happens once per start, not on every read.
#[derive(Clone, Debug, Default)]
pub struct Local {
    pub kuma: Option<Kuma>,
    pub models: Option<ModelServer>,
    /// Something worth telling the user, e.g. Uptime Kuma without a status page.
    pub hint: Option<(String, String)>,
}

/// Read every enabled source once.
pub fn scan(config: &Config, local: &Local) -> Report {
    let d = &config.discovery;
    let mut r = Report { kuma: local.kuma.clone(), models: local.models.clone(), ..Default::default() };
    let wanted: HashSet<&str> = config.service.iter().map(|s| s.id.as_str()).collect();
    let off = || Health::Absent("turned off in the config".into());
    let mut published = HashSet::new();

    if d.containers {
        let c = containers::scan(&d.container_sockets);
        if matches!(c.health, Health::Limited(..)) {
            r.blind.insert("container");
        }
        published = c.ports;
        r.found.extend(c.found);
        r.source("containers", c.health);
    } else {
        r.off.insert("container");
        r.source("containers", off());
    }

    // The guests panel needs them even when they are not listed as services.
    if d.guests || config.panels.order.contains(&Panel::Guests) {
        let g = guests::scan();
        if g.blind {
            r.blind.insert("guest");
        }
        if let (true, Some(list)) = (d.guests, &g.guests) {
            r.found.extend(list.iter().map(guests::found));
        }
        r.guests = g.guests;
        r.source("proxmox guests", g.health);
    } else {
        r.source("proxmox guests", off());
    }
    if !d.guests {
        r.off.insert("guest");
    }

    // Units are read even when they are not shown, to explain ports and to list failures.
    match systemd::scan(&wanted) {
        Ok(s) => {
            r.failed_units = s.failed;
            if d.systemd {
                r.source("systemd", Health::Seen(format!("{} services", s.found.len())));
                r.found.extend(s.found);
            } else {
                r.off.insert("unit");
                r.source("systemd", off());
            }
        }
        Err(e) => {
            r.blind.insert("unit");
            r.source("systemd", Health::Absent(e));
        }
    }

    if d.ports {
        let shown = r.found.clone();
        match ports::scan(Path::new("/"), &published, &shown, &wanted) {
            Ok((found, health)) => {
                r.found.extend(found);
                r.source("listening ports", health);
            }
            Err(e) => {
                r.blind.insert("port");
                r.source("listening ports", Health::Absent(e));
            }
        }
    } else {
        r.off.insert("port");
        r.source("listening ports", off());
    }

    match config.kuma.as_ref().or(local.kuma.as_ref()) {
        Some(k) if k.enabled => match kuma::fetch(k) {
            Ok(found) => {
                r.source("uptime kuma", Health::Seen(format!("{} monitors", found.len())));
                r.found.extend(found);
            }
            Err(e) => {
                r.blind.insert("kuma");
                r.source("uptime kuma", Health::Limited(e, "Check kuma.url and kuma.page in the config.".into()));
            }
        },
        _ => {
            r.off.insert("kuma");
            r.source(
                "uptime kuma",
                match &local.hint {
                    Some((what, fix)) => Health::Limited(what.clone(), fix.clone()),
                    None => Health::Absent("not found on 127.0.0.1".into()),
                },
            );
        }
    }

    distinct_names(&mut r.found);
    r
}

/// Two databases are both "PostgreSQL": add what the source calls each of them.
fn distinct_names(found: &mut [Found]) {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for f in found.iter() {
        *count.entry(f.name.clone()).or_default() += 1;
    }
    for f in found.iter_mut() {
        if count[&f.name] > 1 && !f.raw.is_empty() && f.raw != f.name {
            f.name = format!("{} ({})", f.name, f.raw);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_names_are_told_apart() {
        let f = |raw: &str, name: &str| Found { raw: raw.into(), name: name.into(), ..Default::default() };
        let mut v = [f("shop-db", "PostgreSQL"), f("wiki-db", "PostgreSQL"), f("x", "Redis")];
        distinct_names(&mut v);
        assert_eq!(v.map(|f| f.name), ["PostgreSQL (shop-db)", "PostgreSQL (wiki-db)", "Redis"]);
    }

    #[test]
    fn blind_sources_are_unknown_not_down() {
        let r = Report { blind: ["container"].into(), ..Default::default() };
        assert!(!r.can_see("container:x"));
        assert!(r.can_see("unit:x"));
        assert!(!r.can_see("nonsense"));
    }
}
