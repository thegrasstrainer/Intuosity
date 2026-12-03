//! Reads the KDE Plasma "Pad" settings (System Settings → Drawing Tablet → Pad).
//! KWin stores them in `kcminputrc`:
//!   [ButtonRebinds][Tablet][<pad name>]            1=Key,Ctrl+Z
//!   [ButtonRebinds][TabletRing][<pad name>][<mode>] 0=AxisKey,[,],120
//! Only these groups are read. Everything else in the file is ignored.

use std::path::PathBuf;
use std::{env, fs, io};

pub struct Binding {
    /// `Button` or `Ring mode <n>`
    pub group: String,
    pub key: String,
    /// KDE's own value, e.g. `Key,Ctrl+Z`
    pub value: String,
}

pub fn config_path() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("kcminputrc")
}

/// Current pad bindings for `pad`. Returns an empty list if KDE has never saved any.
pub fn pad_bindings(pad: &str) -> io::Result<Vec<Binding>> {
    match fs::read_to_string(config_path()) {
        Ok(text) => Ok(parse(&text, pad)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}

/// KDE's value for pad button `n`, if set.
pub fn button(bindings: &[Binding], n: u16) -> Option<&str> {
    let n = n.to_string();
    bindings.iter().find(|b| b.group == "Button" && b.key == n).map(|b| b.value.as_str())
}

fn parse(text: &str, pad: &str) -> Vec<Binding> {
    let buttons = format!("[ButtonRebinds][Tablet][{pad}]");
    let ring = format!("[ButtonRebinds][TabletRing][{pad}][");
    let mut group: Option<String> = None;
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            group = if line == buttons {
                Some("Button".into())
            } else {
                line.strip_prefix(&ring)
                    .and_then(|rest| rest.strip_suffix(']'))
                    .map(|mode| format!("Ring mode {mode}"))
            };
        } else if let (Some(g), Some((k, v))) = (&group, line.split_once('=')) {
            out.push(Binding { group: g.clone(), key: k.into(), value: v.into() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
[ButtonRebinds][Tablet][Wacom Intuos4 6x9 Pad]
1=Key,Ctrl+Z
8=Key,Ctrl+S

[ButtonRebinds][Tablet][Some Other Pad]
1=Key,X

[ButtonRebinds][TabletRing][Wacom Intuos4 6x9 Pad][0]
0=AxisKey,[,],120

[Libinput][1386][185][Wacom Intuos4 6x9 Pen]
TabletToolPressureCurve=0.4,0.8;
";

    #[test]
    fn reads_only_this_pads_groups() {
        let b = parse(SAMPLE, "Wacom Intuos4 6x9 Pad");
        assert_eq!(b.len(), 3);
        assert_eq!(button(&b, 1), Some("Key,Ctrl+Z"));
        assert_eq!(button(&b, 8), Some("Key,Ctrl+S"));
        assert_eq!(button(&b, 2), None);
        assert_eq!((b[2].group.as_str(), b[2].value.as_str()), ("Ring mode 0", "AxisKey,[,],120"));
    }
}
