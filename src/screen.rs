//! Which kind of screen is plugged into this host: a TV or a monitor.
//!
//! The kernel keeps each connected screen's EDID, its self-description, under `/sys/class/drm`.
//! EDID has no "I am a TV" field, so this goes by the name and the size. `display.screen` overrules it.

use crate::config::{Config, ScreenSetting};
use crate::model::Screen;
use std::path::Path;

/// Monitors end at about 38 inches, and most TVs are larger.
const TV_DIAGONAL_CM: f64 = 100.0;

pub fn find(config: &Config, root: &Path) -> Option<Screen> {
    match config.display.screen {
        ScreenSetting::Tv => Some(Screen::Tv),
        ScreenSetting::Monitor => Some(Screen::Monitor),
        ScreenSetting::None => None,
        // Someone who set up a TV's inputs has a TV.
        ScreenSetting::Auto if config.tv.is_some() => Some(Screen::Tv),
        ScreenSetting::Auto => connected(root),
    }
}

/// A TV wins when there are several screens. A laptop's own panel does not count.
fn connected(root: &Path) -> Option<Screen> {
    let built_in = |name: &str| ["-eDP-", "-LVDS-", "-DSI-"].iter().any(|p| name.contains(p));
    std::fs::read_dir(root.join("sys/class/drm"))
        .ok()?
        .flatten()
        .filter(|e| !built_in(&e.file_name().to_string_lossy()))
        .filter(|e| crate::util::read(e.path().join("status")).trim() == "connected")
        .filter_map(|e| kind(&std::fs::read(e.path().join("edid")).ok()?))
        .max_by_key(|s| *s == Screen::Tv)
}

/// None when this is not an EDID, as with the virtual screens of some servers.
fn kind(edid: &[u8]) -> Option<Screen> {
    let edid = edid.get(..128).filter(|e| e.starts_with(&[0, 255, 255, 255, 255, 255, 255, 0]))?;
    // Four 18-byte descriptors; the one with tag 0xfc is the name.
    let name = edid[54..126].chunks(18).find(|d| d[..4] == [0, 0, 0, 0xfc]).map(|d| String::from_utf8_lossy(&d[5..]).to_uppercase());
    let named_tv = name.is_some_and(|n| n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "TV" || w == "HDTV"));
    // Width and height in cm. If either is 0, the size is not known.
    let (w, h) = (edid[21] as f64, edid[22] as f64);
    let large = w > 0.0 && h > 0.0 && w.hypot(h) >= TV_DIAGONAL_CM;
    Some(if named_tv || large { Screen::Tv } else { Screen::Monitor })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edid(name: &str, w: u8, h: u8) -> Vec<u8> {
        let mut e = vec![0; 128];
        e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        (e[21], e[22]) = (w, h);
        e[72 + 3] = 0xfc;
        e[72 + 5..72 + 5 + name.len()].copy_from_slice(name.as_bytes());
        e
    }

    #[test]
    fn tv_or_monitor() {
        assert_eq!(kind(&edid("DESK 27\n", 60, 34)), Some(Screen::Monitor));
        assert_eq!(kind(&edid("WIDE 38\n", 88, 37)), Some(Screen::Monitor));
        assert_eq!(kind(&edid("E55\n", 121, 68)), Some(Screen::Tv));
        assert_eq!(kind(&edid("ACME TV\n", 70, 39)), Some(Screen::Tv));
        assert_eq!(kind(&edid("TVISION\n", 0, 0)), Some(Screen::Monitor));
        // A size in one direction only is an aspect ratio, not a size.
        assert_eq!(kind(&edid("BEAM\n", 200, 0)), Some(Screen::Monitor));
        assert_eq!(kind(&[]), None);
        assert_eq!(kind(&[7; 256]), None);
    }

    #[test]
    fn only_connected_screens_count_and_the_config_wins() {
        let d = tempfile::tempdir().unwrap();
        let put = |port: &str, status: &str, edid: Vec<u8>| {
            let p = d.path().join("sys/class/drm").join(port);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("status"), status).unwrap();
            std::fs::write(p.join("edid"), edid).unwrap();
        };
        let auto = Config::default();
        assert_eq!(find(&auto, d.path()), None);
        put("card0-eDP-1", "connected\n", edid("PANEL\n", 30, 19));
        put("card0-DP-1", "disconnected\n", vec![]);
        put("card0-VGA-1", "connected\n", vec![]);
        assert_eq!(find(&auto, d.path()), None);
        put("card0-DP-2", "connected\n", edid("DESK 27\n", 60, 34));
        assert_eq!(find(&auto, d.path()), Some(Screen::Monitor));
        put("card0-HDMI-A-1", "connected\n", edid("E55\n", 121, 68));
        assert_eq!(find(&auto, d.path()), Some(Screen::Tv));

        let set = |s: &str| Config::parse(s).unwrap();
        assert_eq!(find(&set("[display]\nscreen = \"monitor\""), d.path()), Some(Screen::Monitor));
        assert_eq!(find(&set("[display]\nscreen = \"none\""), d.path()), None);
        let tv = "[tv]\nkind = \"vizio\"\naddress = \"tv:1\"\ntoken_file = \"/t\"\n";
        let empty = Path::new("/nonexistent");
        assert_eq!(find(&set(tv), empty), Some(Screen::Tv));
        assert_eq!(find(&set(&format!("[display]\nscreen = \"monitor\"\n{tv}")), empty), Some(Screen::Monitor));
    }
}
