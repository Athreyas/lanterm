//! Host, disks and GPUs, from /proc, /sys, statvfs and nvidia-smi. Every value may be missing.

use crate::config::DiskPath;
use crate::model::{Disk, Gpu, Host, Net};
use crate::util::{clean, read, run};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Keeps the previous counters, to turn them into rates.
pub struct HostReader {
    root: PathBuf,
    interface: String,
    cpu: Option<(u64, u64)>,
    net: Option<(String, u64, u64, Instant)>,
}

impl HostReader {
    pub fn new(root: impl Into<PathBuf>, interface: &str) -> Self {
        HostReader { root: root.into(), interface: interface.into(), cpu: None, net: None }
    }

    pub fn read(&mut self) -> Host {
        let proc = |f: &str| read(self.root.join("proc").join(f));
        let mut h = Host::default();

        let stat = proc("stat");
        // user nice system idle iowait irq softirq steal; guest time is already inside user.
        let v: Vec<u64> = stat.lines().next().unwrap_or("").split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
        if v.len() >= 5 {
            let (idle, total) = (v[3] + v[4], v.iter().sum::<u64>());
            if let Some((i, t)) = self.cpu {
                let dt = total.saturating_sub(t);
                if dt > 0 {
                    h.cpu_pct = (100.0 * (1.0 - idle.saturating_sub(i) as f64 / dt as f64)).clamp(0.0, 100.0);
                }
            }
            self.cpu = Some((idle, total));
        }

        let mem = proc("meminfo");
        let kb =
            |key: &str| mem.lines().find_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) * 1024;
        h.mem_total = kb("MemTotal:");
        h.mem_used = h.mem_total.saturating_sub(kb("MemAvailable:"));
        let load: Vec<f64> = proc("loadavg").split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect();
        if let [a, b, c] = load[..] {
            h.load = [a, b, c];
        }
        h.uptime_s = proc("uptime").split('.').next().and_then(|x| x.parse().ok()).unwrap_or(0);
        h.cpu_temp = cpu_temp(&self.root);

        let name = if self.interface.is_empty() { default_interface(&proc("net/route")) } else { Some(self.interface.clone()) };
        h.net = name.and_then(|n| self.rates(n));
        h
    }

    fn rates(&mut self, name: String) -> Option<Net> {
        let dev = read(self.root.join("proc/net/dev"));
        let v: Vec<u64> = dev
            .lines()
            .find_map(|l| l.trim_start().strip_prefix(&name)?.strip_prefix(':'))?
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        let (rx, tx, now) = (*v.first()?, *v.get(8)?, Instant::now());
        let mut net = Net { interface: clean(&name), rx: 0.0, tx: 0.0 };
        if let Some((n, r, t, at)) = &self.net {
            let dt = now.duration_since(*at).as_secs_f64();
            if *n == name && dt > 0.0 {
                net.rx = rx.saturating_sub(*r) as f64 / dt;
                net.tx = tx.saturating_sub(*t) as f64 / dt;
            }
        }
        self.net = Some((name, rx, tx, now));
        Some(net)
    }
}

/// The interface of the default route with the lowest metric.
fn default_interface(route: &str) -> Option<String> {
    route
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() > 7 && f[1] == "00000000" && f[7] == "00000000").then(|| (f[6].parse::<u32>().unwrap_or(0), f[0].to_string()))
        })
        .min()
        .map(|(_, n)| n)
}

fn milli(p: impl AsRef<Path>) -> Option<f64> {
    read(p).trim().parse::<f64>().ok().map(|t| t / 1000.0)
}

/// Intel, AMD and ARM sensors, then the ACPI package zone.
fn cpu_temp(root: &Path) -> Option<f64> {
    let dirs = |p: &str| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(root.join(p)).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    };
    const CHIPS: [&str; 5] = ["coretemp", "k10temp", "zenpower", "cpu_thermal", "soc_thermal"];
    let chip = dirs("sys/class/hwmon")
        .into_iter()
        .filter(|d| CHIPS.contains(&read(d.join("name")).trim()))
        .find_map(|d| milli(d.join("temp1_input")));
    chip.or_else(|| {
        dirs("sys/class/thermal")
            .into_iter()
            .filter(|d| ["x86_pkg_temp", "cpu-thermal"].contains(&read(d.join("type")).trim()))
            .find_map(|d| milli(d.join("temp")))
    })
}

/// Local file systems worth a gauge: one per device, without system and container mounts.
fn auto_disks(mounts: &str) -> Vec<DiskPath> {
    const REAL: [&str; 10] = ["ext2", "ext3", "ext4", "xfs", "btrfs", "zfs", "f2fs", "bcachefs", "ntfs3", "exfat"];
    const SKIP: [&str; 6] = ["/boot", "/var/lib/docker", "/var/lib/containers", "/run", "/snap", "/etc"];
    let mut list: Vec<(String, String)> = mounts
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let path = f.get(1)?.replace("\\040", " ");
            let ok = REAL.contains(f.get(2)?) && !SKIP.iter().any(|s| path == *s || path.starts_with(&format!("{s}/")));
            // Every ZFS dataset reports its pool's free space, so one per pool is enough.
            let device = if f[2] == "zfs" { f[0].split('/').next()? } else { f[0] };
            ok.then(|| (path, device.to_string()))
        })
        .collect();
    list.sort();
    let mut seen = HashSet::new();
    list.retain(|(_, d)| seen.insert(d.clone()));
    list.into_iter()
        .map(|(path, _)| {
            let label = if path == "/" { "root".to_string() } else { clean(path.rsplit('/').next().unwrap_or(&path)) };
            DiskPath { label, path }
        })
        .collect()
}

pub fn disks(configured: &[DiskPath]) -> Vec<Disk> {
    let auto;
    let list = if configured.is_empty() {
        auto = auto_disks(&read("/proc/mounts"));
        &auto[..]
    } else {
        configured
    };
    list.iter()
        .filter_map(|d| {
            let s = rustix::fs::statvfs(d.path.as_str()).ok()?;
            // As df does: space reserved for root counts as neither used nor available.
            let used = (s.f_blocks - s.f_bfree) * s.f_frsize;
            let size = used + s.f_bavail * s.f_frsize;
            (size > 0).then(|| Disk { label: clean(&d.label), used, size })
        })
        .collect()
}

pub fn gpus() -> Vec<Gpu> {
    let mut v = nvidia();
    v.extend(amd(Path::new("/")));
    v
}

fn nvidia() -> Vec<Gpu> {
    if !Path::new("/proc/driver/nvidia/version").exists() {
        return Vec::new();
    }
    let args = ["--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw", "--format=csv,noheader,nounits"];
    run("nvidia-smi", &args, Duration::from_secs(8)).map(|o| parse_nvidia(&o.stdout)).unwrap_or_default()
}

fn parse_nvidia(text: &str) -> Vec<Gpu> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            // Some values read "[N/A]".
            let num = |i: usize| f[i].parse::<f64>().ok();
            (f.len() >= 6).then(|| Gpu {
                name: clean(f[0].trim_start_matches("NVIDIA ").trim_start_matches("GeForce ")),
                util: num(1),
                mem_used: (num(2).unwrap_or(0.0) * 1048576.0) as u64,
                mem_total: (num(3).unwrap_or(0.0) * 1048576.0) as u64,
                temp: num(4),
                power: num(5),
            })
        })
        .collect()
}

fn amd(root: &Path) -> Vec<Gpu> {
    let mut cards: Vec<PathBuf> = std::fs::read_dir(root.join("sys/class/drm"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().strip_prefix("card").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())))
        .map(|e| e.path().join("device"))
        .collect();
    cards.sort();
    cards
        .into_iter()
        .filter_map(|d| {
            let num = |f: &str| read(d.join(f)).trim().parse::<f64>().ok();
            let util = num("gpu_busy_percent")?;
            let hw = std::fs::read_dir(d.join("hwmon")).ok().and_then(|mut r| r.next()?.ok()).map(|e| e.path());
            let name = clean(&read(d.join("product_name")));
            Some(Gpu {
                name: if name.is_empty() { "AMD GPU".into() } else { name },
                util: Some(util),
                mem_used: num("mem_info_vram_used").unwrap_or(0.0) as u64,
                mem_total: num("mem_info_vram_total").unwrap_or(0.0) as u64,
                temp: hw.as_ref().and_then(|h| milli(h.join("temp1_input"))),
                power: hw.as_ref().and_then(|h| milli(h.join("power1_average")).map(|w| w / 1000.0)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_from_fixture() {
        let d = tempfile::tempdir().unwrap();
        let put = |f: &str, t: &str| {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        put("proc/stat", "cpu 100 0 0 100 0 0 0 0 0 0\n");
        put("proc/meminfo", "MemTotal: 1000 kB\nMemFree: 1 kB\nMemAvailable: 400 kB\n");
        put("proc/loadavg", "0.5 1.0 1.5 1/100 1\n");
        put("proc/uptime", "93600.10 1\n");
        put("proc/net/route", "Iface Dest Gw Flags Ref Use Metric Mask\neth1 00000000 01 3 0 0 200 00000000 0 0 0\nbr0 00000000 01 3 0 0 100 00000000 0 0 0\n");
        put("proc/net/dev", "h\nh\n  br0: 1000 0 0 0 0 0 0 0 500 0\n");
        put("sys/class/hwmon/hwmon1/name", "k10temp\n");
        put("sys/class/hwmon/hwmon1/temp1_input", "51500\n");
        let mut r = HostReader::new(d.path(), "");
        r.read();
        put("proc/stat", "cpu 175 0 0 125 0 0 0 0 0 0\n");
        put("proc/net/dev", "h\nh\n  br0:9000 0 0 0 0 0 0 0 500 0\n");
        let h = r.read();
        assert_eq!((h.cpu_pct, h.mem_used, h.uptime_s, h.cpu_temp), (75.0, 600 * 1024, 93600, Some(51.5)));
        let n = h.net.unwrap();
        assert!(n.interface == "br0" && n.rx > 0.0 && n.tx == 0.0);
        // Nothing readable is not an error.
        assert_eq!(HostReader::new("/nonexistent", "").read().mem_total, 0);
    }

    #[test]
    fn disks_are_real_and_not_repeated() {
        let m = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /mnt/data ext4 rw 0 0\n/dev/sdb1 /srv/again ext4 rw 0 0\ntank/a /tank/a zfs rw 0 0\n\
                 tank/b /tank/b zfs rw 0 0\nnas:/x /mnt/nas nfs4 rw 0 0\n/dev/sda2 /boot ext4 rw 0 0\n/dev/sdc /mnt/my\\040disk xfs rw 0 0\n";
        let v: Vec<_> = auto_disks(m).into_iter().map(|d| d.label).collect();
        assert_eq!(v, ["root", "data", "my disk", "a"]);
    }

    #[test]
    fn nvidia_with_missing_values() {
        let g = parse_nvidia("NVIDIA GeForce RTX 4070, 12, 1024, 12288, 40, 35.5\nNVIDIA T4, [N/A], 0, 15360, 50, [N/A]\n");
        assert_eq!((g[0].name.as_str(), g[0].mem_used), ("RTX 4070", 1 << 30));
        assert_eq!((g[1].util, g[1].power), (None, None));
    }
}
