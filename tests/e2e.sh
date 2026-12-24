#!/bin/sh
# Discovery against a real Linux host. It creates a user, a service and a container, and fakes the
# Proxmox commands, so it runs only on a throwaway CI machine.
set -eu
[ "${CI:-}" = true ] || { echo "only for a throwaway CI machine (CI=true)"; exit 2; }
BIN=$(realpath "$1")
HERE=$(realpath "$(dirname "$0")")
fail() { echo "FAIL: $1"; exit 1; }
has() { grep -qF -- "$2" "$1" || { cat "$1"; fail "$3"; }; }
hasnt() { if grep -qF -- "$2" "$1"; then cat "$1"; fail "$3"; fi; }

sudo install -m 755 "$BIN" /usr/local/bin/towerview
sudo useradd -m viewer
# The checkout is in a home folder that this user cannot enter.
sudo install -m 755 "$HERE/terminal.py" /usr/local/bin/towerview-terminal-test
sudo tee /etc/systemd/system/demo-app.service >/dev/null <<U
[Unit]
Description=Demo app
[Service]
ExecStart=/usr/bin/python3 -m http.server 7070
WorkingDirectory=/srv
[Install]
WantedBy=multi-user.target
U
sudo systemctl daemon-reload
sudo systemctl start demo-app
docker run -d --name web-test -p 7080:80 nginx:alpine >/dev/null
printf '#!/bin/sh\necho "VMID Status Lock Name"\necho "201 running  jellyfin"\necho "202 stopped  spare"\n' | sudo tee /usr/sbin/pct >/dev/null
printf '#!/bin/sh\necho "VMID NAME STATUS MEM"\necho "301 desk running 1024 10 1"\n' | sudo tee /usr/sbin/qm >/dev/null
sudo chmod 755 /usr/sbin/pct /usr/sbin/qm
sleep 3
cd /tmp
# A clean environment: the CI machine sets variables such as XDG_CONFIG_HOME.
AS="sudo -u viewer env -i HOME=/home/viewer PATH=$PATH"
ROOT="sudo env -i HOME=/root PATH=$PATH"

echo "== as an ordinary user"
$AS towerview discover > user.txt
cat user.txt
has user.txt "unit:demo-app" "admin unit not found"
has user.txt "limited  containers" "missing socket access not reported"
has user.txt "limited  proxmox guests" "missing sudo rule not reported"
hasnt user.txt "container:web-test" "container seen without access"
C=/home/viewer/.config/towerview/config.toml
sudo test -f $C || fail "no config written"
$AS towerview check

echo "== edits survive"
sudo sed -i 's/^name = "demo-app"/name = "My app"  # mine/' $C
sudo cp $C before.toml
echo 'viewer ALL=(root) NOPASSWD: /usr/sbin/pct list, /usr/sbin/qm list' | sudo tee /etc/sudoers.d/towerview >/dev/null
$AS towerview discover > second.txt
has second.txt "guest:201" "guest not found with the sudo rule"
sudo cat $C > after.toml
sudo head -c "$(sudo stat -c %s before.toml)" $C | sudo cmp - before.toml || fail "an old byte changed"
has after.toml 'name = "My app"  # mine' "edit lost"
has after.toml 'id = "guest:202"' "stopped guest not added"
$AS towerview discover | grep -q "Nothing new" || fail "third run was not quiet"
$AS towerview --snapshot 160x45 > screen.txt
cat screen.txt
has screen.txt "My app" "edited name not on screen"
has screen.txt "jellyfin" "guest not on screen"

echo "== as root"
$ROOT towerview discover --dry-run --config /tmp/none.toml > root.txt
cat root.txt
has root.txt "container:web-test" "container not found as root"
hasnt root.txt "port:7080 " "published port listed twice"
hasnt root.txt "port:7070 " "unit's port listed twice"
[ ! -e /tmp/none.toml ] || fail "a dry run wrote a file"

$ROOT towerview discover --dry-run --config /tmp/none.toml 2>pipe.txt | head -1 >/dev/null
[ ! -s pipe.txt ] || { cat pipe.txt; fail "noise when the reader leaves"; }

echo "== a stopped service is down"
sudo systemctl stop demo-app
$AS towerview --snapshot 160x45 | grep -q "DOWN" || fail "stopped service is not down"

echo "== the dashboard starts, draws and quits"
$AS towerview-terminal-test towerview
sudo test -s /home/viewer/.config/towerview/config.toml || fail "config gone"
echo "ALL OK"
