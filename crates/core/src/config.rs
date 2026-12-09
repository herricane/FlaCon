//! 用户配置（flacon.toml）。所有字段都有默认值，没有配置文件也能运行。
//!
//! 默认配置文件位于系统的用户配置目录（见 [`Config::default_path`]），
//! 可以用 `flacon config set` 修改（见 [`crate::config_file`]），不必手动编辑。

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::seeds::Seeds;

/// 默认的域名发现日志文件名（相对于配置文件所在目录）。
pub const DEFAULT_DOMAIN_LOG: &str = "flacon-domains.log";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// 代理监听地址。主机要通过局域网连接，所以默认监听所有网卡。
    pub listen: SocketAddr,
    /// 启用的平台 ID（见 platforms.toml）。
    pub platforms: Vec<String>,
    /// 自定义域名池文件；省略则用内置的。相对路径相对于配置文件所在目录。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<PathBuf>,
    /// 自定义种子文件；省略则用内置的。相对路径相对于配置文件所在目录。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seeds: Option<PathBuf>,
    /// 域名发现日志：记录经过代理的所有域名。默认开启；设为空字符串则不记录。
    /// 相对路径相对于配置文件所在目录。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain_log: Option<PathBuf>,
    pub probe: ProbeConfig,
    pub discovery: DiscoveryConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProbeConfig {
    /// 单次 TCP/TLS 探测超时（毫秒）。
    pub timeout_ms: u64,
    /// 每个候选 IP 探测几轮。
    pub rounds: u32,
    /// 同时探测的连接数上限。
    pub concurrency: usize,
    /// 运行期间每隔多少秒重新测速。
    pub interval_secs: u64,
    /// 滞回：新的最优节点要比当前主节点快这么多（百分比）才切换。
    pub switch_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiscoveryConfig {
    /// 运行期间是否通过 DoH + ECS 发现多地区节点。
    pub enabled: bool,
    /// 每隔多少秒重新发现一次。
    pub interval_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([0, 0, 0, 0], 8080)),
            platforms: vec!["switch".into()],
            catalog: None,
            seeds: None,
            domain_log: Some(PathBuf::from(DEFAULT_DOMAIN_LOG)),
            probe: ProbeConfig::default(),
            discovery: DiscoveryConfig::default(),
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
    /// 切换阈值（0.0 ~ 1.0）。
    pub fn switch_margin(&self) -> f64 {
        f64::from(self.switch_percent) / 100.0
    }
}

impl Config {
    /// 默认配置文件路径：用户配置目录下的 `FlaCon/flacon.toml`。
    /// macOS：`~/Library/Application Support/FlaCon/flacon.toml`；
    /// Windows：`%APPDATA%\FlaCon\flacon.toml`；Linux：`~/.config/FlaCon/flacon.toml`。
    /// 取不到用户配置目录时退回当前目录。
    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .map(|d| d.join("FlaCon"))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("flacon.toml")
    }

    /// 读取配置文件。文件不存在时：`must_exist` 为 true 报错，否则使用默认配置。
    /// 相对路径（域名池、种子、域名日志）都相对于配置文件所在目录解析成绝对路径。
    pub fn load(path: &Path, must_exist: bool) -> Result<Self> {
        let mut cfg = match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text)
                .with_context(|| format!("配置文件 {} 无效", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !must_exist => Self::default(),
            Err(e) => {
                return Err(e).with_context(|| format!("无法读取配置文件 {}", path.display()));
            }
        };
        let base = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let base = std::path::absolute(base).unwrap_or_else(|_| base.to_owned());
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
        // 空字符串表示关闭域名日志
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
            bail!("platforms 不能为空");
        }
        if self.listen.port() == 0 {
            bail!("监听端口不能为 0");
        }
        let p = &self.probe;
        if p.timeout_ms == 0 || p.rounds == 0 || p.concurrency == 0 {
            bail!("probe.timeout_ms / rounds / concurrency 必须大于 0");
        }
        if p.interval_secs < 60 {
            bail!("probe.interval_secs 不能小于 60（测速太频繁会给 CDN 造成压力）");
        }
        if p.switch_percent >= 100 {
            bail!("probe.switch_percent 必须小于 100");
        }
        if self.discovery.interval_secs < 600 {
            bail!("discovery.interval_secs 不能小于 600");
        }
        Ok(())
    }

    /// 加载域名池（自定义文件或内置）。
    pub fn load_catalog(&self) -> Result<Catalog> {
        match &self.catalog {
            Some(path) => Catalog::from_toml(&read(path)?)
                .with_context(|| format!("域名池 {} 无效", path.display())),
            None => Catalog::builtin(),
        }
    }

    /// 加载种子（自定义文件或内置）。
    pub fn load_seeds(&self) -> Result<Seeds> {
        match &self.seeds {
            Some(path) => Seeds::from_json(&read(path)?)
                .with_context(|| format!("种子文件 {} 无效", path.display())),
            None => Seeds::builtin(),
        }
    }
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("无法读取 {}", path.display()))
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
        // 默认开启域名日志，放在配置文件旁边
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
        // 绝对路径要按平台构造（Windows 上 "/abs" 不算绝对路径）；TOML 单引号字符串不转义反斜杠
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
