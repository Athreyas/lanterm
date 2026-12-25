# Lanterm

A terminal dashboard for one Linux host. It finds the containers, services, Proxmox guests, disks and
GPUs by itself, and shows them on any screen: a TV on a text console, a terminal, or SSH.

It is a TUI, so the whole lab view is not only for the TV: run `lanterm` in any terminal, or on any monitor
connected to the machine.

The name is *lantern* plus *terminal*: a terminal app that lights up your lab.

![The demo: host, GPU and storage above groups of services with their history; alerts and recent events on the right](docs/demo.png)

## Try it

```sh
lanterm --demo                  # made-up data, reads nothing on your machine
lanterm discover --dry-run      # what it finds here, and what it cannot see
lanterm                         # the dashboard
```

## Install

You need Linux, a C compiler, and Rust 1.88 or newer to build it.

From [crates.io](https://crates.io/crates/lanterm):

```sh
cargo install lanterm
```

This puts it in `~/.cargo/bin`. To use it as root or as another user, also run
`sudo install -m 755 ~/.cargo/bin/lanterm /usr/local/bin/`.

From source:

```sh
git clone https://github.com/Athreyas/lanterm && cd lanterm
cargo build --release
sudo install -m 755 target/release/lanterm /usr/local/bin/
```

For a host without Rust, build a static binary elsewhere: `cargo build --release --target
x86_64-unknown-linux-musl`. CI also builds one for x86-64 and one for ARM64 (see the Artifacts of a run).

## Make it yours

```sh
lanterm discover
```

This writes `~/.config/lanterm/config.toml` (as root: `/etc/lanterm/config.toml`) with every service
it found. Edit it to rename, hide, group and reorder services, and to choose panels, colours and refresh
times. Each setting has a comment. Then run `lanterm check`, and restart Lanterm to see the change.

Run `lanterm discover` again whenever you like. **It only adds new services to the end and changes
nothing that is already in the file.** The previous version is kept as `config.toml.bak`. To remove a
service, set `hide = true`; if you delete its block, the next discovery adds it again.

Containers can also name themselves with labels: `lanterm.name`, `lanterm.group`, `lanterm.hide`.

### Views

Press `v` to change how the services look. Lanterm remembers your choice. `view` under `[display]` sets the
first one, and `--view` sets it for one start. Try them with `lanterm --demo`.

| | |
|---|---|
| `rows` | one line per service: name, uptime, history. The default |
| `cards` | the name, with a long history below it |
| `table` | one wide list with a column for the section |
| `terminal` | words instead of bars |

### Sections

`discover` makes a section for each kind of thing it finds. Change them as you like: `[[group]]` blocks set
the order, and `title`, `color` and `hide` for each. `group` in a `[[service]]` block moves a service; a new
name makes a new section.

When a section has more services than fit, it rolls by itself in its own place, and the others stand still.
Up and down move it by hand.

### What the colours mean

| | |
|---|---|
| green | up |
| red | down: failed, unhealthy, or in the config but not running |
| yellow | starting, or being checked |
| blue | paused or in maintenance |
| grey, "off" | stopped, and `optional = true` or never seen running |
| dark, "?" | the source could not be read, so Lanterm does not know |

Uptime covers the last 24 hours, but only the time Lanterm was running. Uptime Kuma monitors bring
their own history.

## Permissions

Lanterm runs as an ordinary user and says what it could not see (press `i`, or run `discover`).
It only reads, and only this host. It contacts other machines only if you write their address in the config.

| To see | You need |
|---|---|
| systemd services, ports, host, disks, GPUs | nothing |
| Docker or Podman containers | access to the socket. **The `docker` group is equal to root.** A safer way is a proxy that allows only `GET /containers`, set in `discovery.container_sockets` |
| Proxmox names, stopped guests and tasks | the rule in [packaging/sudoers](packaging/sudoers) |
| process names behind other users' ports | root, once: `sudo lanterm discover` |

## Keys

| Key | |
|---|---|
| `v` | next view |
| up, down | scroll what does not fit; after 30 seconds it rolls on by itself |
| left, right, space | previous or next page, when there are too many sections for one |
| `i` | what Lanterm cannot see |
| `r` | redraw |
| `q` | quit (`keys.quit`) |
| `s` | root shell. Off unless you set `keys.root_shell = true`; it asks for the root password |
| your own | TV inputs, see below |

## TV

Lanterm can switch the input of a Vizio SmartCast TV. The input that is on now is brighter in the footer.

1. Pair with the TV to get a token, and put the token in a file that only Lanterm's user can read.
2. Run `lanterm tv fingerprint TV-ADDRESS:7345`. This sends nothing to the TV.
3. Fill in `[tv]` in the config, with that fingerprint.
4. Run `lanterm tv status` to check it.

The TV's certificate is self-signed, so Lanterm accepts only the one with this fingerprint, and checks
it before it sends the token. If the TV gets a new certificate, the footer says so and the token stays
here; run step 2 again. A pin is as good as the moment you took it, and it cannot help if the maker put
the same key in many TVs.

## On a TV

See [packaging/kiosk](packaging/kiosk/README.md) to start Lanterm on a host's own screen.

The bottom right corner says "TV connected to" or "Monitor connected to" and the host's name. Lanterm
tells them apart by the screen's name and size, and takes it for a TV if you filled in `[tv]`. If it is
wrong, set `screen` under `[display]` to `tv`, `monitor` or `none`.

## Limits

Linux with systemd. No Swarm, Kubernetes, LXD, Incus or libvirt; no load for Intel GPUs; one host per
screen; no alerts. An app known only by its port gets a guessed name, and
without root a service's own port can be listed next to it the first time: set `hide = true`.

## Development

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
UPDATE=1 cargo test --test screens    # accept changed pictures
```

[DESIGN.md](DESIGN.md) explains how discovery and the config work. `tests/e2e.sh` runs in CI only: it
changes the machine it runs on.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer. Unless you say otherwise, any
contribution you submit is under both, without extra terms.
