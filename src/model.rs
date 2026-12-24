//! What the screen shows. The UI draws only from `State`; collectors and the demo fill it.

use crate::theme::Paint;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Down,
    Up,
    Pending,
    Maintenance,
    /// Not running, and allowed not to be.
    Stopped,
    /// The source could not be read, so we do not know.
    #[default]
    Unknown,
}

impl Status {
    pub fn is_bad(self) -> bool {
        matches!(self, Status::Down | Status::Pending)
    }
}

/// When the current bad streak began, and whether it began before we were watching.
pub type Since = Option<(DateTime<Utc>, bool)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// Share of checks that were up over the last 24 h, 0 to 1.
    pub uptime: Option<f64>,
    /// Recent checks, oldest first.
    pub beats: Vec<Status>,
    pub since: Since,
    pub last_bad: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub status: Status,
    pub track: Track,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub name: String,
    pub accent: Paint,
    /// One line per service, however much room there is.
    pub compact: bool,
    pub services: Vec<Service>,
}

#[derive(Clone, Debug, Default)]
pub struct Disk {
    pub label: String,
    pub used: u64,
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Host {
    pub cpu_pct: f64,
    pub mem_used: u64,
    pub mem_total: u64,
    pub load: [f64; 3],
    pub uptime_s: u64,
    pub cpu_temp: Option<f64>,
    pub net: Option<Net>,
}

#[derive(Clone, Debug, Default)]
pub struct Net {
    pub interface: String,
    /// Bytes per second.
    pub rx: f64,
    pub tx: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gpu {
    pub name: String,
    pub util: Option<f64>,
    /// Bytes.
    pub mem_used: u64,
    pub mem_total: u64,
    pub temp: Option<f64>,
    pub power: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guest {
    pub id: String,
    pub name: Option<String>,
    pub vm: bool,
    pub running: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Host,
    Git,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub when: DateTime<Utc>,
    pub source: Source,
    pub text: String,
    pub ok: bool,
}

/// A screen plugged into this host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Tv,
    Monitor,
}

#[derive(Clone, Debug)]
pub struct TvInput {
    pub key: char,
    pub input: String,
    pub label: String,
}

#[derive(Clone, Debug, Default)]
pub struct Tv {
    pub inputs: Vec<TvInput>,
    /// Label of the input on screen; None when the TV does not answer.
    pub current: Option<String>,
    /// Outcome of the last key press, whether it worked, and when.
    pub note: Option<(String, bool, DateTime<Utc>)>,
}

#[derive(Clone, Debug, Default)]
pub enum Models {
    #[default]
    Off,
    Unreachable,
    Loaded(Vec<String>),
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub title: String,
    pub subtitle: String,
    /// This machine's own name, whatever the title says.
    pub hostname: String,
    pub screen: Option<Screen>,
    pub groups: Vec<Group>,
    /// When the services were last read.
    pub services_at: Option<DateTime<Utc>>,
    pub host: Host,
    pub disks: Vec<Disk>,
    pub gpus: Vec<Gpu>,
    pub models: Models,
    /// None when this host has no Proxmox guests to list.
    pub guests: Option<Vec<Guest>>,
    /// Newest first.
    pub events: Vec<Event>,
    pub failed_units: Vec<String>,
    /// What Lanterm could not see, and what would fix it.
    pub notes: Vec<String>,
    pub tv: Option<Tv>,
}
