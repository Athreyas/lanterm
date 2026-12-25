//! The config file: reading it, and adding to it without touching what is already there.

use crate::discover::{Found, Report};
use crate::theme::{Mode, Paint, Theme, SLOTS};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub display: Display,
    pub panels: Panels,
    pub refresh: Refresh,
    pub colors: BTreeMap<String, String>,
    pub keys: Keys,
    pub discovery: Discovery,
    pub storage: Storage,
    pub network: Network,
    pub proxmox: Proxmox,
    pub kuma: Option<Kuma>,
    pub models: Option<ModelServer>,
    pub github: Vec<Github>,
    pub tv: Option<Tv>,
    pub group: Vec<Group>,
    pub service: Vec<Service>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glyphs {
    #[default]
    Unicode,
    Ascii,
}

/// How the services are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// One line per service: name, uptime, history.
    #[default]
    Rows,
    /// Name and uptime, with a long history below.
    Cards,
    /// One wide list with a column for the section.
    Table,
    /// Words instead of bars, like the output of a command.
    Terminal,
}

impl Look {
    pub const ALL: [(Look, &'static str); 4] =
        [(Look::Rows, "rows"), (Look::Cards, "cards"), (Look::Table, "table"), (Look::Terminal, "terminal")];

    pub fn name(self) -> &'static str {
        Look::ALL[self as usize].1
    }

    pub fn parse(s: &str) -> Option<Look> {
        Look::ALL.iter().find(|(_, n)| *n == s).map(|(l, _)| *l)
    }

    pub fn next(self) -> Look {
        Look::ALL[(self as usize + 1) % Look::ALL.len()].0
    }
}

/// What the footer calls the screen that is plugged into this host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreenSetting {
    #[default]
    Auto,
    Tv,
    Monitor,
    None,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Display {
    pub title: String,
    pub subtitle: String,
    pub view: Look,
    pub glyphs: Glyphs,
    pub colors: Mode,
    pub page_seconds: u64,
    pub screen: ScreenSetting,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            title: String::new(),
            subtitle: "lab".into(),
            view: Look::Rows,
            glyphs: Glyphs::Unicode,
            colors: Mode::Auto,
            page_seconds: 10,
            screen: ScreenSetting::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Host,
    Gpu,
    Storage,
    Guests,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Panels {
    pub order: Vec<Panel>,
    pub attention: bool,
    pub recent: bool,
}

impl Default for Panels {
    fn default() -> Self {
        Panels { order: vec![Panel::Host, Panel::Gpu, Panel::Storage, Panel::Guests], attention: true, recent: true }
    }
}

/// Seconds between reads.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Refresh {
    pub host: u64,
    pub services: u64,
    pub storage: u64,
    pub github: u64,
    pub tv: u64,
}

impl Default for Refresh {
    fn default() -> Self {
        Refresh { host: 3, services: 15, storage: 30, github: 600, tv: 15 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quit {
    #[default]
    Always,
    /// Over SSH or in a terminal emulator, but not on the text console.
    Remote,
    Never,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Keys {
    pub root_shell: bool,
    pub quit: Quit,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Discovery {
    pub containers: bool,
    pub guests: bool,
    pub systemd: bool,
    pub ports: bool,
    pub probe: bool,
    pub show_new: bool,
    pub container_sockets: Vec<String>,
}

impl Default for Discovery {
    fn default() -> Self {
        Discovery { containers: true, guests: true, systemd: true, ports: true, probe: true, show_new: true, container_sockets: vec![] }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Storage {
    pub disk: Vec<DiskPath>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiskPath {
    pub label: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Network {
    pub interface: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Proxmox {
    pub node: String,
    pub tasks: bool,
}

impl Default for Proxmox {
    fn default() -> Self {
        Proxmox { node: String::new(), tasks: true }
    }
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kuma {
    pub url: String,
    pub page: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelKind {
    LlamaSwap,
    Ollama,
}

impl ModelKind {
    pub fn key(self) -> &'static str {
        match self {
            ModelKind::LlamaSwap => "llama-swap",
            ModelKind::Ollama => "ollama",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelServer {
    pub kind: ModelKind,
    pub url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Github {
    pub repo: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TvKind {
    Vizio,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tv {
    pub kind: TvKind,
    /// host:port
    pub address: String,
    pub token_file: PathBuf,
    /// SHA-256 of the TV's certificate. Without it the token is never sent.
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub input: Vec<TvInput>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TvInput {
    pub key: char,
    pub input: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    /// Shown instead of the name, so a section can be renamed without a change to its services.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub hide: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub hide: bool,
    /// May be stopped without counting as down.
    #[serde(default)]
    pub optional: bool,
}

/// Keys the dashboard uses itself, so a TV input cannot have them.
const RESERVED: &str = "sriqv ";

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        c.check()?;
        Ok(c)
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn check(&self) -> Result<(), String> {
        let r = &self.refresh;
        for (k, v, min) in
            [("host", r.host, 1), ("services", r.services, 5), ("storage", r.storage, 5), ("github", r.github, 300), ("tv", r.tv, 5)]
        {
            if !(min..=86400).contains(&v) {
                return Err(format!("refresh.{k} = {v}: use {min} to 86400 seconds"));
            }
        }
        if !(2..=3600).contains(&self.display.page_seconds) {
            return Err("display.page_seconds: use 2 to 3600".into());
        }
        for (name, value) in &self.colors {
            if !SLOTS.iter().any(|(n, _)| n == name) {
                return Err(format!("colors.{name}: unknown name; use one of {}", SLOTS.map(|(n, _)| n).join(", ")));
            }
            if !matches!(Paint::parse(value), Ok(Paint::Rgb(_))) {
                return Err(format!("colors.{name}: use #rrggbb"));
            }
        }
        let mut seen = HashSet::new();
        for g in &self.group {
            if !g.color.is_empty() {
                Paint::parse(&g.color).map_err(|e| format!("group \"{}\": {e}", g.name))?;
            }
            if !seen.insert(&g.name) {
                return Err(format!("group \"{}\" is there twice", g.name));
            }
        }
        let mut seen = HashSet::new();
        for s in &self.service {
            if !seen.insert(&s.id) {
                return Err(format!("service \"{}\" is there twice", s.id));
            }
        }
        for g in &self.github {
            let ok = |s: &str| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
            if !g.repo.split_once('/').is_some_and(|(o, n)| ok(o) && ok(n)) {
                return Err(format!("github repo \"{}\": use owner/name", g.repo));
            }
        }
        for url in self.kuma.iter().map(|k| &k.url).chain(self.models.iter().map(|m| &m.url)) {
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err(format!("\"{url}\": a url starts with http:// or https://"));
            }
        }
        if let Some(tv) = &self.tv {
            if !tv.fingerprint.is_empty() {
                crate::tv::parse_fingerprint(&tv.fingerprint)?;
            }
            let mut keys = HashSet::new();
            for i in &tv.input {
                if RESERVED.contains(i.key) || !keys.insert(i.key) {
                    return Err(format!("tv input key '{}' is already used", i.key));
                }
            }
        }
        Ok(())
    }

    pub fn theme(&self) -> Theme {
        let mut palette = SLOTS.map(|(_, v)| v);
        for (i, (name, _)) in SLOTS.iter().enumerate() {
            if let Some(Ok(Paint::Rgb(v))) = self.colors.get(*name).map(|s| Paint::parse(s)) {
                palette[i] = v;
            }
        }
        let env = |k: &str| std::env::var(k).unwrap_or_default();
        Theme { palette, mode: self.display.colors.detect(crate::console::own_vt().is_some(), &env("TERM"), &env("COLORTERM")) }
    }

    pub fn title(&self) -> String {
        if self.display.title.is_empty() {
            crate::util::hostname()
        } else {
            self.display.title.clone()
        }
    }
}

const SYSTEM: &str = "/etc/lanterm/config.toml";

fn user_path() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    Some(var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?.join("lanterm/config.toml"))
}

/// The config in use, if there is one.
pub fn find() -> Option<PathBuf> {
    user_path().into_iter().chain([PathBuf::from(SYSTEM)]).find(|p| p.exists())
}

/// Where a first `discover` writes: the system file as root, the user's own otherwise.
pub fn default_path() -> PathBuf {
    if crate::util::is_root() {
        SYSTEM.into()
    } else {
        user_path().unwrap_or_else(|| SYSTEM.into())
    }
}

const TEMPLATE: &str = include_str!("template.toml");

fn quote(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

fn service_block(f: &Found) -> String {
    let mut b = format!("\n[[service]]\nid = {}\nname = {}\ngroup = {}\n", quote(&f.id), quote(&f.name), quote(&f.group));
    if f.guess {
        b += "# The name is a guess from the port number.\n";
    }
    if f.status == crate::model::Status::Stopped {
        b += "optional = true  # was stopped when found\n";
    }
    b
}

/// What a discovery adds to a config.
pub struct Merge {
    pub text: String,
    pub added: Vec<String>,
}

/// Add what is new to `existing` (or to the template). The old text is always an exact prefix of
/// the new text, so names, order, comments and spacing cannot change.
pub fn merge(existing: Option<&str>, report: &Report) -> Result<Merge, String> {
    let old = existing.unwrap_or(TEMPLATE);
    let config = Config::parse(old)?;
    let mut add = String::new();
    let mut added = Vec::new();

    if let (None, Some(k)) = (&config.kuma, &report.kuma) {
        add += &format!("\n[kuma]\nurl = {}\npage = {}\n", quote(&k.url), quote(&k.page));
        added.push("kuma".into());
    }
    if let (None, Some(m)) = (&config.models, &report.models) {
        add += &format!("\n[models]\nkind = {}\nurl = {}\n", quote(m.kind.key()), quote(&m.url));
        added.push("models".into());
    }
    let known: HashSet<&str> = config.service.iter().map(|s| s.id.as_str()).collect();
    let mut groups: HashSet<&str> = config.group.iter().map(|g| g.name.as_str()).collect();
    let mut services = String::new();
    for f in report.found.iter().filter(|f| !known.contains(f.id.as_str())) {
        if groups.insert(&f.group) {
            add += &format!("\n[[group]]\nname = {}\n", quote(&f.group));
        }
        services += &service_block(f);
        added.push(f.id.clone());
    }
    add += &services;

    let mut text = old.to_string();
    if !add.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text += &add;
    }
    Config::parse(&text)
        .map_err(|e| format!("could not add to this file, so it was not changed (are service or group written as inline lists?): {e}"))?;
    Ok(Merge { text, added })
}

/// Replace `path` in one step, keeping the previous version as `<name>.bak`. A symlink stays a symlink.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let dir = real.parent().ok_or("no parent folder")?;
    std::fs::create_dir_all(dir).map_err(err)?;
    let with = |ext: &str| real.with_file_name(format!("{}.{ext}", real.file_name().unwrap_or_default().to_string_lossy()));
    if real.exists() {
        std::fs::copy(&real, with("bak")).map_err(err)?;
    }
    let tmp = with("new");
    std::fs::write(&tmp, text).map_err(err)?;
    if let Ok(meta) = std::fs::metadata(&real) {
        use std::os::unix::fs::MetadataExt;
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
        // Keep the owner and group too; only root can, and only root needs to.
        let _ = std::os::unix::fs::chown(&tmp, Some(meta.uid()), Some(meta.gid()));
    }
    std::fs::rename(&tmp, &real).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Status;

    fn found(id: &str, name: &str, group: &str) -> Found {
        Found { id: id.into(), name: name.into(), group: group.into(), status: Status::Up, ..Default::default() }
    }

    fn report(found: Vec<Found>) -> Report {
        Report { found, ..Default::default() }
    }

    #[test]
    fn template_is_valid_and_documents_real_keys() {
        Config::parse(TEMPLATE).unwrap();
        // Every commented-out example must parse too, so the file never teaches a wrong key.
        let all: String = TEMPLATE.lines().map(|l| l.strip_prefix("#: ").unwrap_or(l)).collect::<Vec<_>>().join("\n");
        let c = Config::parse(&all).unwrap_or_else(|e| panic!("{e}"));
        assert!(c.tv.is_some() && c.kuma.is_some() && !c.github.is_empty());
    }

    #[test]
    fn edits_survive_a_new_discovery() {
        let first = merge(None, &report(vec![found("unit:a", "A", "System"), found("port:80", "Web", "Ports")])).unwrap();
        // A person renames, hides, reorders, moves and comments, with odd spacing.
        let edited =
            first.text.replace("name = \"A\"", "name   =   'My \u{e9} A' # mine\nhide = true").replace("\"Ports\"", "\"Web things\"");
        let second = merge(
            Some(&edited),
            &report(vec![found("unit:a", "A2", "Other"), found("port:80", "X", "Ports"), found("unit:b", "B", "System")]),
        )
        .unwrap();
        assert!(second.text.starts_with(&edited));
        assert_eq!(second.added, ["unit:b"]);
        let c = Config::parse(&second.text).unwrap();
        assert_eq!(c.service[0].name, "My \u{e9} A");
        assert!(c.service[0].hide);
        assert_eq!(c.service[1].group, "Web things");
        assert_eq!(c.service.len(), 3);
        // Nothing new: not one byte changes.
        let third = merge(Some(&second.text), &report(vec![found("unit:b", "B", "System")])).unwrap();
        assert_eq!(third.text, second.text);
    }

    #[test]
    fn hostile_names_cannot_break_out_of_the_string() {
        let evil = "x\"\n[keys]\nroot_shell = true\n#";
        let m = merge(None, &report(vec![found("container:a", evil, "G")])).unwrap();
        let c = Config::parse(&m.text).unwrap();
        assert!(!c.keys.root_shell);
        assert_eq!(c.service[0].name, evil);
    }

    #[test]
    fn broken_or_inline_files_are_refused() {
        assert!(merge(Some("[display\n"), &report(vec![])).is_err());
        assert!(merge(Some("service = [{id=\"a\"}]\n"), &report(vec![found("b", "B", "G")])).is_err());
    }

    #[test]
    fn typos_are_errors() {
        assert!(Config::parse("[display]\ntitel = \"x\"").unwrap_err().contains("titel"));
        assert!(Config::parse("[colors]\nredd = \"#ffffff\"").is_err());
        assert!(Config::parse("[refresh]\nservices = 0").is_err());
        assert!(Config::parse("[[github]]\nrepo = \"a/../b\"").is_err());
        assert!(Config::parse("[kuma]\nurl = \"file:///x\"\npage = \"a\"").is_err());
    }

    #[test]
    fn views_have_names() {
        for (look, name) in Look::ALL {
            assert_eq!((look.name(), Look::parse(name)), (name, Some(look)));
            assert_eq!(Config::parse(&format!("[display]\nview = \"{name}\"")).unwrap().display.view, look);
        }
        assert_eq!(Look::Terminal.next(), Look::Rows);
    }

    #[test]
    fn root_shell_is_off_by_default() {
        assert!(!Config::default().keys.root_shell);
        assert!(!Config::parse(TEMPLATE).unwrap().keys.root_shell);
    }

    #[test]
    fn write_keeps_a_backup_the_mode_and_symlinks() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real.toml");
        let link = d.path().join("config.toml");
        std::fs::write(&real, "old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write(&link, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(d.path().join("real.toml.bak")).unwrap(), "old");
        assert!(link.is_symlink());
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
    }
}
