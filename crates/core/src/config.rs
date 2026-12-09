//! 用户配置（flacon.toml）。所有字段都有默认值，不提供配置文件也能运行。

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::catalog::Catalog;
use crate::seeds::Seeds;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// 代理监听地址。主机要通过局域网连接，所以默认监听所有网卡。
    pub listen: SocketAddr,
    /// 启用的平台 ID（见 platforms.toml）。
    pub platforms: Vec<String>,
    /// 自定义域名池文件；省略则用内置的。相对路径相对于配置文件所在目录。
    pub catalog: Option<PathBuf>,
    /// 自定义种子文件；省略则用内置的。相对路径相对于配置文件所在目录。
    pub seeds: Option<PathBuf>,
    /// 域名发现日志：记录经过代理的所有域名；省略则不记录。
    pub domain_log: Option<PathBuf>,
    pub probe: ProbeConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProbeConfig {
    /// 单次 TCP/TLS 探测超时（毫秒）。
    pub timeout_ms: u64,
    /// 每个候选 IP 探测几轮。
    pub rounds: u32,
    /// 同时探测的连接数上限。
    pub concurrency: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([0, 0, 0, 0], 8080)),
            platforms: vec!["switch".into()],
            catalog: None,
            seeds: None,
            domain_log: None,
            probe: ProbeConfig::default(),
        }
    }
}

impl Default for ProbeConfig {
    fn default() -> Self {
        Self {
            timeout_ms: 3000,
            rounds: 3,
            concurrency: 32,
        }
    }
}

impl Config {
    /// 读取配置文件；`path` 为 None 时使用默认配置。
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("无法读取配置文件 {}", path.display()))?;
        let mut cfg =
            Self::from_toml(&text).with_context(|| format!("配置文件 {} 无效", path.display()))?;
        let base = path.parent().unwrap_or(Path::new("."));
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
        let cfg: Self = toml::from_str(text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<()> {
        if self.platforms.is_empty() {
            bail!("platforms 不能为空");
        }
        let p = &self.probe;
        if p.timeout_ms == 0 || p.rounds == 0 || p.concurrency == 0 {
            bail!("probe.timeout_ms / rounds / concurrency 必须大于 0");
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

    #[test]
    fn defaults() {
        let cfg = Config::load(None).unwrap();
        assert_eq!(cfg.listen.port(), 8080);
        assert_eq!(cfg.platforms, ["switch"]);
        assert!(cfg.load_catalog().is_ok());
        assert!(cfg.load_seeds().is_ok());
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
        assert!(Config::from_toml("platforms = []").is_err());
        assert!(Config::from_toml("[probe]\nrounds = 0").is_err());
        assert!(Config::from_toml("unknown = 1").is_err());
    }

    #[test]
    fn relative_paths_resolve_against_config_dir() {
        let dir = std::env::temp_dir().join(format!("flacon-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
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
        let cfg = Config::load(Some(&path)).unwrap();
        assert_eq!(cfg.seeds.unwrap(), dir.join("my-seeds.json"));
        assert_eq!(cfg.domain_log.unwrap(), abs);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
