//! Reads and writes the config file from the command line (`flacon config get/set/unset`),
//! preserving the file's existing comments and formatting.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::config::Config;

/// Value type; decides how `set` parses its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A string.
    Str,
    /// `IP:port`.
    Addr,
    /// A non-negative integer.
    Int,
    /// A comma-separated list of strings.
    List,
    /// A boolean: on/off, true/false, 1/0, yes/no.
    Bool,
    /// A port number (changes only the port part of `listen`).
    Port,
}

/// Settings that can be changed from the command line.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub name: &'static str,
    pub kind: Kind,
    pub help: &'static str,
}

pub const KEYS: &[Key] = &[
    Key {
        name: "port",
        kind: Kind::Port,
        help: "Proxy listen port (changes only the port part of listen)",
    },
    Key {
        name: "listen",
        kind: Kind::Addr,
        help: "Proxy listen address, e.g. 0.0.0.0:8080",
    },
    Key {
        name: "platforms",
        kind: Kind::List,
        help: "Platforms to accelerate, e.g. switch; all for every platform; comma-separated for several",
    },
    Key {
        name: "domain_log",
        kind: Kind::Str,
        help: "Domain log path (relative to the config directory); an empty string \"\" turns it off",
    },
    Key {
        name: "catalog",
        kind: Kind::Str,
        help: "Custom catalog file (built-in by default)",
    },
    Key {
        name: "seeds",
        kind: Kind::Str,
        help: "Custom seed IP file (built-in by default)",
    },
    Key {
        name: "probe.timeout_ms",
        kind: Kind::Int,
        help: "Timeout of a single probe (milliseconds)",
    },
    Key {
        name: "probe.rounds",
        kind: Kind::Int,
        help: "Probe rounds per candidate IP",
    },
    Key {
        name: "probe.concurrency",
        kind: Kind::Int,
        help: "Maximum concurrent probe connections",
    },
    Key {
        name: "probe.interval_secs",
        kind: Kind::Int,
        help: "Seconds between re-probes while running (at least 60)",
    },
    Key {
        name: "probe.switch_percent",
        kind: Kind::Int,
        help: "How much faster (percent) a new node must be than the primary to switch (prevents flapping)",
    },
    Key {
        name: "discovery.enabled",
        kind: Kind::Bool,
        help: "Discover multi-region nodes while running (on / off)",
    },
    Key {
        name: "discovery.interval_secs",
        kind: Kind::Int,
        help: "Seconds between discovery runs (at least 600)",
    },
    Key {
        name: "network.bypass_tun",
        kind: Kind::Bool,
        help: "When proxy software's TUN mode is on, reach CDN nodes through the physical network interface (on / off)",
    },
    Key {
        name: "network.interface",
        kind: Kind::Str,
        help: "Physical network interface to use, e.g. en0 or Wi-Fi (detected automatically by default)",
    },
];

/// Looks up a setting; fails with the list of available settings if unknown.
pub fn key(name: &str) -> Result<&'static Key> {
    KEYS.iter().find(|k| k.name == name).with_context(|| {
        let names: Vec<_> = KEYS.iter().map(|k| k.name).collect();
        format!("unknown setting {name:?}; available: {}", names.join(", "))
    })
}

/// Returns a setting's effective value (defaults included) for display.
pub fn get(config: &Config, name: &str) -> Result<String> {
    let k = key(name)?;
    let path = |p: &Option<PathBuf>| {
        p.as_ref()
            .map_or_else(|| "(not set)".to_owned(), |p| p.display().to_string())
    };
    Ok(match k.name {
        "port" => config.listen.port().to_string(),
        "listen" => config.listen.to_string(),
        "platforms" => config.platforms.join(","),
        "domain_log" => config
            .domain_log
            .as_ref()
            .map_or_else(|| "(off)".to_owned(), |p| p.display().to_string()),
        "catalog" => path(&config.catalog),
        "seeds" => path(&config.seeds),
        "probe.timeout_ms" => config.probe.timeout_ms.to_string(),
        "probe.rounds" => config.probe.rounds.to_string(),
        "probe.concurrency" => config.probe.concurrency.to_string(),
        "probe.interval_secs" => config.probe.interval_secs.to_string(),
        "probe.switch_percent" => config.probe.switch_percent.to_string(),
        "discovery.enabled" => if config.discovery.enabled {
            "on"
        } else {
            "off"
        }
        .to_owned(),
        "discovery.interval_secs" => config.discovery.interval_secs.to_string(),
        "network.bypass_tun" => if config.network.bypass_tun {
            "on"
        } else {
            "off"
        }
        .to_owned(),
        "network.interface" => config
            .network
            .interface
            .clone()
            .unwrap_or_else(|| "(auto)".to_owned()),
        other => bail!("setting {other:?} cannot be read"),
    })
}

/// An editable config file.
pub struct ConfigFile {
    path: PathBuf,
    doc: DocumentMut,
}

impl ConfigFile {
    /// Opens a config file; a missing file is treated as empty (created on save).
    pub fn open(path: &Path) -> Result<Self> {
        let doc = match std::fs::read_to_string(path) {
            Ok(text) => text
                .parse::<DocumentMut>()
                .with_context(|| format!("malformed config file {}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => DocumentMut::new(),
            Err(e) => {
                return Err(e).with_context(|| format!("cannot read {}", path.display()));
            }
        };
        Ok(Self {
            path: path.to_owned(),
            doc,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The config described by the file (defaults for anything unset).
    pub fn config(&self) -> Result<Config> {
        Config::from_toml(&self.doc.to_string())
    }

    /// Sets one setting. Validates the whole config and changes nothing if it becomes invalid.
    pub fn set(&mut self, name: &str, input: &str) -> Result<()> {
        let k = key(name)?;
        let input = input.trim();
        let (target, item) = match k.kind {
            Kind::Str => (k.name, value(input)),
            Kind::Addr => {
                let addr: SocketAddr = input.parse().with_context(|| {
                    format!("{input:?} is not a valid IP:port, e.g. 0.0.0.0:8080")
                })?;
                (k.name, value(addr.to_string()))
            }
            Kind::Int => {
                let n: u32 = input
                    .parse()
                    .with_context(|| format!("{input:?} is not a valid non-negative integer"))?;
                (k.name, value(i64::from(n)))
            }
            Kind::Bool => {
                let b = match input.to_ascii_lowercase().as_str() {
                    "on" | "true" | "1" | "yes" => true,
                    "off" | "false" | "0" | "no" => false,
                    _ => bail!("{input:?} is not a valid switch value; use on or off"),
                };
                (k.name, value(b))
            }
            Kind::List => {
                let mut arr = Array::new();
                for s in split_list(input) {
                    arr.push(s);
                }
                (k.name, value(arr))
            }
            Kind::Port => {
                let port: u16 = input
                    .parse()
                    .ok()
                    .filter(|&p| p != 0)
                    .with_context(|| format!("{input:?} is not a valid port (1-65535)"))?;
                let mut addr = self.config()?.listen;
                addr.set_port(port);
                ("listen", value(addr.to_string()))
            }
        };
        let backup = self.doc.clone();
        *self.slot(target) = item;
        let checked = self.config().and_then(|cfg| {
            // Platform IDs are checked against the catalog, so typos fail here rather than at `run`
            if k.name == "platforms" {
                cfg.load_catalog()?.select(&cfg.platforms)?;
            }
            Ok(())
        });
        if let Err(e) = checked {
            self.doc = backup;
            return Err(e.context(format!(
                "setting {name} to {input:?} makes the config invalid"
            )));
        }
        Ok(())
    }

    /// Removes a setting (restoring its default). Returns whether it was set.
    pub fn unset(&mut self, name: &str) -> Result<bool> {
        let k = key(name)?;
        let target = if k.kind == Kind::Port {
            "listen"
        } else {
            k.name
        };
        let removed = match target.split_once('.') {
            Some((table, field)) => self
                .doc
                .get_mut(table)
                .and_then(Item::as_table_like_mut)
                .and_then(|t| t.remove(field))
                .is_some(),
            None => self.doc.remove(target).is_some(),
        };
        Ok(removed)
    }

    /// Saves by writing a temporary file and renaming it, so a partial write can't corrupt the config.
    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create directory {}", dir.display()))?;
        }
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, self.doc.to_string())
            .with_context(|| format!("cannot write {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path)
            .with_context(|| format!("cannot write {}", self.path.display()))?;
        Ok(())
    }

    /// Returns a writable slot for a key (one table level is supported, e.g. `probe.rounds`),
    /// creating the table if needed.
    fn slot(&mut self, dotted: &str) -> &mut Item {
        match dotted.split_once('.') {
            Some((table, field)) => {
                let t = self
                    .doc
                    .entry(table)
                    .or_insert_with(|| Item::Table(Table::new()));
                &mut t[field]
            }
            None => &mut self.doc[dotted],
        }
    }
}

impl std::fmt::Display for ConfigFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.doc)
    }
}

/// Splits a comma-separated list, trimming and lowercasing entries and dropping empty ones.
pub fn split_list(input: &str) -> Vec<String> {
    input
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> ConfigFile {
        ConfigFile {
            path: PathBuf::from("unused.toml"),
            doc: text.parse().unwrap(),
        }
    }

    #[test]
    fn set_keeps_comments_and_validates() {
        let mut f = file("# my config\nlisten = \"0.0.0.0:8080\" # port\n");
        f.set("port", "8888").unwrap();
        assert_eq!(f.config().unwrap().listen.port(), 8888);
        let text = f.to_string();
        assert!(text.contains("# my config"), "{text}");
        assert!(text.contains("\"0.0.0.0:8888\""), "{text}");

        f.set("probe.rounds", "5").unwrap();
        f.set("discovery.enabled", "off").unwrap();
        assert!(!f.config().unwrap().discovery.enabled);
        assert!(f.set("discovery.enabled", "maybe").is_err());
        f.set("platforms", "Switch, ").unwrap();
        let cfg = f.config().unwrap();
        assert_eq!(cfg.probe.rounds, 5);
        assert_eq!(cfg.platforms, ["switch"]);
        f.set("platforms", "ALL").unwrap();
        assert_eq!(f.config().unwrap().platforms, ["all"]);

        // Invalid values change nothing
        let before = f.to_string();
        assert!(f.set("port", "0").is_err());
        assert!(f.set("port", "70000").is_err());
        assert!(f.set("listen", "localhost").is_err());
        assert!(f.set("probe.rounds", "0").is_err());
        assert!(f.set("probe.rounds", "-1").is_err());
        assert!(f.set("platforms", "").is_err());
        assert!(f.set("platforms", "xbox").is_err());
        assert!(f.set("nope", "1").is_err());
        assert_eq!(f.to_string(), before);
    }

    #[test]
    fn port_on_empty_file_uses_default_address() {
        let mut f = file("");
        f.set("port", "9000").unwrap();
        assert_eq!(f.config().unwrap().listen.to_string(), "0.0.0.0:9000");
    }

    #[test]
    fn unset_restores_default() {
        let mut f = file("listen = \"0.0.0.0:9000\"\n[probe]\nrounds = 7\n");
        assert!(f.unset("port").unwrap());
        assert!(f.unset("probe.rounds").unwrap());
        assert!(!f.unset("probe.rounds").unwrap());
        let cfg = f.config().unwrap();
        assert_eq!(cfg.listen.port(), 8080);
        assert_eq!(cfg.probe.rounds, 3);
    }

    #[test]
    fn get_shows_effective_values() {
        let cfg = Config::from_toml("domain_log = \"\"").unwrap();
        assert_eq!(get(&cfg, "port").unwrap(), "8080");
        assert_eq!(get(&cfg, "domain_log").unwrap(), "(off)");
        assert_eq!(get(&cfg, "catalog").unwrap(), "(not set)");
        assert!(get(&cfg, "nope").is_err());
        // Every setting in KEYS can be read
        for k in KEYS {
            get(&cfg, k.name).unwrap();
        }
    }

    #[test]
    fn save_and_reopen() {
        let dir = std::env::temp_dir().join(format!("flacon-cfgfile-{}", std::process::id()));
        let path = dir.join("sub").join("flacon.toml");
        let mut f = ConfigFile::open(&path).unwrap();
        f.set("port", "8123").unwrap();
        f.save().unwrap();
        let cfg = Config::load(&path, true).unwrap();
        assert_eq!(cfg.listen.port(), 8123);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
