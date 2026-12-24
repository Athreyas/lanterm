# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-24

The first version.

### Added

- Read-only discovery of one Linux host: Docker and Podman containers, systemd services, listening
  ports, Proxmox guests, Uptime Kuma monitors, disks, GPUs, and Ollama or llama-swap models. It works
  without root and says what it could not see.
- `towerview discover` writes a config file to rename, hide, group and reorder services, and to choose
  panels, colours and refresh times. A later discovery only adds to it.
- A dashboard that fits any terminal size and any number of services, with an ASCII mode.
- `--demo` with made-up data, and `--snapshot` as text or SVG.
- Input switching for Vizio SmartCast TVs, with a pinned certificate.
- An optional root shell key, off by default.

[0.1.0]: https://github.com/Athreyas/towerview/releases/tag/v0.1.0
