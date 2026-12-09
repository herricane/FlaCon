use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use flacon_core::config::Config;
use tracing_subscriber::EnvFilter;

mod config_cmd;
mod discover;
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

    /// 配置文件路径；省略则用默认位置（`flacon config path` 查看）
    #[arg(short, long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// 启动本地代理（主机将 HTTP 代理指向本机）
    Run(RunArgs),
    /// 对候选节点测速并输出排名
    Probe(ProbeArgs),
    /// 以各地区、各运营商的视角（DoH + ECS）发现 CDN 边缘节点
    Discover {
        /// 只查指定的组（可重复）
        #[arg(short, long = "group", value_name = "ID")]
        groups: Vec<String>,
        /// 把发现的节点写成种子文件（seeds.json 格式）
        #[arg(long, value_name = "FILE")]
        write_seeds: Option<PathBuf>,
    },
    /// 查看运行中代理的状态与统计（仅本机）
    Status {
        /// 输出原始 JSON
        #[arg(long)]
        json: bool,
        /// 代理端口（用 `run --port` 临时改过端口时需要指定）
        #[arg(short, long)]
        port: Option<u16>,
    },
    /// 查看或修改配置（无需手动编辑文件）
    #[command(subcommand)]
    Config(ConfigCmd),
}

#[derive(Debug, Args)]
struct RunArgs {
    /// 本次使用的监听端口（不写入配置；永久修改用 `flacon config set port <端口>`）
    #[arg(short, long, conflicts_with = "listen")]
    port: Option<u16>,
    /// 本次使用的监听地址，例如 0.0.0.0:8888（不写入配置）
    #[arg(short, long, value_name = "IP:PORT")]
    listen: Option<SocketAddr>,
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

#[derive(Debug, Subcommand)]
enum ConfigCmd {
    /// 显示所有配置项的当前值（含默认值）和配置文件位置
    Show,
    /// 显示配置文件路径
    Path,
    /// 读取一项，例如 `flacon config get port`
    Get { key: String },
    /// 修改一项并保存，例如 `flacon config set port 8888`
    Set { key: String, value: String },
    /// 删除一项，恢复默认值，例如 `flacon config unset port`
    Unset { key: String },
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

    // 显式指定的配置文件必须存在；默认位置没有文件时使用默认配置
    let explicit = cli.config.is_some();
    let config_path = cli.config.unwrap_or_else(Config::default_path);
    if let Command::Config(cmd) = cli.command {
        return config_cmd::run(&config_path, explicit, cmd);
    }
    let mut config = Config::load(&config_path, explicit)?;

    match cli.command {
        Command::Run(args) => {
            if let Some(port) = args.port {
                config.listen.set_port(port);
            }
            if let Some(listen) = args.listen {
                config.listen = listen;
            }
            run::run(config).await
        }
        Command::Probe(args) => probe::run(&config, &args.groups, args.top).await,
        Command::Discover {
            groups,
            write_seeds,
        } => discover::run(&config, &groups, write_seeds.as_deref()).await,
        Command::Status { json, port } => {
            if let Some(port) = port {
                config.listen.set_port(port);
            }
            status::run(&config, json).await
        }
        Command::Config(_) => unreachable!("已在上面处理"),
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

    #[test]
    fn parses_run_and_config() {
        let cli = Cli::try_parse_from(["flacon", "run", "--port", "8888"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Run(RunArgs {
                port: Some(8888),
                ..
            })
        ));
        assert!(Cli::try_parse_from(["flacon", "run", "-p", "1", "-l", "0.0.0.0:2"]).is_err());

        let cli = Cli::try_parse_from(["flacon", "config", "set", "domain_log", ""]).unwrap();
        let Command::Config(ConfigCmd::Set { key, value }) = cli.command else {
            panic!("应解析为 config set");
        };
        assert_eq!((key.as_str(), value.as_str()), ("domain_log", ""));
    }
}
