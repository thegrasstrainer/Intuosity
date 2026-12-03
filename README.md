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

## License
GPL-3.0. See `LICENSE`.
