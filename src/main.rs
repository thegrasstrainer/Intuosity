mod device;
mod kde;
mod oled;

use device::Tablet;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::process::ExitCode;

type Res = Result<(), Box<dyn std::error::Error>>;

const USAGE: &str = "usage:
  intuosity [status]          show the tablet and its current KDE pad mappings
  intuosity probe             press pad keys / turn the ring to see which is which
  intuosity oled <0-7> <text> draw a centered text label on one key display";

const NEED_RULE: &str = "install packaging/70-intuosity.rules (see README)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["status"] => status(),
        ["probe"] => probe(),
        ["oled", n, text] => oled_cmd(n, text),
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
    println!("Ring mode LED: {}", ring_led.trim());
    println!("KDE pad mappings ({}):", kde::config_path().display());
    let bindings = kde::pad_bindings(&t.pad_name)?;
    if bindings.is_empty() {
        println!("  (none set in System Settings → Drawing Tablet → Pad)");
    }
    for b in bindings {
        println!("  {:<12} {:>2}  {}", b.group, b.key, b.value);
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
                println!("BTN_{n}  → KDE pad button {n}: {}", kde::button(&bindings, n).unwrap_or("(not set)"));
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
