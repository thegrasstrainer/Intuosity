//! Intuosity's own settings: what each key display shows. These are never written to KDE.
//! Stored in `$XDG_CONFIG_HOME/intuosity/config.toml`, e.g.
//!   [keys]
//!   1 = "shortcut"          # show the KDE shortcut (default)
//!   2 = { text = "Undo" }
//!   3 = { icon = "brush.png" }   # relative to the config directory
//!   4 = "blank"

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::{env, fs, io};

/// What one key display shows. Text and icon can't both be set, because this is one choice.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Label {
    #[default]
    Shortcut,
    Blank,
    Text(String),
    Icon(PathBuf),
}

#[derive(Deserialize, Serialize, Default, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// "1".."8" = keys from top to bottom
    #[serde(default)]
    keys: BTreeMap<String, Label>,
}

/// `$XDG_CONFIG_HOME`, or `$HOME/.config`.
pub fn xdg_config() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
}

pub fn dir() -> PathBuf {
    xdg_config().join("intuosity")
}

pub fn path() -> PathBuf {
    dir().join("config.toml")
}

impl Config {
    /// The saved settings, or defaults if there is no file yet.
    pub fn load() -> Result<Config, String> {
        match fs::read_to_string(path()) {
            Ok(text) => Self::parse(&text).map_err(|e| format!("{}: {e}", path().display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("{}: {e}", path().display())),
        }
    }

    fn parse(text: &str) -> Result<Config, String> {
        let c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        match c.keys.keys().find(|k| !k.parse::<u8>().is_ok_and(|n| (1..=8).contains(&n))) {
            Some(bad) => Err(format!("unknown key {bad:?} (keys are 1-8)")),
            None => Ok(c),
        }
    }

    pub fn label(&self, key: u8) -> Label {
        self.keys.get(&key.to_string()).cloned().unwrap_or_default()
    }

    pub fn set(&mut self, key: u8, label: Label) {
        self.keys.insert(key.to_string(), label);
    }

    pub fn save(&self) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir()).and_then(|_| fs::write(path(), text)).map_err(|e| format!("{}: {e}", path().display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_label_kind() {
        let c = Config::parse("[keys]\n1 = \"shortcut\"\n2 = { text = \"Undo\" }\n3 = { icon = \"brush.png\" }\n4 = \"blank\"\n").unwrap();
        assert_eq!(c.label(1), Label::Shortcut);
        assert_eq!(c.label(2), Label::Text("Undo".into()));
        assert_eq!(c.label(3), Label::Icon("brush.png".into()));
        assert_eq!(c.label(4), Label::Blank);
        assert_eq!(c.label(5), Label::Shortcut, "unset keys show the shortcut");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Config::parse("[keys]\n9 = \"blank\"\n").is_err());
        assert!(Config::parse("[keys]\n1 = { text = \"A\", icon = \"a.png\" }\n").is_err(), "text and icon together");
        assert!(Config::parse("[keys]\n1 = \"sparkles\"\n").is_err());
    }

    #[test]
    fn save_format_round_trips() {
        let mut c = Config::default();
        c.set(2, Label::Text("Undo".into()));
        c.set(3, Label::Icon("brush.png".into()));
        c.set(4, Label::Blank);
        assert_eq!(Config::parse(&toml::to_string(&c).unwrap()).unwrap(), c);
    }
}
