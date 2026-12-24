//! systemd services: known apps, and what an admin installed.

use super::{catalog, Found};
use crate::model::Status;
use crate::util::{clean, run};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10);

pub struct Scan {
    pub found: Vec<Found>,
    pub failed: Vec<String>,
}

pub fn scan(wanted: &HashSet<&str>) -> Result<Scan, String> {
    if !Path::new("/run/systemd/system").exists() {
        return Err("this host does not run systemd".into());
    }
    let list = run("systemctl", &["list-units", "--type=service", "--all", "--plain", "--no-legend", "--no-pager"], TIMEOUT)?;
    if !list.ok {
        return Err(clean(&list.stderr));
    }
    let mut names: Vec<String> = list
        .stdout
        .lines()
        .filter_map(|l| {
            l.trim_start_matches(['●', '*', ' ']).split_whitespace().next().filter(|n| n.ends_with(".service")).map(String::from)
        })
        .collect();
    // A unit from the config may not be loaded; ask for it by name.
    for w in wanted.iter().filter_map(|w| w.strip_prefix("unit:")) {
        let full = format!("{w}.service");
        if !names.contains(&full) {
            names.push(full);
        }
    }
    let mut args = vec!["show", "--no-pager", "-p", "Id,Names,LoadState,ActiveState,SubState,FragmentPath,Type", "--"];
    args.extend(names.iter().map(String::as_str));
    let show = run("systemctl", &args, TIMEOUT)?;
    Ok(parse(&show.stdout, wanted))
}

fn status(active: &str, sub: &str) -> Status {
    match active {
        "active" | "reloading" => Status::Up,
        // Between restarts of a crashing service.
        "activating" if sub == "auto-restart" => Status::Down,
        "activating" | "deactivating" => Status::Pending,
        "failed" => Status::Down,
        "maintenance" => Status::Maintenance,
        _ => Status::Stopped,
    }
}

fn parse(text: &str, wanted: &HashSet<&str>) -> Scan {
    let mut out = Scan { found: Vec::new(), failed: Vec::new() };
    let mut seen = HashSet::new();
    for block in text.split("\n\n") {
        let p: HashMap<&str, &str> = block.lines().filter_map(|l| l.split_once('=')).collect();
        let get = |k: &str| p.get(k).copied().unwrap_or("");
        let Some(unit) = get("Id").strip_suffix(".service") else { continue };
        if get("LoadState") != "loaded" || !seen.insert(unit.to_string()) {
            continue;
        }
        // An alias in the config (ssh or sshd) still means this unit; keep the id the config uses.
        let alias = get("Names")
            .split_whitespace()
            .filter_map(|n| n.strip_suffix(".service"))
            .find(|n| wanted.contains(format!("unit:{n}").as_str()));
        if get("ActiveState") == "failed" {
            out.failed.push(clean(unit));
        }
        let app = catalog::by_key(unit).or_else(|| catalog::by_key(unit.split('@').next().unwrap_or(unit)));
        let ours = get("FragmentPath").starts_with("/etc/systemd/system/") && get("Type") != "oneshot" && !catalog::is_os_unit(unit);
        let show = match app {
            Some(a) => a.group != catalog::PLUMBING && !(get("ActiveState") == "inactive" && get("FragmentPath").starts_with("/usr/")),
            None => ours,
        };
        if alias.is_none() && !show {
            continue;
        }
        let plain = clean(unit.strip_prefix("snap.").unwrap_or(unit));
        out.found.push(Found {
            id: format!("unit:{}", alias.unwrap_or(unit)),
            name: app.map_or(plain.clone(), |a| a.name.to_string()),
            group: app.map(|a| a.group).filter(|g| *g != catalog::PLUMBING).unwrap_or("Services").to_string(),
            status: status(get("ActiveState"), get("SubState")),
            raw: plain,
            ..Default::default()
        });
    }
    out.found.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(id: &str, active: &str, sub: &str, path: &str, kind: &str) -> String {
        format!("Type={kind}\nId={id}.service\nNames={id}.service\nLoadState=loaded\nActiveState={active}\nSubState={sub}\nFragmentPath={path}\n\n")
    }

    #[test]
    fn shows_apps_and_admin_units_only() {
        let lib = "/usr/lib/systemd/system/x.service";
        let etc = "/etc/systemd/system/x.service";
        let text = [
            unit("smbd", "active", "running", lib, "notify"),
            unit("cron", "active", "running", lib, "simple"),
            unit("my-app", "active", "running", etc, "simple"),
            unit("crashy", "activating", "auto-restart", etc, "simple"),
            unit("boot-check", "inactive", "dead", etc, "oneshot"),
            unit("getty@tty1", "active", "running", etc, "idle"),
            unit("nginx", "inactive", "dead", lib, "forking"),
            unit("broken", "failed", "failed", lib, "simple"),
        ]
        .concat();
        let s = parse(&text, &HashSet::new());
        let got: Vec<_> = s.found.iter().map(|f| (f.id.as_str(), f.name.as_str(), f.status)).collect();
        assert_eq!(
            got,
            [("unit:crashy", "crashy", Status::Down), ("unit:my-app", "my-app", Status::Up), ("unit:smbd", "Samba", Status::Up)]
        );
        assert_eq!(s.failed, ["broken"]);
    }

    #[test]
    fn the_config_can_ask_for_any_unit_by_any_name() {
        let text = "Type=simple\nId=cron.service\nNames=cron.service crond.service\nLoadState=loaded\nActiveState=active\nSubState=running\nFragmentPath=/usr/lib/x\n";
        let s = parse(text, &["unit:crond"].into());
        assert_eq!(s.found[0].id, "unit:crond");
        assert_eq!(s.found[0].group, "Services");
    }
}
