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

/// FlaCon (Flash Console): picks the best official CDN node for console downloads and routes them through a local HTTP proxy.
#[derive(Debug, Parser)]
#[command(name = "flacon", version, about)]
struct Cli {
    /// Log verbosity: -v for debug, -vv for trace (RUST_LOG takes precedence when set)
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,

    /// Config file path; defaults to the standard location (see `flacon config path`)
    #[arg(short, long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Start the local proxy (point the console's HTTP proxy at this machine)
    Run(RunArgs),
    /// Probe candidate nodes and print the ranking
    Probe(ProbeArgs),
    /// Discover CDN edge nodes as seen from many regions and ISPs (DoH + ECS)
    Discover {
        /// Only query this group (repeatable)
        #[arg(short, long = "group", value_name = "ID")]
        groups: Vec<String>,
        /// Write the discovered nodes as a seeds file (seeds.json format)
        #[arg(long, value_name = "FILE")]
        write_seeds: Option<PathBuf>,
    },
    /// Show status and statistics of the running proxy (local machine only)
    Status {
        /// Print raw JSON
        #[arg(long)]
        json: bool,
        /// Proxy port (needed if you started it with `run --port`)
        #[arg(short, long)]
        port: Option<u16>,
    },
    /// View or change settings (no need to edit the file by hand)
    #[command(subcommand)]
    Config(ConfigCmd),
}

#[derive(Debug, Args)]
struct RunArgs {
    /// Listen port for this run only (not saved; to change it permanently use `flacon config set port <PORT>`)
    #[arg(short, long, conflicts_with = "listen")]
    port: Option<u16>,
    /// Listen address for this run only, e.g. 0.0.0.0:8888 (not saved)
    #[arg(short, long, value_name = "IP:PORT")]
    listen: Option<SocketAddr>,
}

#[derive(Debug, Args)]
struct ProbeArgs {
    /// Only probe this group (repeatable); defaults to all groups of the enabled platforms
    #[arg(short, long = "group", value_name = "ID")]
    groups: Vec<String>,
    /// Number of top nodes to show per group
    #[arg(short = 'n', long, default_value_t = 10)]
    top: usize,
}

#[derive(Debug, Subcommand)]
enum ConfigCmd {
    /// Show every setting's current value (including defaults) and the config file location
    Show,
    /// Show the config file path
    Path,
    /// Read a setting, e.g. `flacon config get port`
    Get { key: String },
    /// Change a setting and save it, e.g. `flacon config set port 8888`
    Set { key: String, value: String },
    /// Remove a setting to restore its default, e.g. `flacon config unset port`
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
    tracing::debug!(version = flacon_core::VERSION, "flacon starting");

    // An explicitly given config file must exist; a missing file at the default location means defaults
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
        Command::Config(_) => unreachable!("handled above"),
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
            panic!("expected probe");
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
            panic!("expected config set");
        };
        assert_eq!((key.as_str(), value.as_str()), ("domain_log", ""));
    }
}
