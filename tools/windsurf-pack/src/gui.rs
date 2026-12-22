//! The window: pick a game folder (or drop it), check the few settings, make the APK.

use crate::icon;
use crate::pack::{self, IconSource, Options, Settings, Stage};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

// ------------------------------------------------------------------ text

pub struct Text {
    pub title: &'static str,
    subtitle: &'static str,
    drop_title: &'static str,
    drop_hint: &'static str,
    drop_release: &'static str,
    game: &'static str,
    name: &'static str,
    name_hint: &'static str,
    program: &'static str,
    no_program: &'static str,
    change: &'static str,
    change_icon: &'static str,
    settings: &'static str,
    graphics: &'static str,
    graphics_hint: &'static str,
    gpu: &'static str,
    gpu_hint: &'static str,
    controls: &'static str,
    keyboard: &'static str,
    show_pad: &'static str,
    advanced: &'static str,
    registry: &'static str,
    registry_none: &'static str,
    registry_hint: &'static str,
    registry_add: &'static str,
    add: &'static str,
    package: &'static str,
    package_bad: &'static str,
    args: &'static str,
    args_hint: &'static str,
    icon: &'static str,
    icon_exe: &'static str,
    icon_file: &'static str,
    icon_keep: &'static str,
    base: &'static str,
    base_latest: &'static str,
    base_file: &'static str,
    browse: &'static str,
    create: &'static str,
    working: &'static str,
    dont_close: &'static str,
    stage_template: &'static str,
    stage_payload: &'static str,
    stage_apk: &'static str,
    stage_sign: &'static str,
    done: &'static str,
    done_hint: &'static str,
    done_hint_split: &'static str,
    open_folder: &'static str,
    another: &'static str,
    failed: &'static str,
    back: &'static str,
    legal: &'static str,
}

const EN: Text = Text {
    title: "WindSurf Pack",
    subtitle: "Turn a Windows game into an Android app",
    drop_title: "Drop the game folder here",
    drop_hint: "or click to choose it — the program is found by itself",
    drop_release: "Release to add the game",
    game: "Game",
    name: "App name",
    name_hint: "The name under the icon",
    program: "Program to start",
    no_program: "There is no .exe in this folder",
    change: "Change…",
    change_icon: "Click to choose another icon",
    settings: "Settings",
    graphics: "Graphics",
    graphics_hint: "Vulkan is the fastest; try OpenGL or GDI if the game shows nothing",
    gpu: "Phone GPU",
    gpu_hint: "Adreno: Snapdragon phones. Mali: MediaTek Dimensity/Helio, Exynos, Tensor. The WindSurf Installer app tells you which one you have.",
    controls: "Controller",
    keyboard: "Keyboard keys",
    show_pad: "On-screen pad",
    advanced: "Advanced",
    registry: "Registry",
    registry_none: "No settings of this game found in the registry",
    registry_hint: "The game's settings on this PC (written by its setup) go into the APK, so the game does not ask for them again",
    registry_add: "Another key, e.g. HKCU\\Software\\Company\\Game",
    add: "Add",
    package: "Package name",
    package_bad: "Only letters, digits and dots, at least two parts (e.g. windsurf.game.mafia)",
    args: "Arguments",
    args_hint: "Optional, e.g. -window",
    icon: "Icon",
    icon_exe: "From the program",
    icon_file: "Image file",
    icon_keep: "WindSurf's",
    base: "WindSurf APK",
    base_latest: "Latest release",
    base_file: "A file",
    browse: "Browse…",
    create: "Create APK",
    working: "Creating the APK",
    dont_close: "Big games take a few minutes. Keep this window open.",
    stage_template: "Download WindSurf",
    stage_payload: "Pack the game",
    stage_apk: "Write the APK",
    stage_sign: "Sign",
    done: "The APK is ready",
    done_hint: "Copy it to the phone and open it to install. On its first start the app unpacks the game: that takes a few minutes, then it starts by itself.",
    done_hint_split: "The game does not fit in one APK (4 GiB at most), so its data is in the .obb file next to it. Copy both to the phone's Download folder, then install the APK and open it: on its first start it unpacks the game from the .obb (a few minutes) and offers to delete it.",
    open_folder: "Show in folder",
    another: "Pack another game",
    failed: "Something went wrong",
    back: "Back",
    legal: "Only pack games you legally own. The APK is for your own devices: do not share it.",
};

const IT: Text = Text {
    title: "WindSurf Pack",
    subtitle: "Trasforma un gioco Windows in un'app Android",
    drop_title: "Trascina qui la cartella del gioco",
    drop_hint: "oppure clicca per sceglierla — il programma lo trovo da solo",
    drop_release: "Rilascia per aggiungere il gioco",
    game: "Gioco",
    name: "Nome dell'app",
    name_hint: "Il nome sotto l'icona",
    program: "Programma da avviare",
    no_program: "In questa cartella non c'è nessun .exe",
    change: "Cambia…",
    change_icon: "Clicca per scegliere un'altra icona",
    settings: "Impostazioni",
    graphics: "Grafica",
    graphics_hint: "Vulkan è la più veloce; prova OpenGL o GDI se il gioco non mostra niente",
    gpu: "GPU del telefono",
    gpu_hint: "Adreno: telefoni Snapdragon. Mali: MediaTek Dimensity/Helio, Exynos, Tensor. L'app WindSurf Installer ti dice quale hai.",
    controls: "Controller",
    keyboard: "Tasti della tastiera",
    show_pad: "Pad sullo schermo",
    advanced: "Avanzate",
    registry: "Registro",
    registry_none: "Nessuna impostazione del gioco trovata nel registro",
    registry_hint: "Le impostazioni del gioco su questo PC (scritte dal suo setup) vanno nell'APK, così il gioco non le richiede",
    registry_add: "Un'altra chiave, es. HKCU\\Software\\Azienda\\Gioco",
    add: "Aggiungi",
    package: "Nome del pacchetto",
    package_bad: "Solo lettere, cifre e punti, almeno due parti (es. windsurf.game.mafia)",
    args: "Argomenti",
    args_hint: "Facoltativi, es. -window",
    icon: "Icona",
    icon_exe: "Dal programma",
    icon_file: "File immagine",
    icon_keep: "Quella di WindSurf",
    base: "APK di WindSurf",
    base_latest: "Ultima release",
    base_file: "Un file",
    browse: "Sfoglia…",
    create: "Crea APK",
    working: "Creazione dell'APK",
    dont_close: "Per i giochi grandi servono alcuni minuti. Tieni aperta questa finestra.",
    stage_template: "Download di WindSurf",
    stage_payload: "Compressione del gioco",
    stage_apk: "Scrittura dell'APK",
    stage_sign: "Firma",
    done: "L'APK è pronto",
    done_hint: "Copialo sul telefono e aprilo per installarlo. Al primo avvio l'app estrae il gioco: ci vuole qualche minuto, poi parte da sola.",
    done_hint_split: "Il gioco non sta in un solo APK (massimo 4 GiB), quindi i suoi dati sono nel file .obb accanto. Copia entrambi nella cartella Download del telefono, poi installa l'APK e aprilo: al primo avvio estrae il gioco dall'.obb (qualche minuto) e propone di cancellarlo.",
    open_folder: "Mostra nella cartella",
    another: "Crea un altro gioco",
    failed: "Qualcosa è andato storto",
    back: "Indietro",
    legal: "Crea APK solo di giochi che possiedi legalmente. L'APK è per i tuoi dispositivi: non condividerlo.",
};

pub fn text() -> &'static Text {
    #[cfg(windows)]
    {
        let lang = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if lang & 0x3ff == 0x10 {
            return &IT;
        }
    }
    &EN
}

// ------------------------------------------------------------------ look

const BG: Color32 = Color32::from_rgb(0x0e, 0x11, 0x17);
const CARD: Color32 = Color32::from_rgb(0x17, 0x1b, 0x24);
const FIELD: Color32 = Color32::from_rgb(0x10, 0x13, 0x1a);
const RAISED: Color32 = Color32::from_rgb(0x22, 0x28, 0x34);
const HOVER: Color32 = Color32::from_rgb(0x2b, 0x33, 0x42);
const BORDER: Color32 = Color32::from_rgb(0x2a, 0x30, 0x3d);
const TEXT: Color32 = Color32::from_rgb(0xe7, 0xea, 0xf0);
const MUTED: Color32 = Color32::from_rgb(0x8b, 0x94, 0xa7);
const ACCENT: Color32 = Color32::from_rgb(0x1f, 0xa2, 0xf5);
const ACCENT_HI: Color32 = Color32::from_rgb(0x4c, 0xb8, 0xff);
const OK: Color32 = Color32::from_rgb(0x3e, 0xcf, 0x8e);
const ERR: Color32 = Color32::from_rgb(0xff, 0x5d, 0x6c);

const LOGO: &[u8] = include_bytes!("../../../android/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png");

fn style(ctx: &egui::Context) {
    use egui::{FontFamily::Proportional, TextStyle};
    let mut s = (*ctx.style()).clone();
    s.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, Proportional)),
        (TextStyle::Body, FontId::new(14.5, Proportional)),
        (TextStyle::Button, FontId::new(14.5, Proportional)),
        (TextStyle::Small, FontId::new(12.0, Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, egui::FontFamily::Monospace)),
    ]
    .into();
    s.spacing.item_spacing = egui::vec2(8.0, 8.0);
    s.spacing.button_padding = egui::vec2(14.0, 6.0);
    s.spacing.interact_size.y = 30.0;
    s.spacing.combo_height = 300.0;

    let v = &mut s.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = FIELD;
    v.text_edit_bg_color = Some(FIELD);
    v.faint_bg_color = CARD;
    v.hyperlink_color = ACCENT_HI;
    v.override_text_color = None;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0f32, ACCENT_HI);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0f32, BORDER);
    let r = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0f32, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0f32, TEXT);
    w.noninteractive.corner_radius = r;
    for (st, fill) in [(&mut w.inactive, RAISED), (&mut w.hovered, HOVER), (&mut w.active, HOVER), (&mut w.open, RAISED)] {
        st.bg_fill = fill;
        st.weak_bg_fill = fill;
        st.corner_radius = r;
        st.expansion = 0.0;
        st.fg_stroke = Stroke::new(1.5f32, TEXT);
    }
    w.inactive.bg_stroke = Stroke::new(1.0f32, BORDER);
    w.hovered.bg_stroke = Stroke::new(1.0f32, ACCENT.gamma_multiply(0.7));
    w.active.bg_stroke = Stroke::new(1.0f32, ACCENT);
    w.open.bg_stroke = Stroke::new(1.0f32, ACCENT);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, s);
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title.to_uppercase()).size(11.5f32).color(MUTED).strong());
    ui.add_space(2.0);
}

fn field_label(ui: &mut egui::Ui, s: &str) -> egui::Response {
    ui.label(RichText::new(s).color(MUTED).size(13.0f32))
}

fn primary(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(label).size(15.5f32).strong().color(Color32::WHITE))
        .fill(if enabled { ACCENT } else { RAISED })
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(170.0, 40.0));
    ui.add_enabled(enabled, b).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn secondary(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(egui::Button::new(label).corner_radius(CornerRadius::same(10)).min_size(egui::vec2(0.0, 40.0)))
}

fn text_field(ui: &mut egui::Ui, value: &mut String, hint: &str, bad: bool) -> egui::Response {
    let r = ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(MUTED.gamma_multiply(0.7)))
            .margin(Margin::symmetric(10, 7))
            .desired_width(f32::INFINITY),
    );
    if bad {
        ui.painter().rect_stroke(r.rect, CornerRadius::same(8), Stroke::new(1.5f32, ERR), StrokeKind::Inside);
    }
    r
}

/// A row of buttons, one of them chosen.
fn segmented(ui: &mut egui::Ui, value: &mut u8, options: &[&str]) {
    egui::Frame::new().fill(FIELD).stroke(Stroke::new(1.0f32, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, label) in options.iter().enumerate() {
                let on = *value as usize == i;
                let b = egui::Button::new(RichText::new(*label).color(if on { Color32::WHITE } else { MUTED }).strong())
                    .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(egui::vec2(96.0, 28.0));
                if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *value = i as u8;
                }
            }
        });
    });
}

/// An on/off switch with its label.
fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) {
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(40.0, 22.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let label_resp = ui.add(egui::Label::new(RichText::new(label).color(TEXT)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() || label_resp.clicked() {
            *on = !*on;
        }
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(11), RAISED.lerp_to_gamma(ACCENT, t));
        let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
        p.circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    });
}

// ------------------------------------------------------------------ state

enum Msg {
    Progress(Stage, f32),
    Done(Result<pack::Done, String>),
}

#[derive(Clone, PartialEq)]
enum IconKey {
    Exe(PathBuf),
    File(PathBuf),
    Keep,
}

pub struct App {
    folder: String,
    programs: Vec<String>,
    program: usize,
    title: String,
    package: String,
    package_edited: bool,
    args: String,
    icon_mode: u8,
    icon_file: String,
    template_mode: u8,
    template_file: String,
    renderer: u8,
    gpu: u8,
    dxvk: bool,
    xinput: u8,
    show_pad: bool,
    rx: Option<mpsc::Receiver<Msg>>,
    stage: (Stage, f32),
    result: Option<Result<pack::Done, String>>,
    logo: egui::TextureHandle,
    icon_key: Option<IconKey>,
    icon_tex: Option<egui::TextureHandle>,
    icon_rx: Option<mpsc::Receiver<(IconKey, Option<egui::ColorImage>)>>,
    /// Registry keys to carry over, and whether each is chosen.
    reg_keys: Vec<(String, bool)>,
    reg_for: Option<PathBuf>,
    reg_rx: Option<mpsc::Receiver<(PathBuf, Vec<String>)>>,
    reg_new: String,
}

fn color_image(png: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        style(&cc.egui_ctx);
        let logo = cc.egui_ctx.load_texture("logo", color_image(LOGO).unwrap_or_default(), egui::TextureOptions::LINEAR);
        App {
            folder: String::new(),
            programs: Vec::new(),
            program: 0,
            title: String::new(),
            package: String::new(),
            package_edited: false,
            args: String::new(),
            icon_mode: 0,
            icon_file: String::new(),
            template_mode: 0,
            template_file: String::new(),
            renderer: 0,
            gpu: 0,
            dxvk: false,
            xinput: 0,
            show_pad: true,
            rx: None,
            stage: (Stage::Template, -1.0),
            result: None,
            logo,
            icon_key: None,
            icon_tex: None,
            icon_rx: None,
            reg_keys: Vec::new(),
            reg_for: None,
            reg_rx: None,
            reg_new: String::new(),
        }
    }

    fn set_folder(&mut self, folder: PathBuf, exe: Option<String>) {
        self.folder = folder.display().to_string();
        self.programs = pack::find_programs(&folder);
        self.program = 0;
        if let Some(exe) = exe {
            match self.programs.iter().position(|p| p.eq_ignore_ascii_case(&exe)) {
                Some(i) => self.program = i,
                None => self.programs.insert(0, exe),
            }
        }
        self.title = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.package_edited = false;
        self.package = pack::package_for(&self.title);
        self.result = None;
    }

    /// A dropped (or chosen) folder, or a program inside the game's folder.
    fn take_path(&mut self, path: &Path) {
        if path.is_dir() {
            self.set_folder(path.to_path_buf(), None);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            if let Some(dir) = path.parent() {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                self.set_folder(dir.to_path_buf(), name);
            }
        }
    }

    fn reset(&mut self) {
        self.folder.clear();
        self.programs.clear();
        self.title.clear();
        self.package.clear();
        self.args.clear();
        self.result = None;
        self.icon_key = None;
        self.icon_tex = None;
        self.reg_keys.clear();
        self.reg_for = None;
    }

    /// Looks for the program's registry keys in the background when the program changes.
    fn update_registry(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.reg_rx {
            if let Ok((exe, keys)) = rx.try_recv() {
                self.reg_rx = None;
                if Some(&exe) == self.reg_for.as_ref() {
                    self.reg_keys = keys.into_iter().map(|k| (k, true)).collect();
                }
            }
        }
        let Some(p) = self.programs.get(self.program) else { return };
        let exe = Path::new(&self.folder).join(p);
        if self.reg_for.as_ref() == Some(&exe) {
            return;
        }
        self.reg_for = Some(exe.clone());
        self.reg_keys.clear();
        let title = self.title.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let keys = crate::registry::suggest(&exe, &title);
            let _ = tx.send((exe, keys));
            ctx.request_repaint();
        });
        self.reg_rx = Some(rx);
    }

    fn wanted_icon(&self) -> Option<IconKey> {
        match self.icon_mode {
            0 => self.programs.get(self.program).map(|p| IconKey::Exe(Path::new(&self.folder).join(p))),
            1 if !self.icon_file.is_empty() => Some(IconKey::File(PathBuf::from(&self.icon_file))),
            _ => Some(IconKey::Keep),
        }
    }

    /// Loads the icon preview in the background when what it shows changes.
    fn update_icon(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.icon_rx {
            if let Ok((key, img)) = rx.try_recv() {
                self.icon_rx = None;
                if Some(&key) == self.icon_key.as_ref() {
                    self.icon_tex = img.map(|i| ctx.load_texture("icon", i, egui::TextureOptions::LINEAR));
                }
            }
        }
        let want = self.wanted_icon();
        if want == self.icon_key {
            return;
        }
        self.icon_key = want.clone();
        self.icon_tex = None;
        let Some(key) = want else { return };
        if key == IconKey::Keep {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let img = match &key {
                IconKey::Exe(p) => icon::from_exe(p),
                IconKey::File(p) => icon::from_file(p),
                IconKey::Keep => unreachable!(),
            };
            let img = img.ok().and_then(|i| icon::png(&i, 192).ok()).and_then(|p| color_image(&p));
            let _ = tx.send((key, img));
            ctx.request_repaint();
        });
        self.icon_rx = Some(rx);
    }

    fn ready(&self) -> bool {
        !self.programs.is_empty()
            && !self.title.trim().is_empty()
            && pack::valid_package(self.package.trim())
            && (self.icon_mode != 1 || !self.icon_file.is_empty())
            && (self.template_mode != 1 || !self.template_file.is_empty())
    }

    fn start(&mut self, ctx: &egui::Context, out: PathBuf) {
        let opts = Options {
            folder: PathBuf::from(&self.folder),
            exe: self.programs[self.program].clone(),
            args: self.args.clone(),
            title: self.title.trim().to_string(),
            package: self.package.trim().to_string(),
            icon: match self.icon_mode {
                0 => IconSource::FromExe,
                1 => IconSource::File(PathBuf::from(&self.icon_file)),
                _ => IconSource::Keep,
            },
            template: (self.template_mode == 1).then(|| PathBuf::from(&self.template_file)),
            gpu: ["adreno", "mali"][self.gpu as usize].into(),
            out,
            settings: Settings {
                renderer: ["vulkan", "opengl", "gdi"][self.renderer as usize].into(),
                dxvk: self.dxvk,
                input_mode: if self.xinput == 1 { "xinput" } else { "keyboard" }.into(),
                show_overlay: self.show_pad,
            },
            registry: self.reg_keys.iter().filter(|k| k.1).map(|k| k.0.clone()).collect(),
            separate_data: false,
        };
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut last = (Stage::Template, 0.0f32);
            let r = pack::run(&opts, &mut |stage, f, _| {
                if stage != last.0 || (f - last.1).abs() >= 0.004 || f <= 0.0 {
                    last = (stage, f);
                    let _ = tx.send(Msg::Progress(stage, f));
                    ctx.request_repaint();
                }
            });
            let _ = tx.send(Msg::Done(r.map_err(|e| format!("{e:#}"))));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.stage = (if self.template_mode == 1 { Stage::Payload } else { Stage::Template }, -1.0);
        self.result = None;
    }

    fn choose_out(&mut self, ctx: &egui::Context) {
        let name: String = self.title.trim().chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let mut dialog = rfd::FileDialog::new().set_file_name(format!("{name}.apk")).add_filter("APK", &["apk"]);
        if let Some(parent) = Path::new(&self.folder).parent() {
            dialog = dialog.set_directory(parent);
        }
        if let Some(out) = dialog.save_file() {
            self.start(ctx, out);
        }
    }

    fn icon_image(&self, size: f32) -> egui::Image<'_> {
        let tex = self.icon_tex.as_ref().unwrap_or(&self.logo);
        egui::Image::from_texture(egui::load::SizedTexture::from_handle(tex)).fit_to_exact_size(Vec2::splat(size)).corner_radius(CornerRadius::same(14))
    }

    // -------------------------------------------------------------- screens

    fn header(&self, ui: &mut egui::Ui, t: &Text) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::from_texture(egui::load::SizedTexture::from_handle(&self.logo)).fit_to_exact_size(Vec2::splat(40.0)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(t.title).size(20.0f32).strong().color(TEXT));
                ui.label(RichText::new(t.subtitle).size(13.0f32).color(MUTED));
            });
        });
    }

    fn drop_zone(&mut self, ui: &mut egui::Ui, t: &Text) {
        let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let size = egui::vec2(ui.available_width(), ui.available_height().max(260.0));
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = hovering || resp.hovered();
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(16), if hot { ACCENT.gamma_multiply(0.08) } else { CARD });
        // dashed border
        let border = if hot { ACCENT } else { BORDER.gamma_multiply(1.6) };
        let r = rect.shrink(1.0);
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        for w in pts.windows(2) {
            p.add(egui::Shape::dashed_line(&[w[0], w[1]], Stroke::new(1.5f32, border), 9.0, 6.0));
        }
        let c = rect.center();
        let ic = c - egui::vec2(0.0, 52.0);
        p.circle_filled(ic, 40.0, if hot { ACCENT } else { RAISED });
        folder_glyph(p, ic, if hot { Color32::WHITE } else { ACCENT_HI });
        let title = if hovering { t.drop_release } else { t.drop_title };
        p.text(c + egui::vec2(0.0, 12.0), Align2::CENTER_CENTER, title, FontId::proportional(20.0f32), TEXT);
        p.text(c + egui::vec2(0.0, 42.0), Align2::CENTER_CENTER, t.drop_hint, FontId::proportional(14.0f32), MUTED);
        if resp.clicked() {
            if let Some(f) = rfd::FileDialog::new().pick_folder() {
                self.take_path(&f);
            }
        }
    }

    fn form(&mut self, ui: &mut egui::Ui, t: &Text) {
        card(ui, |ui| {
            section(ui, t.game);
            ui.horizontal_top(|ui| {
                let icon = ui.add(self.icon_image(112.0).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t.change_icon);
                if self.icon_rx.is_some() {
                    ui.put(egui::Rect::from_center_size(icon.rect.center(), Vec2::splat(28.0)), egui::Spinner::new());
                }
                if icon.clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("PNG / ICO / EXE", &["png", "ico", "exe"]).pick_file() {
                        self.icon_file = f.display().to_string();
                        self.icon_mode = 1;
                    }
                }
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    field_label(ui, t.name);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.title)
                            .hint_text(t.name_hint)
                            .font(FontId::proportional(18.0f32))
                            .margin(Margin::symmetric(10, 7))
                            .desired_width(f32::INFINITY),
                    );
                    if r.changed() && !self.package_edited {
                        self.package = pack::package_for(&self.title);
                    }
                    ui.add_space(2.0);
                    field_label(ui, t.program);
                    if self.programs.is_empty() {
                        ui.label(RichText::new(format!("⚠  {}", t.no_program)).color(ERR));
                    } else {
                        let w = ui.available_width();
                        ui.spacing_mut().button_padding.y = 8.0;
                        egui::ComboBox::from_id_salt("program")
                            .width(w)
                            .height(320.0)
                            .selected_text(RichText::new(format!("▶  {}", self.programs[self.program])))
                            .show_ui(ui, |ui| {
                                for (i, p) in self.programs.iter().enumerate() {
                                    ui.selectable_value(&mut self.program, i, p);
                                }
                            });
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&self.folder).color(MUTED).size(13.0f32)).truncate().halign(Align::Min)).on_hover_text(&self.folder);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t.change).clicked() {
                        if let Some(f) = rfd::FileDialog::new().set_directory(&self.folder).pick_folder() {
                            self.take_path(&f);
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            section(ui, t.settings);
            egui::Grid::new("settings").num_columns(2).spacing([18.0, 12.0]).show(ui, |ui| {
                field_label(ui, t.graphics);
                ui.horizontal(|ui| {
                    segmented(ui, &mut self.renderer, &["Vulkan", "OpenGL", "GDI"]);
                    ui.add_space(8.0);
                    switch(ui, &mut self.dxvk, "DXVK");
                })
                .response
                .on_hover_text(t.graphics_hint);
                ui.end_row();

                field_label(ui, t.gpu);
                ui.horizontal(|ui| segmented(ui, &mut self.gpu, &["Adreno", "Mali"])).response.on_hover_text(t.gpu_hint);
                ui.end_row();

                field_label(ui, t.controls);
                ui.horizontal(|ui| {
                    segmented(ui, &mut self.xinput, &[t.keyboard, "XInput"]);
                    ui.add_space(8.0);
                    switch(ui, &mut self.show_pad, t.show_pad);
                });
                ui.end_row();

                field_label(ui, t.registry).on_hover_text(t.registry_hint);
                ui.vertical(|ui| {
                    if self.reg_rx.is_some() {
                        ui.spinner();
                    } else if self.reg_keys.is_empty() {
                        ui.label(RichText::new(t.registry_none).color(MUTED).size(13.0f32));
                    }
                    for (k, on) in &mut self.reg_keys {
                        switch(ui, on, k);
                    }
                })
                .response
                .on_hover_text(t.registry_hint);
                ui.end_row();
            });
        });

        ui.add_space(10.0);
        egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0f32, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(18, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::CollapsingHeader::new(RichText::new(t.advanced).color(MUTED).strong()).id_salt("advanced").show(ui, |ui| {
                ui.add_space(4.0);
                egui::Grid::new("advanced").num_columns(2).spacing([18.0, 10.0]).min_col_width(130.0).show(ui, |ui| {
                    field_label(ui, t.package);
                    ui.vertical(|ui| {
                        let bad = !pack::valid_package(self.package.trim());
                        if text_field(ui, &mut self.package, "windsurf.game.name", bad).changed() {
                            self.package_edited = true;
                        }
                        if bad {
                            ui.label(RichText::new(t.package_bad).color(ERR).size(12.0f32));
                        }
                    });
                    ui.end_row();

                    field_label(ui, t.args);
                    text_field(ui, &mut self.args, t.args_hint, false);
                    ui.end_row();

                    field_label(ui, t.registry);
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 100.0;
                        ui.add_sized([w.max(120.0), 30.0], egui::TextEdit::singleline(&mut self.reg_new).hint_text(t.registry_add).margin(Margin::symmetric(8, 6)));
                        let key = self.reg_new.trim().trim_matches('\\').to_string();
                        let ok = key.to_ascii_uppercase().starts_with("HKCU\\") || key.to_ascii_uppercase().starts_with("HKLM\\")
                            || key.to_ascii_uppercase().starts_with("HKEY_");
                        if ui.add_enabled(ok, egui::Button::new(t.add)).clicked() {
                            if !self.reg_keys.iter().any(|k| k.0.eq_ignore_ascii_case(&key)) {
                                self.reg_keys.push((key, true));
                            }
                            self.reg_new.clear();
                        }
                    });
                    ui.end_row();

                    field_label(ui, t.icon);
                    ui.vertical(|ui| {
                        segmented(ui, &mut self.icon_mode, &[t.icon_exe, t.icon_file, t.icon_keep]);
                        if self.icon_mode == 1 {
                            file_row(ui, &mut self.icon_file, t.browse, "PNG / ICO / EXE", &["png", "ico", "exe"]);
                        }
                    });
                    ui.end_row();

                    field_label(ui, t.base);
                    ui.vertical(|ui| {
                        segmented(ui, &mut self.template_mode, &[t.base_latest, t.base_file]);
                        if self.template_mode == 1 {
                            file_row(ui, &mut self.template_file, t.browse, "APK", &["apk"]);
                        }
                    });
                    ui.end_row();
                });
            });
        });
    }

    fn working(&self, ui: &mut egui::Ui, t: &Text) {
        let (stage, f) = self.stage;
        let steps: &[(Stage, &str)] = if self.template_mode == 1 {
            &[(Stage::Payload, t.stage_payload), (Stage::Apk, t.stage_apk), (Stage::Sign, t.stage_sign)]
        } else {
            &[(Stage::Template, t.stage_template), (Stage::Payload, t.stage_payload), (Stage::Apk, t.stage_apk), (Stage::Sign, t.stage_sign)]
        };
        let current = steps.iter().position(|s| s.0 == stage).unwrap_or(0);
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.add(self.icon_image(96.0));
            ui.add_space(6.0);
            ui.label(RichText::new(self.title.trim()).size(22.0f32).strong().color(TEXT));
            ui.label(RichText::new(t.working).color(MUTED));
        });
        ui.add_space(22.0);
        card(ui, |ui| {
            // stepper
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 64.0), Sense::hover());
            let p = ui.painter();
            let n = steps.len();
            let x = |i: usize| rect.left() + w * (i as f32 + 0.5) / n as f32;
            let y = rect.top() + 16.0;
            for i in 0..n - 1 {
                let col = if i < current { OK } else { BORDER };
                p.line_segment([egui::pos2(x(i) + 18.0, y), egui::pos2(x(i + 1) - 18.0, y)], Stroke::new(2.0f32, col));
            }
            for (i, (_, label)) in steps.iter().enumerate() {
                let c = egui::pos2(x(i), y);
                let (fill, glyph, txt) = if i < current {
                    (OK, "✔".to_string(), TEXT)
                } else if i == current {
                    (ACCENT, (i + 1).to_string(), TEXT)
                } else {
                    (RAISED, (i + 1).to_string(), MUTED)
                };
                p.circle_filled(c, 14.0, fill);
                p.text(c, Align2::CENTER_CENTER, glyph, FontId::proportional(14.0f32), Color32::WHITE);
                p.text(egui::pos2(c.x, rect.top() + 46.0), Align2::CENTER_CENTER, *label, FontId::proportional(13.0f32), txt);
            }
            ui.add_space(14.0);
            let bar = egui::ProgressBar::new(f.max(0.0))
                .fill(ACCENT)
                .corner_radius(CornerRadius::same(6))
                .desired_height(12.0)
                .animate(f < 0.0);
            ui.add(bar);
            ui.horizontal(|ui| {
                ui.label(RichText::new(steps[current].1).color(MUTED).size(13.0f32));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if f >= 0.0 {
                        ui.label(RichText::new(format!("{:.0}%", f * 100.0)).strong().color(TEXT));
                    } else {
                        ui.spinner();
                    }
                });
            });
        });
        ui.add_space(10.0);
        ui.vertical_centered(|ui| ui.label(RichText::new(t.dont_close).color(MUTED).size(13.0f32)));
    }

    fn finished(&mut self, ui: &mut egui::Ui, t: &Text) {
        let Some(result) = &self.result else { return };
        let mut again = false;
        let mut back = false;
        ui.add_space(30.0);
        match result {
            Ok(d) => {
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(76.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 38.0, OK.gamma_multiply(0.18));
                    ui.painter().circle_filled(rect.center(), 28.0, OK);
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "✔", FontId::proportional(28.0f32), Color32::WHITE);
                    ui.add_space(8.0);
                    ui.label(RichText::new(t.done).size(24.0f32).strong().color(TEXT));
                });
                ui.add_space(16.0);
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(self.icon_image(64.0));
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            let name = d.out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            ui.label(RichText::new(name).size(17.0f32).strong().color(TEXT));
                            ui.label(RichText::new(format!("{}  ·  {}", size_text(d.size), d.package)).color(MUTED).size(13.0f32));
                            ui.add(egui::Label::new(RichText::new(d.out.display().to_string()).color(MUTED).size(12.0f32)).truncate());
                        });
                    });
                    if let Some(data) = &d.data_file {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_space(70.0);
                            let name = data.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let size = std::fs::metadata(data).map(|m| m.len()).unwrap_or(0);
                            ui.label(RichText::new(format!("+ {name}")).size(15.0f32).strong().color(TEXT));
                            ui.label(RichText::new(size_text(size)).color(MUTED).size(13.0f32));
                        });
                    }
                    ui.add_space(8.0);
                    let hint = if d.data_file.is_some() { t.done_hint_split } else { t.done_hint };
                    ui.label(RichText::new(hint).color(if d.data_file.is_some() { TEXT } else { MUTED }).size(13.5f32));
                });
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let total = 230.0 + 200.0;
                    ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                    if primary(ui, t.open_folder, true).clicked() {
                        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", d.out.display())).spawn();
                    }
                    if secondary(ui, t.another).clicked() {
                        again = true;
                    }
                });
            }
            Err(e) => {
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(76.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 38.0, ERR.gamma_multiply(0.18));
                    ui.painter().circle_filled(rect.center(), 28.0, ERR);
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "✖", FontId::proportional(26.0f32), Color32::WHITE);
                    ui.add_space(8.0);
                    ui.label(RichText::new(t.failed).size(24.0f32).strong().color(TEXT));
                });
                ui.add_space(16.0);
                card(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(e).color(ERR).monospace()).selectable(true));
                    });
                });
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    if secondary(ui, t.back).clicked() {
                        back = true;
                    }
                });
            }
        }
        if again {
            self.reset();
        } else if back {
            self.result = None;
        }
    }
}

/// A folder drawn with two shapes: its tab and its body.
fn folder_glyph(p: &egui::Painter, c: egui::Pos2, col: Color32) {
    let body = egui::Rect::from_center_size(c + egui::vec2(0.0, 3.0), egui::vec2(36.0, 25.0));
    let tab = egui::Rect::from_min_size(body.left_top() - egui::vec2(0.0, 5.0), egui::vec2(15.0, 8.0));
    p.rect_filled(tab, CornerRadius::same(2), col.gamma_multiply(0.75));
    p.rect_filled(body, CornerRadius::same(4), col);
    p.line_segment([egui::pos2(body.left() + 7.0, body.center().y + 2.0), egui::pos2(body.right() - 7.0, body.center().y + 2.0)], Stroke::new(2.0f32, RAISED.gamma_multiply(0.6)));
}

fn file_row(ui: &mut egui::Ui, path: &mut String, browse: &str, filter: &str, ext: &[&str]) {
    ui.horizontal(|ui| {
        let w = ui.available_width() - 100.0;
        ui.add_sized([w.max(120.0), 30.0], egui::TextEdit::singleline(path).margin(Margin::symmetric(8, 6)));
        if ui.button(browse).clicked() {
            if let Some(f) = rfd::FileDialog::new().add_filter(filter, ext).pick_file() {
                *path = f.display().to_string();
            }
        }
    });
}

fn size_text(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.2} GB", bytes as f64 / (1u64 << 30) as f64)
    } else {
        format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64)
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let t = text();
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Progress(s, f) => self.stage = (s, f),
                    Msg::Done(r) => self.result = Some(r),
                }
            }
            if self.result.is_some() {
                self.rx = None;
            }
        }
        let busy = self.rx.is_some();
        let editing = !busy && self.result.is_none();

        if editing {
            let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
            if let Some(p) = dropped.first() {
                self.take_path(p);
            }
        }
        if editing && !self.folder.is_empty() {
            self.update_icon(ctx);
            self.update_registry(ctx);
        }

        egui::TopBottomPanel::top("header")
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 24, top: 18, bottom: 10 }))
            .show_separator_line(false)
            .show(ctx, |ui| self.header(ui, t));

        egui::TopBottomPanel::bottom("footer")
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 24, top: 10, bottom: 16 }))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let show_button = editing && !self.folder.is_empty();
                    let text_w = ui.available_width() - if show_button { 190.0 } else { 0.0 };
                    ui.add_sized(
                        [text_w, 40.0],
                        egui::Label::new(RichText::new(format!("⚖  {}", t.legal)).color(MUTED).size(12.0f32)).wrap().halign(Align::Min),
                    );
                    if show_button {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let ready = self.ready();
                            if primary(ui, &t.create.to_string(), ready).clicked() {
                                self.choose_out(ctx);
                            }
                        });
                    }
                });
            });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(24, 6))).show(ctx, |ui| {
            if busy {
                self.working(ui, t);
            } else if self.result.is_some() {
                self.finished(ui, t);
            } else if self.folder.is_empty() {
                self.drop_zone(ui, t);
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.form(ui, t));
            }
        });
    }
}

pub fn run(start: Option<PathBuf>) {
    let icon = image::load_from_memory(LOGO).ok().map(|i| {
        let i = i.to_rgba8();
        egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([720.0, 680.0])
        .with_min_inner_size([600.0, 560.0])
        .with_drag_and_drop(true)
        .with_title(text().title);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let _ = eframe::run_native(text().title, options, Box::new(move |cc| {
            let mut app = App::new(cc);
            if let Some(p) = start {
                app.take_path(&p);
            }
            Ok(Box::new(app))
        }));
}
