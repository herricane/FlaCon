//! User configuration (flacon.toml). Every field has a default, so FlaCon runs without a file.
//!
//! The default file lives in the user's config directory (see [`Config::default_path`]) and is
//! changed with `flacon config set` (see [`crate::config_file`]) rather than edited by hand.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::seeds::Seeds;

/// Default domain log file name (relative to the config file's directory).
pub const DEFAULT_DOMAIN_LOG: &str = "flacon-domains.log";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Proxy listen address. Consoles connect over the LAN, so the default listens on all interfaces.
    pub listen: SocketAddr,
    /// Enabled platform IDs (see platforms.toml).
    pub platforms: Vec<String>,
    /// Custom catalog file; the built-in one if omitted. Relative to the config file's directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<PathBuf>,
    /// Custom seeds file; the built-in one if omitted. Relative to the config file's directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seeds: Option<PathBuf>,
    /// Domain log: records every domain seen by the proxy. On by default; an empty string turns it
    /// off. Relative to the config file's directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain_log: Option<PathBuf>,
    pub probe: ProbeConfig,
    pub discovery: DiscoveryConfig,
    pub network: NetworkConfig,
    /// Use the remote configuration (see [`crate::remote`]) when the catalog or seeds aren't
    /// custom files. Off in debug builds, so edits to `data/` take effect while developing.
    pub remote_config: bool,
    /// The config file's directory, where the remote configuration is cached. Set by [`Config::load`].
    #[serde(skip)]
    pub dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkConfig {
    /// When proxy software's TUN / VPN mode is detected, connect to CDN nodes through the physical
    /// LAN interface instead (see [`crate::netenv`]).
    pub bypass_tun: bool,
    /// Physical LAN interface name (e.g. en0, Wi-Fi); detected automatically if omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            bypass_tun: true,
            interface: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProbeConfig {
    /// Timeout of a single TCP/TLS probe (milliseconds).
    pub timeout_ms: u64,
    /// Probe rounds per candidate IP.
    pub rounds: u32,
    /// Maximum concurrent probe connections.
    pub concurrency: usize,
    /// Seconds between re-probes while running.
    pub interval_secs: u64,
    /// Hysteresis: a new best node must beat the current primary by this percentage to switch.
    pub switch_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiscoveryConfig {
    /// Whether to discover multi-region nodes via DoH + ECS while running.
    pub enabled: bool,
    /// Seconds between discovery runs.
    pub interval_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([0, 0, 0, 0], 8080)),
            platforms: vec!["switch".into()],
            catalog: None,
            seeds: None,
            remote_config: !cfg!(debug_assertions),
            dir: None,
            domain_log: Some(PathBuf::from(DEFAULT_DOMAIN_LOG)),
            probe: ProbeConfig::default(),
            discovery: DiscoveryConfig::default(),
            network: NetworkConfig::default(),
        }
    }
}

impl Default for ProbeConfig {
    fn default() -> Self {
        Self {
            timeout_ms: 3000,
            rounds: 3,
            concurrency: 32,
            interval_secs: 600,
            switch_percent: 20,
        }
    }
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_secs: 6 * 3600,
        }
    }
}

impl ProbeConfig {
    /// Switch threshold (0.0 to 1.0).
    pub fn switch_margin(&self) -> f64 {
        f64::from(self.switch_percent) / 100.0
    }
}

impl Config {
    /// Default config path: `FlaCon/flacon.toml` in the user's config directory.
    /// macOS：`~/Library/Application Support/FlaCon/flacon.toml`；
    /// Windows：`%APPDATA%\FlaCon\flacon.toml`；Linux：`~/.config/FlaCon/flacon.toml`。
    /// Falls back to the current directory if there is no user config directory.
    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .map(|d| d.join("FlaCon"))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("flacon.toml")
    }

    /// Loads a config file. If it doesn't exist, fails when `must_exist` is true and otherwise uses
    /// the defaults. Relative paths (catalog, seeds, domain log) are resolved against the config
    /// file's directory.
    pub fn load(path: &Path, must_exist: bool) -> Result<Self> {
        let mut cfg = match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text)
                .with_context(|| format!("invalid config file {}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !must_exist => Self::default(),
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("cannot read config file {}", path.display()));
            }
        };
        let base = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let base = std::path::absolute(base).unwrap_or_else(|_| base.to_owned());
        cfg.dir = Some(base.clone());
        for p in [&mut cfg.catalog, &mut cfg.seeds, &mut cfg.domain_log]
            .into_iter()
            .flatten()
        {
            if p.is_relative() {
                *p = base.join(&*p);
            }
        }
        Ok(cfg)
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        let mut cfg: Self = toml::from_str(text)?;
        // An empty string turns the domain log off
        if cfg
            .domain_log
            .as_ref()
            .is_some_and(|p| p.as_os_str().is_empty())
        {
            cfg.domain_log = None;
        }
        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<()> {
        if self.platforms.is_empty() {
            bail!("platforms must not be empty");
        }
        if self.listen.port() == 0 {
            bail!("listen port must not be 0");
        }
        let p = &self.probe;
        if p.timeout_ms == 0 || p.rounds == 0 || p.concurrency == 0 {
            bail!("probe.timeout_ms / rounds / concurrency must be greater than 0");
        }
        if p.interval_secs < 60 {
            bail!(
                "probe.interval_secs must be at least 60 (probing too often puts load on the CDN)"
            );
        }
        if p.switch_percent >= 100 {
            bail!("probe.switch_percent must be less than 100");
        }
        if self.discovery.interval_secs < 600 {
            bail!("discovery.interval_secs must be at least 600");
        }
        Ok(())
    }

    /// Loads the catalog (custom file or built-in).
    pub fn load_catalog(&self) -> Result<Catalog> {
        match &self.catalog {
            Some(path) => Catalog::from_toml(&read(path)?)
                .with_context(|| format!("invalid catalog {}", path.display())),
            None => match self.remote() {
                Some(r) => Ok(r.catalog),
                None => Catalog::builtin(),
            },
        }
    }

    /// The cached remote configuration, if enabled and valid.
    pub fn remote(&self) -> Option<crate::remote::Remote> {
        let dir = self.dir.as_deref().filter(|_| self.remote_config)?;
        let r = crate::remote::load_cached(dir)?;
        tracing::debug!(generated = %r.generated, "using the remote configuration");
        Some(r)
    }

    /// Loads the seeds (custom file or built-in).
    pub fn load_seeds(&self) -> Result<Seeds> {
        match &self.seeds {
            Some(path) => Seeds::from_json(&read(path)?)
                .with_context(|| format!("invalid seeds file {}", path.display())),
            None => match self.remote() {
                Some(r) => Ok(r.seeds),
                None => Seeds::builtin(),
            },
        }
    }
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("flacon-cfg-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_when_file_missing() {
        let dir = temp_dir("missing");
        let path = dir.join("flacon.toml");
        let cfg = Config::load(&path, false).unwrap();
        assert_eq!(cfg.listen.port(), 8080);
        assert_eq!(cfg.platforms, ["switch"]);
        // The domain log is on by default, next to the config file
        assert_eq!(
            cfg.domain_log.as_deref(),
            Some(dir.join(DEFAULT_DOMAIN_LOG).as_path())
        );
        assert!(cfg.load_catalog().is_ok());
        assert!(cfg.load_seeds().is_ok());
        assert!(Config::load(&path, true).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn default_path_is_flacon_toml_in_flacon_dir() {
        let p = Config::default_path();
        assert_eq!(p.file_name().unwrap(), "flacon.toml");
        if dirs::config_dir().is_some() {
            assert_eq!(p.parent().unwrap().file_name().unwrap(), "FlaCon");
        }
    }

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../flacon.example.toml");
        let cfg = Config::from_toml(text).unwrap();
        let catalog = cfg.load_catalog().unwrap();
        catalog.select(&cfg.platforms).unwrap();
    }

    #[test]
    fn partial_and_invalid() {
        let cfg = Config::from_toml("listen = \"127.0.0.1:9000\"\n[probe]\nrounds = 5\n").unwrap();
        assert_eq!(cfg.listen.port(), 9000);
        assert_eq!(cfg.probe.rounds, 5);
        assert_eq!(cfg.probe.timeout_ms, 3000);
        assert!(
            Config::from_toml("domain_log = \"\"")
                .unwrap()
                .domain_log
                .is_none()
        );
        assert!(Config::from_toml("platforms = []").is_err());
        assert!(Config::from_toml("listen = \"0.0.0.0:0\"").is_err());
        assert!(Config::from_toml("[probe]\nrounds = 0").is_err());
        assert!(Config::from_toml("[probe]\ninterval_secs = 10").is_err());
        assert!(Config::from_toml("[probe]\nswitch_percent = 100").is_err());
        assert!(Config::from_toml("[discovery]\ninterval_secs = 1").is_err());
        let cfg = Config::from_toml("[discovery]\nenabled = false").unwrap();
        assert!(!cfg.discovery.enabled);
        assert_eq!(Config::default().probe.switch_margin(), 0.2);
        assert!(Config::from_toml("unknown = 1").is_err());
    }

    #[test]
    fn relative_paths_resolve_against_config_dir() {
        let dir = temp_dir("rel");
        let path = dir.join("flacon.toml");
        // Build the absolute path per platform ("/abs" is not absolute on Windows); TOML single-quoted
        // strings do not escape backslashes
        let abs = std::env::temp_dir().join("elsewhere").join("domains.log");
        assert!(abs.is_absolute());
        std::fs::write(
            &path,
            format!(
                "seeds = \"my-seeds.json\"\ndomain_log = '{}'\n",
                abs.display()
            ),
        )
        .unwrap();
        let cfg = Config::load(&path, true).unwrap();
        assert_eq!(cfg.seeds.unwrap(), dir.join("my-seeds.json"));
        assert_eq!(cfg.domain_log.unwrap(), abs);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
