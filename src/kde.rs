//! Reads the KDE Plasma "Pad" settings (System Settings → Drawing Tablet → Pad).
//! KWin stores them in `kcminputrc`:
//!   [ButtonRebinds][Tablet][<pad name>]            1=Key,Ctrl+Z
//!   [ButtonRebinds][TabletRing][<pad name>][<mode>] 0=AxisKey,[,],120
//! Only these groups are read or written. Everything else in the file is never touched.
//!
//! Numbering: the config key is libinput's 0-based pad button. KDE's settings page shows key+1,
//! so the top key (config `1`) is "Pad button 2" there. Ring modes are 0-based here and 1-based in KDE's UI.
//! Writes go through `kwriteconfig6 --notify`, as the KDE settings page does, so KWin reloads at once.

use std::path::PathBuf;
use std::process::Command;
use std::{fs, io};

/// A pad control, using KDE's config numbering.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    /// 0 = ring center button, 1..=8 = keys from top to bottom
    Button(u8),
    /// ring mode 0..=3
    Ring(u8),
}

impl Control {
    /// Names the control in our numbering and in the label KDE's Pad settings page shows.
    pub fn label(self) -> String {
        match self {
            Control::Button(0) => "Ring button (KDE: Pad button 1)".into(),
            Control::Button(n) => format!("Key {n} (KDE: Pad button {})", n + 1),
            Control::Ring(m) => format!("Ring mode {} (KDE: Pad ring 1, mode {})", m + 1, m + 1),
        }
    }

    pub fn value(self, bindings: &[Binding]) -> Option<&str> {
        let (group, key) = match self {
            Control::Button(n) => ("Button".to_string(), n.to_string()),
            Control::Ring(m) => (format!("Ring mode {m}"), "0".into()),
        };
        bindings.iter().find(|b| b.group == group && b.key == key).map(|b| b.value.as_str())
    }
}

/// Every control the Intuos4 pad has (libwacom: 9 buttons, 1 ring with 4 modes).
pub const CONTROLS: [Control; 13] = [
    Control::Button(1), Control::Button(2), Control::Button(3), Control::Button(4),
    Control::Button(0),
    Control::Button(5), Control::Button(6), Control::Button(7), Control::Button(8),
    Control::Ring(0), Control::Ring(1), Control::Ring(2), Control::Ring(3),
];

/// Qt::KeyboardModifier values, as KDE stores them for MouseButton actions.
const MODIFIERS: [(&str, u32); 4] = [("Ctrl", 0x0400_0000), ("Shift", 0x0200_0000), ("Alt", 0x0800_0000), ("Meta", 0x1000_0000)];

/// Turn CLI words into the action KDE stores, allowing only what KDE's Pad settings page offers
/// for that control. `Ok(None)` means "Application defined", which KDE stores as no entry.
///   buttons: default | disabled | key <shortcut> | mouse <left|right|middle> [<modifiers>]
///   ring:    default | disabled | scroll | keys <up-shortcut> <down-shortcut> [<threshold>]
pub fn parse_action(control: Control, words: &[&str]) -> Result<Option<Vec<String>>, String> {
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let lower: Vec<&str> = lower.iter().map(String::as_str).collect();
    let ring = matches!(control, Control::Ring(_));
    Ok(Some(match (ring, &lower[..]) {
        (_, ["default"]) => return Ok(None),
        (_, ["disabled"]) => vec!["Disabled".into()],
        (false, ["key", _]) => vec!["Key".into(), shortcut(words[1])?],
        (false, ["mouse", button, mods @ ..]) if mods.len() <= 1 => {
            let code = match *button {
                "left" => 0x110,
                "right" => 0x111,
                "middle" => 0x112,
                _ => return Err("mouse button must be left, right or middle".into()),
            };
            let mut v = vec!["MouseButton".into(), code.to_string()];
            if let [m] = mods {
                v.push(modifier_flags(m)?.to_string());
            }
            v
        }
        (true, ["scroll"]) => vec!["Scroll".into()],
        (true, ["keys", _, _, rest @ ..]) if rest.len() <= 1 => {
            let threshold = rest.first().map_or(Ok(120), |t| t.parse::<u32>().ok().filter(|t| *t > 0).ok_or("threshold must be a positive number"))?;
            vec!["AxisKey".into(), shortcut(words[1])?, shortcut(words[2])?, threshold.to_string()]
        }
        (false, _) => return Err("button actions: default | disabled | key <shortcut> | mouse <left|right|middle> [<modifiers>]".into()),
        (true, _) => return Err("ring actions: default | disabled | scroll | keys <up-shortcut> <down-shortcut> [<threshold>]".into()),
    }))
}

/// Validate a single-chord shortcut like `Ctrl+Shift+S` and normalize it to Qt's portable text.
/// shortcut: only modifiers and chord shape are checked; Qt accepts many key names (F1, PgUp, Media Play…)
/// and KWin silently ignores unknown ones. The GUI (M4) will capture real keys instead.
fn shortcut(s: &str) -> Result<String, String> {
    let (mods, key) = match s.strip_suffix('+') {
        Some(rest) if rest.is_empty() || rest.ends_with('+') => (rest.strip_suffix('+').unwrap_or(""), "+"),
        _ => s.rsplit_once('+').unwrap_or(("", s)),
    };
    if key.is_empty() || key.contains(", ") || s.contains(", ") {
        return Err(format!("{s:?} is not a single shortcut like Ctrl+Shift+S"));
    }
    // A modifier on its own (e.g. a recorded `ControlLeft`) is not a key KWin can send.
    let k = key.to_lowercase();
    if ["ctrl", "control", "shift", "alt", "meta", "super"].iter().any(|m| k.starts_with(m)) {
        return Err(format!("{s:?} needs a key besides the modifiers, e.g. Ctrl+Z"));
    }
    let mut out: Vec<&str> = Vec::new();
    for m in mods.split('+').filter(|m| !m.is_empty()) {
        out.push(canonical_modifier(m)?);
    }
    let key = if key.len() == 1 { key.to_uppercase() } else { key.to_string() };
    Ok(out.iter().map(|m| format!("{m}+")).collect::<String>() + &key)
}

fn canonical_modifier(m: &str) -> Result<&'static str, String> {
    MODIFIERS
        .iter()
        .map(|(name, _)| *name)
        .find(|name| name.eq_ignore_ascii_case(m) || (m.eq_ignore_ascii_case("control") && *name == "Ctrl"))
        .ok_or_else(|| format!("unknown modifier {m:?} (use Ctrl, Shift, Alt, Meta)"))
}

/// Qt modifier flags as `Ctrl+Shift`, empty for none.
pub fn modifier_names(flags: u32) -> String {
    MODIFIERS.iter().filter(|(_, f)| flags & f != 0).map(|(n, _)| *n).collect::<Vec<_>>().join("+")
}

fn modifier_flags(mods: &str) -> Result<u32, String> {
    mods.split('+').try_fold(0, |acc, m| {
        let name = canonical_modifier(m)?;
        Ok(acc | MODIFIERS.iter().find(|(n, _)| *n == name).unwrap().1)
    })
}

/// KConfig list encoding: elements joined by `,` with `\` and `,` escaped.
/// (kwriteconfig6 then adds KConfig's own string escaping, as KDE's settings page does.)
pub fn encode(list: &[String]) -> String {
    list.iter().map(|e| e.replace('\\', "\\\\").replace(',', "\\,")).collect::<Vec<_>>().join(",")
}

/// Store `action` for `control` on `pad` in KDE's config and notify KWin. `None` removes the entry.
pub fn write(pad: &str, control: Control, action: Option<&[String]>) -> Result<(), String> {
    let mut cmd = Command::new("kwriteconfig6");
    cmd.args(["--file", "kcminputrc", "--group", "ButtonRebinds"]);
    match control {
        Control::Button(n) => cmd.args(["--group", "Tablet", "--group", pad, "--key", &n.to_string()]),
        Control::Ring(m) => cmd.args(["--group", "TabletRing", "--group", pad, "--group", &m.to_string(), "--key", "0"]),
    };
    cmd.arg("--notify");
    match action {
        Some(list) => cmd.arg(encode(list)),
        None => cmd.arg("--delete"),
    };
    let status = cmd.status().map_err(|e| format!("cannot run kwriteconfig6 (KDE Plasma 6 needed): {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("kwriteconfig6 failed ({status})")) }
}

pub struct Binding {
    /// `Button` or `Ring mode <n>`
    pub group: String,
    pub key: String,
    /// KDE's own value, e.g. `Key,Ctrl+Z`
    pub value: String,
}

pub fn config_path() -> PathBuf {
    crate::config::xdg_config().join("kcminputrc")
}

/// Decode a stored value into its list: first KConfig's string escapes (`\\`, `\s`, `\t`, `\n`, `\r`),
/// then the list layer (unescaped `,` separates, `\,` and `\\` are literal).
pub fn decode(raw: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut it = raw.chars();
    while let Some(c) = it.next() {
        plain.push(if c != '\\' {
            c
        } else {
            match it.next() {
                Some('s') => ' ',
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                Some(other) => other,
                None => '\\',
            }
        });
    }
    let mut list = vec![String::new()];
    let mut it = plain.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => list.last_mut().unwrap().extend(it.next()),
            ',' => list.push(String::new()),
            _ => list.last_mut().unwrap().push(c),
        }
    }
    list
}

/// Short human text for a stored action, for the key displays. Empty when there is nothing to show.
pub fn describe(raw: Option<&str>) -> String {
    let list = raw.map(decode).unwrap_or_default();
    match list.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["Key", keys] => keys.to_string(),
        ["MouseButton", code, ref mods @ ..] => {
            let flags: u32 = mods.first().and_then(|m| m.parse().ok()).unwrap_or(0);
            let button = match code {
                "272" => "Left click",
                "273" => "Right click",
                "274" => "Middle click",
                _ => "Click",
            };
            let mods = modifier_names(flags);
            if mods.is_empty() { button.to_string() } else { format!("{mods}+{button}") }
        }
        _ => String::new(), // Disabled or application defined
    }
}

/// Current pad bindings for `pad`. Returns an empty list if KDE has never saved any.
pub fn pad_bindings(pad: &str) -> io::Result<Vec<Binding>> {
    match fs::read_to_string(config_path()) {
        Ok(text) => Ok(parse(&text, pad)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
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
        assert_eq!(Control::Button(1).value(&b), Some("Key,Ctrl+Z"));
        assert_eq!(Control::Button(8).value(&b), Some("Key,Ctrl+S"));
        assert_eq!(Control::Button(2).value(&b), None);
        assert_eq!(Control::Ring(0).value(&b), Some("AxisKey,[,],120"));
        assert_eq!(Control::Ring(1).value(&b), None);
    }

    fn act(c: Control, s: &str) -> Result<Option<String>, String> {
        parse_action(c, &s.split(' ').collect::<Vec<_>>()).map(|a| a.map(|l| encode(&l)))
    }

    #[test]
    fn button_actions_match_kde_format() {
        let k = Control::Button(3);
        assert_eq!(act(k, "key ctrl+shift+s"), Ok(Some("Key,Ctrl+Shift+S".into())));
        assert_eq!(act(k, "key Ctrl++"), Ok(Some("Key,Ctrl++".into())));
        assert_eq!(act(k, "key Ctrl+,"), Ok(Some("Key,Ctrl+\\,".into())));
        assert_eq!(act(k, "key Space"), Ok(Some("Key,Space".into())));
        assert_eq!(act(k, "mouse right"), Ok(Some("MouseButton,273".into())));
        assert_eq!(act(k, "mouse left Ctrl+Shift"), Ok(Some(format!("MouseButton,272,{}", 0x0600_0000))));
        assert_eq!(act(k, "disabled"), Ok(Some("Disabled".into())));
        assert_eq!(act(k, "default"), Ok(None));
    }

    #[test]
    fn ring_actions_match_kde_format() {
        let r = Control::Ring(0);
        assert_eq!(act(r, "keys [ ]"), Ok(Some("AxisKey,[,],120".into())));
        assert_eq!(act(r, "keys Ctrl+- Ctrl+= 240"), Ok(Some("AxisKey,Ctrl+-,Ctrl+=,240".into())));
        assert_eq!(act(r, "scroll"), Ok(Some("Scroll".into())));
    }

    #[test]
    fn decodes_stored_values() {
        assert_eq!(decode("AxisKey,[,],120"), ["AxisKey", "[", "]", "120"]);
        assert_eq!(decode("Key,Ctrl+\\\\,"), ["Key", "Ctrl+,"]); // file text: Key,Ctrl+\\,
        assert_eq!(decode("Key,\\sSpace"), ["Key", " Space"]);
    }

    #[test]
    fn describes_actions_for_displays() {
        assert_eq!(describe(Some("Key,Ctrl+Shift+S")), "Ctrl+Shift+S");
        assert_eq!(describe(Some(&format!("MouseButton,273,{}", 0x0600_0000))), "Ctrl+Shift+Right click");
        assert_eq!(describe(Some("Disabled")), "");
        assert_eq!(describe(None), "");
    }

    #[test]
    fn rejects_what_kde_does_not_offer() {
        assert!(act(Control::Button(1), "scroll").is_err()); // ring-only in KDE
        assert!(act(Control::Ring(0), "key Ctrl+Z").is_err()); // buttons only
        assert!(act(Control::Ring(0), "mouse left").is_err());
        assert!(act(Control::Button(1), "key Hyper+Z").is_err());
        assert!(act(Control::Button(1), "key Ctrl+").is_err());
        assert!(act(Control::Button(1), "key ControlLeft").is_err(), "modifier alone");
        assert!(act(Control::Button(1), "key Ctrl+Shift").is_err(), "modifiers only");
        assert!(act(Control::Button(1), "mouse back").is_err());
        assert!(act(Control::Ring(0), "keys [ ] 0").is_err());
    }
}
