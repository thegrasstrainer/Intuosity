# Intuosity

Companion app for the **Wacom Intuos4 Medium** (USB PTK-640) on **KDE Plasma 6**. It reads the
pad mappings you set in *System Settings → Drawing Tablet → Pad* and shows labels on the tablet's
8 key displays. It is not a driver. The kernel `wacom` driver and KWin still do the input handling.

What it adds on top of what KDE already does:
- **Labels on the 8 key displays.** By default each key shows its current shortcut and updates when you
  change it. You can also show your own text, an icon, or nothing.
- **A settings window and command line** for the Pad shortcuts. Changes are saved into KDE's own Pad
  settings, using only the actions KDE offers, so System Settings and Intuosity always agree.
- **Starts and stops with the tablet.** It runs only while the tablet is plugged in.

![The Intuosity settings window: each pad key with its KDE shortcut, its key display label, and a preview of the display](docs/screenshot.png)

## Requirements
- Wacom Intuos4 Medium on USB (`056a:00b9`, model PTK-640). Other Intuos4 sizes are not supported yet.
- **KDE Plasma 6** on Wayland or X11. `kwriteconfig6` comes with Plasma 6.
- Linux with systemd and the in-kernel `wacom` driver (any recent kernel).
- To build with cargo (not needed for the Fedora package): Rust (via [rustup](https://rustup.rs)) and a C linker (`gcc`).

## Install
| Your system | How |
|---|---|
| Fedora Kinoite / Silverblue (atomic, `rpm-ostree`) | [layer the package](#fedora-kinoite--silverblue-rpm-ostree) |
| Fedora Workstation / KDE spin (`dnf`) | [install the package](#fedora-workstation--kde-spin-dnf) |
| Other distros (Debian, Ubuntu, Arch, openSUSE, …) | [build with cargo](#install-with-cargo) |

The Fedora package comes from the [intuosity COPR repository](https://copr.fedorainfracloud.org/coprs/thegrasstrainer/intuosity/)
(Fedora 44, 45 and rawhide, x86_64). It installs the program, the udev rule, the background service, the app menu
entry and the bundled icons (in `/usr/share/intuosity/icons`, where **Browse…** opens), and it updates with the rest
of the system. No Rust or compiler is needed.

### Fedora Kinoite / Silverblue (rpm-ostree)
On Fedora's atomic desktops, extra packages are *layered* onto the system image with `rpm-ostree` and take effect
after a reboot. `rpm-ostree` asks for your password itself, so it doesn't need `sudo`.

**1. Add the repository** (once per machine):
```bash
sudo curl -o /etc/yum.repos.d/intuosity.repo https://copr.fedorainfracloud.org/coprs/thegrasstrainer/intuosity/repo/fedora-$(rpm -E %fedora)/thegrasstrainer-intuosity-fedora-$(rpm -E %fedora).repo
```

**2. Layer Intuosity and reboot:**
```bash
rpm-ostree install intuosity
systemctl reboot
```

**3. Unplug the tablet and plug it back in.** The key displays now show your shortcuts.

`rpm-ostree status` lists `intuosity` under *LayeredPackages*. New versions arrive with your normal system updates
(Discover, or `rpm-ostree upgrade` and a reboot). To remove it: `rpm-ostree uninstall intuosity`, then reboot.

Without adding the repository, you can layer the RPM attached to the latest
[release](https://github.com/thegrasstrainer/Intuosity/releases) (built on Fedora 45). This copy doesn't update by itself:
```bash
rpm-ostree install https://github.com/thegrasstrainer/Intuosity/releases/latest/download/intuosity.x86_64.rpm
```

### Fedora Workstation / KDE spin (dnf)
```bash
sudo dnf copr enable thegrasstrainer/intuosity
sudo dnf install intuosity
```
Then unplug the tablet and plug it back in. Updates come with `sudo dnf upgrade` (or Discover). To remove it:
`sudo dnf remove intuosity`.

If you installed with cargo before, remove that copy first (see [Uninstall](#uninstall)): its files in
`~/.config/systemd/user` and `/etc/udev/rules.d` take priority over the package's.

To build the RPM yourself, in a toolbox from a clone of this repository:
```bash
sudo dnf install rpm-build cargo rust gcc systemd-rpm-macros
mkdir -p ~/rpmbuild/SOURCES
git archive --prefix=Intuosity-0.1.0/ -o ~/rpmbuild/SOURCES/Intuosity-0.1.0.tar.gz HEAD
rpmbuild -ba packaging/intuosity.spec       # result: ~/rpmbuild/RPMS/x86_64/
```

### Install with cargo
For distros without a package. These steps install everything for your user. Only the udev rule (step 4) needs `sudo`.

**1. Rust and a linker**

Install Rust from <https://rustup.rs>, then a linker if `cc --version` fails:

| Distro | Linker |
|---|---|
| Fedora Kinoite / Silverblue | see [below](#building-on-kinoite--silverblue) (or use the [package](#fedora-kinoite--silverblue-rpm-ostree)) |
| Fedora Workstation / KDE spin | `sudo dnf install gcc` |
| Debian, Ubuntu, Kubuntu, KDE neon | `sudo apt install build-essential` |
| Arch, EndeavourOS, Manjaro | `sudo pacman -S --needed base-devel` |
| openSUSE Tumbleweed | `sudo zypper install gcc` |

#### Building on Kinoite / Silverblue
The [package](#fedora-kinoite--silverblue-rpm-ostree) is easier. To build anyway: on atomic desktops packages are layered with `rpm-ostree`.
`gcc` is the only package Intuosity needs, and many installs already have it. Check first:
```bash
cc --version
```
If that fails, layer `gcc` and reboot into the new deployment:
```bash
rpm-ostree install gcc
systemctl reboot
```
If you'd rather not layer packages, build inside a toolbox instead. The finished program still runs on the host:
```bash
toolbox create && toolbox enter
sudo dnf install gcc
```
All the other steps below work the same on Kinoite. `cargo install` writes to your home folder, and `/etc`
(for the udev rule in step 4) is writable on atomic desktops. Install Rust with rustup as usual. Don't
layer Fedora's `rust`/`cargo` packages for this.

**2. Build and install the program** to `~/.local/bin`:
```bash
git clone https://github.com/thegrasstrainer/Intuosity.git
cd Intuosity
cargo install --path . --root ~/.local
```

**3. Install the background service**, which starts when the tablet is plugged in and stops when it's unplugged:
```bash
mkdir -p ~/.config/systemd/user
cp packaging/intuosity@.service ~/.config/systemd/user/
systemctl --user daemon-reload
```

**4. Install the udev rule.** It lets your desktop session draw on the key displays and read the pad
(not your keyboard), and it starts the service when the tablet appears:
```bash
sudo cp packaging/70-intuosity.rules /etc/udev/rules.d/
sudo udevadm control --reload
```

**5. Optional: copy the bundled icons** (see [Icons](#icons)) to a lasting place. Labels refer to
an icon by its location, so this keeps them working even if you delete the downloaded folder:
```bash
mkdir -p ~/.config/intuosity
cp -r icons ~/.config/intuosity/
```

**6. Optional: add Intuosity to your app menu.**
```bash
mkdir -p ~/.local/share/applications
cp packaging/intuosity.desktop ~/.local/share/applications/
```

**7. Unplug the tablet and plug it back in.** The key displays now show your shortcuts.

### Check that it works
```bash
intuosity status                          # tablet found? displays writable? current mappings
systemctl --user status 'intuosity@*'     # the background service
journalctl --user -u 'intuosity@*'        # its log
```
With a cargo install, if your shell can't find `intuosity`, add `~/.local/bin` to your `PATH`. The service and the app menu
entry work without that.

### Update
Fedora package: it updates with the system (`rpm-ostree upgrade` and a reboot, or `sudo dnf upgrade`).

Cargo install:
```bash
git pull
cargo install --path . --root ~/.local
systemctl --user restart 'intuosity@*'
```

### Uninstall
Fedora package: `rpm-ostree uninstall intuosity` and a reboot, or `sudo dnf remove intuosity`.
Optionally also `rm -r ~/.config/intuosity` (your labels) and `sudo rm /etc/yum.repos.d/intuosity.repo` (Kinoite/Silverblue).

Cargo install:
```bash
cargo uninstall --root ~/.local intuosity
rm ~/.config/systemd/user/intuosity@.service ~/.local/share/applications/intuosity.desktop
systemctl --user daemon-reload
sudo rm /etc/udev/rules.d/70-intuosity.rules && sudo udevadm control --reload
rm -r ~/.config/intuosity                 # your labels (optional)
```
Uninstalling leaves your KDE Pad shortcuts as they are.

### Troubleshooting
- **"key displays: not writable"**: the udev rule isn't active. With the Fedora package on Kinoite / Silverblue,
  check that you rebooted after `rpm-ostree install` (`rpm-ostree status` shows it in the booted deployment).
  With cargo, repeat step 4. Then replug the tablet.
- **Labels look mirrored or upside down**: Intuosity assumes the tablet's default right-handed
  orientation (keys on the left). Left-handed mode isn't supported yet.
- **A shortcut does nothing**: run `intuosity status`. If it looks right, check the same button in
  System Settings → Drawing Tablet → Pad. KWin quietly ignores key names it doesn't know.

## Settings window
Run `intuosity gui`, or open **Intuosity** from the app menu. For each key you can:
- pick what it does: a recorded keyboard shortcut, a mouse click, disabled, or application defined;
- pick what its display shows: the shortcut, your own text, an icon (**Browse…** opens KDE's file dialog), or nothing;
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
intuosity label 3 icon ~/brush.png    # a PNG, scaled to fit and drawn as its shape (any colour)
intuosity label 4 blank
intuosity label 2 shortcut            # back to showing the KDE shortcut
```
Labels are saved in `~/.config/intuosity/config.toml` and are never written to KDE's settings.

### Icons
The `icons/` folder has 20 of [Krita](https://krita.org)'s tool icons, downloaded from the
[Krita Scripting School icon library](https://scripting.krita.org/icon-library), ready for the key displays: brush,
pen, eraser, fill, colour picker, text, line, curve, move, transform, crop, pan, zoom, selection tools,
save and save-as. The Fedora package installs them in `/usr/share/intuosity/icons`, where **Browse…** in the settings
window opens. With cargo, copy them yourself (step 5). From the command line:
```bash
intuosity label 1 icon /usr/share/intuosity/icons/light_krita_tool_freehand.png       # Fedora package
intuosity label 1 icon ~/.config/intuosity/icons/light_krita_tool_freehand.png        # cargo install, step 5
```
Any PNG works. It's scaled to fit the 64×32 display and drawn as its shape, so dark and light icons both
show. The Krita icons are by Timothée Giet, Andrei Rudenko, Uri Herrera and other Krita contributors,
under CC BY-SA 4.0 or GPL-3.0. See [`icons/LICENSE.md`](icons/LICENSE.md) for each icon.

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
GPL-3.0. See `LICENSE`. The bundled icons keep their own licences; see `icons/LICENSE.md`.
