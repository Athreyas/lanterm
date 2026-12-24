//! Small helpers shared by the collectors.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Text from containers, units and monitors is untrusted: drop control characters, tidy spaces, cap length.
pub fn clean(s: &str) -> String {
    let s: String =
        s.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control() && !is_bidi(*c)).take(200).collect();
    s.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn is_bidi(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

pub fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

pub fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

pub fn hostname() -> String {
    let n = rustix::system::uname().nodename().to_string_lossy().to_string();
    clean(n.split('.').next().unwrap_or("host"))
}

pub struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Run a command without a shell, in the C locale, and give up after `timeout`.
pub fn run(cmd: &str, args: &[&str], timeout: Duration) -> Result<Output, String> {
    let mut child = Command::new(cmd)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{cmd}: {e}"))?;
    let (tx, rx) = mpsc::channel();
    let pipes: [Box<dyn Read + Send>; 2] =
        [Box::new(child.stdout.take().ok_or("no stdout")?), Box::new(child.stderr.take().ok_or("no stderr")?)];
    for (i, mut p) in pipes.into_iter().enumerate() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = p.read_to_end(&mut buf);
            let _ = tx.send((i, String::from_utf8_lossy(&buf).into_owned()));
        });
    }
    let end = Instant::now() + timeout;
    let mut text = [String::new(), String::new()];
    for _ in 0..2 {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((i, s)) => text[i] = s,
            Err(_) => {
                let _ = child.kill();
                // Reap it off this thread: a child of sudo may not die at once.
                std::thread::spawn(move || child.wait());
                return Err(format!("{cmd}: no answer after {} s", timeout.as_secs()));
            }
        }
    }
    let status = child.wait().map_err(|e| format!("{cmd}: {e}"))?;
    let [stdout, stderr] = text;
    Ok(Output { ok: status.success(), stdout, stderr })
}

/// Run a root-only query: directly as root, else through `sudo -n`. A refusal is remembered until
/// restart, so a missing sudo rule is asked about once and does not fill the auth log.
pub fn run_as_root(cmd: &str, args: &[&str], timeout: Duration) -> Result<Output, String> {
    static REFUSED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    if is_root() {
        return run(cmd, args, timeout);
    }
    let refused = REFUSED.get_or_init(Default::default);
    let key = format!("{cmd} {}", args.join(" "));
    if refused.lock().is_ok_and(|r| r.contains(&key)) {
        return Err("needs a sudo rule".into());
    }
    let mut full = vec!["-n", cmd];
    full.extend(args);
    let out = run("sudo", &full, timeout);
    let denied = match &out {
        Ok(o) => !o.ok && o.stderr.contains("sudo"),
        Err(e) => e.starts_with("sudo: ") && !e.contains("no answer"),
    };
    if denied {
        if let Ok(mut r) = refused.lock() {
            r.insert(key);
        }
        return Err("needs a sudo rule".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_removes_escapes_and_bidi() {
        assert_eq!(clean("a\x1b[31mb\n\tc\u{202e}d"), "a[31mb cd");
    }

    #[test]
    fn run_times_out() {
        let t = Instant::now();
        assert!(run("sleep", &["5"], Duration::from_millis(200)).is_err());
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn run_reports_failure_and_output() {
        let o = run("sh", &["-c", "echo hi; echo no >&2; exit 3"], Duration::from_secs(5)).unwrap();
        assert!(!o.ok);
        assert_eq!((o.stdout.trim(), o.stderr.trim()), ("hi", "no"));
    }
}
