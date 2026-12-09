//! `flacon config`: view and change the config file.

use std::path::Path;

use anyhow::Result;
use flacon_core::config::Config;
use flacon_core::config_file::{self, ConfigFile, KEYS};

use crate::ConfigCmd;

pub fn run(path: &Path, explicit: bool, cmd: ConfigCmd) -> Result<()> {
    match cmd {
        ConfigCmd::Path => {
            println!("{}", path.display());
            if !path.exists() {
                eprintln!(
                    "(file does not exist yet; using defaults. `flacon config set` will create it)"
                );
            }
        }
        ConfigCmd::Show => {
            let config = Config::load(path, explicit)?;
            let exists = if path.exists() {
                ""
            } else {
                " (does not exist yet; using defaults)"
            };
            println!("Config file: {}{exists}\n", path.display());
            let width = KEYS.iter().map(|k| k.name.len()).max().unwrap_or(0);
            for k in KEYS {
                println!(
                    "  {:<width$}  {}\n  {:<width$}  └ {}",
                    k.name,
                    config_file::get(&config, k.name)?,
                    "",
                    k.help
                );
            }
            println!(
                "\nChange: flacon config set <KEY> <VALUE>    Restore default: flacon config unset <KEY>"
            );
        }
        ConfigCmd::Get { key } => {
            let config = Config::load(path, explicit)?;
            println!("{}", config_file::get(&config, &key)?);
        }
        ConfigCmd::Set { key, value } => {
            let mut file = ConfigFile::open(path)?;
            file.set(&key, &value)?;
            file.save()?;
            let config = Config::load(path, true)?;
            println!("Saved: {key} = {}", config_file::get(&config, &key)?);
            println!("Config file: {}", path.display());
            if matches!(key.as_str(), "port" | "listen") {
                println!(
                    "Note: change the proxy port on your console to {} as well.",
                    config.listen.port()
                );
            }
        }
        ConfigCmd::Unset { key } => {
            let mut file = ConfigFile::open(path)?;
            if file.unset(&key)? {
                file.save()?;
                let config = Config::load(path, true)?;
                println!(
                    "Restored default: {key} = {}",
                    config_file::get(&config, &key)?
                );
            } else {
                // The key is still validated (unset does that); nothing to change if it was never set
                println!("{key} is already at its default; nothing to change");
            }
        }
    }
    Ok(())
}
