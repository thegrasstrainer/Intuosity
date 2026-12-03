# Intuosity

Companion app for the **Wacom Intuos4 Medium** (USB PTK-640) on **KDE Plasma 6**. It reads the
pad mappings you set in *System Settings → Drawing Tablet → Pad* and shows labels on the tablet's
8 key displays. It is not a driver. The kernel `wacom` driver and KWin still do the input handling.

> Early development. Full install and autostart instructions come in a later milestone.

## Build
Install Rust from <https://rustup.rs>, then:
```bash
cargo build --release
```

## One-time permission setup
The kernel makes the key displays and pad events root-only. This rule opens them to your desktop
session:
```bash
sudo cp packaging/70-intuosity.rules /etc/udev/rules.d/
sudo udevadm control --reload
```
Then unplug and replug the tablet.

## Use
```bash
intuosity status          # tablet + current KDE pad mappings
intuosity probe           # numbers every key display, then reports which key you press
intuosity oled 0 "Undo"   # draw a centered label on key display 0
```

### Change pad shortcuts
Changes are saved to KDE's own Pad settings and take effect immediately. System Settings shows
them too. Only the actions KDE's Pad page offers are accepted.
```bash
intuosity set key 1 key Ctrl+Z            # keys are numbered 1-8, top to bottom
intuosity set key 2 mouse right Ctrl      # right click with Ctrl held
intuosity set key 3 disabled
intuosity set ring-button default         # back to "Application defined"
intuosity set ring 1 keys "[" "]"         # ring mode 1: [ and ] when turning
intuosity set ring 2 scroll
```
KDE's System Settings numbers the buttons differently: key 1 is "Pad button 2" there, and the ring's
center button is "Pad button 1". `intuosity status` shows both names.

## License
GPL-3.0. See `LICENSE`.
