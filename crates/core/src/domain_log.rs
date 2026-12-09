//! 域名发现日志：把经过代理的每个新域名追加写入文件，用于实测补全域名池。
//!
//! 格式：每行 `UTC 时间<TAB>域名<TAB>所属组（未命中为 -）`。同一次运行内每个域名只记一次。

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

pub struct DomainLog {
    path: PathBuf,
    inner: Mutex<(File, HashSet<String>)>,
}

impl DomainLog {
    pub fn open(path: &Path) -> Result<Self> {
        // 转成绝对路径，启动时打印出来用户才知道文件在哪
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("无法打开域名日志 {}", path.display()))?;
        Ok(Self {
            path,
            inner: Mutex::new((file, HashSet::new())),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 记录一个域名；本次运行已记录过则忽略。写失败只记日志，不影响代理。
    pub fn record(&self, domain: &str, group: Option<&str>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (file, seen) = &mut *guard;
        if !seen.insert(domain.to_owned()) {
            return;
        }
        let line = format!("{}\t{}\t{}\n", utc_now(), domain, group.unwrap_or("-"));
        if let Err(e) = file.write_all(line.as_bytes()) {
            tracing::warn!(path = %self.path.display(), "写域名日志失败：{e}");
        }
    }
}

/// 当前 UTC 时间，RFC 3339 格式（精确到秒）。
pub fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format_utc(secs)
}

fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant 的 civil_from_days 算法
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_format() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_utc(1_796_780_661), "2026-12-09T01:44:21Z");
    }

    #[test]
    fn records_each_domain_once() {
        let path = std::env::temp_dir().join(format!("flacon-domains-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let log = DomainLog::open(&path).unwrap();
        log.record("a.com", Some("g"));
        log.record("b.com", None);
        log.record("a.com", Some("g"));
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("\ta.com\tg"));
        assert!(lines[1].ends_with("\tb.com\t-"));
        std::fs::remove_file(&path).unwrap();
    }
}
