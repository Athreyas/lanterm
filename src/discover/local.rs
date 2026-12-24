//! Recognise a few apps on 127.0.0.1, so their own data can be shown. Only ports that already listen
//! are asked, with one plain GET each, and redirects are not followed.

use super::{ports, Local};
use crate::config::{Config, Kuma, ModelKind, ModelServer};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

pub fn probe(config: &Config) -> Local {
    if !config.discovery.probe {
        return Local::default();
    }
    probe_ports(config, &ports::local(Path::new("/")), &|port, path| {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(2)).redirects(0).build();
        agent.get(&format!("http://127.0.0.1:{port}{path}")).call().ok()?.into_json().ok()
    })
}

fn probe_ports(config: &Config, open: &HashSet<u16>, get: &dyn Fn(u16, &str) -> Option<Value>) -> Local {
    let mut out = Local::default();
    if config.kuma.is_none() && open.contains(&3001) {
        if let Some(v) = get(3001, "/api/entry-page") {
            let slug = v["statusPageSlug"].as_str().or_else(|| v["entryPage"].as_str()?.strip_prefix("statusPage-"));
            match slug {
                Some(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => {
                    out.kuma = Some(Kuma { url: "http://127.0.0.1:3001".into(), page: s.into(), enabled: true });
                }
                _ if v["type"].is_string() => {
                    out.hint = Some((
                        "found on port 3001, but its status page name is not public".into(),
                        "Set [kuma] url and page in the config to show its monitors.".into(),
                    ));
                }
                _ => {}
            }
        }
    }
    if config.models.is_none() {
        let server = |kind, port: u16| Some(ModelServer { kind, url: format!("http://127.0.0.1:{port}"), enabled: true });
        if open.contains(&11434) && get(11434, "/api/version").is_some_and(|v| v["version"].is_string()) {
            out.models = server(ModelKind::Ollama, 11434);
        } else if open.contains(&8080) && get(8080, "/running").is_some_and(|v| v["running"].is_array()) {
            out.models = server(ModelKind::LlamaSwap, 8080);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn asks_only_open_ports_and_checks_the_answer() {
        let answer = |port: u16, path: &str| match (port, path) {
            (3001, "/api/entry-page") => Some(json!({"type":"entryPage","entryPage":"statusPage-home"})),
            (8080, "/running") => Some(json!({"hello":1})),
            p => panic!("asked {p:?}"),
        };
        let l = probe_ports(&Config::default(), &[3001, 8080].into(), &answer);
        assert_eq!(l.kuma.unwrap().page, "home");
        assert!(l.models.is_none());
        probe_ports(&Config::default(), &HashSet::new(), &|p, _| panic!("asked {p}"));
    }

    #[test]
    fn kuma_without_a_public_page_gives_a_hint() {
        let l = probe_ports(&Config::default(), &[3001].into(), &|_, _| Some(json!({"type":"entryPage","entryPage":"dashboard"})));
        assert!(l.kuma.is_none() && l.hint.is_some());
    }
}
