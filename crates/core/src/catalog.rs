//! 域名池（platforms.toml）：平台 → 加速组 → 域名。

use std::collections::HashSet;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::certs;
use crate::matcher::{Matcher, Pattern};

/// 内置域名池，编译进二进制。
const BUILTIN: &str = include_str!("../../../data/platforms.toml");

/// 组内节点使用的协议。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    #[default]
    Https,
    Http,
}

impl Scheme {
    pub fn default_port(self) -> u16 {
        match self {
            Scheme::Https => 443,
            Scheme::Http => 80,
        }
    }
}

/// 加速组：共用同一 CDN 边缘集群的一组域名。
#[derive(Debug, Clone)]
pub struct Group {
    pub id: String,
    pub description: String,
    pub domains: Vec<Pattern>,
    /// 测速/校验时用作 SNI 与 Host 的域名。
    pub probe_host: String,
    pub scheme: Scheme,
    /// 内置 CA 名（见 [`certs::BUILTIN`]）；None 表示用公共根证书。
    pub tls_ca: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Platform {
    pub id: String,
    pub name: String,
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub platforms: Vec<Platform>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCatalog {
    platforms: Vec<RawPlatform>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlatform {
    id: String,
    name: String,
    groups: Vec<RawGroup>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGroup {
    id: String,
    #[serde(default)]
    description: String,
    domains: Vec<String>,
    probe_host: Option<String>,
    #[serde(default)]
    scheme: Scheme,
    tls_ca: Option<String>,
}

impl Catalog {
    /// 内置域名池。
    pub fn builtin() -> Result<Self> {
        Self::from_toml(BUILTIN).context("内置 platforms.toml 无效")
    }

    /// 解析并校验 platforms.toml 内容。
    pub fn from_toml(text: &str) -> Result<Self> {
        let raw: RawCatalog = toml::from_str(text).context("platforms.toml 格式错误")?;
        let mut platform_ids = HashSet::new();
        let mut group_ids = HashSet::new();
        let mut platforms = Vec::with_capacity(raw.platforms.len());
        for p in raw.platforms {
            if !platform_ids.insert(p.id.clone()) {
                bail!("平台 ID 重复：{:?}", p.id);
            }
            let mut groups = Vec::with_capacity(p.groups.len());
            for g in p.groups {
                if !group_ids.insert(g.id.clone()) {
                    bail!("组 ID 重复：{:?}", g.id);
                }
                groups.push(Group::from_raw(g)?);
            }
            platforms.push(Platform {
                id: p.id,
                name: p.name,
                groups,
            });
        }
        let catalog = Catalog { platforms };
        // 跨组的域名冲突检查
        catalog.matcher_for(catalog.platforms.iter())?;
        Ok(catalog)
    }

    pub fn platform(&self, id: &str) -> Option<&Platform> {
        self.platforms.iter().find(|p| p.id == id)
    }

    /// 按启用的平台 ID 取出平台；有未知 ID 时报错。
    pub fn select(&self, ids: &[String]) -> Result<Vec<&Platform>> {
        ids.iter()
            .map(|id| {
                self.platform(id).with_context(|| {
                    let known: Vec<_> = self.platforms.iter().map(|p| p.id.as_str()).collect();
                    format!("未知平台 {id:?}，可选：{}", known.join(", "))
                })
            })
            .collect()
    }

    /// 为指定平台构建域名匹配器。
    pub fn matcher_for<'a>(
        &self,
        platforms: impl IntoIterator<Item = &'a Platform>,
    ) -> Result<Matcher> {
        let rules: Vec<_> = platforms
            .into_iter()
            .flat_map(|p| &p.groups)
            .flat_map(|g| g.domains.iter().map(move |d| (d, g.id.as_str())))
            .collect();
        Matcher::new(rules)
    }
}

impl Group {
    fn from_raw(g: RawGroup) -> Result<Self> {
        let ctx = || format!("组 {:?}", g.id);
        if g.domains.is_empty() {
            bail!("{}：domains 不能为空", ctx());
        }
        let domains = g
            .domains
            .iter()
            .map(|d| Pattern::parse(d))
            .collect::<Result<Vec<_>>>()
            .with_context(ctx)?;
        let probe_host = match &g.probe_host {
            Some(h) => match Pattern::parse(h).with_context(ctx)? {
                Pattern::Exact(h) => h,
                Pattern::Subdomains(_) => bail!("{}：probe_host 不能是通配域名", ctx()),
            },
            None => domains
                .iter()
                .find_map(|d| match d {
                    Pattern::Exact(h) => Some(h.clone()),
                    Pattern::Subdomains(_) => None,
                })
                .with_context(|| format!("{}：domains 全是通配域名，需指定 probe_host", ctx()))?,
        };
        if let Some(ca) = &g.tls_ca {
            if g.scheme == Scheme::Http {
                bail!("{}：http 组不能设置 tls_ca", ctx());
            }
            if certs::builtin_pem(ca).is_none() {
                bail!("{}：未知的内置 CA {ca:?}", ctx());
            }
        }
        Ok(Group {
            id: g.id,
            description: g.description,
            domains,
            probe_host,
            scheme: g.scheme,
            tls_ca: g.tls_ca,
        })
    }

    pub fn port(&self) -> u16 {
        self.scheme.default_port()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_is_valid() {
        let c = Catalog::builtin().unwrap();
        let switch = c.platform("switch").unwrap();
        assert!(!switch.groups.is_empty());
        let m = c
            .matcher_for(c.select(&["switch".into()]).unwrap())
            .unwrap();
        assert_eq!(
            m.lookup("atum.hac.lp1.d4c.nintendo.net"),
            Some("switch-atum")
        );
        assert_eq!(m.lookup("www.nintendo.com"), None);
        for g in &switch.groups {
            assert_eq!(g.tls_ca.as_deref(), Some("nintendo-class2-g3"));
            assert_eq!(g.port(), 443);
        }
    }

    #[test]
    fn unknown_platform_is_error() {
        let c = Catalog::builtin().unwrap();
        assert!(c.select(&["xbox".into()]).is_err());
    }

    fn parse(groups: &str) -> Result<Catalog> {
        Catalog::from_toml(&format!(
            "[[platforms]]\nid = \"p\"\nname = \"P\"\n{groups}"
        ))
    }

    #[test]
    fn probe_host_defaults_to_first_exact() {
        let c = parse("[[platforms.groups]]\nid = \"g\"\ndomains = [\"*.x.com\", \"a.x.com\"]\n")
            .unwrap();
        assert_eq!(c.platforms[0].groups[0].probe_host, "a.x.com");
    }

    #[test]
    fn invalid_groups_are_rejected() {
        let cases = [
            // 全是通配又没有 probe_host
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"*.x.com\"]\n",
            // 空 domains
            "[[platforms.groups]]\nid = \"g\"\ndomains = []\n",
            // 未知 CA
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\ntls_ca = \"nope\"\n",
            // http + tls_ca
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\nscheme = \"http\"\ntls_ca = \"nintendo-class2-g3\"\n",
            // 组 ID 重复
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\n[[platforms.groups]]\nid = \"g\"\ndomains = [\"b.com\"]\n",
            // 域名跨组重复
            "[[platforms.groups]]\nid = \"g1\"\ndomains = [\"a.com\"]\n[[platforms.groups]]\nid = \"g2\"\ndomains = [\"a.com\"]\n",
            // 未知字段
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\nfoo = 1\n",
        ];
        for case in cases {
            assert!(parse(case).is_err(), "应当报错：\n{case}");
        }
    }
}
