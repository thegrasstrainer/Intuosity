# Intuosity

Companion app for the **Wacom Intuos4 Medium** (USB PTK-640) on **KDE Plasma 6**. It reads the
pad mappings you set in *System Settings → Drawing Tablet → Pad* and shows labels on the tablet's
8 key displays. It is not a driver. The kernel `wacom` driver and KWin still do the input handling.

> Early development. A settings window is coming. For now everything is done from the command line.

## Install
1. Install Rust from <https://rustup.rs>, then build and install for your user:
   ```bash
   cargo install --path . --root ~/.local
   ```
2. Install the background service, which starts when the tablet is plugged in and stops when it's unplugged:
   ```bash
   mkdir -p ~/.config/systemd/user
   cp packaging/intuosity@.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   ```
3. Install the udev rule. It gives your desktop session access to the key displays and pad, and starts the
   service when the tablet appears:
   ```bash
   sudo cp packaging/70-intuosity.rules /etc/udev/rules.d/
   sudo udevadm control --reload
   ```
4. Unplug and replug the tablet. The key displays now show your shortcuts.
5. Optional: add Intuosity to your app menu:
   ```bash
   cp packaging/intuosity.desktop ~/.local/share/applications/
   ```

Check the service with `systemctl --user status 'intuosity@*'` and its log with `journalctl --user -u 'intuosity@*'`.

## Settings window
Run `intuosity gui`, or open **Intuosity** from the app menu. For each key you can:
- pick what it does: a recorded keyboard shortcut, a mouse click, disabled, or application defined;
- pick what its display shows: the shortcut, your own text, an icon, or nothing;
- see a live preview of the 64×32 display.

The ring button and the 4 ring modes are listed too. **Apply** saves the actions to KDE's Pad settings and
the labels to Intuosity, and the tablet redraws by itself.

## Command line
```bash
intuosity status          # tablet + current KDE pad mappings
intuosity probe           # numbers every key display, then reports which key you press
intuosity oled 0 "Undo"   # draw a centered label on key display 0 (until the next redraw)
```

### Key display labels
By default each key shows its KDE shortcut, and it updates when you change the shortcut. You can choose
something else per key. A key shows text or an icon, never both:
```bash
intuosity label 2 text "Brush"        # your own text (up to 4 lines of 8 characters)
intuosity label 3 icon ~/brush.png    # a PNG, scaled to fit. White on transparent looks best
intuosity label 4 blank
intuosity label 2 shortcut            # back to showing the KDE shortcut
```
Labels are saved in `~/.config/intuosity/config.toml` and are never written to KDE's settings.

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
