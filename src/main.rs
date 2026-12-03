mod config;
mod device;
mod gui;
mod kde;
mod oled;

use config::{Config, Label};
use device::Tablet;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::process::ExitCode;

type Res = Result<(), Box<dyn std::error::Error>>;

const USAGE: &str = "usage:
  intuosity [status]          show the tablet and its current KDE pad mappings
  intuosity probe             press pad keys / turn the ring to see which is which
  intuosity oled <0-7> <text> draw a centered text label on one key display
  intuosity set key <1-8> <action>       change a key in KDE's Pad settings (keys counted top to bottom)
  intuosity set ring-button <action>     change the ring's center button
      actions: default | disabled | key <shortcut> | mouse <left|right|middle> [<modifiers>]
  intuosity set ring <1-4> <action>      change what the ring does in that ring mode
      actions: default | disabled | scroll | keys <up-shortcut> <down-shortcut> [<threshold>]
  intuosity label <1-8> shortcut | blank | text <text> | icon <file.png>
                                         choose what a key display shows (saved for Intuosity only)
  intuosity gui                          open the settings window
  intuosity daemon                       keep the key displays up to date (started by systemd on plug-in)";

/// How KDE shows a control with no entry ("Application defined" in its settings page).
const DEFAULT: &str = "(default: passed to the application)";

const NEED_RULE: &str = "install packaging/70-intuosity.rules (see README)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["status"] => status(),
        ["probe"] => probe(),
        ["oled", n, text] => oled_cmd(n, text),
        ["set", "key", n, ref action @ ..] => match n.parse::<u8>() {
            Ok(n @ 1..=8) => set(kde::Control::Button(n), action),
            _ => Err("key number must be 1-8".into()),
        },
        ["set", "ring-button", ref action @ ..] => set(kde::Control::Button(0), action),
        ["set", "ring", m, ref action @ ..] => match m.parse::<u8>() {
            Ok(m @ 1..=4) => set(kde::Control::Ring(m - 1), action),
            _ => Err("ring mode must be 1-4".into()),
        },
        ["label", n, ref what @ ..] => label_cmd(n, what),
        ["daemon"] => daemon(),
        ["gui"] => gui::run().map_err(Into::into),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("intuosity: {e}");
            ExitCode::FAILURE
        }
    }
}

fn tablet() -> Result<Tablet, String> {
    Tablet::find().ok_or_else(|| "no Wacom Intuos4 Medium (USB 056a:00b9) connected".into())
}

fn status() -> Res {
    let t = tablet()?;
    let led = t.led_dir();
    let writable = OpenOptions::new().write(true).open(led.join("button0_rawimg")).is_ok();
    let ring_led = std::fs::read_to_string(led.join("status_led0_select")).unwrap_or_default();
    println!("Tablet:        {} ({})", t.pad_name, t.pad_event.display());
    println!("Key displays:  {}", if writable { "writable".into() } else { format!("not writable, {NEED_RULE}") });
    // The ring button cycles the 4 ring modes; the lit LED (0-3) is the mode KWin applies.
    match ring_led.trim().parse::<u8>() {
        Ok(led) => println!("Ring mode:     {} of 4", led + 1),
        Err(_) => println!("Ring mode:     unknown"),
    }
    println!("KDE Pad settings ({}):", kde::config_path().display());
    let bindings = kde::pad_bindings(&t.pad_name)?;
    for c in kde::CONTROLS {
        println!("  {:<44} {}", c.label(), c.value(&bindings).unwrap_or(DEFAULT));
    }
    Ok(())
}

fn probe() -> Res {
    let t = tablet()?;
    // Show each display's index so the physical key ↔ display ↔ button code link is visible.
    for i in 0..8 {
        if let Err(e) = oled::write(&t.led_dir(), i, &oled::render_text(&i.to_string())?) {
            eprintln!("note: cannot label key displays ({e}); {NEED_RULE}");
            break;
        }
    }
    let bindings = kde::pad_bindings(&t.pad_name)?;
    let mut dev = File::open(&t.pad_event).map_err(|e| format!("cannot read {}: {e}; {NEED_RULE}", t.pad_event.display()))?;
    println!("Each key display shows its index. Press keys / turn the ring. Ctrl+C quits.");

    // struct input_event = struct timeval (two C longs) + u16 type + u16 code + i32 value
    const TV: usize = 2 * size_of::<std::ffi::c_long>();
    let mut ev = [0u8; TV + 8];
    loop {
        dev.read_exact(&mut ev)?;
        let typ = u16::from_ne_bytes([ev[TV], ev[TV + 1]]);
        let code = u16::from_ne_bytes([ev[TV + 2], ev[TV + 3]]);
        let value = i32::from_ne_bytes([ev[TV + 4], ev[TV + 5], ev[TV + 6], ev[TV + 7]]);
        match (typ, code) {
            // EV_KEY, BTN_0..BTN_9, pressed
            (1, 0x100..=0x109) if value == 1 => {
                let n = code - 0x100;
                let c = kde::Control::Button(n as u8);
                println!("BTN_{n}  {:<36} {}", c.label(), c.value(&bindings).unwrap_or(DEFAULT));
            }
            // EV_ABS, ABS_WHEEL (touch ring position; 0 when released)
            (3, 8) => println!("ring  {value}"),
            (0, _) => {}                  // EV_SYN
            (1, _) if value != 1 => {}    // key releases / repeats
            _ => println!("other event type={typ} code={code} value={value}"),
        }
    }
}

fn oled_cmd(n: &str, text: &str) -> Res {
    let n: u8 = n.parse().ok().filter(|n| *n < 8).ok_or("display index must be 0-7")?;
    let t = tablet()?;
    oled::write(&t.led_dir(), n, &oled::render_text(text)?).map_err(|e| format!("cannot write key display {n}: {e}; {NEED_RULE}"))?;
    Ok(())
}

fn set(control: kde::Control, words: &[&str]) -> Res {
    let action = kde::parse_action(control, words)?;
    let t = tablet()?;
    kde::write(&t.pad_name, control, action.as_deref())?;
    let now = kde::pad_bindings(&t.pad_name)?;
    println!("{}: {}", control.label(), control.value(&now).unwrap_or(DEFAULT));
    Ok(())
}

fn label_cmd(n: &str, what: &[&str]) -> Res {
    let n: u8 = n.parse().ok().filter(|n| (1..=8).contains(n)).ok_or("key number must be 1-8")?;
    let label = match what {
        ["shortcut"] => Label::Shortcut,
        ["blank"] => Label::Blank,
        ["text", text] => Label::Text(text.to_string()),
        ["icon", file] => Label::Icon(std::fs::canonicalize(file).map_err(|e| format!("{file}: {e}"))?),
        _ => return Err("label <1-8> shortcut | blank | text <text> | icon <file.png>".into()),
    };
    // Check now that it renders, so a bad label is reported here instead of in the background.
    render_label(&label, "")?;
    let mut cfg = Config::load()?;
    cfg.set(n, label);
    cfg.save()?;
    if let Some(t) = Tablet::find() {
        draw_labels(&t)?;
    }
    Ok(())
}

fn render_label(label: &Label, shortcut: &str) -> Result<oled::Image, String> {
    match label {
        Label::Shortcut => oled::render_text(shortcut),
        Label::Blank => oled::render_text(""),
        Label::Text(text) => oled::render_text(text),
        Label::Icon(file) => oled::render_icon(&config::dir().join(file)),
    }
}

/// Draw every key's label. Label problems are reported and shown as "?". Only a failed write
/// to the tablet returns an error, because those are worth retrying (e.g. the udev rule not applied yet).
fn draw_labels(t: &Tablet) -> Result<(), String> {
    let cfg = Config::load().unwrap_or_else(|e| {
        eprintln!("{e}; showing shortcuts instead");
        Config::default()
    });
    let bindings = kde::pad_bindings(&t.pad_name).map_err(|e| e.to_string())?;
    for key in 1..=8u8 {
        let shortcut = kde::describe(kde::Control::Button(key).value(&bindings));
        let img = render_label(&cfg.label(key), &shortcut).unwrap_or_else(|e| {
            eprintln!("key {key}: {e}");
            oled::render_text("?").expect("? always fits")
        });
        oled::write(&t.led_dir(), key - 1, &img).map_err(|e| format!("key display {}: {e}; {NEED_RULE}", key - 1))?;
    }
    Ok(())
}

/// Redraw whenever KDE's Pad settings or Intuosity's labels change, and exit when the tablet is gone.
fn daemon() -> Res {
    let mtime = |p: std::path::PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut drawn = None;
    let mut last_error = String::new();
    loop {
        let Some(t) = Tablet::find() else {
            println!("tablet disconnected, exiting");
            return Ok(());
        };
        let stamp = Some((mtime(kde::config_path()), mtime(config::path())));
        if drawn != stamp {
            match draw_labels(&t) {
                Ok(()) => {
                    println!("labels drawn");
                    drawn = stamp;
                    last_error.clear();
                }
                Err(e) if e != last_error => {
                    eprintln!("{e} (retrying)");
                    last_error = e;
                }
                Err(_) => {}
            }
        }
        // shortcut: polls file times once a second; switch to inotify/D-Bus if this ever matters.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
