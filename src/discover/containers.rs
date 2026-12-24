//! Docker and Podman, through their API socket. This client can only send GET.

use super::{catalog, Found, Health};
use crate::model::Status;
use crate::util::clean;
use serde_json::Value;
use std::collections::HashSet;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const LIST: &str = "/containers/json?all=1";
const LIMIT: u64 = 32 * 1024 * 1024;

pub struct Scan {
    pub found: Vec<Found>,
    /// Host ports the containers publish.
    pub ports: HashSet<u16>,
    pub health: Health,
}

fn default_sockets() -> Vec<String> {
    let mut v = vec!["/var/run/docker.sock".to_string(), "/run/podman/podman.sock".to_string()];
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        v.push(format!("{dir}/docker.sock"));
        v.push(format!("{dir}/podman/podman.sock"));
    }
    if let Some(s) = std::env::var("DOCKER_HOST").ok().and_then(|h| h.strip_prefix("unix://").map(String::from)) {
        if !v.contains(&s) {
            v.insert(0, s);
        }
    }
    v
}

/// GET over a unix socket. HTTP/1.0, so the answer is never chunked and ends when the socket closes.
fn get(socket: &str, path: &str) -> std::io::Result<Vec<u8>> {
    let mut s = UnixStream::connect(socket)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    write!(s, "GET {path} HTTP/1.0\r\nHost: localhost\r\nAccept: application/json\r\n\r\n")?;
    let mut buf = Vec::new();
    s.take(LIMIT).read_to_end(&mut buf)?;
    let bad = |m: &str| std::io::Error::new(ErrorKind::InvalidData, m.to_string());
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| bad("not an HTTP answer"))?;
    let head = String::from_utf8_lossy(&buf[..split]).to_string();
    let first = head.lines().next().unwrap_or("");
    if first.split(' ').nth(1) != Some("200") {
        return Err(bad(&clean(first)));
    }
    Ok(buf.split_off(split + 4))
}

pub fn scan(configured: &[String]) -> Scan {
    let sockets = if configured.is_empty() { default_sockets() } else { configured.to_vec() };
    let mut out = Scan { found: Vec::new(), ports: HashSet::new(), health: Health::Absent("no Docker or Podman socket".into()) };
    let (mut read, mut problem) = (0, None);
    let mut done = HashSet::new();
    for s in &sockets {
        // /var/run is usually a link to /run: do not read one socket twice.
        if !done.insert(std::fs::canonicalize(s).unwrap_or_else(|_| s.into())) {
            continue;
        }
        let body = if s.starts_with("http://") {
            ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(5))
                .redirects(0)
                .build()
                .get(&format!("{}{LIST}", s.trim_end_matches('/')))
                .call()
                .map_err(|e| e.to_string())
                .and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string()))
        } else {
            match get(s, LIST) {
                Err(e) if e.kind() == ErrorKind::NotFound && configured.is_empty() => continue,
                Err(e) if e.kind() == ErrorKind::PermissionDenied => Err("no permission".into()),
                r => r.map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())),
            }
        };
        match body {
            Ok(v) => {
                read += 1;
                parse(&v, &mut out);
            }
            Err(e) => problem = Some(format!("{s}: {e}")),
        }
    }
    if let Some(p) = problem {
        out.health = Health::Limited(p, "Give this user access to the socket (the docker group is equal to root), or set discovery.container_sockets to a read-only socket proxy.".into());
    } else if read > 0 {
        out.health = Health::Seen(format!("{} containers", out.found.len()));
    }
    out
}

fn status(state: &str, text: &str) -> Status {
    match state {
        "running" if text.contains("(unhealthy)") => Status::Down,
        "running" if text.contains("(health: starting)") || text.contains("(starting)") => Status::Pending,
        "running" => Status::Up,
        "restarting" => Status::Pending,
        "paused" => Status::Maintenance,
        "dead" => Status::Down,
        "created" | "configured" | "exited" | "stopped" | "removing" | "initialized" => Status::Stopped,
        _ => Status::Unknown,
    }
}

fn parse(v: &Value, out: &mut Scan) {
    for c in v.as_array().into_iter().flatten() {
        let label = |k: &str| c["Labels"][k].as_str().map(clean).filter(|s| !s.is_empty());
        for p in c["Ports"].as_array().into_iter().flatten() {
            let port = p["PublicPort"].as_u64().or_else(|| p["host_port"].as_u64());
            out.ports.extend(port.and_then(|p| u16::try_from(p).ok()));
        }
        if label("towerview.hide").as_deref() == Some("true") {
            continue;
        }
        let raw = clean(c["Names"][0].as_str().unwrap_or("").trim_start_matches('/'));
        if raw.is_empty() {
            continue;
        }
        let project = label("com.docker.compose.project").or_else(|| label("io.podman.compose.project"));
        let service = label("com.docker.compose.service");
        let id = match (&project, &service) {
            // Replicas share a service name; keep the container number after the first.
            (Some(p), Some(s)) => match label("com.docker.compose.container-number").as_deref() {
                None | Some("1") => format!("container:{p}/{s}"),
                Some(n) => format!("container:{p}/{s}/{n}"),
            },
            _ => format!("container:{raw}"),
        };
        let image = c["Image"].as_str().unwrap_or("");
        let app = catalog::by_image(image);
        out.found.push(Found {
            id,
            name: label("towerview.name").or(app.map(|a| a.name.to_string())).or(service).unwrap_or_else(|| raw.clone()),
            group: label("towerview.group").or(app.map(|a| a.group.to_string())).or(project).unwrap_or_else(|| "Containers".into()),
            status: status(c["State"].as_str().unwrap_or(""), c["Status"].as_str().unwrap_or("")),
            raw,
            ..Default::default()
        });
    }
    out.found.sort_by(|a, b| a.id.cmp(&b.id));
    out.found.dedup_by(|a, b| a.id == b.id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;

    const SAMPLE: &str = r#"[
      {"Names":["/media-player-1"],"Image":"jellyfin/jellyfin:10","State":"running","Status":"Up 2 days (healthy)",
       "Ports":[{"PrivatePort":8096,"PublicPort":8096,"Type":"tcp"},{"PrivatePort":8920,"Type":"tcp"}],
       "Labels":{"com.docker.compose.project":"media","com.docker.compose.service":"player","com.docker.compose.container-number":"1"}},
      {"Names":["/odd"],"Image":"example/odd","State":"running","Status":"Up 3 minutes (unhealthy)","Ports":[],"Labels":{}},
      {"Names":["/named"],"Image":"example/x","State":"exited","Status":"Exited (0) 2 hours ago","Ports":null,
       "Labels":{"towerview.name":"Nice\u001b[31m name","towerview.group":"Mine"}},
      {"Names":["/secret"],"Image":"x","State":"running","Status":"Up","Ports":[],"Labels":{"towerview.hide":"true"}}
    ]"#;

    #[test]
    fn reads_a_socket_and_sends_only_get() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("d.sock");
        let l = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut first = String::new();
            BufReader::new(s.try_clone().unwrap()).read_line(&mut first).unwrap();
            write!(s, "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{SAMPLE}").unwrap();
            first
        });
        let r = scan(&[path.to_string_lossy().to_string()]);
        assert_eq!(server.join().unwrap().trim(), "GET /containers/json?all=1 HTTP/1.0");
        assert_eq!(r.health, Health::Seen("3 containers".into()));
        assert_eq!(r.ports, [8096].into());
        let get = |id: &str| r.found.iter().find(|f| f.id == id).unwrap();
        let p = get("container:media/player");
        assert_eq!((p.name.as_str(), p.group.as_str(), p.status), ("Jellyfin", "Media", Status::Up));
        assert_eq!(get("container:odd").status, Status::Down);
        assert_eq!(get("container:odd").group, "Containers");
        let n = get("container:named");
        assert_eq!((n.name.as_str(), n.group.as_str(), n.status), ("Nice[31m name", "Mine", Status::Stopped));
    }

    #[test]
    fn a_missing_configured_socket_is_reported() {
        assert!(matches!(scan(&["/nonexistent/x.sock".into()]).health, Health::Limited(..)));
    }
}
