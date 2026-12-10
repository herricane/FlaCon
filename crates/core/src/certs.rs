//! Bundled CA certificates (PEM), used to verify CDN certificates issued by vendors' private CAs.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Nintendo's private root CA, which issues the Switch CDN certificates (*.hac.lp1.d4c.nintendo.net etc.).
/// SHA-256 fingerprint: 58:05:4C:AA:85:DA:74:B2:B9:F3:40:7B:17:BB:84:28:04:0E:46:A9:15:9A:1A:FB:9F:58:CA:DA:C2:76:42:C0
const NINTENDO_CLASS2_G3: &str = include_str!("../../../data/certs/nintendo-class2-g3.pem");

/// Nintendo's newer private root CA, which issues the Switch 2 CDN certificates
/// (*.p01.lp1.d4c.srv.nintendo.net, through "Nintendo Server CA G4 v1"). Taken from the chain the CDN
/// sends, identical on nodes of several Akamai clusters (2026-12-09).
/// SHA-256 fingerprint: D7:FE:30:F4:B4:AA:D6:AD:6C:18:4E:07:EE:BE:95:9E:A2:7B:6E:BF:04:40:EB:6A:51:B3:D3:34:63:9D:31:94
const NINTENDO_ROOT_G4: &str = include_str!("../../../data/certs/nintendo-root-g4.pem");

/// All bundled CAs as (name, PEM). The name is referenced by `tls_ca` in platforms.toml.
pub const BUILTIN: &[(&str, &str)] = &[
    ("nintendo-class2-g3", NINTENDO_CLASS2_G3),
    ("nintendo-root-g4", NINTENDO_ROOT_G4),
];

/// Looks up a bundled CA's PEM by name.
pub fn builtin_pem(name: &str) -> Option<&'static str> {
    BUILTIN
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, pem)| *pem)
}

/// CAs delivered by the signed remote configuration (see [`crate::remote`]), by name.
static EXTRA: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());

/// Makes a CA from the remote configuration available under `name`. A bundled CA of the same
/// name keeps precedence.
pub fn register(name: &str, pem: &str) {
    EXTRA
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(name.to_owned(), pem.to_owned());
}

/// Looks up a CA's PEM by name: bundled first, then ones from the remote configuration.
pub fn pem(name: &str) -> Option<Cow<'static, str>> {
    builtin_pem(name).map(Cow::Borrowed).or_else(|| {
        EXTRA
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned()
            .map(Cow::Owned)
    })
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
        assert!(builtin_pem("nintendo-root-g4").is_some());
        assert!(builtin_pem("nope").is_none());
    }
}
