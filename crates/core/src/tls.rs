//! TLS client configuration, used to verify candidate nodes' certificates while probing.
//!
//! The proxy itself never terminates TLS (CONNECT tunnels are passed through as-is); only probing uses this.

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use rustls::ClientConfig;
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;

use crate::certs;

/// Builds the TLS client configuration for a group.
///
/// When `tls_ca` names a bundled CA, only that CA is trusted (e.g. Nintendo's private CA for
/// Switch); when it is None, the public roots (webpki-roots) are trusted. Hostnames are always verified.
pub fn client_config(tls_ca: Option<&str>) -> Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    match tls_ca {
        Some(name) => {
            let pem =
                certs::builtin_pem(name).with_context(|| format!("unknown bundled CA {name:?}"))?;
            let mut added = 0;
            for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
                let cert = cert.with_context(|| format!("failed to parse bundled CA {name:?}"))?;
                roots.add(cert).with_context(|| {
                    format!("bundled CA {name:?} cannot be used as a trust anchor")
                })?;
                added += 1;
            }
            if added == 0 {
                bail!("bundled CA {name:?} contains no certificate");
            }
        }
        None => roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
    }
    // Since rustls 0.23.48 the ring provider is deprecated for lacking post-quantum key
    // exchange, nudging users towards aws-lc-rs. Probing only verifies certificates and times
    // handshakes; no sensitive data is sent, so post-quantum key exchange buys nothing here.
    // aws-lc-rs needs a C toolchain, is larger and makes cross-compiling for Android harder,
    // so we stay on ring. Re-evaluate when upgrading to rustls 0.24.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .context("failed to configure TLS protocol versions")?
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
