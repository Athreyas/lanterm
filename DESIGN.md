# Lanterm design: discovery and customizing

Lanterm is a terminal dashboard for one Linux host. Install it, run it, and it shows what runs
there. It works on a text console on a TV, in a terminal, or over SSH.

## What similar tools do

| Tool | How it finds things | What we take from it |
|---|---|---|
| [Netdata](https://learn.netdata.cloud/docs/collecting-metrics/service-discovery/local-listening-processes) | Reads the kernel's listening sockets and matches them to about 100 curated rules. Reads Docker separately and skips host-network containers there. A setuid helper sees other users' processes. | Sockets plus a catalogue. No setuid helper. Its port-only rules can guess wrong, so we label a port-only match as a guess. |
| [Homepage](https://gethomepage.dev/configs/docker/) | Container labels (`homepage.name`, `homepage.group`). Unlabelled containers stay invisible. | Optional `lanterm.*` labels, but labels are never required. |
| [Beszel](https://beszel.dev/guide/systemd) | Container socket and systemd over D-Bus. | The same two sources. |
| [Glances](https://glances.readthedocs.io/en/latest/aoa/containers.html) | Docker and Podman sockets. | The same sockets. |

None of them writes a config file that a person can then own. That is the part we add.

## Rules

1. **Read-only.** Container sockets get `GET` requests only. Commands are a fixed list of queries
   (`systemctl list-units`, `systemctl show`, `pct list`, `qm list`, `pvesh get`, `nvidia-smi`).
   The config file cannot add commands.
2. **This host only.** Discovery reads local files and sockets. The only network traffic it makes is
   to `127.0.0.1`, to recognise Uptime Kuma, Ollama and llama-swap on ports that are already
   listening. It never scans. Other hosts are contacted only if you write their address in the config.
3. **No root needed.** Each source fails on its own, and Lanterm says what it could not see and
   what would fix it: in `lanterm discover`, and on screen with the `i` key.

## Sources

| Source | Finds | Without root | Service id |
|---|---|---|---|
| Docker, Podman | Containers, state, health, compose project | Needs socket access. The `docker` group is equal to root, so this is a choice, not a default. A read-only socket proxy also works. | `container:<project>/<service>` or `container:<name>` |
| Proxmox | Guests and state | Needs a two-line sudo rule for names. Without it, running containers and VMs show by number. | `guest:<vmid>` |
| systemd | Services an admin installed, plus known apps from the catalogue | Works | `unit:<name>` |
| Listening ports | Anything not explained above | Works, but process names of other users are hidden | `port:<port>` |
| Uptime Kuma | Every monitor on one status page | Works | `kuma:<monitor id>` |
| GPU | NVIDIA through `nvidia-smi`, AMD through sysfs | Works | (panel) |
| Host | CPU, memory, disks, network, temperature | Works | (panel) |

**Avoiding noise.** A systemd unit is shown when it is in the catalogue, or when its unit file is in
`/etc/systemd/system` and is not on the list of operating-system units. A port is dropped when a
container publishes it or when a shown unit owns it, when it listens on loopback only, or when it is
an unknown port in the ephemeral range. Failed units always appear under "needs attention".

**Ids are stable.** They do not use container hashes, pids or unit descriptions, so a recreated
container keeps its name and its place.

## Status and history

A service is up, down, pending (starting, or unhealthy checks not finished) or unknown. If its source
cannot be read, it is **unknown, not down**. A service that is in the config but no longer on the host
is **down**: the config is the list of what you expect.

Uptime Kuma supplies its own history. For the rest, Lanterm records one beat a minute and keeps
hourly totals for 24 h in `$XDG_STATE_HOME/lanterm/history.json`. Uptime covers the time Lanterm
was watching, not the time before.

## Customizing

Lanterm reads the first of: `--config FILE`, `$XDG_CONFIG_HOME/lanterm/config.toml`
(`~/.config` by default), `/etc/lanterm/config.toml`. With no file it still runs, from live discovery.

`lanterm discover` writes the file:

```toml
[[group]]            # order of groups = order on screen
name = "Media"
color = "teal"

[[service]]          # order of services = order in the group
id = "container:media/player"   # the key; leave it alone
name = "Film player"
group = "Media"
hide = false
```

**Edits survive because discovery only appends.** On an existing file it adds blocks for ids that are
not there and leaves every existing byte as it was, including comments. It then parses the result
before it replaces the file, and keeps the previous version as `config.toml.bak`. If the file does not
parse, discovery stops and changes nothing. To remove a service, set `hide = true`; a deleted block
comes back at the next discovery. Services that are not in the file yet still show on the live screen,
after the listed ones (`discovery.show_new = false` turns that off). Bare port numbers are the exception:
once there is a list, only `discover` offers them, because without root they are often a listed service's own port.

Everything else (panels and their order, colours, refresh times, disks, network interface, Uptime Kuma,
models, GitHub, TV) is a table in the same file with a comment for each key. An unknown key is an error
with its line number, so a typo does not pass in silence.

## Any display

There are no boxes. Colour, headings and empty space separate things, and one thin line sets off the right
side. That side belongs to "needs attention" (above) and "recent" (below). It is there from 80 columns;
on a narrower screen both go under the services when there is room.

Groups of services flow down the columns on the left, like text in a newspaper. There are four views, and
all but the table use the same steps. The first step that shows everything wins:

1. Whole groups. Some may move to another column, so that the columns are about equally high. Groups stand
   up to three empty lines apart. Cards try three lines per service, then two, then one.
2. Groups split over columns.
3. Sections that roll. Small groups are whole, and the long ones get windows of equal height, at least three
   lines. A group with more than a column's share of the services gets several windows.
4. Pages, when there are too many groups for three lines each. They turn by themselves (or with left and
   right). Nothing rolls there, because a page could turn before its lines have come round.

The table is one list and rolls as a whole. Guests are one line under "host". On a small terminal, or when
they would cost a page of services, the stat panels shrink to one line.

The `v` key writes the chosen view to `~/.local/state/lanterm/view`, with the config's view at that time. If
you change `display.view` later, the config wins again. The config file itself is never touched.

Nothing is dropped without a page number or a "+N" that says so. The lists on the right roll too, one
line every 2 seconds, and come round again after an empty line. "Needs attention" is as high as its items,
up to half of the side, and rolls only when two or more things are wrong now and the list does not fit.
"Recent" gets the rest. It keeps the last 50 events, one line each. A long text ends in "…", and the same
backup on many days is one entry; a failed one stays apart. It rolls only when it does not all fit.

Colours adapt: the Linux console gets its 16 slots repainted, and other terminals get true colour, 256
or 16 colours, without changes to their own palette.

A Linux virtual console is recognised by its device (`/dev/tty1`), not by `TERM`. The kernel accepts 256
and true colours but reduces them to 8 hues, which turns this pastel palette into white. The palette is
painted again every minute, in case something else reset it, and put back on exit or when a signal stops
Lanterm. Bars and history are the heavy line "━" everywhere, with the empty part in a dim colour. Debian's
console fonts have it. They have no part blocks (`▄`), "■" leaves gaps, "░" is coarse dots and "█" fills its
line.

The footer says whether a TV or a monitor is connected to the host. This comes from the screen's EDID in
`/sys/class/drm`. EDID does not say "TV", so the name (a word "TV") or a diagonal of 100 cm or more
decides. A `[tv]` table means a TV, and `display.screen` overrules both.

## TV input switching (optional)

Vizio TVs use a self-signed certificate. Lanterm pins its SHA-256 fingerprint: `lanterm tv
fingerprint` shows it without sending the token, and you put it in the config. The certificate is
checked during the TLS handshake, before any request. Without a pin, or with a different certificate,
the token is not sent. Redirects are not followed.

## Safety defaults

- The root shell key is off. `keys.root_shell = true` turns it on, and it still asks for the password.
- Secrets are never in the config, only the path of a token file.
- Text from containers, units and monitors is stripped of control characters before display.
- `sudo` is tried once with `-n`. If it is refused, it is not tried again until restart, so it does not
  fill the auth log.

## Modules

`discover/` (one file per source) and `metrics` fill a plain `State`; `ui/` draws only from `State`.
`demo` makes a `State` from a clock and nothing else, so demo mode, snapshots and tests use the real UI.
Every reader takes a root path or raw text, so tests run on fixtures. Candidates for separate crates
later: `console` (palette and VT handling), `tv` (SmartCast), `discover::kuma`.

## Not in the first version

Docker Swarm and Kubernetes, LXD/Incus, libvirt, Intel GPU load, systems without systemd, several hosts
on one screen, and alerts.
