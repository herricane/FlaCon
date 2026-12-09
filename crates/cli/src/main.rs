use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use flacon_core::config::Config;
use tracing_subscriber::EnvFilter;

/// FlaCon (Flash Console)：为主机下载挑选官方 CDN 的最优节点，经本地 HTTP 代理转发。
#[derive(Debug, Parser)]
#[command(name = "flacon", version, about)]
struct Cli {
    /// 日志详细程度：-v 为 debug，-vv 为 trace（设置 RUST_LOG 时以其为准）
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,

    /// 配置文件路径（TOML，参考 flacon.example.toml）；省略则用默认配置
    #[arg(short, long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// 启动本地代理（主机将 HTTP 代理指向本机）
    Run,
    /// 对候选节点测速并输出排名
    Probe,
    /// 通过 DNS（ECS）发现各地区的 CDN 边缘节点
    Discover,
    /// 查看运行中代理的状态与统计
    Status,
}

fn init_tracing(verbose: u8) {
    let level = match verbose {
        0 => "info",
        1 => "debug",
        _ => "trace",
    };
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("warn,flacon={level},flacon_core={level}")));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    init_tracing(cli.verbose);
    tracing::debug!(version = flacon_core::VERSION, "flacon 启动");

    let config = Config::load(cli.config.as_deref())?;
    let catalog = config.load_catalog()?;
    let seeds = config.load_seeds()?;
    let platforms = catalog.select(&config.platforms)?;
    tracing::debug!(
        platforms = ?config.platforms,
        groups = platforms.iter().map(|p| p.groups.len()).sum::<usize>(),
        seeds_generated = %seeds.generated,
        "配置已加载"
    );

    let name = match cli.command {
        Command::Run => "run",
        Command::Probe => "probe",
        Command::Discover => "discover",
        Command::Status => "status",
    };
    bail!("`{name}` 尚未实现（计划于阶段 1/2）")
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_subcommand_with_verbosity() {
        let cli = Cli::try_parse_from(["flacon", "-vv", "probe"]).unwrap();
        assert_eq!(cli.verbose, 2);
        assert!(matches!(cli.command, Command::Probe));
    }
}
