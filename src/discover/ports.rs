//! Listening TCP ports that nothing else explains, from /proc.

use super::{catalog, Found, Health};
use crate::model::Status;
use crate::util::{clean, read};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

struct Socket {
    port: u16,
    loopback: bool,
    inode: u64,
}

/// /proc/net/tcp and tcp6: `sl local_address rem_address st ... inode`. State 0A is LISTEN.
fn listening(text: &str) -> Vec<Socket> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 10 || f[3] != "0A" {
                return None;
            }
            let (addr, port) = f[1].split_once(':')?;
            // Addresses are printed as little-endian 32-bit words.
            let loopback = match addr.len() {
                8 => addr.ends_with("7F"),
                _ => addr == "00000000000000000000000001000000" || (addr.starts_with("0000000000000000FFFF0000") && addr.ends_with("7F")),
            };
            Some(Socket { port: u16::from_str_radix(port, 16).ok()?, loopback, inode: f[9].parse().ok()? })
        })
        .collect()
}

/// Ports with a listener reachable on 127.0.0.1.
pub fn local(root: &Path) -> HashSet<u16> {
    all(root).unwrap_or_default().iter().map(|s| s.port).collect()
}

fn all(root: &Path) -> Option<Vec<Socket>> {
    let v4 = std::fs::read_to_string(root.join("proc/net/tcp")).ok()?;
    let mut v = listening(&v4);
    v.extend(listening(&read(root.join("proc/net/tcp6"))));
    Some(v)
}

struct Owner {
    process: String,
    /// Unit or container scope from the cgroup.
    cgroup: String,
}

/// inode -> owner, for the processes this user may look into; and whether that was all of them.
fn owners(root: &Path) -> (HashMap<u64, Owner>, bool) {
    let mut map = HashMap::new();
    let mut complete = true;
    for e in std::fs::read_dir(root.join("proc")).into_iter().flatten().flatten() {
        if !e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let dir = e.path();
        let fds = match std::fs::read_dir(dir.join("fd")) {
            Ok(f) => f,
            Err(e) => {
                complete &= e.kind() != std::io::ErrorKind::PermissionDenied;
                continue;
            }
        };
        for fd in fds.flatten() {
            let Ok(link) = std::fs::read_link(fd.path()) else { continue };
            let link = link.to_string_lossy().to_string();
            if let Some(inode) = link.strip_prefix("socket:[").and_then(|s| s.strip_suffix(']')).and_then(|s| s.parse().ok()) {
                map.entry(inode).or_insert_with(|| Owner {
                    process: clean(&read(dir.join("comm"))),
                    cgroup: read(dir.join("cgroup")).trim().to_string(),
                });
            }
        }
    }
    (map, complete)
}

pub fn scan(root: &Path, published: &HashSet<u16>, shown: &[Found], wanted: &HashSet<&str>) -> Result<(Vec<Found>, Health), String> {
    let sockets = all(root).ok_or("no /proc/net/tcp on this system")?;
    let (owners, complete) = owners(root);
    let range = read(root.join("proc/sys/net/ipv4/ip_local_port_range"));
    let ephemeral_from = range.split_whitespace().next().and_then(|n| n.parse::<u16>().ok()).unwrap_or(32768);
    let names: HashSet<&str> = shown.iter().map(|f| f.name.as_str()).collect();
    let units: Vec<String> = shown.iter().filter_map(|f| f.id.strip_prefix("unit:")).map(|u| format!("/{u}.service")).collect();

    let mut ports: BTreeMap<u16, (bool, Option<&Owner>)> = BTreeMap::new();
    for s in &sockets {
        let e = ports.entry(s.port).or_insert((true, None));
        e.0 &= s.loopback;
        e.1 = e.1.or(owners.get(&s.inode));
    }
    let mut found = Vec::new();
    let mut quiet = 0;
    for (port, (loopback, owner)) in ports {
        let id = format!("port:{port}");
        let by_port = catalog::by_port(port);
        let by_process = owner.and_then(|o| catalog::by_key(&o.process));
        let app = by_process.or(if owner.is_none() { by_port } else { None });
        if !wanted.contains(id.as_str()) {
            let explained = published.contains(&port)
                || app.is_some_and(|a| a.group == catalog::PLUMBING || names.contains(a.name))
                || by_port.is_some_and(|a| names.contains(a.name))
                || owner.is_some_and(|o| {
                    units.iter().any(|u| o.cgroup.contains(u.as_str()))
                        || ["docker", "libpod", "/lxc/", "qemu.slice"].iter().any(|c| o.cgroup.contains(c))
                });
            let noise = loopback || (app.is_none() && port >= ephemeral_from);
            if explained || noise {
                quiet += (noise && !explained) as usize;
                continue;
            }
        }
        let process = owner.map(|o| o.process.clone()).filter(|p| !p.is_empty());
        found.push(Found {
            name: match (app, &process) {
                (Some(a), _) => a.name.to_string(),
                (None, Some(p)) => p.clone(),
                (None, None) => format!("port {port}"),
            },
            group: app.map(|a| a.group).filter(|g| *g != catalog::PLUMBING).unwrap_or("Ports").to_string(),
            status: Status::Up,
            guess: app.is_some() && by_process.is_none(),
            nameless: app.is_none() && process.is_none(),
            raw: format!("port {port}"),
            id,
            track: None,
        });
    }
    let seen = format!("{} not explained by another source; {quiet} local or temporary ones left out", found.len());
    let nameless = found.iter().any(|f| f.guess || f.nameless);
    let health = if complete || !nameless {
        Health::Seen(seen)
    } else {
        Health::Limited(
            format!("{seen}. Other users' process names are hidden, so some names are guesses"),
            "Rename them in the config, or run `sudo towerview discover` once.".into(),
        )
    };
    Ok((found, health))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(addr: &str, port: u16, state: &str, inode: u64) -> String {
        format!("   0: {addr}:{port:04X} 00000000:0000 {state} 00000000:00000000 00:00000000 00000000     0        0 {inode} 1 0 100 0 0 10 0\n")
    }

    fn host(tcp: &[String]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("proc");
        std::fs::create_dir_all(p.join("net")).unwrap();
        std::fs::write(p.join("net/tcp"), format!("  sl  local_address\n{}", tcp.concat())).unwrap();
        std::fs::create_dir_all(p.join("77/fd")).unwrap();
        std::fs::write(p.join("77/comm"), "my-server\n").unwrap();
        std::fs::write(p.join("77/cgroup"), "0::/user.slice/x\n").unwrap();
        std::os::unix::fs::symlink("socket:[900]", p.join("77/fd/3")).unwrap();
        d
    }

    #[test]
    fn only_unexplained_ports_are_listed() {
        let any = "00000000";
        let d = host(&[
            line(any, 8096, "0A", 1),        // known app, name is a guess
            line("0100007F", 5000, "0A", 2), // loopback only
            line(any, 9999, "01", 3),        // not listening
            line(any, 445, "0A", 4),         // Samba unit shows it
            line(any, 8443, "0A", 5),        // published by a container
            line(any, 40000, "0A", 6),       // ephemeral
            line(any, 111, "0A", 7),         // plumbing
            line(any, 7000, "0A", 900),      // process known
            line(any, 7001, "0A", 8),        // nothing known
        ]);
        let samba = Found { id: "unit:smbd".into(), name: "Samba".into(), ..Default::default() };
        let (f, _) = scan(d.path(), &[8443].into(), &[samba], &HashSet::new()).unwrap();
        let got: Vec<_> = f.iter().map(|f| (f.id.as_str(), f.name.as_str(), f.guess)).collect();
        assert_eq!(got, [("port:7000", "my-server", false), ("port:7001", "port 7001", false), ("port:8096", "Jellyfin", true)]);
        let (f, _) = scan(d.path(), &HashSet::new(), &[], &["port:40000"].into()).unwrap();
        assert!(f.iter().any(|f| f.id == "port:40000"));
    }

    #[test]
    fn loopback_addresses() {
        let v = |a: &str| listening(&format!("h\n{}", line(a, 80, "0A", 1)))[0].loopback;
        assert!(v("0100007F") && v("00000000000000000000000001000000") && v("0000000000000000FFFF00000100007F"));
        assert!(!v("00000000") && !v("00000000000000000000000000000000"));
    }
}
