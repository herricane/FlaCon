//! 内置 CA 证书（PEM）。用于校验厂商私有 CA 签发的 CDN 证书。

/// 任天堂私有根 CA，Switch CDN（*.hac.lp1.d4c.nintendo.net 等）证书由其签发。
/// SHA-256 指纹：58:05:4C:AA:85:DA:74:B2:B9:F3:40:7B:17:BB:84:28:04:0E:46:A9:15:9A:1A:FB:9F:58:CA:DA:C2:76:42:C0
const NINTENDO_CLASS2_G3: &str = include_str!("../../../data/certs/nintendo-class2-g3.pem");

/// 所有内置 CA：(名称, PEM)。名称供 platforms.toml 的 `tls_ca` 字段引用。
pub const BUILTIN: &[(&str, &str)] = &[("nintendo-class2-g3", NINTENDO_CLASS2_G3)];

/// 按名称查内置 CA 的 PEM。
pub fn builtin_pem(name: &str) -> Option<&'static str> {
    BUILTIN
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, pem)| *pem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_certs_are_pem() {
        for (name, pem) in BUILTIN {
            assert!(pem.starts_with("-----BEGIN CERTIFICATE-----"), "{name}");
            assert!(
                pem.trim_end().ends_with("-----END CERTIFICATE-----"),
                "{name}"
            );
        }
        assert!(builtin_pem("nintendo-class2-g3").is_some());
        assert!(builtin_pem("nope").is_none());
    }
}
