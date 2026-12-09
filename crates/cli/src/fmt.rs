//! 输出格式化小工具。

/// 字节数 → 人类可读（1024 进制）。
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// 速率（字节/秒）→ 人类可读，同时给出 Mbps 方便和宽带对比。
pub fn rate(bytes_per_sec: f64) -> String {
    format!(
        "{}/s（{:.1} Mbps）",
        bytes(bytes_per_sec as u64),
        bytes_per_sec * 8.0 / 1_000_000.0
    )
}

/// 秒数 → "1h02m03s"。
pub fn duration(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if h > 0 {
        format!("{h}h{m:02}m{s:02}s")
    } else if m > 0 {
        format!("{m}m{s:02}s")
    } else {
        format!("{s}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(duration(5), "5s");
        assert_eq!(duration(65), "1m05s");
        assert_eq!(duration(3723), "1h02m03s");
        assert_eq!(rate(1_250_000.0), "1.2 MB/s（10.0 Mbps）");
    }
}
