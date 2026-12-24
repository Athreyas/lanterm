#!/bin/sh
# Discovery against a real Linux host. It creates a user, a service and a container, and fakes the
# Proxmox commands, so it runs only on a throwaway CI machine.
set -eu
[ "${CI:-}" = true ] || { echo "only for a throwaway CI machine (CI=true)"; exit 2; }
BIN=$(realpath "$1")
fail() { echo "FAIL: $1"; exit 1; }
has() { grep -qF -- "$2" "$1" || { cat "$1"; fail "$3"; }; }
hasnt() { if grep -qF -- "$2" "$1"; then cat "$1"; fail "$3"; fi; }

sudo install -m 755 "$BIN" /usr/local/bin/towerview
sudo useradd -m viewer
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

echo "== as an ordinary user"
sudo -u viewer -H towerview discover > user.txt
cat user.txt
has user.txt "unit:demo-app" "admin unit not found"
hasnt user.txt "port:7070 " "port of a shown unit is a duplicate only root can explain" || true
has user.txt "limited  containers" "missing socket access not reported"
has user.txt "limited  proxmox guests" "missing sudo rule not reported"
hasnt user.txt "container:web-test" "container seen without access"
C=/home/viewer/.config/towerview/config.toml
sudo test -f $C || fail "no config written"
sudo -u viewer -H towerview check

echo "== edits survive"
sudo sed -i 's/^name = "demo-app"/name = "My app"  # mine/' $C
sudo cp $C before.toml
echo 'viewer ALL=(root) NOPASSWD: /usr/sbin/pct list, /usr/sbin/qm list' | sudo tee /etc/sudoers.d/towerview >/dev/null
sudo -u viewer -H towerview discover > second.txt
has second.txt "guest:201" "guest not found with the sudo rule"
sudo cat $C > after.toml
sudo head -c "$(sudo stat -c %s before.toml)" $C | sudo cmp - before.toml || fail "an old byte changed"
has after.toml 'name = "My app"  # mine' "edit lost"
has after.toml 'id = "guest:202"' "stopped guest not added"
sudo -u viewer -H towerview discover | grep -q "Nothing new" || fail "third run was not quiet"
sudo -u viewer -H towerview --snapshot 160x45 > screen.txt
cat screen.txt
has screen.txt "My app" "edited name not on screen"
has screen.txt "jellyfin" "guest not on screen"

echo "== as root"
sudo towerview discover --dry-run --config /tmp/none.toml > root.txt
cat root.txt
has root.txt "container:web-test" "container not found as root"
hasnt root.txt "port:7080 " "published port listed twice"
hasnt root.txt "port:7070 " "unit's port listed twice"
[ ! -e /tmp/none.toml ] || fail "a dry run wrote a file"

echo "== a stopped service is down"
sudo systemctl stop demo-app
sudo -u viewer -H towerview --snapshot 160x45 | grep -q "DOWN" || fail "stopped service is not down"

echo "== the dashboard starts, draws and quits"
sudo -u viewer -H env TERM=xterm-256color timeout 20 script -qec 'stty cols 160 rows 45; (sleep 6; printf q) | cat - | towerview' /dev/null > tty.txt < /dev/null || true
grep -q "host" tty.txt || fail "nothing drawn"
echo "ALL OK"
