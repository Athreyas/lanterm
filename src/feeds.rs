//! Loaded models, the Proxmox task log and GitHub pushes.

use crate::config::{Github, ModelKind, ModelServer, Proxmox};
use crate::model::{Event, Guest, Models, Source};
use crate::util::{clean, run_as_root};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub fn models(m: &ModelServer) -> Models {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(6)).build();
    let get = |path: &str| -> Option<Value> { agent.get(&format!("{}{path}", m.url.trim_end_matches('/'))).call().ok()?.into_json().ok() };
    let list = match m.kind {
        ModelKind::LlamaSwap => get("/v1/models").and_then(|v| llama_swap(&v)).or_else(|| running(&get("/running")?)),
        ModelKind::Ollama => get("/api/ps").and_then(|v| ids(&v["models"], "name")),
    };
    list.map_or(Models::Unreachable, Models::Loaded)
}

fn ids(v: &Value, key: &str) -> Option<Vec<String>> {
    Some(v.as_array()?.iter().filter_map(|m| m[key].as_str().map(clean)).collect())
}

/// The model list, when this version reports a status with each model.
fn llama_swap(v: &Value) -> Option<Vec<String>> {
    let data = v["data"].as_array()?;
    data.iter().any(|m| m["status"]["value"].is_string()).then(|| {
        data.iter()
            .filter(|m| m["status"]["value"].as_str().is_some_and(|s| s != "unloaded"))
            .filter_map(|m| m["id"].as_str().map(clean))
            .collect()
    })
}

fn running(v: &Value) -> Option<Vec<String>> {
    ids(&v["running"], "model")
}

/// Proxmox tasks worth a line, and how to say them.
const TASKS: [(&str, &str); 16] = [
    ("vzdump", "backed up"),
    ("qmstart", "started"),
    ("vzstart", "started"),
    ("qmstop", "stopped"),
    ("vzstop", "stopped"),
    ("qmshutdown", "shut down"),
    ("vzshutdown", "shut down"),
    ("qmreboot", "rebooted"),
    ("vzreboot", "rebooted"),
    ("qmcreate", "created"),
    ("vzcreate", "created"),
    ("qmdestroy", "destroyed"),
    ("vzdestroy", "destroyed"),
    ("vzrestore", "restored"),
    ("qmrestore", "restored"),
    ("qmigrate", "migrated"),
];

pub fn proxmox_tasks(p: &Proxmox, guests: Option<&[Guest]>) -> Result<Vec<Event>, String> {
    const PVESH: &str = "/usr/bin/pvesh";
    if !p.tasks || !Path::new(PVESH).exists() {
        return Ok(Vec::new());
    }
    let node = if p.node.is_empty() { crate::util::hostname() } else { p.node.clone() };
    let path = format!("/nodes/{node}/tasks");
    // The README's sudo rule allows exactly these arguments.
    let out = run_as_root(PVESH, &["get", &path, "--limit", "50", "--output-format", "json"], Duration::from_secs(12))?;
    let v: Value = serde_json::from_str(&out.stdout).map_err(|_| "the task log could not be read".to_string())?;
    Ok(tasks(&v, guests.unwrap_or_default()))
}

fn tasks(v: &Value, guests: &[Guest]) -> Vec<Event> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let kind = t["type"].as_str()?;
            let verb = TASKS.iter().find(|(k, _)| *k == kind)?.1;
            let when = DateTime::from_timestamp(t["starttime"].as_i64()?, 0)?;
            let id = clean(t["id"].as_str().unwrap_or(""));
            let name = guests.iter().find(|g| g.id == id).and_then(|g| g.name.clone());
            let what = match name {
                Some(n) => format!("{n} ({id})"),
                None if id.is_empty() => "all guests".into(),
                None => id,
            };
            let status = t["status"].as_str().unwrap_or("");
            Some(Event {
                when,
                source: Source::Host,
                text: format!("{verb} {what}"),
                ok: status.is_empty() || status == "OK" || status.starts_with("WARNINGS"),
            })
        })
        .collect()
}

/// Recent commits on a public repository's default branch, without merges.
pub fn github(g: &Github) -> Option<Vec<Event>> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).build();
    let url = format!("https://api.github.com/repos/{}/commits?per_page=8", g.repo);
    let v: Value = agent.get(&url).set("User-Agent", "towerview").call().ok()?.into_json().ok()?;
    let label = if g.label.is_empty() { g.repo.rsplit('/').next()? } else { &g.label };
    Some(commits(&v, label))
}

fn commits(v: &Value, label: &str) -> Vec<Event> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let msg = clean(c["commit"]["message"].as_str()?.lines().next()?);
            let when = DateTime::parse_from_rfc3339(c["commit"]["committer"]["date"].as_str()?).ok()?.with_timezone(&Utc);
            (!msg.starts_with("Merge ")).then(|| Event { when, source: Source::Git, text: format!("{}: {msg}", clean(label)), ok: true })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn model_lists() {
        let v = json!({"data":[{"id":"a","status":{"value":"loaded"}},{"id":"b","status":{"value":"unloaded"}}]});
        assert_eq!(llama_swap(&v), Some(vec!["a".to_string()]));
        assert_eq!(llama_swap(&json!({"data":[{"id":"a"}]})), None);
        assert_eq!(running(&json!({"running":[{"model":"x","state":"ready"}]})), Some(vec!["x".to_string()]));
    }

    #[test]
    fn task_log() {
        let g = [Guest { id: "201".into(), name: Some("web".into()), ..Default::default() }];
        let v = json!([{"type":"vzdump","id":"201","starttime":1700000000,"status":"OK"},{"type":"vzdump","id":"","starttime":1700000000,"status":"job errors"},
            {"type":"aptupdate","id":"","starttime":1700000000,"status":"OK"}]);
        let e = tasks(&v, &g);
        assert_eq!(
            e.iter().map(|e| (e.text.as_str(), e.ok)).collect::<Vec<_>>(),
            [("backed up web (201)", true), ("backed up all guests", false)]
        );
    }

    #[test]
    fn merges_are_skipped() {
        let c = |m: &str| json!({"commit":{"message":m,"committer":{"date":"2026-01-01T00:00:00Z"}}});
        assert_eq!(
            commits(&json!([c("Merge x"), c("Fix y\n\nbody")]), "site").iter().map(|e| e.text.as_str()).collect::<Vec<_>>(),
            ["site: Fix y"]
        );
    }
}
