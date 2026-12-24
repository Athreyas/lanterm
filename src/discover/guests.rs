//! Proxmox containers and VMs on this node.

use super::{catalog, Found, Health};
use crate::model::{Guest, Status};
use crate::util::{clean, run, run_as_root};
use std::path::Path;
use std::time::Duration;

const PCT: &str = "/usr/sbin/pct";
const QM: &str = "/usr/sbin/qm";
const TIMEOUT: Duration = Duration::from_secs(12);

pub struct Scan {
    /// None when this is not a Proxmox host.
    pub guests: Option<Vec<Guest>>,
    pub blind: bool,
    pub health: Health,
}

pub fn scan() -> Scan {
    if !Path::new(PCT).exists() && !Path::new(QM).exists() {
        return Scan { guests: None, blind: false, health: Health::Absent("not a Proxmox host".into()) };
    }
    let list = |cmd: &str| run_as_root(cmd, &["list"], TIMEOUT).and_then(|o| if o.ok { Ok(o.stdout) } else { Err(clean(&o.stderr)) });
    match (list(PCT), list(QM)) {
        (Ok(ct), Ok(vm)) => {
            let mut g = parse(&ct, false);
            g.extend(parse(&vm, true));
            g.sort_by_key(|g| g.id.parse::<u32>().unwrap_or(u32::MAX));
            let n = g.len();
            Scan { guests: Some(g), blind: false, health: Health::Seen(format!("{n} guests")) }
        }
        (Err(e), _) | (_, Err(e)) => {
            // The running ones are visible to everyone, by number.
            let g = running_without_root();
            Scan {
                health: Health::Limited(
                    format!("only {} running guests by number, no names or stopped guests ({e})", g.len()),
                    "Add the sudo rule from the README.".into(),
                ),
                guests: Some(g),
                blind: true,
            }
        }
    }
}

/// `pct list`: VMID Status [Lock] Name. `qm list`: VMID NAME STATUS MEM...
fn parse(text: &str, vm: bool) -> Vec<Guest> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 3 || f[0].parse::<u32>().is_err() {
                return None;
            }
            let (status, name) = if vm { (f[2], f[1]) } else { (f[1], f[f.len() - 1]) };
            Some(Guest { id: f[0].into(), name: Some(clean(name)), vm, running: status == "running" })
        })
        .collect()
}

fn running_without_root() -> Vec<Guest> {
    let units = run(
        "systemctl",
        &["list-units", "--plain", "--no-legend", "--no-pager", "--state=active", "pve-container@*.service", "*.scope"],
        TIMEOUT,
    )
    .map(|o| o.stdout)
    .unwrap_or_default();
    let vms = std::fs::read_dir("/sys/fs/cgroup/qemu.slice")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect::<Vec<_>>();
    from_units(&units, &vms)
}

fn from_units(units: &str, vms: &[String]) -> Vec<Guest> {
    let number = |s: &str| s.parse::<u32>().is_ok().then(|| s.to_string());
    let guest = |id: String, vm: bool| Guest { id, name: None, vm, running: true };
    let mut g: Vec<Guest> = units
        .lines()
        .filter_map(|l| number(l.split_whitespace().next()?.strip_prefix("pve-container@")?.strip_suffix(".service")?))
        .map(|id| guest(id, false))
        .collect();
    g.extend(vms.iter().filter_map(|n| number(n.strip_suffix(".scope")?)).map(|id| guest(id, true)));
    g
}

pub fn found(g: &Guest) -> Found {
    let kind = if g.vm { "VM" } else { "CT" };
    let app = g.name.as_deref().and_then(catalog::by_key);
    let raw = format!("{kind} {}", g.id);
    Found {
        id: format!("guest:{}", g.id),
        name: g.name.clone().unwrap_or_else(|| raw.clone()),
        group: app.map_or("Guests", |a| a.group).to_string(),
        status: if g.running { Status::Up } else { Status::Stopped },
        raw,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_lists() {
        let ct = parse("VMID       Status     Lock         Name\n201        running                 web\n202        stopped    backup       jellyfin\n", false);
        assert_eq!(ct.len(), 2);
        assert_eq!((ct[1].name.as_deref(), ct[1].running), (Some("jellyfin"), false));
        assert_eq!(found(&ct[1]).group, "Media");
        assert_eq!(found(&ct[0]).group, "Guests");
        let vm = parse("      VMID NAME                 STATUS     MEM(MB)    BOOTDISK(GB) PID\n       301 desk                 running    8192              64.00 4242\n", true);
        assert_eq!(vm, [Guest { id: "301".into(), name: Some("desk".into()), vm: true, running: true }]);
    }

    #[test]
    fn without_root_there_are_still_numbers() {
        let g = from_units(
            "pve-container@201.service loaded active running PVE LXC Container: 201\nsession-2.scope loaded active running x\n",
            &["301.scope".into(), "cgroup.procs".into()],
        );
        assert_eq!(g.iter().map(|g| found(g).name).collect::<Vec<_>>(), ["CT 201", "VM 301"]);
    }
}
