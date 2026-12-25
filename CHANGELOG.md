# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

Version 0.2.0, the first one under the name Lanterm.

### Changed

- **The app has a new name.** The command, the crate, the container labels (`lanterm.name`,
  `lanterm.group`, `lanterm.hide`) and the folders are now `lanterm`. It does not read the folders and
  labels of 0.1.0. To keep your settings, copy your old config folder to `~/.config/lanterm` or
  `/etc/lanterm`, and your old history folder to `~/.local/state/lanterm`. Then correct `token_file` if
  you have a `[tv]` table.
- A lighter screen without boxes. The right side is for "needs attention" and, below it, "recent".
- "Recent" is a list instead of a line at the bottom. It keeps 50 events and rolls through all of them when
  they do not fit.
  Each has one line, and the same backup on many days is one entry.
- "Needs attention" is as high as its items. It stands still with one alert and rolls when several do not
  fit.
- Services flow down columns of about the same height, all in the same style. Guests are one line under
  "host".
- All bars of a panel have the same length.
- The bottom right corner says "TV connected to" or "Monitor connected to" and the host's own name. The
  TV input that is on now is brighter among the keys.

### Fixed

- Colours on a Linux console when `TERM` does not say "linux". Nearly everything was white there.
- Bars and history on a Linux console are thin lines, because its fonts show the blocks as squares, dots or
  bars that merge.
- The console gets its own palette back when a signal stops Lanterm.

### Added

- The app's name in the top banner.
- `display.screen`: `auto`, `tv`, `monitor` or `none`.
- `--alerts N` and `--recent N` for the demo.

## [0.1.0] - 2026-12-24

The first version.

### Added

- Read-only discovery of one Linux host: Docker and Podman containers, systemd services, listening
  ports, Proxmox guests, Uptime Kuma monitors, disks, GPUs, and Ollama or llama-swap models. It works
  without root and says what it could not see.
- `lanterm discover` writes a config file to rename, hide, group and reorder services, and to choose
  panels, colours and refresh times. A later discovery only adds to it.
- A dashboard that fits any terminal size and any number of services, with an ASCII mode.
- `--demo` with made-up data, and `--snapshot` as text or SVG.
- Input switching for Vizio SmartCast TVs, with a pinned certificate.
- An optional root shell key, off by default.

[0.1.0]: https://github.com/Athreyas/lanterm/releases/tag/v0.1.0
