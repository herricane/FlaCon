use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand};
use flacon_core::config::Config;
use tracing_subscriber::EnvFilter;

mod fmt;
mod probe;
mod run;
mod status;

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
    Probe(ProbeArgs),
    /// 通过 DNS（ECS）发现各地区的 CDN 边缘节点
    Discover,
    /// 查看运行中代理的状态与统计（仅本机）
    Status {
        /// 输出原始 JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Args)]
struct ProbeArgs {
    /// 只测指定的组（可重复）；省略则测所有启用平台的组
    #[arg(short, long = "group", value_name = "ID")]
    groups: Vec<String>,
    /// 每组显示前几名
    #[arg(short = 'n', long, default_value_t = 10)]
    top: usize,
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

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    init_tracing(cli.verbose);
    tracing::debug!(version = flacon_core::VERSION, "flacon 启动");

    let config = Config::load(cli.config.as_deref())?;
    match cli.command {
        Command::Probe(args) => probe::run(&config, &args.groups, args.top).await,
        Command::Run => run::run(config).await,
        Command::Discover => bail!("`discover` 尚未实现（阶段 2）"),
        Command::Status { json } => status::run(&config, json).await,
    }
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
        let cli = Cli::try_parse_from(["flacon", "-vv", "probe", "-g", "switch-atum", "-n", "3"])
            .unwrap();
        assert_eq!(cli.verbose, 2);
        let Command::Probe(args) = cli.command else {
            panic!("应解析为 probe");
        };
        assert_eq!(args.groups, ["switch-atum"]);
        assert_eq!(args.top, 3);
    }
}
