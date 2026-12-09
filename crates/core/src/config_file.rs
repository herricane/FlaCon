//! 通过命令行读写配置文件（`flacon config get/set/unset`），保留文件里原有的注释和格式。

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::config::Config;

/// 值的类型，决定 `set` 时如何解析输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 字符串。
    Str,
    /// `IP:端口`。
    Addr,
    /// 非负整数。
    Int,
    /// 逗号分隔的字符串列表。
    List,
    /// 布尔：on/off、true/false、1/0、yes/no。
    Bool,
    /// 端口号（只改 `listen` 的端口部分）。
    Port,
}

/// 可通过命令行设置的配置项。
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
        help: "代理监听端口（只改 listen 的端口部分）",
    },
    Key {
        name: "listen",
        kind: Kind::Addr,
        help: "代理监听地址，例如 0.0.0.0:8080",
    },
    Key {
        name: "platforms",
        kind: Kind::List,
        help: "启用的平台，逗号分隔，例如 switch",
    },
    Key {
        name: "domain_log",
        kind: Kind::Str,
        help: "域名发现日志路径（相对配置文件目录）；设为空字符串 \"\" 则不记录",
    },
    Key {
        name: "catalog",
        kind: Kind::Str,
        help: "自定义域名池文件（默认用内置的）",
    },
    Key {
        name: "seeds",
        kind: Kind::Str,
        help: "自定义种子 IP 文件（默认用内置的）",
    },
    Key {
        name: "probe.timeout_ms",
        kind: Kind::Int,
        help: "单次测速超时（毫秒）",
    },
    Key {
        name: "probe.rounds",
        kind: Kind::Int,
        help: "每个候选 IP 测速几轮",
    },
    Key {
        name: "probe.concurrency",
        kind: Kind::Int,
        help: "测速时同时进行的连接数上限",
    },
    Key {
        name: "probe.interval_secs",
        kind: Kind::Int,
        help: "运行期间每隔多少秒重新测速（至少 60）",
    },
    Key {
        name: "probe.switch_percent",
        kind: Kind::Int,
        help: "新节点要比当前主节点快多少百分比才切换（防止来回切换）",
    },
    Key {
        name: "discovery.enabled",
        kind: Kind::Bool,
        help: "运行期间是否自动发现多地区节点（on / off）",
    },
    Key {
        name: "discovery.interval_secs",
        kind: Kind::Int,
        help: "每隔多少秒重新发现节点（至少 600）",
    },
];

/// 查配置项；不存在时报错并列出所有可用项。
pub fn key(name: &str) -> Result<&'static Key> {
    KEYS.iter().find(|k| k.name == name).with_context(|| {
        let names: Vec<_> = KEYS.iter().map(|k| k.name).collect();
        format!("未知配置项 {name:?}，可用：{}", names.join(", "))
    })
}

/// 读取生效配置中某项的值（含默认值），以便显示。
pub fn get(config: &Config, name: &str) -> Result<String> {
    let k = key(name)?;
    let path = |p: &Option<PathBuf>| {
        p.as_ref()
            .map_or_else(|| "（未设置）".to_owned(), |p| p.display().to_string())
    };
    Ok(match k.name {
        "port" => config.listen.port().to_string(),
        "listen" => config.listen.to_string(),
        "platforms" => config.platforms.join(","),
        "domain_log" => config
            .domain_log
            .as_ref()
            .map_or_else(|| "（不记录）".to_owned(), |p| p.display().to_string()),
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
        other => bail!("配置项 {other:?} 不支持读取"),
    })
}

/// 可编辑的配置文件。
pub struct ConfigFile {
    path: PathBuf,
    doc: DocumentMut,
}

impl ConfigFile {
    /// 打开配置文件；不存在时视为空文件（保存时创建）。
    pub fn open(path: &Path) -> Result<Self> {
        let doc = match std::fs::read_to_string(path) {
            Ok(text) => text
                .parse::<DocumentMut>()
                .with_context(|| format!("配置文件 {} 格式错误", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => DocumentMut::new(),
            Err(e) => {
                return Err(e).with_context(|| format!("无法读取 {}", path.display()));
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

    /// 文件内容对应的配置（未写的项取默认值）。
    pub fn config(&self) -> Result<Config> {
        Config::from_toml(&self.doc.to_string())
    }

    /// 设置一项。会校验整份配置，无效时不做任何修改。
    pub fn set(&mut self, name: &str, input: &str) -> Result<()> {
        let k = key(name)?;
        let input = input.trim();
        let (target, item) = match k.kind {
            Kind::Str => (k.name, value(input)),
            Kind::Addr => {
                let addr: SocketAddr = input
                    .parse()
                    .with_context(|| format!("{input:?} 不是有效的 IP:端口，例如 0.0.0.0:8080"))?;
                (k.name, value(addr.to_string()))
            }
            Kind::Int => {
                let n: u32 = input
                    .parse()
                    .with_context(|| format!("{input:?} 不是有效的非负整数"))?;
                (k.name, value(i64::from(n)))
            }
            Kind::Bool => {
                let b = match input.to_ascii_lowercase().as_str() {
                    "on" | "true" | "1" | "yes" => true,
                    "off" | "false" | "0" | "no" => false,
                    _ => bail!("{input:?} 不是有效的开关值，请用 on 或 off"),
                };
                (k.name, value(b))
            }
            Kind::List => {
                let mut arr = Array::new();
                for s in input.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    arr.push(s);
                }
                (k.name, value(arr))
            }
            Kind::Port => {
                let port: u16 = input
                    .parse()
                    .ok()
                    .filter(|&p| p != 0)
                    .with_context(|| format!("{input:?} 不是有效的端口（1-65535）"))?;
                let mut addr = self.config()?.listen;
                addr.set_port(port);
                ("listen", value(addr.to_string()))
            }
        };
        let backup = self.doc.clone();
        *self.slot(target) = item;
        if let Err(e) = self.config() {
            self.doc = backup;
            return Err(e.context(format!("{name} 设为 {input:?} 后配置无效")));
        }
        Ok(())
    }

    /// 删除一项（恢复默认值）。返回该项之前是否存在。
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

    /// 保存：先写临时文件再改名，避免写到一半损坏配置。
    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("无法创建目录 {}", dir.display()))?;
        }
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, self.doc.to_string())
            .with_context(|| format!("无法写入 {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path)
            .with_context(|| format!("无法写入 {}", self.path.display()))?;
        Ok(())
    }

    /// 取得某个键（支持一层表，如 `probe.rounds`）的可写位置，必要时创建表。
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
        let mut f = file("# 我的配置\nlisten = \"0.0.0.0:8080\" # 端口\n");
        f.set("port", "8888").unwrap();
        assert_eq!(f.config().unwrap().listen.port(), 8888);
        let text = f.to_string();
        assert!(text.contains("# 我的配置"), "{text}");
        assert!(text.contains("\"0.0.0.0:8888\""), "{text}");

        f.set("probe.rounds", "5").unwrap();
        f.set("discovery.enabled", "off").unwrap();
        assert!(!f.config().unwrap().discovery.enabled);
        assert!(f.set("discovery.enabled", "maybe").is_err());
        f.set("platforms", "switch, ").unwrap();
        let cfg = f.config().unwrap();
        assert_eq!(cfg.probe.rounds, 5);
        assert_eq!(cfg.platforms, ["switch"]);

        // 无效值：不修改
        let before = f.to_string();
        assert!(f.set("port", "0").is_err());
        assert!(f.set("port", "70000").is_err());
        assert!(f.set("listen", "localhost").is_err());
        assert!(f.set("probe.rounds", "0").is_err());
        assert!(f.set("probe.rounds", "-1").is_err());
        assert!(f.set("platforms", "").is_err());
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
        assert_eq!(get(&cfg, "domain_log").unwrap(), "（不记录）");
        assert_eq!(get(&cfg, "catalog").unwrap(), "（未设置）");
        assert!(get(&cfg, "nope").is_err());
        // 每个 KEYS 里的项都能读取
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
