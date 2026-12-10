use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use flacon_core::config::Config;
use flacon_core::config_file::split_list;
use flacon_core::netenv::{self, NetEnv};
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

    /// Defaults to `run` (so double-clicking the program starts the proxy)
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Start the local proxy (point the console's HTTP proxy at this machine)
    Run(RunArgs),
    /// Probe candidate nodes and print the ranking
    Probe(ProbeArgs),
    /// Discover CDN edge nodes as seen from many regions and ISPs (DoH + ECS)
    Discover {
        #[command(flatten)]
        platform: PlatformArg,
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

/// Platform selection shared by run / probe / discover.
#[derive(Debug, Default, Args)]
struct PlatformArg {
    /// Platform to accelerate for this run: switch, or all (comma-separated for several).
    /// Defaults to the `platforms` setting (switch unless changed with `flacon config set platforms`)
    #[arg(value_name = "PLATFORM")]
    platform: Option<String>,
}

impl PlatformArg {
    fn apply(&self, config: &mut Config) {
        if let Some(p) = &self.platform {
            config.platforms = split_list(p);
        }
    }
}

#[derive(Debug, Default, Args)]
struct RunArgs {
    #[command(flatten)]
    platform: PlatformArg,
    /// Listen port for this run only (not saved; to change it permanently use `flacon config set port <PORT>`)
    #[arg(short, long, conflicts_with = "listen")]
    port: Option<u16>,
    /// Listen address for this run only, e.g. 0.0.0.0:8888 (not saved)
    #[arg(short, long, value_name = "IP:PORT")]
    listen: Option<SocketAddr>,
}

#[derive(Debug, Args)]
struct ProbeArgs {
    #[command(flatten)]
    platform: PlatformArg,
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

/// Network environment detected at startup (for the `run` banner).
static NET: std::sync::OnceLock<NetEnv> = std::sync::OnceLock::new();

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    init_tracing(cli.verbose);
    tracing::debug!(version = flacon_core::VERSION, "flacon starting");

    // No subcommand usually means the program was double-clicked: on error, keep the window
    // open so the message can be read instead of the console closing immediately
    let double_clicked = cli.command.is_none();
    let result = dispatch(cli).await;
    if let Err(e) = &result
        && double_clicked
    {
        eprintln!("Error: {e:?}");
        eprintln!("\nPress Enter to exit…");
        let _ = std::io::stdin().read_line(&mut String::new());
        std::process::exit(1);
    }
    result
}

async fn dispatch(cli: Cli) -> Result<()> {
    // An explicitly given config file must exist; a missing file at the default location means defaults
    let explicit = cli.config.is_some();
    let config_path = cli.config.unwrap_or_else(Config::default_path);
    let command = cli
        .command
        .unwrap_or_else(|| Command::Run(RunArgs::default()));
    if let Command::Config(cmd) = command {
        return config_cmd::run(&config_path, explicit, cmd);
    }
    let mut config = Config::load(&config_path, explicit)?;

    // Coexisting with proxy software: detect TUN mode before any network activity
    if matches!(
        command,
        Command::Run(_) | Command::Probe(_) | Command::Discover { .. }
    ) {
        let net = netenv::detect(&config.network);
        tracing::debug!(lan = ?net.lan, tunneled = ?net.tunneled, bypass = ?net.bypass.as_ref().map(|i| &i.name), "network environment");
        netenv::install(&net);
        if let Some(msg) = run::describe_net(&net) {
            tracing::info!("{msg}");
        }
        if let Command::Run(_) = command {
            NET.set(net).ok();
        }
    }

    match command {
        Command::Run(args) => {
            refresh_remote(&config).await;
            args.platform.apply(&mut config);
            if let Some(port) = args.port {
                config.listen.set_port(port);
            }
            if let Some(listen) = args.listen {
                config.listen = listen;
            }
            run::run(config, NET.get().cloned().unwrap_or_default()).await
        }
        Command::Probe(args) => {
            args.platform.apply(&mut config);
            probe::run(&config, &args.groups, args.top).await
        }
        Command::Discover {
            platform,
            groups,
            write_seeds,
        } => {
            // Discovery writes seeds for the catalog in data/, so it never uses the remote copy
            config.remote_config = false;
            platform.apply(&mut config);
            discover::run(&config, &groups, write_seeds.as_deref()).await
        }
        Command::Status { json, port } => {
            if let Some(port) = port {
                config.listen.set_port(port);
            }
            status::run(&config, json).await
        }
        Command::Config(_) => unreachable!("handled above"),
    }
}

/// Fetches the remote configuration (catalog, seeds) before accelerating, briefly: a slow or
/// unreachable website just means the cached or built-in data is used.
async fn refresh_remote(config: &Config) {
    let Some(dir) = config.dir.as_deref().filter(|_| config.remote_config) else {
        return;
    };
    match flacon_core::remote::refresh(dir, std::time::Duration::from_secs(5)).await {
        Ok(Some(generated)) => tracing::info!(%generated, "updated the remote configuration"),
        Ok(None) => tracing::debug!("the remote configuration is up to date"),
        Err(e) => tracing::debug!("could not fetch the remote configuration: {e:#}"),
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
        let Command::Probe(args) = cli.command.unwrap() else {
            panic!("expected probe");
        };
        assert_eq!(args.groups, ["switch-atum"]);
        assert_eq!(args.top, 3);
    }

    #[test]
    fn no_subcommand_means_run() {
        assert!(Cli::try_parse_from(["flacon"]).unwrap().command.is_none());
        assert!(
            Cli::try_parse_from(["flacon", "-v"])
                .unwrap()
                .command
                .is_none()
        );
    }

    #[test]
    fn parses_platform_argument() {
        let mut config = Config::default();
        let cli = Cli::try_parse_from(["flacon", "run", "All", "-p", "8888"]).unwrap();
        let Command::Run(args) = cli.command.unwrap() else {
            panic!("expected run");
        };
        args.platform.apply(&mut config);
        assert_eq!(config.platforms, ["all"]);
        assert_eq!(args.port, Some(8888));

        let cli = Cli::try_parse_from(["flacon", "probe", "switch", "-g", "switch-sun"]).unwrap();
        let Command::Probe(args) = cli.command.unwrap() else {
            panic!("expected probe");
        };
        assert_eq!(args.platform.platform.as_deref(), Some("switch"));

        // Without an argument the setting is kept
        let cli = Cli::try_parse_from(["flacon", "run"]).unwrap();
        let Command::Run(args) = cli.command.unwrap() else {
            panic!("expected run");
        };
        args.platform.apply(&mut config);
        assert_eq!(config.platforms, ["all"]);
    }

    #[test]
    fn parses_run_and_config() {
        let cli = Cli::try_parse_from(["flacon", "run", "--port", "8888"]).unwrap();
        assert!(matches!(
            cli.command.unwrap(),
            Command::Run(RunArgs {
                port: Some(8888),
                ..
            })
        ));
        assert!(Cli::try_parse_from(["flacon", "run", "-p", "1", "-l", "0.0.0.0:2"]).is_err());

        let cli = Cli::try_parse_from(["flacon", "config", "set", "domain_log", ""]).unwrap();
        let Command::Config(ConfigCmd::Set { key, value }) = cli.command.unwrap() else {
            panic!("expected config set");
        };
        assert_eq!((key.as_str(), value.as_str()), ("domain_log", ""));
    }
}
