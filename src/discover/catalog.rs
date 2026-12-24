//! Known apps: how to recognise them, what to call them and where to put them.
//! Used for names and groups only; anything not listed here is still found.

pub struct App {
    pub name: &'static str,
    pub group: &'static str,
    /// Matches a unit name, an image path part, a process name or a guest name.
    pub keys: &'static [&'static str],
    pub ports: &'static [u16],
}

const fn app(name: &'static str, group: &'static str, keys: &'static [&'static str], ports: &'static [u16]) -> App {
    App { name, group, keys, ports }
}

/// Operating-system plumbing: never shown unless the config asks for it.
pub const PLUMBING: &str = "";

const SYSTEM: &str = "System";
const NETWORK: &str = "Network";
const MEDIA: &str = "Media";
const FILES: &str = "Files";
const HOME: &str = "Home";
const AI: &str = "AI";
const DATA: &str = "Data";
const MONITORING: &str = "Monitoring";
const APPS: &str = "Apps";

#[rustfmt::skip]
pub const APPS_LIST: &[App] = &[
    app("Proxmox VE", SYSTEM, &["pveproxy"], &[8006]),
    app("Proxmox Backup", SYSTEM, &["proxmox-backup-proxy", "proxmox-backup", "pbs"], &[8007]),
    app("Docker", SYSTEM, &["docker", "dockerd"], &[]),
    app("SSH", SYSTEM, &["ssh", "sshd"], &[22]),
    app("Cockpit", SYSTEM, &["cockpit"], &[9090]),
    app("Portainer", SYSTEM, &["portainer", "portainer-ce"], &[9443]),
    app("Dockge", SYSTEM, &["dockge"], &[]),
    app("Watchtower", SYSTEM, &["watchtower"], &[]),
    app("Tailscale", NETWORK, &["tailscaled", "tailscale"], &[]),
    app("WireGuard", NETWORK, &["wg-easy", "wireguard"], &[]),
    app("AdGuard Home", NETWORK, &["adguardhome", "adguard"], &[]),
    app("Pi-hole", NETWORK, &["pihole-ftl", "pihole"], &[]),
    app("Unbound", NETWORK, &["unbound"], &[]),
    app("dnsmasq", NETWORK, &["dnsmasq"], &[]),
    app("BIND", NETWORK, &["named", "bind9"], &[]),
    app("nginx", NETWORK, &["nginx"], &[]),
    app("Proxy Manager", NETWORK, &["nginx-proxy-manager"], &[]),
    app("Caddy", NETWORK, &["caddy"], &[]),
    app("Traefik", NETWORK, &["traefik"], &[]),
    app("HAProxy", NETWORK, &["haproxy"], &[]),
    app("Apache", NETWORK, &["apache2", "httpd"], &[]),
    app("Cloudflare Tunnel", NETWORK, &["cloudflared"], &[]),
    app("UniFi", NETWORK, &["unifi", "unifi-network-application"], &[]),
    app("Authentik", NETWORK, &["authentik", "goauthentik"], &[]),
    app("Authelia", NETWORK, &["authelia"], &[]),
    app("Jellyfin", MEDIA, &["jellyfin"], &[8096]),
    app("Plex", MEDIA, &["plexmediaserver", "plex", "pms-docker"], &[32400]),
    app("Emby", MEDIA, &["emby-server", "embyserver", "emby"], &[]),
    app("Navidrome", MEDIA, &["navidrome"], &[4533]),
    app("Audiobookshelf", MEDIA, &["audiobookshelf"], &[]),
    app("Immich", MEDIA, &["immich", "immich-server"], &[2283]),
    app("Immich ML", MEDIA, &["immich-machine-learning"], &[]),
    app("PhotoPrism", MEDIA, &["photoprism"], &[2342]),
    app("Sonarr", MEDIA, &["sonarr"], &[8989]),
    app("Radarr", MEDIA, &["radarr"], &[7878]),
    app("Prowlarr", MEDIA, &["prowlarr"], &[9696]),
    app("Bazarr", MEDIA, &["bazarr"], &[6767]),
    app("Transmission", MEDIA, &["transmission-daemon", "transmission"], &[9091]),
    app("qBittorrent", MEDIA, &["qbittorrent-nox", "qbittorrent"], &[]),
    app("Samba", FILES, &["smbd", "samba"], &[445]),
    app("NFS server", FILES, &["nfs-server", "nfs-kernel-server"], &[2049]),
    app("Nextcloud", FILES, &["nextcloud", "nextcloud-aio-mastercontainer"], &[]),
    app("Syncthing", FILES, &["syncthing"], &[8384]),
    app("Filestash", FILES, &["filestash"], &[8334]),
    app("File Browser", FILES, &["filebrowser"], &[]),
    app("MinIO", FILES, &["minio"], &[]),
    app("Paperless", FILES, &["paperless-ngx", "paperless"], &[]),
    app("Home Assistant", HOME, &["home-assistant", "homeassistant", "haos"], &[8123]),
    app("Homebridge", HOME, &["homebridge"], &[8581]),
    app("Mosquitto", HOME, &["mosquitto", "eclipse-mosquitto"], &[1883]),
    app("Zigbee2MQTT", HOME, &["zigbee2mqtt"], &[]),
    app("ESPHome", HOME, &["esphome"], &[6052]),
    app("Node-RED", HOME, &["nodered", "node-red"], &[1880]),
    app("Frigate", HOME, &["frigate"], &[]),
    app("TeslaMate", HOME, &["teslamate"], &[]),
    app("Ollama", AI, &["ollama"], &[11434]),
    app("llama-swap", AI, &["llama-swap"], &[]),
    app("Open WebUI", AI, &["open-webui"], &[]),
    app("ComfyUI", AI, &["comfyui"], &[8188]),
    app("Speaches", AI, &["speaches"], &[]),
    app("vLLM", AI, &["vllm", "vllm-openai"], &[]),
    app("Jupyter", AI, &["jupyter", "jupyterhub", "jupyter-lab", "jupyterlab", "jupyter-notebook"], &[8888]),
    app("PostgreSQL", DATA, &["postgresql", "postgres", "pgvector", "postgis"], &[5432]),
    app("MariaDB", DATA, &["mariadb", "mariadbd"], &[]),
    app("MySQL", DATA, &["mysql", "mysqld"], &[3306]),
    app("Redis", DATA, &["redis-server", "redis"], &[6379]),
    app("Valkey", DATA, &["valkey-server", "valkey"], &[]),
    app("MongoDB", DATA, &["mongod", "mongo", "mongodb"], &[27017]),
    app("InfluxDB", DATA, &["influxdb", "influxd"], &[8086]),
    app("Elasticsearch", DATA, &["elasticsearch"], &[9200]),
    app("RabbitMQ", DATA, &["rabbitmq-server", "rabbitmq"], &[5672]),
    app("Uptime Kuma", MONITORING, &["uptime-kuma"], &[]),
    app("Grafana", MONITORING, &["grafana-server", "grafana", "grafana-oss"], &[]),
    app("Prometheus", MONITORING, &["prometheus"], &[]),
    app("Node exporter", MONITORING, &["node_exporter", "prometheus-node-exporter", "node-exporter"], &[9100]),
    app("Netdata", MONITORING, &["netdata"], &[19999]),
    app("Beszel", MONITORING, &["beszel", "beszel-agent", "beszel-hub"], &[45876]),
    app("Dozzle", MONITORING, &["dozzle"], &[]),
    app("Glances", MONITORING, &["glances"], &[61208]),
    app("Gitea", APPS, &["gitea"], &[]),
    app("Forgejo", APPS, &["forgejo"], &[]),
    app("GitLab", APPS, &["gitlab-ce", "gitlab-ee", "gitlab-runsvdir"], &[]),
    app("Vaultwarden", APPS, &["vaultwarden"], &[]),
    app("IT-Tools", APPS, &["it-tools"], &[]),
    app("Homepage", APPS, &["gethomepage"], &[]),
    app("n8n", APPS, &["n8n"], &[5678]),
    app("Mealie", APPS, &["mealie"], &[]),
    app("FreshRSS", APPS, &["freshrss"], &[]),
    app("rpcbind", PLUMBING, &["rpcbind"], &[111]),
    app("LLMNR", PLUMBING, &["systemd-resolved", "systemd-resolve"], &[53, 5355]),
    app("SPICE proxy", PLUMBING, &["spiceproxy", "spiceproxy work"], &[3128]),
    app("Mail (local)", PLUMBING, &["postfix", "master", "exim4"], &[25]),
    app("NetBIOS", PLUMBING, &["nmbd"], &[139]),
    app("CUPS", PLUMBING, &["cups", "cupsd"], &[631]),
];

pub fn by_key(key: &str) -> Option<&'static App> {
    let key = key.to_ascii_lowercase();
    APPS_LIST.iter().find(|a| a.keys.contains(&key.as_str()))
}

pub fn by_port(port: u16) -> Option<&'static App> {
    APPS_LIST.iter().find(|a| a.ports.contains(&port))
}

/// `ghcr.io/owner/uptime-kuma:1@sha256:...`: match the last path part first, then the owner.
pub fn by_image(image: &str) -> Option<&'static App> {
    let path = image.split('@').next().unwrap_or(image);
    path.rsplit('/').enumerate().find_map(|(i, part)| {
        let part = part.split(':').next().unwrap_or(part);
        // The registry host is not a name.
        (i < 2 || !part.contains('.')).then(|| by_key(part)).flatten()
    })
}

/// Units from `/etc/systemd/system` that belong to the operating system all the same.
pub fn is_os_unit(name: &str) -> bool {
    const PREFIX: [&str; 12] = [
        "systemd-",
        "getty@",
        "serial-getty@",
        "user@",
        "user-runtime-dir@",
        "dbus",
        "cloud-",
        "snapd",
        "pve-",
        "lxc",
        "display-manager",
        "towerview",
    ];
    PREFIX.iter().any(|p| name.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_ports_are_unique() {
        let (mut keys, mut ports) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for a in APPS_LIST {
            a.keys.iter().for_each(|k| assert!(keys.insert(k), "{k} twice"));
            a.keys.iter().for_each(|k| assert_eq!(*k, k.to_ascii_lowercase()));
            a.ports.iter().for_each(|p| assert!(ports.insert(p), "{p} twice"));
        }
    }

    #[test]
    fn images() {
        let name = |i: &str| by_image(i).map(|a| a.name);
        assert_eq!(name("louislam/uptime-kuma:1"), Some("Uptime Kuma"));
        assert_eq!(name("vaultwarden/server:latest"), Some("Vaultwarden"));
        assert_eq!(name("postgres@sha256:abcd"), Some("PostgreSQL"));
        assert_eq!(name("registry.example:5000/x/thing"), None);
    }
}
