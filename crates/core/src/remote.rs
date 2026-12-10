//! Remote configuration: the catalog (platforms.toml), the seeds and the CA certificates,
//! published as one bundle at <https://flacon.top/config/v1.json> whenever `data/` changes on
//! main. New domains (Switch 2 moving to another CDN, say) and fresh seeds reach installed apps
//! without a new release.
//!
//! The bundle is signed with the project's key (the same one the app updater uses) and verified
//! before use, so a tampered website cannot redirect downloads. Apps fetch it in the background and
//! cache it next to the config file; a session uses the cached copy when it starts. Anything
//! wrong with it (missing, bad signature, a format this version doesn't know) falls back to the
//! data built into the binary.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use rustls::pki_types::ServerName;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::catalog::Catalog;
use crate::certs;
use crate::seeds::Seeds;

const HOST: &str = "flacon.top";
const PATH: &str = "/config/v1.json";
/// The bundle format this version understands.
const SCHEMA: u32 = 1;
/// Public key (base64 of a minisign public key file), the same as the updater's in tauri.conf.json.
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDYwNjk1QjlCRjQ1MzIzMkMKUldRc0kxUDBtMXRwWUNXN0pVVmN6eHp3MU5YY05XV2NQS1A4TUZJanZQNmZEUk5MSWRtdko1SGUK";
/// Cache file names, next to the config file.
const CACHE: &str = "remote-config.json";
const CACHE_SIG: &str = "remote-config.json.sig";
/// Largest bundle accepted (it is about 50 KB).
const MAX_SIZE: u64 = 4 * 1024 * 1024;

#[derive(Deserialize)]
struct Bundle {
    schema: u32,
    /// When the bundle was made (RFC 3339, UTC); newer bundles replace older ones.
    generated: String,
    /// platforms.toml content.
    catalog: String,
    /// seeds.json content.
    seeds: serde_json::Value,
    /// CA name → PEM, for `tls_ca` names not bundled with this version.
    #[serde(default)]
    certs: BTreeMap<String, String>,
}

/// A verified remote configuration.
pub struct Remote {
    pub generated: String,
    pub catalog: Catalog,
    pub seeds: Seeds,
}

/// Verifies a bundle against the project's key. `sig` is the `.sig` file content (base64 of a
/// minisign signature, as `tauri signer sign` writes it).
fn verify(data: &[u8], sig: &str) -> Result<()> {
    let decode = |s: &str| -> Result<String> {
        let bytes = BASE64.decode(s.trim()).context("not base64")?;
        String::from_utf8(bytes).context("not UTF-8")
    };
    let key = minisign_verify::PublicKey::decode(&decode(PUBKEY)?)
        .map_err(|e| anyhow!("bad public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(&decode(sig)?)
        .map_err(|e| anyhow!("malformed signature: {e}"))?;
    key.verify(data, &sig, false)
        .map_err(|e| anyhow!("signature does not match: {e}"))
}

/// Verifies and parses a bundle. Its CAs are registered first, so the catalog may use them.
fn parse(data: &[u8], sig: &str) -> Result<Remote> {
    verify(data, sig)?;
    let bundle: Bundle = serde_json::from_slice(data).context("malformed bundle")?;
    if bundle.schema != SCHEMA {
        bail!(
            "bundle format {} is not supported by this version",
            bundle.schema
        );
    }
    for (name, pem) in &bundle.certs {
        certs::register(name, pem);
    }
    Ok(Remote {
        catalog: Catalog::from_toml(&bundle.catalog).context("remote catalog")?,
        seeds: Seeds::from_json(&bundle.seeds.to_string()).context("remote seeds")?,
        generated: bundle.generated,
    })
}

/// The cached remote configuration in `dir`, if there is a valid one.
pub fn load_cached(dir: &Path) -> Option<Remote> {
    let data = std::fs::read(dir.join(CACHE)).ok()?;
    let sig = std::fs::read_to_string(dir.join(CACHE_SIG)).ok()?;
    match parse(&data, &sig) {
        Ok(r) => Some(r),
        Err(e) => {
            tracing::warn!("ignoring the cached remote configuration: {e:#}");
            None
        }
    }
}

/// Fetches the remote configuration and caches it in `dir` if it is valid and newer than the
/// cached one. Returns the new bundle's date when the cache changed.
pub async fn refresh(dir: &Path, timeout: Duration) -> Result<Option<String>> {
    let fetch = async {
        let data = get(PATH).await?;
        let sig = String::from_utf8(get(&format!("{PATH}.sig")).await?)
            .context("signature is not text")?;
        Ok::<_, anyhow::Error>((data, sig))
    };
    let (data, sig) = tokio::time::timeout(timeout, fetch)
        .await
        .map_err(|_| anyhow!("timed out"))??;
    let fresh = parse(&data, &sig)?;
    if let Some(cached) = load_cached(dir)
        && cached.generated >= fresh.generated
    {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    // Signature first: a crash in between leaves a pair that fails verification, never a
    // half-written bundle that passes
    write_atomic(&dir.join(CACHE_SIG), sig.as_bytes())?;
    write_atomic(&dir.join(CACHE), &data)?;
    Ok(Some(fresh.generated))
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp: PathBuf = path.with_extension("tmp");
    std::fs::write(&tmp, data).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
}

/// GET https://flacon.top{path}, over the normal network (like any app download).
async fn get(path: &str) -> Result<Vec<u8>> {
    let tcp = TcpStream::connect((HOST, 443)).await?;
    tcp.set_nodelay(true).ok();
    let tls: Arc<rustls::ClientConfig> = crate::tls::client_config(None)?;
    let name = ServerName::try_from(HOST)?;
    let mut tls = TlsConnector::from(tls).connect(name, tcp).await?;
    // HTTP/1.0: no chunked encoding, the body ends when the connection closes
    let req = format!(
        "GET {path} HTTP/1.0\r\nHost: {HOST}\r\nUser-Agent: flacon/{}\r\nCache-Control: no-cache\r\n\r\n",
        crate::VERSION
    );
    tls.write_all(req.as_bytes()).await?;
    let mut resp = Vec::new();
    match tls.take(MAX_SIZE).read_to_end(&mut resp).await {
        Ok(_) => {}
        // Some servers close without close_notify
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof && !resp.is_empty() => {}
        Err(e) => return Err(e.into()),
    }
    let split = resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .context("incomplete HTTP response")?;
    let status = std::str::from_utf8(&resp[..split])
        .ok()
        .and_then(|h| h.lines().next())
        .unwrap_or("");
    if status.split_whitespace().nth(1) != Some("200") {
        bail!("{path}: unexpected HTTP status: {status}");
    }
    Ok(resp.split_off(split + 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_signatures() {
        assert!(verify(b"data", "not base64!").is_err());
        // A well-formed signature over other data
        let other = BASE64.encode(
            "untrusted comment: x\nRUQsI1P0m1tpYK8AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\ntrusted comment: x\nAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\n",
        );
        assert!(verify(b"data", &other).is_err());
    }

    #[test]
    fn public_key_decodes() {
        let key = String::from_utf8(BASE64.decode(PUBKEY).unwrap()).unwrap();
        minisign_verify::PublicKey::decode(&key).unwrap();
    }

    /// Run with FLACON_TEST_BUNDLE_DIR holding remote-config.json(.sig), signed with the real key.
    #[test]
    #[ignore = "needs a signed bundle in FLACON_TEST_BUNDLE_DIR"]
    fn verifies_a_signed_bundle() {
        let dir = PathBuf::from(std::env::var("FLACON_TEST_BUNDLE_DIR").unwrap());
        let r = load_cached(&dir).expect("the bundle verifies");
        assert!(r.catalog.platform("switch").is_some());
        assert!(!r.seeds.for_group("switch2-atum").is_empty());
        // One changed byte and it no longer verifies
        let mut data = std::fs::read(dir.join(CACHE)).unwrap();
        let sig = std::fs::read_to_string(dir.join(CACHE_SIG)).unwrap();
        let at = data.len() / 2;
        data[at] ^= 1;
        assert!(parse(&data, &sig).is_err());
    }

    #[test]
    fn missing_cache_is_none() {
        let dir = std::env::temp_dir().join(format!("flacon-remote-{}", std::process::id()));
        assert!(load_cached(&dir).is_none());
    }
}
