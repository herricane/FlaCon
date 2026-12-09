//! TLS 客户端配置：用于测速时校验候选节点的证书。
//!
//! 代理本身不终止 TLS（CONNECT 隧道原样透传），只有测速会用到这里。

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use rustls::ClientConfig;
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;

use crate::certs;

/// 为一个加速组构建 TLS 客户端配置。
///
/// `tls_ca` 为内置 CA 名时只信任该 CA（例如 Switch 的任天堂私有 CA）；
/// 为 None 时信任公共根证书（webpki-roots）。主机名始终照常校验。
pub fn client_config(tls_ca: Option<&str>) -> Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    match tls_ca {
        Some(name) => {
            let pem =
                certs::builtin_pem(name).with_context(|| format!("未知的内置 CA {name:?}"))?;
            let mut added = 0;
            for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
                let cert = cert.with_context(|| format!("内置 CA {name:?} 解析失败"))?;
                roots
                    .add(cert)
                    .with_context(|| format!("内置 CA {name:?} 无法作为信任根"))?;
                added += 1;
            }
            if added == 0 {
                bail!("内置 CA {name:?} 中没有证书");
            }
        }
        None => roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
    }
    // rustls 0.23.48 起 ring 后端因"不支持后量子算法"被标为弃用，意在引导改用 aws-lc-rs。
    // 测速只需校验证书、测握手耗时，不传输敏感数据，后量子密钥交换没有意义；
    // 而 aws-lc-rs 需要 C 工具链、体积更大、交叉编译 Android 更麻烦，所以继续用 ring。
    // 升级到 rustls 0.24 时重新评估。
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .context("TLS 协议版本配置失败")?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_configs() {
        client_config(None).unwrap();
        for (name, _) in certs::BUILTIN {
            client_config(Some(name)).unwrap();
        }
        assert!(client_config(Some("nope")).is_err());
    }
}
