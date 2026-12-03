//! Finds the Intuos4 Medium (USB 056a:00b9) through sysfs.

use std::fs;
use std::path::PathBuf;

/// HID sysfs names look like `<bus>:<vendor>:<product>.<instance>`, e.g. `0003:056A:00B9.0001`.
const HID_ID: &str = ":056A:00B9.";
const HID_ROOT: &str = "/sys/bus/hid/devices";

pub struct Tablet {
    /// `/sys/bus/hid/devices/<id>`
    pub hid: PathBuf,
    /// evdev name of the pad, e.g. `Wacom Intuos4 6x9 Pad`. KDE uses it as its config group name.
    pub pad_name: String,
    /// `/dev/input/eventN` of the pad.
    pub pad_event: PathBuf,
}

impl Tablet {
    /// The connected tablet, or `None` if it is unplugged.
    pub fn find() -> Option<Tablet> {
        let hid = fs::read_dir(HID_ROOT)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains(HID_ID)))?;

        for input in fs::read_dir(hid.join("input")).ok()?.flatten() {
            let Ok(name) = fs::read_to_string(input.path().join("name")) else { continue };
            let name = name.trim();
            if !name.ends_with(" Pad") {
                continue;
            }
            let event = fs::read_dir(input.path())
                .ok()?
                .flatten()
                .find(|e| e.file_name().to_string_lossy().starts_with("event"))?;
            return Some(Tablet {
                pad_event: PathBuf::from("/dev/input").join(event.file_name()),
                pad_name: name.to_string(),
                hid,
            });
        }
        None
    }

    /// Kernel `wacom_led` attribute directory (OLED images, luminance, ring LED).
    pub fn led_dir(&self) -> PathBuf {
        self.hid.join("wacom_led")
    }
}
