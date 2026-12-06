#![cfg_attr(windows, windows_subsystem = "windows")]
mod core;
mod cp;
mod extra;

use core::{Options, PlanItem, Rule, Status, UndoLog};
use iced::widget::{
    button, checkbox, column, container, horizontal_space, rich_text, row, scrollable, span, text, text_editor, Space,
};
use iced::{
    border, font, Alignment, Background, Color, Element, Font, Length, Subscription, Task, Theme,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Instant;

const KUFI: Font = Font::with_name("Nem Sans");
const KUFI_BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..Font::with_name("Nem Sans")
};

static LOGO: &[u8] = include_bytes!("../assets/logo.png");

fn main() -> iced::Result {
    iced::application("نيم", App::update, App::view)
        .theme(App::theme)
        .scale_factor(App::scale)
        .subscription(App::subscription)
        .font(include_bytes!("../assets/fonts/NemSans-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/NemSans-Bold.ttf").as_slice())
        .default_font(KUFI)
        .window(iced::window::Settings {
            size: iced::Size::new(1180.0, 760.0),
            icon: iced::window::icon::from_file_data(include_bytes!("../assets/icon64.png"), None).ok(),
            ..Default::default()
        })
        .antialiasing(true)
        .run_with(App::new)
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Preset {
    name: String,
    opts: Options,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Ui {
    mode: u8, // 0 dark, 1 light, 2 amoled, 3 custom
    accent: String,
    custom_bg: String,
    reduce: bool,
    scale: u8,
    autostart: bool,
    start_min: bool,
    confirm: bool,
    dry_run: bool,
    sections: Vec<bool>,
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            mode: 0,
            accent: "#8B6CFF".into(),
            custom_bg: "#14122A".into(),
            reduce: false,
            scale: 1,
            autostart: false,
            start_min: false,
            confirm: false,
            dry_run: false,
            sections: vec![true, true, true, false, false, false, false, false],
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Settings {
    opts: Options,
    ui: Ui,
    presets: Vec<Preset>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct HistEntry {
    ts: u64,
    kind: String, // rename | undo | dry
    count: usize,
    folder: String,
    sample: Vec<(String, String)>,
}

fn data_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("nem-data")
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Main,
    Settings,
    History,
}

struct App {
    page: Page,
    folder: Option<PathBuf>,
    all: Vec<core::FileItem>,
    items: Vec<core::FileItem>,
    series: Option<core::SeriesInfo>,
    presets: Vec<Preset>,
    ui: Ui,
    apply_at: Option<Instant>,
    opts: Options,
    plan: Vec<PlanItem>,
    sugg: Vec<(String, usize)>,
    ext_in: text_editor::Content,
    preset_in: text_editor::Content,
    removal_in: text_editor::Content,
    find_in: text_editor::Content,
    repl_in: text_editor::Content,
    template_in: text_editor::Content,
    prefix_in: text_editor::Content,
    suffix_in: text_editor::Content,
    start_in: text_editor::Content,
    step_in: text_editor::Content,
    newext_in: text_editor::Content,
    datefmt_in: text_editor::Content,
    bg_in: text_editor::Content,
    acc_in: text_editor::Content,
    row_in: text_editor::Content,
    edit_idx: Option<usize>,
    confirming: bool,
    msg: String,
    msg_ok: bool,
    undo: Vec<UndoLog>,
    history: Vec<HistEntry>,
    locked: bool,
    start: Instant,
    reveal: Instant,
    now: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    Removal,
    Find,
    Repl,
    Template,
    Ext,
    PresetName,
    Prefix,
    Suffix,
    Start,
    Step,
    NewExt,
    DateFmt,
    Bg,
    Acc,
    Row,
}

#[derive(Debug, Clone, Copy)]
enum Flag {
    Clean,
    Recursive,
    Pair,
    Regex,
    Arabic,
    Words,
    Symbols,
    Brackets,
    Video,
    FixEnc,
    AutoNum,
    Shorten,
    Protect,
    DryRun,
    Confirm,
    Reduce,
    Autostart,
    StartMin,
}

#[derive(Debug, Clone, Copy)]
enum Knob {
    Case,
    Digits,
    Sort,
    Move,
    Mode,
    Scale,
}

#[derive(Debug, Clone)]
enum Msg {
    Pick,
    Picked(Option<PathBuf>),
    Reload,
    Edit(Field, text_editor::Action),
    AddRemoval,
    DelRemoval(usize),
    AddSugg(String),
    AddAllSugg,
    AddRule,
    DelRule(usize),
    Preset,
    Toggle(Flag, bool),
    Choose(Knob, u8),
    Accent(String),
    Tag(String),
    ReadyTemplate(usize),
    SavePreset,
    LoadPreset(usize),
    DelPreset(usize),
    UseSeries,
    Export,
    Dropped(PathBuf),
    Apply,
    ConfirmYes,
    ConfirmNo,
    Undo,
    Theme,
    Section(usize),
    Go(Page),
    ClearHistory,
    ToggleEx(usize),
    EditRow(usize),
    RowOk,
    RowCancel,
    RowReset(usize),
    Tick(Instant),
}

const ACCENTS: [(&str, &str); 6] = [
    ("بنفسجي", "#8B6CFF"),
    ("أزرق", "#3D8BFF"),
    ("أخضر", "#2FCB8A"),
    ("برتقالي", "#FF9A3D"),
    ("وردي", "#FF5FA2"),
    ("أحمر", "#FF5C6E"),
];

fn parse_hex(s: &str) -> Option<Color> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

#[cfg(windows)]
fn set_autostart(on: bool, minimized: bool) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::*;
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let key = w("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w("Name");
    unsafe {
        let mut hk: HKEY = std::mem::zeroed();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_SET_VALUE, &mut hk) != 0 {
            return Err("registry".into());
        }
        let r = if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = format!("\"{}\"{}", exe.display(), if minimized { " --minimized" } else { "" });
            let v = w(&cmd);
            RegSetValueExW(hk, name.as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32)
        } else {
            let r = RegDeleteValueW(hk, name.as_ptr());
            if r == 2 { 0 } else { r }
        };
        RegCloseKey(hk);
        if r == 0 { Ok(()) } else { Err(format!("registry error {}", r)) }
    }
}

#[cfg(not(windows))]
fn set_autostart(_on: bool, _minimized: bool) -> Result<(), String> {
    Ok(())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn fmt_ts(ts: u64) -> String {
    extra::format_date(ts as i64 + extra::local_offset_secs(), "%Y-%m-%d %H:%M")
}

impl App {
    fn new() -> (Self, Task<Msg>) {
        let now = Instant::now();
        let mut app = App {
            page: Page::Main,
            folder: None,
            all: vec![],
            items: vec![],
            series: None,
            presets: vec![],
            ui: Ui::default(),
            apply_at: None,
            opts: Options::default(),
            plan: vec![],
            sugg: vec![],
            ext_in: text_editor::Content::new(),
            preset_in: text_editor::Content::new(),
            removal_in: text_editor::Content::new(),
            find_in: text_editor::Content::new(),
            repl_in: text_editor::Content::new(),
            template_in: text_editor::Content::with_text("{name}"),
            prefix_in: text_editor::Content::new(),
            suffix_in: text_editor::Content::new(),
            start_in: text_editor::Content::with_text("1"),
            step_in: text_editor::Content::with_text("1"),
            newext_in: text_editor::Content::new(),
            datefmt_in: text_editor::Content::with_text("%Y-%m-%d"),
            bg_in: text_editor::Content::new(),
            acc_in: text_editor::Content::new(),
            row_in: text_editor::Content::new(),
            edit_idx: None,
            confirming: false,
            msg: String::new(),
            msg_ok: true,
            undo: vec![],
            history: vec![],
            locked: false,
            start: now,
            reveal: now,
            now,
        };
        if let Ok(s) = std::fs::read_to_string(data_dir().join("settings.json")) {
            if let Ok(st) = serde_json::from_str::<Settings>(&s) {
                app.opts = st.opts;
                app.ui = st.ui;
                app.presets = st.presets;
                if app.ui.sections.len() < 8 {
                    app.ui.sections.resize(8, false);
                }
            }
        }
        if let Ok(s) = std::fs::read_to_string(data_dir().join("undo.json")) {
            app.undo = serde_json::from_str(&s).unwrap_or_default();
        }
        if let Ok(s) = std::fs::read_to_string(data_dir().join("history.json")) {
            app.history = serde_json::from_str(&s).unwrap_or_default();
        }
        app.sync_inputs();
        let mut task = Task::none();
        let mut minimized = app.ui.start_min && std::env::args().any(|a| a == "--minimized");
        for arg in std::env::args().skip(1) {
            if arg == "--minimized" {
                continue;
            }
            let p = PathBuf::from(arg);
            if p.is_dir() {
                app.load(p);
                minimized = false;
            }
        }
        if minimized {
            task = iced::window::get_oldest().and_then(|id| iced::window::minimize(id, true));
        }
        (app, task)
    }

    /// Put option values into the text boxes.
    fn sync_inputs(&mut self) {
        let c = |s: &str| text_editor::Content::with_text(s);
        self.template_in = c(&self.opts.template);
        self.ext_in = c(&self.opts.ext_filter);
        self.prefix_in = c(&self.opts.prefix);
        self.suffix_in = c(&self.opts.suffix);
        self.start_in = c(&self.opts.num_start.to_string());
        self.step_in = c(&self.opts.num_step.to_string());
        self.newext_in = c(&self.opts.change_ext);
        self.datefmt_in = c(&self.opts.date_fmt);
        self.bg_in = c(&self.ui.custom_bg);
        self.acc_in = c(&self.ui.accent);
    }

    /// Read the text boxes into option values.
    fn read_inputs(&mut self) {
        self.opts.template = one_line_keep(&self.template_in);
        self.opts.ext_filter = one_line(&self.ext_in);
        self.opts.prefix = one_line_keep(&self.prefix_in);
        self.opts.suffix = one_line_keep(&self.suffix_in);
        self.opts.num_start = one_line(&self.start_in).parse().unwrap_or(1);
        self.opts.num_step = one_line(&self.step_in).parse().unwrap_or(1);
        self.opts.change_ext = one_line(&self.newext_in);
        let df = one_line(&self.datefmt_in);
        self.opts.date_fmt = if df.is_empty() { "%Y-%m-%d".into() } else { df };
        let bg = one_line(&self.bg_in);
        if parse_hex(&bg).is_some() {
            self.ui.custom_bg = bg;
        }
        let ac = one_line(&self.acc_in);
        if parse_hex(&ac).is_some() {
            self.ui.accent = ac;
        }
    }

    fn save(&self) {
        let d = data_dir();
        if std::fs::create_dir_all(&d).is_err() {
            return;
        }
        let mut o = self.opts.clone();
        o.excluded.clear();
        o.overrides.clear();
        let st = Settings { opts: o, ui: self.ui.clone(), presets: self.presets.clone() };
        if let Ok(j) = serde_json::to_string_pretty(&st) {
            let _ = std::fs::write(d.join("settings.json"), j);
        }
        let up = d.join("undo.json");
        if self.undo.is_empty() {
            let _ = std::fs::remove_file(up);
        } else if let Ok(j) = serde_json::to_string(&self.undo) {
            let _ = std::fs::write(up, j);
        }
        let h: Vec<&HistEntry> = self.history.iter().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
        if let Ok(j) = serde_json::to_string(&h) {
            let _ = std::fs::write(d.join("history.json"), j);
        }
    }

    fn load(&mut self, dir: PathBuf) {
        self.locked = false;
        self.edit_idx = None;
        self.confirming = false;
        extra::clear_cache();
        match core::scan_folder_p(&dir, self.opts.recursive, self.opts.protect_hidden) {
            Ok(items) => {
                self.msg = format!("تم قراءة {} ملف", items.len());
                self.msg_ok = true;
                self.all = items;
                self.folder = Some(dir);
                self.opts.excluded.clear();
                self.opts.overrides.clear();
            }
            Err(e) => {
                self.msg = format!("مقدرتش أقرأ الفولدر: {}", e);
                self.msg_ok = false;
            }
        }
        self.refresh();
        self.reveal = Instant::now();
    }

    fn refresh(&mut self) {
        self.items = core::select(&self.all, &self.opts);
        self.series = core::detect_series(&self.items);
        self.plan = core::build_plan(&self.items, &self.opts);
        if self.locked {
            for p in self.plan.iter_mut() {
                p.new = p.old.clone();
                p.sub.clear();
                p.status = Status::Unchanged;
            }
        }
        self.sugg = core::suggestions(&self.items, &self.opts.removals, 14);
    }

    fn changed(&mut self) {
        self.locked = false;
        self.confirming = false;
        self.refresh();
        self.save();
    }

    fn pal_parts(&self) -> (Color, Color, Color, bool) {
        // background, text, primary, is_dark
        let accent = parse_hex(&self.ui.accent).unwrap_or(Color::from_rgb8(0x8B, 0x6C, 0xFF));
        match self.ui.mode {
            1 => (Color::from_rgb8(0xF3, 0xF1, 0xEC), Color::from_rgb8(0x1E, 0x1B, 0x2E), accent, false),
            2 => (Color::BLACK, Color::from_rgb8(0xEC, 0xEA, 0xF6), accent, true),
            3 => {
                let bg = parse_hex(&self.ui.custom_bg).unwrap_or(Color::from_rgb8(0x14, 0x12, 0x2A));
                if luminance(bg) > 0.5 {
                    (bg, Color::from_rgb8(0x1E, 0x1B, 0x2E), accent, false)
                } else {
                    (bg, Color::from_rgb8(0xEC, 0xEA, 0xF6), accent, true)
                }
            }
            _ => (Color::from_rgb8(0x0E, 0x0D, 0x16), Color::from_rgb8(0xEC, 0xEA, 0xF6), accent, true),
        }
    }

    fn theme(&self) -> Theme {
        let (bg, text, primary, dark) = self.pal_parts();
        Theme::custom(
            "Nem".into(),
            iced::theme::Palette {
                background: bg,
                text,
                primary,
                success: if dark { Color::from_rgb8(0x3D, 0xD6, 0x9A) } else { Color::from_rgb8(0x1F, 0xA3, 0x71) },
                danger: if dark { Color::from_rgb8(0xFF, 0x5C, 0x6E) } else { Color::from_rgb8(0xD9, 0x3B, 0x4B) },
            },
        )
    }

    fn scale(&self) -> f64 {
        match self.ui.scale {
            0 => 0.9,
            2 => 1.15,
            3 => 1.3,
            _ => 1.0,
        }
    }

    fn animating(&self) -> bool {
        if self.ui.reduce {
            return false;
        }
        self.now.duration_since(self.reveal).as_secs_f32() < 2.6
            || self.now.duration_since(self.start).as_secs_f32() < 1.2
            || self.apply_at.map(|a| self.now.duration_since(a).as_secs_f32() < 1.4).unwrap_or(false)
    }

    fn subscription(&self) -> Subscription<Msg> {
        let drops = iced::event::listen_with(|e, _st, _id| match e {
            iced::Event::Window(iced::window::Event::FileDropped(p)) => Some(Msg::Dropped(p)),
            _ => None,
        });
        if self.animating() {
            Subscription::batch([iced::window::frames().map(Msg::Tick), drops])
        } else {
            drops
        }
    }

    fn reset_after_apply(&mut self) {
        self.opts.template = "{name}".into();
        self.opts.prefix.clear();
        self.opts.suffix.clear();
        self.opts.move_mode = 0;
        self.opts.change_ext.clear();
        self.opts.overrides.clear();
        self.opts.excluded.clear();
        self.sync_inputs();
    }

    fn ready_template(&mut self, i: usize) {
        let keep = self.opts.clone();
        let mut o = Options::default();
        o.ext_filter = keep.ext_filter;
        o.recursive = keep.recursive;
        o.pair_subs = keep.pair_subs;
        o.protect_hidden = keep.protect_hidden;
        o.auto_number = keep.auto_number;
        o.date_fmt = keep.date_fmt;
        o.shorten_long = keep.shorten_long;
        o.removals = vec![];
        match i {
            0 => {
                o.clean_video = true;
                o.strip_brackets = true;
                o.template = "{series} - الموسم {season} - حلقة {ep:2}".into();
            }
            1 => {
                o.clean_video = true;
                o.strip_brackets = true;
                o.strip_symbols = true;
                o.case_mode = 3;
            }
            2 => {
                o.template = "{photodate}_{index:3}".into();
                o.sort = 4;
            }
            3 => {
                o.template = "{date} - {name}".into();
                o.strip_symbols = true;
            }
            _ => {
                o.template = "محاضرة {index:2} - {name}".into();
                o.strip_symbols = true;
            }
        }
        self.opts = o;
        self.sync_inputs();
        self.changed();
    }
}

impl App {
    fn update(&mut self, m: Msg) -> Task<Msg> {
        match m {
            Msg::Tick(t) => {
                self.now = t;
                return Task::none();
            }
            Msg::Pick => return pick_folder(),
            Msg::Picked(p) => {
                if let Some(p) = p {
                    self.load(p);
                }
            }
            Msg::Reload => {
                if let Some(f) = self.folder.clone() {
                    self.load(f);
                }
            }
            Msg::Edit(f, a) => {
                if let text_editor::Action::Edit(text_editor::Edit::Enter) = a {
                    return match f {
                        Field::Removal => self.update(Msg::AddRemoval),
                        Field::Find | Field::Repl => self.update(Msg::AddRule),
                        Field::PresetName => self.update(Msg::SavePreset),
                        Field::Row => self.update(Msg::RowOk),
                        _ => Task::none(),
                    };
                }
                let is_edit = matches!(a, text_editor::Action::Edit(_));
                let c = match f {
                    Field::Removal => &mut self.removal_in,
                    Field::Find => &mut self.find_in,
                    Field::Repl => &mut self.repl_in,
                    Field::Template => &mut self.template_in,
                    Field::Ext => &mut self.ext_in,
                    Field::PresetName => &mut self.preset_in,
                    Field::Prefix => &mut self.prefix_in,
                    Field::Suffix => &mut self.suffix_in,
                    Field::Start => &mut self.start_in,
                    Field::Step => &mut self.step_in,
                    Field::NewExt => &mut self.newext_in,
                    Field::DateFmt => &mut self.datefmt_in,
                    Field::Bg => &mut self.bg_in,
                    Field::Acc => &mut self.acc_in,
                    Field::Row => &mut self.row_in,
                };
                c.perform(a);
                if is_edit && !matches!(f, Field::Removal | Field::Find | Field::Repl | Field::PresetName | Field::Row) {
                    self.read_inputs();
                    self.changed();
                }
            }
            Msg::AddRemoval => {
                let t = one_line(&self.removal_in);
                if !t.is_empty() && !self.opts.removals.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                    self.opts.removals.push(t);
                }
                self.removal_in = text_editor::Content::new();
                self.changed();
            }
            Msg::DelRemoval(i) => {
                if i < self.opts.removals.len() {
                    self.opts.removals.remove(i);
                    self.changed();
                }
            }
            Msg::AddSugg(s) => {
                self.opts.removals.push(s);
                self.changed();
            }
            Msg::AddAllSugg => {
                for (s, _) in self.sugg.clone() {
                    self.opts.removals.push(s);
                }
                self.changed();
            }
            Msg::AddRule => {
                if !one_line(&self.find_in).is_empty() {
                    self.opts.rules.push(Rule { find: one_line(&self.find_in), replace: one_line(&self.repl_in) });
                    self.find_in = text_editor::Content::new();
                    self.repl_in = text_editor::Content::new();
                    self.changed();
                }
            }
            Msg::DelRule(i) => {
                if i < self.opts.rules.len() {
                    self.opts.rules.remove(i);
                    self.changed();
                }
            }
            Msg::Preset => {
                for (f, r) in [("S{n}", "الموسم {n}"), ("E{n}", "حلقة {n}")] {
                    if !self.opts.rules.iter().any(|x| x.find == f) {
                        self.opts.rules.push(Rule { find: f.into(), replace: r.into() });
                    }
                }
                self.changed();
            }
            Msg::Toggle(f, b) => {
                match f {
                    Flag::Clean => self.opts.clean_separators = b,
                    Flag::Recursive => self.opts.recursive = b,
                    Flag::Pair => self.opts.pair_subs = b,
                    Flag::Regex => self.opts.regex_mode = b,
                    Flag::Arabic => self.opts.arabic_digits = b,
                    Flag::Words => self.opts.num_words = b,
                    Flag::Symbols => self.opts.strip_symbols = b,
                    Flag::Brackets => self.opts.strip_brackets = b,
                    Flag::Video => self.opts.clean_video = b,
                    Flag::FixEnc => self.opts.fix_encoding = b,
                    Flag::AutoNum => self.opts.auto_number = b,
                    Flag::Shorten => self.opts.shorten_long = b,
                    Flag::Protect => self.opts.protect_hidden = b,
                    Flag::DryRun => self.ui.dry_run = b,
                    Flag::Confirm => self.ui.confirm = b,
                    Flag::Reduce => self.ui.reduce = b,
                    Flag::StartMin => {
                        self.ui.start_min = b;
                        if self.ui.autostart {
                            let _ = set_autostart(true, b);
                        }
                    }
                    Flag::Autostart => match set_autostart(b, self.ui.start_min) {
                        Ok(()) => self.ui.autostart = b,
                        Err(e) => {
                            self.msg = format!("مقدرتش أغيّر التشغيل مع ويندوز: {}", e);
                            self.msg_ok = false;
                        }
                    },
                }
                if matches!(f, Flag::Recursive | Flag::Protect) {
                    self.save();
                    if let Some(d) = self.folder.clone() {
                        self.load(d);
                    }
                } else {
                    self.changed();
                }
            }
            Msg::Choose(k, v) => {
                match k {
                    Knob::Case => self.opts.case_mode = v,
                    Knob::Digits => self.opts.digits_conv = v,
                    Knob::Sort => self.opts.sort = v,
                    Knob::Move => self.opts.move_mode = v,
                    Knob::Mode => self.ui.mode = v,
                    Knob::Scale => self.ui.scale = v,
                }
                self.changed();
            }
            Msg::Accent(h) => {
                self.ui.accent = h;
                self.acc_in = text_editor::Content::with_text(&self.ui.accent);
                self.save();
            }
            Msg::Tag(t) => {
                let cur = one_line_keep(&self.template_in);
                self.opts.template = if cur.trim().is_empty() || cur == "{name}" && t == "{name}" { t } else { format!("{}{}{}", cur, if cur.ends_with(' ') { "" } else { " " }, t) };
                self.template_in = text_editor::Content::with_text(&self.opts.template);
                self.changed();
            }
            Msg::ReadyTemplate(i) => self.ready_template(i),
            Msg::SavePreset => {
                let name = one_line(&self.preset_in);
                if !name.is_empty() {
                    let mut o = self.opts.clone();
                    o.excluded.clear();
                    o.overrides.clear();
                    let pr = Preset { name: name.clone(), opts: o };
                    match self.presets.iter_mut().find(|x| x.name == name) {
                        Some(x) => *x = pr,
                        None => self.presets.push(pr),
                    }
                    self.preset_in = text_editor::Content::new();
                    self.msg = format!("اتحفظ الإعداد «{}»", name);
                    self.msg_ok = true;
                    self.save();
                }
            }
            Msg::LoadPreset(i) => {
                if let Some(pr) = self.presets.get(i).cloned() {
                    self.opts = pr.opts;
                    self.sync_inputs();
                    self.changed();
                }
            }
            Msg::DelPreset(i) => {
                if i < self.presets.len() {
                    self.presets.remove(i);
                    self.save();
                }
            }
            Msg::UseSeries => {
                if let Some(si) = &self.series {
                    self.opts.template = if si.season.is_some() {
                        "{series} - الموسم {season} - حلقة {ep:2}".into()
                    } else {
                        "{series} - حلقة {ep:2}".into()
                    };
                    self.template_in = text_editor::Content::with_text(&self.opts.template);
                    self.changed();
                }
            }
            Msg::Export => self.export(),
            Msg::Dropped(p) => {
                let dir = if p.is_dir() { Some(p) } else { p.parent().map(|x| x.to_path_buf()) };
                if let Some(d) = dir {
                    self.load(d);
                }
            }
            Msg::Theme => {
                self.ui.mode = match self.ui.mode {
                    0 => 1,
                    1 => 2,
                    _ => 0,
                };
                self.save();
            }
            Msg::Section(i) => {
                if let Some(x) = self.ui.sections.get_mut(i) {
                    *x = !*x;
                }
                self.save();
            }
            Msg::Go(p) => self.page = p,
            Msg::ClearHistory => {
                self.history.clear();
                self.save();
            }
            Msg::ToggleEx(i) => {
                if let Some(p) = self.plan.get(i) {
                    let path = p.from.clone();
                    if !self.opts.excluded.remove(&path) {
                        self.opts.excluded.insert(path);
                    }
                    self.changed();
                }
            }
            Msg::EditRow(i) => {
                if let Some(p) = self.plan.get(i) {
                    self.row_in = text_editor::Content::with_text(&p.new);
                    self.edit_idx = Some(i);
                }
            }
            Msg::RowCancel => self.edit_idx = None,
            Msg::RowOk => {
                if let Some(i) = self.edit_idx.take() {
                    let t = one_line(&self.row_in);
                    if let Some(p) = self.plan.get(i) {
                        if !t.is_empty() {
                            self.opts.overrides.insert(p.from.clone(), t);
                            self.changed();
                        }
                    }
                }
            }
            Msg::RowReset(i) => {
                if let Some(p) = self.plan.get(i) {
                    self.opts.overrides.remove(&p.from);
                    self.changed();
                }
            }
            Msg::Apply => {
                if self.ui.confirm && !self.ui.dry_run && !self.confirming {
                    self.confirming = true;
                    return Task::none();
                }
                self.confirming = false;
                if self.ui.dry_run {
                    self.dry_run();
                } else {
                    self.do_apply();
                }
            }
            Msg::ConfirmYes => {
                self.confirming = false;
                self.do_apply();
            }
            Msg::ConfirmNo => self.confirming = false,
            Msg::Undo => {
                if let Some(u) = self.undo.last().cloned() {
                    match core::undo(&u) {
                        Ok(()) => {
                            self.undo.pop();
                            self.history.push(HistEntry {
                                ts: now_secs(),
                                kind: "undo".into(),
                                count: u.entries.len(),
                                folder: self.folder.as_ref().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
                                sample: u.entries.iter().take(5).map(|(_, o, n)| (n.clone(), o.clone())).collect(),
                            });
                            self.save();
                            if let Some(f) = self.folder.clone() {
                                self.load(f);
                            }
                            self.msg = "اتراجعت آخر عملية والأسماء رجعت زي ما كانت".into();
                            self.msg_ok = true;
                        }
                        Err(e) => {
                            self.msg = format!("التراجع مش ممكن: {}", e);
                            self.msg_ok = false;
                        }
                    }
                }
            }
        }
        Task::none()
    }

    fn export(&mut self) {
        let txt = core::export_text(&self.plan);
        if txt.is_empty() {
            self.msg = "مفيش تغييرات تتصدّر".into();
            self.msg_ok = false;
            return;
        }
        let d = data_dir();
        let _ = std::fs::create_dir_all(&d);
        let f = d.join(format!("changes-{}.txt", now_secs()));
        match std::fs::write(&f, txt) {
            Ok(()) => {
                self.msg = format!("اتصدّرت القائمة: {}", f.to_string_lossy());
                self.msg_ok = true;
            }
            Err(e) => {
                self.msg = format!("التصدير فشل: {}", e);
                self.msg_ok = false;
            }
        }
    }

    fn dry_run(&mut self) {
        let n = core::changes(&self.plan);
        let mut dirs = std::collections::HashSet::new();
        for p in self.plan.iter().filter(|p| p.status == Status::Ok && !p.sub.is_empty()) {
            let d = p.from.parent().map(|x| x.join(&p.sub)).unwrap_or_default();
            if !d.exists() {
                dirs.insert(d);
            }
        }
        self.history.push(HistEntry {
            ts: now_secs(),
            kind: "dry".into(),
            count: n,
            folder: self.folder.as_ref().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
            sample: self.plan.iter().filter(|p| p.status == Status::Ok).take(5).map(|p| (p.old.clone(), p.shown())).collect(),
        });
        self.export();
        let saved = self.msg.clone();
        self.msg = format!("تجربة بس، مفيش حاجة اتغيرت: {} ملف هيتغير و {} فولدر جديد. {}", n, dirs.len(), saved);
        self.msg_ok = true;
        self.save();
    }

    fn do_apply(&mut self) {
        match core::apply_plan(&self.plan) {
            Ok(log) => {
                let n = log.entries.len();
                self.history.push(HistEntry {
                    ts: log.ts,
                    kind: "rename".into(),
                    count: n,
                    folder: self.folder.as_ref().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
                    sample: log.entries.iter().take(5).map(|(_, o, nn)| (o.clone(), nn.clone())).collect(),
                });
                self.undo.push(log);
                if self.undo.len() > 30 {
                    self.undo.remove(0);
                }
                if let Some(f) = self.folder.clone() {
                    self.load(f);
                }
                self.reset_after_apply();
                self.locked = true;
                self.apply_at = Some(Instant::now());
                self.refresh();
                self.save();
                self.msg = format!("اتغيّر اسم {} ملف. غيّر أي إعداد لو عاوز عملية جديدة، أو تراجع", n);
                self.msg_ok = true;
            }
            Err(e) => {
                self.msg = format!("محصلش تغيير: {}", e);
                self.msg_ok = false;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Look {
    bg: Color,
    text: Color,
    dim: Color,
    primary: Color,
    success: Color,
    danger: Color,
    card: Color,
    line: Color,
}

impl App {
    fn look(&self) -> Look {
        let (bg, text, primary, dark) = self.pal_parts();
        let card = if self.ui.mode == 2 {
            Color::from_rgba8(255, 255, 255, 0.07)
        } else if dark {
            Color::from_rgba8(255, 255, 255, 0.055)
        } else {
            Color::from_rgba8(255, 255, 255, 0.85)
        };
        let th = self.theme();
        let p = th.palette();
        Look { bg, text, dim: Color { a: 0.62, ..text }, primary, success: p.success, danger: p.danger, card, line: Color { a: 0.12, ..text } }
    }

    fn view(&self) -> Element<'_, Msg> {
        let l = self.look();
        let body: Element<Msg> = match self.page {
            Page::Main => self.view_main(l),
            Page::Settings => self.view_settings(l),
            Page::History => self.view_history(l),
        };
        container(body)
            .padding(18)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style { background: Some(Background::Color(l.bg)), ..Default::default() })
            .into()
    }

    fn intro_t(&self) -> (f32, f32) {
        if self.ui.reduce {
            (99.0, 99.0)
        } else {
            (self.now.duration_since(self.start).as_secs_f32(), self.now.duration_since(self.reveal).as_secs_f32())
        }
    }

    fn header(&self, l: Look, intro: f32) -> Element<'_, Msg> {
        row![
            button(txt("⚙").size(18)).on_press(Msg::Go(Page::Settings)).padding([4, 12]).style(ghost(l.text)),
            button(txt(match self.ui.mode { 2 => "داكن", 1 => "أسود", _ => "فاتح" }).size(13))
                .on_press(Msg::Theme)
                .padding([6, 14])
                .style(ghost(l.text)),
            button(txt("السجل").size(13)).on_press(Msg::Go(Page::History)).padding([6, 14]).style(ghost(l.text)),
            horizontal_space(),
            iced::widget::image(iced::widget::image::Handle::from_bytes(LOGO)).width(72).height(72),
            Space::with_width(12),
            column![
                txt("نيم").size(34).font(KUFI_BOLD).color(Color { a: intro, ..l.primary }),
                txt("غيّر أسماء ملفاتك كلها مرة واحدة").size(13).color(Color { a: intro * 0.7, ..l.text }),
            ]
            .align_x(Alignment::End),
        ]
        .align_y(Alignment::Center)
        .spacing(6)
        .into()
    }

    fn view_main(&self, l: Look) -> Element<'_, Msg> {
        let (t, rt) = self.intro_t();
        let intro = ease((t / 0.8).min(1.0));
        let (dim, pal_primary, pal_success, pal_danger, pal_text) = (l.dim, l.primary, l.success, l.danger, l.text);
        let (card_bg, line) = (l.card, l.line);
        let header = self.header(l, intro);
        let sec = &self.ui.sections;
        let solid_p = solid(pal_primary, Color::WHITE);

        let pick = button(
            container(txt(if self.folder.is_some() { "غيّر الفولدر" } else { "اختار الفولدر" }).size(16).font(KUFI_BOLD)).center_x(Length::Fill),
        )
        .on_press(Msg::Pick)
        .padding(12)
        .width(Length::Fill)
        .style(solid(pal_primary, Color::WHITE));
        let folder_line: Element<Msg> = match &self.folder {
            Some(f) => txt(f.to_string_lossy().to_string()).size(12).color(dim).into(),
            None => txt("لسه مختارتش فولدر (أو اسحب الفولدر هنا)").size(12).color(dim).into(),
        };

        let mut side: Vec<Element<Msg>> = vec![pick.into(), folder_line];

        // 1 removals
        side.push(sec_header("١  تنضيف الأسماء", 0, sec[0], l));
        if sec[0] {
            let chips = wrap_n(
                self.opts
                    .removals
                    .iter()
                    .enumerate()
                    .map(|(i, s)| button(txt(format!("{}  ✕", s)).size(13)).on_press(Msg::DelRemoval(i)).padding([5, 10]).style(chip(pal_danger)).into())
                    .collect(),
                2,
            );
            let sugg = wrap_n(
                self.sugg
                    .iter()
                    .map(|(s, c)| button(txt(format!("{}  ·  {}", s, c)).size(13)).on_press(Msg::AddSugg(s.clone())).padding([5, 10]).style(chip(pal_success)).into())
                    .collect(),
                2,
            );
            side.push(
                row![
                    button(txt("إضافة").size(13)).on_press(Msg::AddRemoval).padding([8, 12]).style(solid_p),
                    field("اكتب كلمة أو جزء تشيله", &self.removal_in, Field::Removal),
                ]
                .spacing(6)
                .into(),
            );
            side.push(chips);
            side.push(
                row![
                    button(txt("ضيف الكل").size(12)).on_press_maybe((!self.sugg.is_empty()).then_some(Msg::AddAllSugg)).padding([4, 10]).style(ghost(pal_success)),
                    horizontal_space(),
                    txt("اقتراحات (اتكررت في الملفات)").size(12).color(dim),
                ]
                .align_y(Alignment::Center)
                .into(),
            );
            side.push(sugg);
            side.push(cbf("تنضيف الفيديو بضغطة (1080p, WEB-DL, x264...)", self.opts.clean_video, Flag::Video));
            side.push(cbf("شيل الرموز (! @ # $ % & ...)", self.opts.strip_symbols, Flag::Symbols));
            side.push(cbf("شيل الأقواس ومحتواها [ ] ( )", self.opts.strip_brackets, Flag::Brackets));
            side.push(cbf("صلّح الحروف العربي المبوظة في الأسماء", self.opts.fix_encoding, Flag::FixEnc));
            side.push(cbf("نقط وشرطات سفلية تبقى مسافات", self.opts.clean_separators, Flag::Clean));
        }

        // 2 rules
        side.push(sec_header("٢  قواعدك (كلمة أو {n} للرقم)", 1, sec[1], l));
        if sec[1] {
            side.push(
                row![field("بدّل بـ  مثال: حلقة {n}", &self.repl_in, Field::Repl), field("لو لقيت  مثال: E{n}", &self.find_in, Field::Find)]
                    .spacing(6)
                    .into(),
            );
            side.push(
                row![
                    button(txt("إضافة القاعدة").size(13)).on_press(Msg::AddRule).padding([6, 12]).style(solid(pal_primary, Color::WHITE)),
                    button(txt("جرّب S{n} و E{n}").size(12)).on_press(Msg::Preset).padding([6, 10]).style(ghost(pal_primary)),
                ]
                .spacing(8)
                .into(),
            );
            side.push(
                column(
                    self.opts
                        .rules
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            row![
                                button(txt("✕").size(12)).on_press(Msg::DelRule(i)).padding([3, 8]).style(ghost(pal_danger)),
                                txt(format!("{}  ←  {}", r.find, r.replace)).size(13),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .into()
                        })
                        .collect::<Vec<_>>(),
                )
                .spacing(4)
                .into(),
            );
            side.push(cbf("الرقم يطلع بالكلام (حلقة الثانية)", self.opts.num_words, Flag::Words));
            side.push(cbf("الرقم يطلع أرقام عربي ٠١٢٣", self.opts.arabic_digits, Flag::Arabic));
            side.push(cbf("وضع regex (الأجزاء والقواعد تبقى أنماط)", self.opts.regex_mode, Flag::Regex));
        }

        // 3 template
        side.push(sec_header("٣  شكل الاسم الجديد", 2, sec[2], l));
        if sec[2] {
            side.push(section_label("قوالب جاهزة", dim));
            side.push(wrap_n(
                ["مسلسلات", "أفلام", "صور", "مستندات", "محاضرات"]
                    .iter()
                    .enumerate()
                    .map(|(i, n)| button(txt(*n).size(13)).on_press(Msg::ReadyTemplate(i)).padding([5, 10]).style(chip(pal_primary)).into())
                    .collect(),
                3,
            ));
            side.push(field("{name}", &self.template_in, Field::Template));
            side.push(txt("اضغط علامة تضيفها للشكل (حجم، دقة، مدة، تاريخ...)").size(11).color(dim).into());
            side.push(wrap_n(
                ["{name}", "{series}", "{season}", "{ep:2}", "{index:3}", "{size}", "{res}", "{dur}", "{date}", "{created}", "{photodate}", "{parent}"]
                    .iter()
                    .map(|n| button(txt(*n).size(12)).on_press(Msg::Tag(n.to_string())).padding([4, 8]).style(chip(pal_success)).into())
                    .collect(),
                3,
            ));
            side.push(
                row![
                    field("بعد الاسم (suffix)", &self.suffix_in, Field::Suffix),
                    field("قبل الاسم (prefix)", &self.prefix_in, Field::Prefix),
                ]
                .spacing(6)
                .into(),
            );
            if let Some(si) = &self.series {
                let label = match si.season {
                    Some(n) => format!("اتعرّف مسلسل: {} (موسم {}) · {} حلقة", si.title, n, si.count),
                    None => format!("اتعرّف مسلسل: {} · {} حلقة", si.title, si.count),
                };
                side.push(
                    row![
                        button(txt("اقترح شكل اسم").size(12)).on_press(Msg::UseSeries).padding([4, 10]).style(chip(pal_primary)),
                        horizontal_space(),
                        txt(label).size(12).color(dim),
                    ]
                    .align_y(Alignment::Center)
                    .into(),
                );
            }
        }

        // 4 numbering & sort
        side.push(sec_header("٤  ترقيم وترتيب", 3, sec[3], l));
        if sec[3] {
            side.push(
                row![
                    field("الخطوة", &self.step_in, Field::Step),
                    field("يبدأ من", &self.start_in, Field::Start),
                ]
                .spacing(6)
                .into(),
            );
            side.push(txt("الرقم في الشكل: {index} أو {index:3} بأصفار").size(11).color(dim).into());
            side.push(section_label("رتّب قبل الترقيم", dim));
            side.push(choice_row(&["الاسم", "تاريخ التعديل", "الحجم", "تاريخ الإنشاء", "تاريخ الصورة"], self.opts.sort, Knob::Sort, l, 3));
            side.push(field("صيغة التاريخ  %Y-%m-%d", &self.datefmt_in, Field::DateFmt));
        }

        // 5 format
        side.push(sec_header("٥  تنسيق الحروف والامتداد", 4, sec[4], l));
        if sec[4] {
            side.push(section_label("حالة الحروف (إنجليزي)", dim));
            side.push(choice_row(&["زي ما هي", "صغيرة", "كبيرة", "أول حرف", "أول جملة"], self.opts.case_mode, Knob::Case, l, 3));
            side.push(section_label("الأرقام", dim));
            side.push(choice_row(&["زي ما هي", "لعربي ٠١٢", "لإنجليزي 012"], self.opts.digits_conv, Knob::Digits, l, 3));
            side.push(field("غيّر الامتداد لـ (مثال: mp4)", &self.newext_in, Field::NewExt));
        }

        // 6 move
        side.push(sec_header("٦  نقل الملفات لفولدرات", 5, sec[5], l));
        if sec[5] {
            side.push(choice_row(&["مفيش نقل", "فولدر مسلسل + موسم", "فولدر موسم", "حسب النوع", "حسب الامتداد"], self.opts.move_mode, Knob::Move, l, 2));
            side.push(txt("الفولدرات بتتعمل جوّه فولدر كل ملف، والتراجع بيشيل الفاضي منها").size(11).color(dim).into());
        }

        // 7 options
        side.push(sec_header("٧  خيارات", 6, sec[6], l));
        if sec[6] {
            side.push(cbf("ادخل الفولدرات اللي جوّه", self.opts.recursive, Flag::Recursive));
            side.push(cbf("الترجمة تاخد نفس اسم ورقم الفيديو بتاعها", self.opts.pair_subs, Flag::Pair));
            side.push(cbf("لو اسم اتكرر ضيف رقم تلقائي (2)", self.opts.auto_number, Flag::AutoNum));
            side.push(cbf("قصّر الأسماء الطويلة على ويندوز", self.opts.shorten_long, Flag::Shorten));
            side.push(cbf("تجربة بدون تنفيذ (dry-run)", self.ui.dry_run, Flag::DryRun));
            side.push(field("اشتغل على امتدادات بس، مثال: mkv, mp4, srt", &self.ext_in, Field::Ext));
        }

        // 8 presets
        side.push(sec_header("٨  إعداداتك المحفوظة", 7, sec[7], l));
        if sec[7] {
            side.push(
                row![
                    button(txt("احفظ").size(13)).on_press(Msg::SavePreset).padding([8, 12]).style(solid(pal_primary, Color::WHITE)),
                    field("اسم الإعداد", &self.preset_in, Field::PresetName),
                ]
                .spacing(6)
                .into(),
            );
            side.push(
                column(
                    self.presets
                        .iter()
                        .enumerate()
                        .map(|(i, pr)| {
                            row![
                                button(txt("✕").size(12)).on_press(Msg::DelPreset(i)).padding([3, 8]).style(ghost(pal_danger)),
                                horizontal_space(),
                                button(txt(pr.name.clone()).size(13)).on_press(Msg::LoadPreset(i)).padding([5, 12]).style(chip(pal_primary)),
                            ]
                            .align_y(Alignment::Center)
                            .into()
                        })
                        .collect::<Vec<_>>(),
                )
                .spacing(4)
                .into(),
            );
        }

        let side = container(scrollable(container(column(side).spacing(9)).padding(16).width(Length::Fill)))
            .width(390)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(card_bg)),
                border: border::rounded(18).color(line).width(1),
                ..Default::default()
            });

        // ---------- preview ----------
        let n_changes = core::changes(&self.plan);
        let n_issues = core::blocking_issues(&self.plan);
        let rows: Vec<Element<Msg>> = self
            .plan
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let a = ease(((rt - i.min(40) as f32 * 0.025) / 0.35).clamp(0.0, 1.0));
                let (badge, col) = match p.status {
                    Status::Unchanged => ("", dim),
                    Status::Ok => ("✓", pal_success),
                    Status::Empty => ("الاسم هيبقى فاضي", pal_danger),
                    Status::Duplicate => ("اسم مكرر", pal_danger),
                    Status::Exists => ("فيه ملف بنفس الاسم", pal_danger),
                    Status::BadChars => ("رموز ممنوعة", pal_danger),
                    Status::BadPattern => ("النمط غلط", pal_danger),
                    Status::TooLong => ("الاسم طويل على ويندوز", pal_danger),
                    Status::Excluded => ("مستبعد", dim),
                };
                let shown = p.shown();
                let (mo, mn) = extra::diff_masks(&p.old, &shown);
                let new_color = match p.status {
                    Status::Unchanged | Status::Excluded => Color { a: dim.a * a, ..dim },
                    Status::Ok => Color { a, ..pal_text },
                    _ => Color { a, ..pal_danger },
                };
                let hi_new = if p.status == Status::Ok { Color { a, ..pal_success } } else { new_color };
                let old_c = Color { a: a * 0.5, ..pal_text };
                let hi_old = Color { a: a * 0.9, ..pal_danger };
                let old_t: Element<Msg> = if p.status == Status::Ok || matches!(p.status, Status::Duplicate | Status::Exists) {
                    spans_text(&p.old, &mo, old_c, hi_old, 12.0)
                } else {
                    txt(p.old.clone()).size(12).color(old_c).into()
                };
                let new_t: Element<Msg> = if matches!(p.status, Status::Unchanged | Status::Excluded) {
                    txt(shown.clone()).size(15).color(new_color).into()
                } else {
                    spans_text(&shown, &mn, new_color, hi_new, 15.0)
                };
                let editing = self.edit_idx == Some(i);
                let center: Element<Msg> = if editing {
                    row![
                        button(txt("✕").size(12)).on_press(Msg::RowCancel).padding([4, 8]).style(ghost(pal_danger)),
                        button(txt("✓").size(13)).on_press(Msg::RowOk).padding([4, 10]).style(solid(pal_success, Color::BLACK)),
                        field("الاسم الجديد", &self.row_in, Field::Row),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into()
                } else {
                    column![old_t, new_t].spacing(2).align_x(Alignment::End).into()
                };
                let overridden = self.opts.overrides.contains_key(&p.from);
                let mut r = row![txt(badge).size(12).color(Color { a, ..col })].align_y(Alignment::Center).spacing(8);
                if overridden {
                    r = r.push(button(txt("↺").size(13)).on_press(Msg::RowReset(i)).padding([2, 8]).style(ghost(pal_primary)));
                }
                r = r.push(horizontal_space()).push(center);
                r = r.push(button(txt("✎").size(14)).on_press(Msg::EditRow(i)).padding([2, 8]).style(ghost(pal_primary)));
                r = r.push(checkbox("", p.status != Status::Excluded).on_toggle(move |_| Msg::ToggleEx(i)).size(16));
                container(r)
                    .padding(iced::Padding { top: 8.0, bottom: 8.0, left: 14.0 + (1.0 - a) * 24.0, right: 14.0 })
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color { a: card_bg.a * a, ..card_bg })),
                        border: border::rounded(10),
                        ..Default::default()
                    })
                    .into()
            })
            .collect();

        let list: Element<Msg> = if self.items.is_empty() {
            container(
                txt(if self.folder.is_some() { "الفولدر ده مفيهوش ملفات" } else { "اختار فولدر عشان تشوف الأسماء هنا" }).size(18).color(dim),
            )
            .center(Length::Fill)
            .into()
        } else {
            scrollable(column(rows).spacing(5).padding([0, 8])).height(Length::Fill).into()
        };

        let status_color = if self.msg_ok { pal_success } else { pal_danger };
        let n_ex = self.plan.iter().filter(|p| p.status == Status::Excluded).count();
        let summary = if self.plan.is_empty() {
            String::new()
        } else if n_issues > 0 {
            format!("{} فيه مشكلة لازم تتصلح قبل التنفيذ", n_issues)
        } else if self.locked {
            "تم التنفيذ".to_string()
        } else if n_ex > 0 {
            format!("{} ملف هيتغير من {} ({} مستبعد)", n_changes, self.plan.len(), n_ex)
        } else {
            format!("{} ملف هيتغير من {}", n_changes, self.plan.len())
        };
        let can = n_changes > 0 && n_issues == 0;
        let apply_label = if self.ui.dry_run { "جرّب بدون تنفيذ" } else { "نفّذ التغيير" };
        let action: Element<Msg> = if self.confirming {
            row![
                button(txt(format!("أيوه نفّذ {} ملف", n_changes)).size(15).font(KUFI_BOLD)).on_press(Msg::ConfirmYes).padding([10, 20]).style(solid(pal_success, Color::from_rgb8(0x06, 0x1A, 0x12))),
                button(txt("لأ").size(14)).on_press(Msg::ConfirmNo).padding([10, 16]).style(ghost(pal_text)),
            ]
            .spacing(8)
            .into()
        } else {
            button(txt(apply_label).size(16).font(KUFI_BOLD))
                .on_press_maybe(can.then_some(Msg::Apply))
                .padding([10, 26])
                .style(solid(if self.ui.dry_run { pal_primary } else { pal_success }, Color::from_rgb8(0x06, 0x1A, 0x12)))
                .into()
        };
        let undo_label = if self.undo.is_empty() { "تراجع".to_string() } else { format!("تراجع عن آخر عملية ({})", self.undo.len()) };
        let footer = row![
            action,
            button(txt(undo_label).size(14)).on_press_maybe((!self.undo.is_empty()).then_some(Msg::Undo)).padding([10, 18]).style(ghost(pal_text)),
            button(txt("صدّر القائمة").size(13)).on_press_maybe((n_changes > 0).then_some(Msg::Export)).padding([10, 14]).style(ghost(pal_text)),
            button(txt("تحديث").size(13)).on_press_maybe(self.folder.as_ref().map(|_| Msg::Reload)).padding([10, 14]).style(ghost(pal_text)),
            horizontal_space(),
            column![
                txt(summary).size(13).color(if n_issues > 0 { pal_danger } else { dim }),
                txt(self.msg.clone()).size(12).color(status_color),
            ]
            .align_x(Alignment::End),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let prog: Element<Msg> = match self.apply_at {
            Some(a) if !self.ui.reduce && self.now.duration_since(a).as_secs_f32() < 1.4 => {
                let v = ease((self.now.duration_since(a).as_secs_f32() / 0.9).min(1.0));
                iced::widget::progress_bar(0.0..=1.0, v).height(4).into()
            }
            _ => Space::with_height(4).into(),
        };
        let main = column![header, Space::with_height(6), list, prog, footer].spacing(12).width(Length::Fill);
        row![main, side].spacing(16).into()
    }
}

impl App {
    fn page_head(&self, l: Look, title: &str) -> Element<'_, Msg> {
        row![
            button(txt("→ رجوع").size(14)).on_press(Msg::Go(Page::Main)).padding([8, 16]).style(solid(l.primary, Color::WHITE)),
            horizontal_space(),
            txt(title.to_string()).size(28).font(KUFI_BOLD).color(l.primary),
        ]
        .align_y(Alignment::Center)
        .into()
    }

    fn card<'a>(&self, l: Look, title: &'a str, items: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
        let (card_bg, line) = (l.card, l.line);
        container(column![txt(title).size(16).font(KUFI_BOLD).color(l.primary), column(items).spacing(10)].spacing(12))
            .padding(18)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(card_bg)),
                border: border::rounded(16).color(line).width(1),
                ..Default::default()
            })
            .into()
    }

    fn view_settings(&self, l: Look) -> Element<'_, Msg> {
        let dim = l.dim;
        let general = self.card(
            l,
            "عام",
            vec![
                cbf("شغّل نيم مع ويندوز", self.ui.autostart, Flag::Autostart),
                cbf("يفتح مصغّر على شريط المهام لما يشتغل مع ويندوز", self.ui.start_min, Flag::StartMin),
                cbf("اسألني قبل ما أنفّذ التغيير", self.ui.confirm, Flag::Confirm),
                cbf("تجربة بدون تنفيذ (dry-run) دايمًا", self.ui.dry_run, Flag::DryRun),
            ],
        );
        let accents = wrap_n(
            ACCENTS
                .iter()
                .map(|(n, h)| {
                    let c = parse_hex(h).unwrap_or(Color::WHITE);
                    button(txt(*n).size(13)).on_press(Msg::Accent(h.to_string())).padding([5, 12]).style(chip(c)).into()
                })
                .collect(),
            3,
        );
        let look = self.card(
            l,
            "المظهر",
            vec![
                section_label("الثيم", dim),
                choice_row(&["داكن", "فاتح", "AMOLED أسود", "ألوان مخصصة"], self.ui.mode, Knob::Mode, l, 2),
                section_label("لون التمييز", dim),
                accents,
                row![field("لون التمييز #RRGGBB", &self.acc_in, Field::Acc), field("لون الخلفية المخصصة #RRGGBB", &self.bg_in, Field::Bg)].spacing(8).into(),
                section_label("حجم الواجهة", dim),
                choice_row(&["صغير", "عادي", "كبير", "كبير جدًا"], self.ui.scale, Knob::Scale, l, 4),
                cbf("قلّل الحركة (من غير أنيميشن)", self.ui.reduce, Flag::Reduce),
            ],
        );
        let files = self.card(
            l,
            "الملفات والأمان",
            vec![
                cbf("احمي الملفات المخفية وملفات النظام (ما تتلمسش)", self.opts.protect_hidden, Flag::Protect),
                cbf("ادخل الفولدرات اللي جوّه", self.opts.recursive, Flag::Recursive),
                cbf("الترجمة تاخد نفس اسم الفيديو بتاعها", self.opts.pair_subs, Flag::Pair),
                cbf("لو اسم اتكرر ضيف رقم تلقائي", self.opts.auto_number, Flag::AutoNum),
                cbf("قصّر الأسماء الطويلة على ويندوز (٢٦٠ حرف)", self.opts.shorten_long, Flag::Shorten),
                txt("نيم مبيستبدلش أي ملف موجود أبدًا، وكل عملية ليها تراجع").size(12).color(dim).into(),
            ],
        );
        let names = self.card(
            l,
            "الأسماء",
            vec![
                cbf("نقط وشرطات سفلية تبقى مسافات", self.opts.clean_separators, Flag::Clean),
                cbf("وضع regex", self.opts.regex_mode, Flag::Regex),
                cbf("الرقم بالكلام (حلقة الثانية)", self.opts.num_words, Flag::Words),
                cbf("الرقم بأرقام عربي ٠١٢٣", self.opts.arabic_digits, Flag::Arabic),
                field("صيغة التاريخ  %Y-%m-%d", &self.datefmt_in, Field::DateFmt),
            ],
        );
        let data = self.card(
            l,
            "السجل والبيانات",
            vec![
                row![
                    button(txt("امسح السجل").size(13)).on_press(Msg::ClearHistory).padding([8, 14]).style(ghost(l.danger)),
                    button(txt("افتح السجل").size(13)).on_press(Msg::Go(Page::History)).padding([8, 14]).style(solid(l.primary, Color::WHITE)),
                ]
                .spacing(8)
                .into(),
                txt(format!("إعداداتك وسجلك محفوظين جنب البرنامج في: {}", data_dir().to_string_lossy())).size(12).color(dim).into(),
            ],
        );
        let about = self.card(l, "عن Name", vec![txt("Name 2.1.1 · تطبيق محمول لتغيير أسماء الملفات دفعة واحدة · شغّال من غير إنترنت").size(13).color(dim).into()]);
        let col = column![self.page_head(l, "الإعدادات"), general, look, files, names, data, about].spacing(14).max_width(760);
        container(scrollable(container(col).padding([0, 8]).center_x(Length::Fill))).height(Length::Fill).into()
    }

    fn view_history(&self, l: Look) -> Element<'_, Msg> {
        let mut items: Vec<Element<Msg>> = vec![];
        for h in self.history.iter().rev() {
            let (kind, col) = match h.kind.as_str() {
                "undo" => ("تراجع", l.primary),
                "dry" => ("تجربة", l.dim),
                _ => ("تغيير", l.success),
            };
            let mut c = column![row![
                txt(fmt_ts(h.ts)).size(12).color(l.dim),
                horizontal_space(),
                txt(format!("{} · {} ملف", kind, h.count)).size(14).font(KUFI_BOLD).color(col),
            ]]
            .spacing(4);
            c = c.push(txt(h.folder.clone()).size(11).color(l.dim));
            for (o, n) in &h.sample {
                c = c.push(txt(format!("{}  ←  {}", n, o)).size(12));
            }
            let card_bg = l.card;
            items.push(
                container(c)
                    .padding(12)
                    .width(Length::Fill)
                    .style(move |_| container::Style { background: Some(Background::Color(card_bg)), border: border::rounded(12), ..Default::default() })
                    .into(),
            );
        }
        if items.is_empty() {
            items.push(txt("السجل فاضي لسه").size(16).color(l.dim).into());
        }
        let col = column![self.page_head(l, "سجل العمليات"), scrollable(column(items).spacing(8).padding([0, 8])).height(Length::Fill)].spacing(14);
        col.into()
    }
}

fn one_line_keep(c: &text_editor::Content) -> String {
    c.text().replace(['\n', '\r'], " ")
}

fn section_label(s: &str, c: Color) -> Element<'_, Msg> {
    txt(s.to_string()).size(12).color(c).width(Length::Fill).into()
}

fn sec_header<'a>(title: &'a str, i: usize, open: bool, l: Look) -> Element<'a, Msg> {
    button(
        row![txt(if open { "▾" } else { "◂" }).size(13), horizontal_space(), txt(title).size(14).font(KUFI_BOLD)]
            .align_y(Alignment::Center),
    )
    .on_press(Msg::Section(i))
    .width(Length::Fill)
    .padding([7, 12])
    .style(ghost(l.text))
    .into()
}

fn cbf<'a>(label: &'a str, v: bool, f: Flag) -> Element<'a, Msg> {
    checkbox(label, v)
        .on_toggle(move |b| Msg::Toggle(f, b))
        .size(16)
        .text_size(13)
        .text_shaping(iced::widget::text::Shaping::Advanced)
        .into()
}

fn choice_row<'a>(labels: &[&'a str], sel: u8, k: Knob, l: Look, per: usize) -> Element<'a, Msg> {
    wrap_n(
        labels
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let on = i as u8 == sel;
                button(txt(*n).size(13))
                    .on_press(Msg::Choose(k, i as u8))
                    .padding([5, 10])
                    .style(move |t, st| if on { solid(l.primary, Color::WHITE)(t, st) } else { ghost(l.text)(t, st) })
                    .into()
            })
            .collect(),
        per,
    )
}

/// One text with the changed characters colored. Arabic words are colored whole.
fn spans_text<'a>(s: &str, mask: &[bool], base: Color, hi: Color, size: f32) -> Element<'a, Msg> {
    let chars: Vec<char> = s.chars().collect();
    let mut spans: Vec<iced::widget::text::Span<'a, Msg>> = vec![];
    let mut i = 0;
    while i < chars.len() {
        let m = mask.get(i).copied().unwrap_or(false);
        let mut j = i;
        while j < chars.len() && mask.get(j).copied().unwrap_or(false) == m {
            j += 1;
        }
        let t: String = chars[i..j].iter().collect();
        let sp = span(t).color(if m { hi } else { base });
        spans.push(if m { sp.font(KUFI_BOLD) } else { sp });
        i = j;
    }
    rich_text(spans).size(size).into()
}

fn wrap_n<'a>(chips: Vec<Element<'a, Msg>>, per: usize) -> Element<'a, Msg> {
    let mut rows: Vec<Element<'a, Msg>> = vec![];
    let mut cur: Vec<Element<'a, Msg>> = vec![];
    for c in chips {
        cur.push(c);
        if cur.len() == per {
            rows.push(row(std::mem::take(&mut cur)).spacing(6).into());
        }
    }
    if !cur.is_empty() {
        rows.push(row(cur).spacing(6).into());
    }
    column(rows).spacing(6).into()
}

fn ease(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

fn solid(bg: Color, fg: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, st| {
        let a = match st {
            button::Status::Hovered => 1.0,
            button::Status::Pressed => 0.8,
            button::Status::Disabled => 0.3,
            _ => 0.92,
        };
        button::Style {
            background: Some(Background::Color(Color { a, ..bg })),
            text_color: fg,
            border: border::rounded(12),
            ..Default::default()
        }
    }
}

fn ghost(c: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, st| {
        let (bg, a) = match st {
            button::Status::Hovered => (0.14, 1.0),
            button::Status::Pressed => (0.22, 1.0),
            button::Status::Disabled => (0.0, 0.3),
            _ => (0.06, 0.9),
        };
        button::Style {
            background: Some(Background::Color(Color { a: bg, ..c })),
            text_color: Color { a, ..c },
            border: border::rounded(10),
            ..Default::default()
        }
    }
}

fn chip(c: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, st| {
        let bg = match st {
            button::Status::Hovered => 0.30,
            button::Status::Pressed => 0.4,
            _ => 0.16,
        };
        button::Style {
            background: Some(Background::Color(Color { a: bg, ..c })),
            text_color: c,
            border: border::rounded(16).color(Color { a: 0.5, ..c }).width(1),
            ..Default::default()
        }
    }
}

#[cfg(windows)]
fn pick_folder() -> Task<Msg> {
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title("اختار فولدر الملفات")
                .pick_folder()
                .await
                .map(|h| h.path().to_path_buf())
        },
        Msg::Picked,
    )
}

#[cfg(not(windows))]
fn pick_folder() -> Task<Msg> {
    Task::none()
}

fn one_line(c: &text_editor::Content) -> String {
    c.text().replace(['\n', '\r'], " ").trim().to_string()
}

/// Single-line input. Built on text_editor because iced's text_input lays
/// right-to-left text out at an infinite width, which crashes the software renderer.
fn field<'a>(ph: &str, c: &'a text_editor::Content, f: Field) -> Element<'a, Msg> {
    text_editor(c)
        .placeholder(ph.to_string())
        .on_action(move |a| Msg::Edit(f, a))
        .padding(8)
        .size(14)
        .height(40)
        .into()
}

fn txt<'a>(s: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(s).shaping(iced::widget::text::Shaping::Advanced)
}

