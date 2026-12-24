# towerview

A terminal dashboard for one Linux host. It finds the containers, services, Proxmox guests, disks and
GPUs by itself, and shows them on any screen: a TV on a text console, a terminal, or SSH.

![The demo: host, GPU, storage and guest panels above groups of services with their history](docs/demo.png)

## Try it

```sh
towerview --demo                  # made-up data, reads nothing on your machine
towerview discover --dry-run      # what it finds here, and what it cannot see
towerview                         # the dashboard
```

## Install

You need Linux, a C compiler, and Rust 1.88 or newer to build it.

From [crates.io](https://crates.io/crates/towerview):

```sh
cargo install towerview
```

This puts it in `~/.cargo/bin`. To use it as root or as another user, also run
`sudo install -m 755 ~/.cargo/bin/towerview /usr/local/bin/`.

From source:

```sh
git clone https://github.com/Athreyas/towerview && cd towerview
cargo build --release
sudo install -m 755 target/release/towerview /usr/local/bin/
```

For a host without Rust, build a static binary elsewhere: `cargo build --release --target
x86_64-unknown-linux-musl`. CI also builds one for x86-64 and one for ARM64 (see the Artifacts of a run).

## Make it yours

```sh
towerview discover
```

This writes `~/.config/towerview/config.toml` (as root: `/etc/towerview/config.toml`) with every service
it found. Edit it to rename, hide, group and reorder services, and to choose panels, colours and refresh
times. Each setting has a comment. Then run `towerview check`, and restart towerview to see the change.

Run `towerview discover` again whenever you like. **It only adds new services to the end and changes
nothing that is already in the file.** The previous version is kept as `config.toml.bak`. To remove a
service, set `hide = true`; if you delete its block, the next discovery adds it again.

Containers can also name themselves with labels: `towerview.name`, `towerview.group`, `towerview.hide`.

### What the colours mean

| | |
|---|---|
| green | up |
| red | down: failed, unhealthy, or in the config but not running |
| yellow | starting, or being checked |
| blue | paused or in maintenance |
| grey, "off" | stopped, and `optional = true` or never seen running |
| dark, "?" | the source could not be read, so towerview does not know |

Uptime covers the last 24 hours, but only the time towerview was running. Uptime Kuma monitors bring
their own history.

## Permissions

towerview runs as an ordinary user and says what it could not see (press `i`, or run `discover`).
It only reads, and only this host. It contacts other machines only if you write their address in the config.

| To see | You need |
|---|---|
| systemd services, ports, host, disks, GPUs | nothing |
| Docker or Podman containers | access to the socket. **The `docker` group is equal to root.** A safer way is a proxy that allows only `GET /containers`, set in `discovery.container_sockets` |
| Proxmox names, stopped guests and tasks | the rule in [packaging/sudoers](packaging/sudoers) |
| process names behind other users' ports | root, once: `sudo towerview discover` |

## Keys

| Key | |
|---|---|
| arrows, space | next or previous page, when there is more than one |
| `i` | what towerview cannot see |
| `r` | redraw |
| `q` | quit (`keys.quit`) |
| `s` | root shell. Off unless you set `keys.root_shell = true`; it asks for the root password |
| your own | TV inputs, see below |

## TV

towerview can switch the input of a Vizio SmartCast TV and show which one is on.

1. Pair with the TV to get a token, and put the token in a file that only towerview's user can read.
2. Run `towerview tv fingerprint TV-ADDRESS:7345`. This sends nothing to the TV.
3. Fill in `[tv]` in the config, with that fingerprint.
4. Run `towerview tv status` to check it.

The TV's certificate is self-signed, so towerview accepts only the one with this fingerprint, and checks
it before it sends the token. If the TV gets a new certificate, the footer says so and the token stays
here; run step 2 again. A pin is as good as the moment you took it, and it cannot help if the maker put
the same key in many TVs.

## On a TV

See [packaging/kiosk](packaging/kiosk/README.md) to start towerview on a host's own screen.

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
