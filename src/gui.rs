//! Settings window: KDE Pad actions (written back to KDE) and key display labels (Intuosity only).
//! Validation is the same code the CLI uses: `kde::parse_action` and `crate::render_label`.

use crate::config::{Config, Label};
use crate::device::Tablet;
use crate::kde::{self, Control};
use crate::oled;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use std::path::PathBuf;
use std::sync::mpsc;

pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([980.0, 760.0]).with_title("Intuosity"),
        ..Default::default()
    };
    eframe::run_native("Intuosity", options, Box::new(|_| Ok(Box::new(App::load()))))
        .map_err(|e| e.to_string())
}

/// One pad control: its KDE action, plus the display label for keys 1-8.
struct Row {
    control: Control,
    /// action word for `kde::parse_action`: default | disabled | key | mouse | scroll | keys | other
    kind: String,
    /// key: [shortcut]; mouse: [button, modifiers]; keys: [up, down, threshold]
    args: [String; 3],
    loaded: Vec<String>,
    label: Option<LabelEdit>,
    error: String,
}

struct LabelEdit {
    /// shortcut | text | icon | blank
    kind: &'static str,
    text: String,
    icon: String,
    loaded: Label,
    /// (what it was rendered from, texture or error)
    preview: Option<(String, Result<TextureHandle, String>)>,
}

struct App {
    tablet: Option<Tablet>,
    rows: Vec<Row>,
    /// row index and argument index that the next key press is recorded into
    recording: Option<(usize, usize)>,
    meta_held: bool,
    status: String,
    /// open file dialog: which row asked, and where its answer arrives (`None` = cancelled)
    picker: Option<(usize, mpsc::Receiver<Option<PathBuf>>)>,
}

impl App {
    fn load() -> App {
        let tablet = Tablet::find();
        let bindings = tablet.as_ref().map(|t| kde::pad_bindings(&t.pad_name)).transpose();
        let cfg = Config::load();
        let mut status = String::new();
        let bindings = bindings.unwrap_or_else(|e| {
            status = format!("cannot read KDE settings: {e}");
            None
        });
        let cfg = cfg.unwrap_or_else(|e| {
            status = format!("{e} (showing defaults)");
            Config::default()
        });
        let rows = kde::CONTROLS
            .iter()
            .map(|&control| {
                let stored = bindings.as_deref().and_then(|b| control.value(b)).map(kde::decode).unwrap_or_default();
                let (kind, args) = from_stored(&stored);
                let label = match control {
                    Control::Button(n @ 1..=8) => Some(LabelEdit::new(cfg.label(n))),
                    _ => None,
                };
                let mut row = Row { control, kind, args, loaded: vec![], label, error: String::new() };
                row.loaded = row.words();
                row
            })
            .collect();
        App { tablet, rows, recording: None, meta_held: false, status, picker: None }
    }

    fn apply(&mut self) {
        let Some(t) = &self.tablet else { return };
        let mut cfg = Config::load().unwrap_or_default();
        let mut problems = 0;
        for row in &mut self.rows {
            row.error.clear();
            let words = row.words();
            if words != row.loaded && row.kind != "other" {
                let refs: Vec<&str> = words.iter().map(String::as_str).collect();
                if let Err(e) = kde::parse_action(row.control, &refs).and_then(|a| kde::write(&t.pad_name, row.control, a.as_deref())) {
                    row.error = e;
                }
            }
            if let (Control::Button(n), Some(l)) = (row.control, &row.label) {
                match l.label().and_then(|label| crate::render_label(&label, "").map(|_| label)) {
                    Ok(label) => cfg.set(n, label),
                    Err(e) => row.error = e,
                }
            }
            problems += !row.error.is_empty() as usize;
        }
        let saved = cfg.save();
        let loaded_errors: Vec<(Control, String)> = self.rows.iter().map(|r| (r.control, r.error.clone())).collect();
        *self = App::load();
        // keep the per-row errors visible after reloading
        for (row, (_, e)) in self.rows.iter_mut().zip(loaded_errors) {
            row.error = e;
        }
        self.status = match (saved, problems) {
            (Err(e), _) => e,
            (Ok(()), 0) => "Saved. KDE uses the new actions now, and the tablet redraws within a second.".into(),
            (Ok(()), n) => format!("Saved, except {n} control(s) with errors (shown in red)."),
        };
    }
}

impl Row {
    fn words(&self) -> Vec<String> {
        let n = match self.kind.as_str() {
            "key" => 1,
            "mouse" => 2,
            "keys" => 3,
            _ => 0,
        };
        std::iter::once(self.kind.clone()).chain(self.args[..n].iter().filter(|a| !a.is_empty()).cloned()).collect()
    }
}

/// KDE's stored list → editor fields. Anything this editor doesn't offer shows as "other" and is left alone.
fn from_stored(list: &[String]) -> (String, [String; 3]) {
    let s = |x: &str| x.to_string();
    let (kind, args) = match list.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => ("default", [s(""), s(""), s("")]),
        ["Disabled"] => ("disabled", [s(""), s(""), s("")]),
        ["Key", k] => ("key", [s(k), s(""), s("")]),
        ["Scroll"] => ("scroll", [s(""), s(""), s("")]),
        ["AxisKey", up, down, t] => ("keys", [s(up), s(down), s(t)]),
        ["MouseButton", code, ref mods @ ..] => {
            let button = match code {
                "273" => "right",
                "274" => "middle",
                _ => "left",
            };
            let flags = mods.first().and_then(|m| m.parse().ok()).unwrap_or(0);
            ("mouse", [s(button), kde::modifier_names(flags), s("")])
        }
        _ => ("other", [list.join(","), s(""), s("")]),
    };
    (kind.to_string(), args)
}

impl LabelEdit {
    fn new(label: Label) -> LabelEdit {
        let (kind, text, icon) = match &label {
            Label::Shortcut => ("shortcut", String::new(), String::new()),
            Label::Blank => ("blank", String::new(), String::new()),
            Label::Text(t) => ("text", t.clone(), String::new()),
            Label::Icon(p) => ("icon", String::new(), p.display().to_string()),
        };
        LabelEdit { kind, text, icon, loaded: label, preview: None }
    }

    fn label(&self) -> Result<Label, String> {
        Ok(match self.kind {
            "text" => Label::Text(self.text.clone()),
            "icon" if self.icon.trim().is_empty() => return Err("choose a PNG file for the icon".into()),
            "icon" => Label::Icon(self.icon.trim().into()),
            "blank" => Label::Blank,
            _ => Label::Shortcut,
        })
    }
}

/// Qt's portable key name for an egui key, as KDE stores shortcuts.
fn qt_key(key: egui::Key) -> String {
    let name = key.name();
    match name {
        "Escape" => "Esc",
        "Enter" => "Return",
        "Insert" => "Ins",
        "Delete" => "Del",
        "PageUp" => "PgUp",
        "PageDown" => "PgDown",
        "Colon" => ":",
        "Comma" => ",",
        "Minus" => "-",
        "Period" => ".",
        "Plus" => "+",
        "Equals" => "=",
        "Semicolon" => ";",
        "Backslash" => "\\",
        "Slash" => "/",
        "Pipe" => "|",
        "Questionmark" => "?",
        "Exclamationmark" => "!",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "OpenCurlyBracket" => "{",
        "CloseCurlyBracket" => "}",
        "Backtick" => "`",
        "Quote" => "'",
        other => other,
    }
    .to_string()
}

fn is_modifier(key_name: &str) -> bool {
    ["Shift", "Control", "Alt", "Super"].iter().any(|m| key_name.starts_with(m))
}

fn shortcut_text(key: egui::Key, m: egui::Modifiers, meta: bool) -> String {
    let mut s = String::new();
    for (on, name) in [(m.ctrl, "Ctrl+"), (m.shift, "Shift+"), (m.alt, "Alt+"), (meta, "Meta+")] {
        if on {
            s.push_str(name);
        }
    }
    s + &qt_key(key)
}

fn preview(ui: &egui::Ui, l: &mut LabelEdit, shortcut: &str) -> Option<Result<TextureHandle, String>> {
    let source = format!("{}|{}|{}|{shortcut}", l.kind, l.text, l.icon);
    if l.preview.as_ref().is_none_or(|(s, _)| *s != source) {
        let rendered = l.label().and_then(|label| crate::render_label(&label, shortcut)).map(|img| {
            // 4-bit grey → 8-bit, nearest filtering keeps the real pixels visible when scaled up
            let grey: Vec<u8> = img.iter().flatten().map(|v| v * 17).collect();
            ui.ctx().load_texture("preview", ColorImage::from_gray([oled::W, oled::H], &grey), TextureOptions::NEAREST)
        });
        l.preview = Some((source, rendered));
    }
    l.preview.as_ref().map(|(_, r)| r.clone())
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Record a shortcut: modifier keys arrive as their own key events, so skip them and take
        // the first real key. egui has no Meta modifier on Linux, so track the Super key ourselves.
        // A file dialog answered: put the chosen icon into its row.
        if let Some((i, rx)) = &self.picker {
            match rx.try_recv() {
                Ok(choice) => {
                    if let (Some(path), Some(l)) = (choice, self.rows[*i].label.as_mut()) {
                        l.icon = path.display().to_string();
                    }
                    self.picker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.picker = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let events = ui.input(|i| i.events.clone());
        for e in events {
            let egui::Event::Key { key, pressed, repeat, modifiers, .. } = e else { continue };
            let name = key.name();
            if name.starts_with("Super") {
                self.meta_held = pressed;
            } else if let Some((r, a)) = self.recording.filter(|_| pressed && !repeat && !is_modifier(name)) {
                self.rows[r].args[a] = shortcut_text(key, modifiers, self.meta_held);
                self.recording = None;
            }
        }
        // Notice plug/unplug while the window is open.
        if self.tablet.is_some() != Tablet::find().is_some() {
            *self = App::load();
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));

        egui::CentralPanel::default().show(ui, |ui| {
            let Some(pad) = self.tablet.as_ref().map(|t| t.pad_name.clone()) else {
                ui.heading("Connect your Wacom Intuos4 Medium (USB 056a:00b9)");
                ui.label("This window picks the tablet up as soon as it is plugged in.");
                return;
            };
            ui.horizontal(|ui| {
                ui.heading(pad);
                ui.label("Keys are numbered top to bottom. The KDE name is what System Settings → Drawing Tablet → Pad shows.");
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(ui.available_height() - 60.0).show(ui, |ui| {
                egui::Grid::new("controls").striped(true).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.strong("Control");
                    ui.strong("What it does (saved to KDE)");
                    ui.strong("Key display (Intuosity only)");
                    ui.strong("Preview");
                    ui.end_row();
                    for i in 0..self.rows.len() {
                        self.row_ui(ui, i);
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    self.apply();
                }
                if ui.button("Revert").clicked() {
                    *self = App::load();
                }
                ui.label(&self.status);
            });
        });
    }
}

impl App {
    fn row_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let App { rows, recording, picker, .. } = self;
        let row = &mut rows[i];
        let ring = matches!(row.control, Control::Ring(_));
        ui.label(row.control.label());

        ui.vertical(|ui| {
            let kinds: &[(&str, &str)] = if ring {
                &[("default", "Application defined"), ("disabled", "Disabled"), ("keys", "Keyboard keys"), ("scroll", "Scroll")]
            } else {
                &[("default", "Application defined"), ("disabled", "Disabled"), ("key", "Keyboard shortcut"), ("mouse", "Mouse click")]
            };
            if row.kind == "other" {
                ui.label(format!("KDE value {:?} (not editable here, left unchanged)", row.args[0]));
            } else {
                let current = kinds.iter().find(|(k, _)| *k == row.kind).map_or("?", |(_, n)| n);
                egui::ComboBox::from_id_salt(("kind", i)).selected_text(current).show_ui(ui, |ui| {
                    for (k, name) in kinds {
                        ui.selectable_value(&mut row.kind, k.to_string(), *name);
                    }
                });
            }
            // Text field plus a Record toggle; the key press itself is caught in `ui()`.
            let mut record = |ui: &mut egui::Ui, a: usize, hint: &str, row: &mut Row| {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut row.args[a]).hint_text(hint).desired_width(120.0));
                    let active = *recording == Some((i, a));
                    if ui.selectable_label(active, if active { "Press keys…" } else { "Record" }).clicked() {
                        *recording = if active { None } else { Some((i, a)) };
                    }
                });
            };
            match row.kind.as_str() {
                "key" => record(ui, 0, "e.g. Ctrl+Z", row),
                "keys" => {
                    record(ui, 0, "turn one way", row);
                    record(ui, 1, "turn other way", row);
                    ui.horizontal(|ui| {
                        ui.label("Threshold");
                        ui.add(egui::TextEdit::singleline(&mut row.args[2]).hint_text("120").desired_width(50.0));
                    });
                }
                "mouse" => {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("mouse", i)).selected_text(&row.args[0]).show_ui(ui, |ui| {
                            for b in ["left", "right", "middle"] {
                                ui.selectable_value(&mut row.args[0], b.to_string(), b);
                            }
                        });
                        ui.add(egui::TextEdit::singleline(&mut row.args[1]).hint_text("modifiers, e.g. Ctrl").desired_width(120.0));
                    });
                }
                _ => {}
            }
            if !row.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &row.error);
            }
        });

        // A key display shows what this key does in KDE right now (as edited, before Apply).
        let shortcut = if row.kind == "key" { row.args[0].clone() } else { kde::describe(Some(&kde_value(row))) };
        match &mut row.label {
            None => {
                ui.label("");
                ui.label("");
            }
            Some(l) => {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        for (k, name) in [("shortcut", "Shortcut"), ("text", "Text"), ("icon", "Icon"), ("blank", "Blank")] {
                            ui.radio_value(&mut l.kind, k, name);
                        }
                    });
                    match l.kind {
                        "text" => {
                            ui.add(egui::TextEdit::singleline(&mut l.text).hint_text("label text").desired_width(200.0));
                        }
                        "icon" => {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut l.icon).hint_text("/path/to/icon.png").desired_width(200.0));
                                if ui.add_enabled(picker.is_none(), egui::Button::new("Browse…")).clicked() {
                                    *picker = Some((i, pick_png(&l.icon, ui.ctx().clone())));
                                }
                            });
                        }
                        _ => {}
                    }
                    if l.label().is_ok_and(|now| now != l.loaded) {
                        ui.weak("changed, not applied yet");
                    }
                });
                match preview(ui, l, &shortcut) {
                    Some(Ok(tex)) => {
                        ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(192.0, 96.0)));
                    }
                    Some(Err(e)) => {
                        ui.colored_label(Color32::LIGHT_RED, e);
                    }
                    None => {}
                }
            }
        }
    }
}

/// Open the desktop's file dialog (KDE's, through the XDG portal) on a background thread so the
/// window keeps drawing. The answer arrives on the returned channel.
fn pick_png(current: &str, ctx: egui::Context) -> mpsc::Receiver<Option<PathBuf>> {
    let start = PathBuf::from(current.trim())
        .parent()
        .filter(|d| d.is_dir())
        .map(PathBuf::from)
        .or_else(bundled_icons_dir)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new().set_title("Choose an icon").add_filter("PNG image", &["png"]);
        if let Some(dir) = start {
            dialog = dialog.set_directory(dir);
        }
        let _ = tx.send(dialog.pick_file());
        ctx.request_repaint();
    });
    rx
}

/// The icons a package installed (`/usr/share/intuosity/icons` from the RPM), found through `XDG_DATA_DIRS`.
fn bundled_icons_dir() -> Option<PathBuf> {
    let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty());
    dirs.as_deref()
        .unwrap_or("/usr/local/share:/usr/share") // the XDG spec's default
        .split(':')
        .map(|d| PathBuf::from(d).join("intuosity/icons"))
        .find(|d| d.is_dir())
}

/// The edited action in KDE's stored form, for the preview text (best effort while typing).
fn kde_value(row: &Row) -> String {
    let words = row.words();
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    match kde::parse_action(row.control, &refs) {
        Ok(Some(list)) => kde::encode(&list),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loading any KDE value into the editor and saving it unchanged must give back the same value.
    #[test]
    fn editor_round_trips_kde_values() {
        let cases: [(Control, &[&str]); 7] = [
            (Control::Button(1), &["Key", "Ctrl+Z"]),
            (Control::Button(2), &["Key", "Ctrl+,"]),
            (Control::Button(3), &["Disabled"]),
            (Control::Button(4), &["MouseButton", "273"]),
            (Control::Button(5), &["MouseButton", "272", "100663296"]), // Ctrl+Shift
            (Control::Ring(0), &["AxisKey", "[", "]", "120"]),
            (Control::Ring(1), &["Scroll"]),
        ];
        for (control, stored) in cases {
            let stored: Vec<String> = stored.iter().map(|s| s.to_string()).collect();
            let (kind, args) = from_stored(&stored);
            let row = Row { control, kind, args, loaded: vec![], label: None, error: String::new() };
            let words = row.words();
            let refs: Vec<&str> = words.iter().map(String::as_str).collect();
            assert_eq!(kde::parse_action(control, &refs).unwrap(), Some(stored.clone()), "{stored:?}");
        }
        assert_eq!(from_stored(&[]).0, "default");
        assert_eq!(from_stored(&["TabletToolButton".into(), "331".into()]).0, "other", "unknown kinds are left alone");
    }

    #[test]
    fn recorded_keys_use_qt_names() {
        let ctrl_shift = egui::Modifiers { ctrl: true, shift: true, ..Default::default() };
        assert_eq!(shortcut_text(egui::Key::S, ctrl_shift, false), "Ctrl+Shift+S");
        assert_eq!(shortcut_text(egui::Key::E, egui::Modifiers::NONE, true), "Meta+E");
        assert_eq!(shortcut_text(egui::Key::OpenBracket, egui::Modifiers::NONE, false), "[");
        assert_eq!(shortcut_text(egui::Key::PageUp, egui::Modifiers::NONE, false), "PgUp");
        assert_eq!(shortcut_text(egui::Key::Escape, egui::Modifiers::NONE, false), "Esc");
        assert!(is_modifier(egui::Key::ControlLeft.name()) && is_modifier(egui::Key::ShiftRight.name()));
        assert!(!is_modifier(egui::Key::S.name()));
    }
}
