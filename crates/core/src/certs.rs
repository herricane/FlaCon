//! Bundled CA certificates (PEM), used to verify CDN certificates issued by vendors' private CAs.

/// Nintendo's private root CA, which issues the Switch CDN certificates (*.hac.lp1.d4c.nintendo.net etc.).
/// SHA-256 fingerprint: 58:05:4C:AA:85:DA:74:B2:B9:F3:40:7B:17:BB:84:28:04:0E:46:A9:15:9A:1A:FB:9F:58:CA:DA:C2:76:42:C0
const NINTENDO_CLASS2_G3: &str = include_str!("../../../data/certs/nintendo-class2-g3.pem");

/// All bundled CAs as (name, PEM). The name is referenced by `tls_ca` in platforms.toml.
pub const BUILTIN: &[(&str, &str)] = &[("nintendo-class2-g3", NINTENDO_CLASS2_G3)];

/// Looks up a bundled CA's PEM by name.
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
