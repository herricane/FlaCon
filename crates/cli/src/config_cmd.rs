//! `flacon config`：查看和修改配置文件。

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
                    "（文件尚不存在，正在使用默认配置；执行 `flacon config set` 后会自动创建）"
                );
            }
        }
        ConfigCmd::Show => {
            let config = Config::load(path, explicit)?;
            let exists = if path.exists() {
                ""
            } else {
                "（尚不存在，使用默认配置）"
            };
            println!("配置文件：{}{exists}\n", path.display());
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
            println!("\n修改：flacon config set <项> <值>    恢复默认：flacon config unset <项>");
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
            println!("已保存：{key} = {}", config_file::get(&config, &key)?);
            println!("配置文件：{}", path.display());
            if matches!(key.as_str(), "port" | "listen") {
                println!(
                    "提示：Switch 上的代理端口也要改成 {}。",
                    config.listen.port()
                );
            }
        }
        ConfigCmd::Unset { key } => {
            let mut file = ConfigFile::open(path)?;
            if file.unset(&key)? {
                file.save()?;
                let config = Config::load(path, true)?;
                println!("已恢复默认：{key} = {}", config_file::get(&config, &key)?);
            } else {
                // 仍校验 key 合法（unset 内部已校验）；未设置过则无需改动
                println!("{key} 本来就是默认值，无需修改");
            }
        }
    }
    Ok(())
}
