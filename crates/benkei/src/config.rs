//! ~/.config/benkei/config.toml and file locations.

use std::path::PathBuf;

use serde::Deserialize;

const DEFAULT_CONFIG: &str = r#"# Benkei の設定。変更後は `benkei reload` で反映されます。

# 起動時に薙刀式を有効にする
enabled = true

# 対象キーボード名（部分一致）。空なら全キーボード
# （接続済みキーボードの除外は `systemctl --user restart benkei` で反映されます）
include = []
# 対象外キーボード名（部分一致）
exclude = []

# 変換テーブル。~/.config/benkei/naginata.yaml があればそれを使い、
# なければ同梱のテーブルを使います。
# table = "/path/to/naginata.yaml"
"#;

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub table: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Config { enabled: true, include: Vec::new(), exclude: Vec::new(), table: None }
    }
}

pub fn xdg_config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".config"))
}

pub fn config_dir() -> PathBuf {
    xdg_config_home().join("benkei")
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

pub fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe_uid())));
    dir.join("benkei.sock")
}

fn unsafe_uid() -> u32 {
    // getuid never fails; read it from /proc to avoid a libc dependency.
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|u| u.parse().ok())
        })
        .unwrap_or(0)
}

impl Config {
    /// Loads the config, writing a commented default on first run.
    pub fn load() -> Result<Config, String> {
        let path = config_dir().join("config.toml");
        if !path.exists() {
            let _ = std::fs::create_dir_all(config_dir());
            let _ = std::fs::write(&path, DEFAULT_CONFIG);
            return Ok(Config::default());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Loads the conversion table: config `table`, else the user's
    /// naginata.yaml, else the bundled one.
    pub fn load_table(&self) -> Result<(engine::Table, String), String> {
        let user = config_dir().join("naginata.yaml");
        let path = self.table.clone().or_else(|| user.exists().then_some(user));
        match path {
            Some(p) => {
                let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                let table = engine::Table::from_yaml(&text).map_err(|e| format!("{}: {e}", p.display()))?;
                Ok((table, p.display().to_string()))
            }
            None => {
                let table = engine::Table::from_yaml(engine::DEFAULT_TABLE).map_err(|e| e.to_string())?;
                Ok((table, "built-in".into()))
            }
        }
    }

    pub fn wants_device(&self, name: &str) -> bool {
        (self.include.is_empty() || self.include.iter().any(|p| name.contains(p.as_str())))
            && !self.exclude.iter().any(|p| name.contains(p.as_str()))
    }
}
