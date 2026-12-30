// SPDX-License-Identifier: MIT
//! Archive window: contents list, extract/test, and a create panel.

use crate::WINDOW_CLASS;
use lbf_archive::{self as arc, Entry, Error, Format, Report};
use lbf_core::{AppPaths, settings as cfg};
use lbf_i18n::{Arg, count, format_size, tr, tr_args};
use lbf_ui::dialogs;
use lbf_ui::layout::Rect;
use lbf_ui::listview::Align;
use lbf_ui::theme::TextColor;
use lbf_ui::tray;
use lbf_ui::window::{self, WindowSpec};
use lbf_ui::{Ctl, EditOpts, Flow, Handler, ListView, NMHDR, Win};
use lbf_win::registry::{HKEY_CURRENT_USER, RegKey};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::{LVN_GETDISPINFOW, NM_CUSTOMDRAW};
use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, SendMessageW, SetWindowLongW};

const ID_OPEN: u16 = 100;
const ID_EXTRACT_HERE: u16 = 101;
const ID_EXTRACT_TO: u16 = 102;
const ID_TEST: u16 = 103;
const ID_NEW: u16 = 104;
const ID_FORMAT: u16 = 105;
const ID_PASSWORD: u16 = 106;
const ID_CREATE: u16 = 107;
const ID_CANCEL: u16 = 108;
const ID_LIST: u16 = 109;
const ID_TITLE: u16 = 110;
const ID_STATUS: u16 = 111;
const ID_PROGRESS: u16 = 112;
const ID_OPEN_FOLDER: u16 = 113;
const ID_INTEGRATE: u16 = 114;
const ID_SHOW: u16 = 115;
const MSG_DONE: u32 = lbf_ui::WM_TOOL + 1;
const MSG_LISTED: u32 = lbf_ui::WM_TOOL + 2;
const TIMER_PROGRESS: usize = 1;
const TIMER_BATCH: usize = 2;
const CREATE_FORMATS: [Format; 5] = [Format::Zip, Format::SevenZ, Format::TarGz, Format::TarXz, Format::TarZst];
const EXTRACT_EXTS: &[&str] = &[".zip", ".7z", ".tar", ".gz", ".tgz", ".xz", ".txz", ".zst", ".tzst", ".cab", ".lzh", ".lha"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Settings {
    format: usize,
}

type Listed = Result<Vec<Entry>, Error>;

/// What a worker did, and the contents of the archive if it had to read them first.
struct Done {
    what: What,
    listed: Option<Vec<Entry>>,
}

enum What {
    Extracted(PathBuf, Report),
    Tested(usize),
    Created(PathBuf, Vec<String>),
    Failed(Error),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Empty,
    Archive,
    Create,
}

/// How far the contents of the open archive are known.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Contents {
    Reading,
    Known,
    /// The names are encrypted too.
    Locked,
    Unreadable,
}

/// Bytes done, bytes in total, cancelled.
#[derive(Clone, Default)]
struct Job(Arc<(AtomicUsize, AtomicUsize, AtomicBool)>);

impl Job {
    fn step(&self, done: usize, total: usize) -> bool {
        self.0.0.store(done, Ordering::Relaxed);
        self.0.1.store(total, Ordering::Relaxed);
        !self.0.2.load(Ordering::Relaxed)
    }
    fn cancel(&self) {
        self.0.2.store(true, Ordering::Relaxed);
    }
}

struct Ui {
    open: Ctl,
    extract_here: Ctl,
    extract_to: Ctl,
    test: Ctl,
    new: Ctl,
    format: Ctl,
    password: Ctl,
    show: Ctl,
    create: Ctl,
    cancel: Ctl,
    title: Ctl,
    list: ListView,
    progress: Ctl,
    status: Ctl,
    open_folder: Ctl,
    integrate: Ctl,
}

struct App {
    paths: AppPaths,
    settings: Settings,
    mode: Mode,
    archive: Option<PathBuf>,
    contents: Contents,
    /// Counts opened archives: a slow listing must not land in the next one.
    listing: usize,
    entries: Vec<Entry>,
    sources: Vec<PathBuf>,
    /// Sizes of the sources (`None` for folders).
    sizes: Vec<Option<u64>>,
    /// The sources are packed: the next ones start a new archive.
    packed: bool,
    /// "Extract here" was asked for before the password was known.
    then_extract: bool,
    busy: Option<Job>,
    closing: bool,
    last_folder: Option<PathBuf>,
    ui: Option<Ui>,
    start_args: Vec<String>,
    pending: Vec<PathBuf>,
}

pub fn run(paths: AppPaths, args: Vec<String>) {
    let settings: Settings = cfg::load(&paths.settings_file());
    let app = App {
        paths,
        settings,
        mode: Mode::Empty,
        archive: None,
        contents: Contents::Reading,
        listing: 0,
        entries: vec![],
        sources: vec![],
        sizes: vec![],
        packed: false,
        then_extract: false,
        busy: None,
        closing: false,
        last_folder: None,
        ui: None,
        start_args: args,
        pending: vec![],
    };
    let spec = WindowSpec {
        class: WINDOW_CLASS.into(),
        title: tr("app-title"),
        width: 820,
        height: 560,
        min_width: 720,
        min_height: 380,
        accept_files: true,
        main: true,
        popup: false,
    };
    if let Ok(w) = window::create(spec, Box::new(app)) {
        window::show(w);
        lbf_ui::run();
    }
}

fn is_archive(p: &Path) -> bool {
    p.is_file() && arc::detect(p).is_some()
}

const VERB_COMPRESS_FILES: &str = r"Software\Classes\*\shell\LBFPack.Compress";
const VERB_COMPRESS_DIRS: &str = r"Software\Classes\Directory\shell\LBFPack.Compress";

fn integrated() -> bool {
    lbf_win::registry::read_string(HKEY_CURRENT_USER, VERB_COMPRESS_FILES, "MUIVerb").is_some()
}

fn set_integration(on: bool) {
    let exe = lbf_win::process::current_exe().display().to_string();
    let mut verbs: Vec<(String, &str, String)> =
        vec![(VERB_COMPRESS_FILES.into(), "compress-verb", "a".into()), (VERB_COMPRESS_DIRS.into(), "compress-verb", "a".into())];
    for ext in EXTRACT_EXTS {
        verbs.push((format!(r"Software\Classes\SystemFileAssociations\{ext}\shell\LBFPack.Extract"), "extract-verb", "x".into()));
        verbs.push((format!(r"Software\Classes\SystemFileAssociations\{ext}\shell\LBFPack.Open"), "open-verb", String::new()));
    }
    for (key, label, cmd) in verbs {
        if on {
            if let Ok(k) = RegKey::create(HKEY_CURRENT_USER, &key) {
                let _ = k.set_string("MUIVerb", &tr(label));
                let _ = k.set_string("Icon", &format!("\"{exe}\",0"));
                // Without this Explorer hides the entry when more than 15 files are selected.
                let _ = k.set_string("MultiSelectModel", "Player");
            }
            if let Ok(k) = RegKey::create(HKEY_CURRENT_USER, &format!(r"{key}\command")) {
                let sep = if cmd.is_empty() { String::new() } else { format!("{cmd} ") };
                let _ = k.set_string("", &format!("\"{exe}\" {sep}\"%1\""));
            }
        } else {
            let _ = lbf_win::registry::delete_tree(HKEY_CURRENT_USER, &key);
        }
    }
}

fn error_text(e: &Error) -> String {
    let with = |key: &str, s: &str| tr_args(key, &[("detail", Arg::from(lbf_i18n::ltr(s)))]);
    match e {
        Error::NeedPassword => tr("need-password"),
        Error::WrongPassword => tr("wrong-password"),
        Error::Cancelled => tr("cancelled"),
        Error::Corrupt(s) => with("damaged", s),
        Error::Unsupported(s) => with("unsupported", s),
        Error::Io(s) => with("failed", s),
    }
}

/// A count for a text with a singular: `n` chooses the form, `count` is shown.
fn counted(n: usize) -> [(&'static str, Arg); 2] {
    [("n", Arg::from(n)), ("count", Arg::Str(count(n as u64)))]
}

fn path_text(p: &Path) -> String {
    lbf_i18n::ltr(&p.display().to_string())
}

/// Name for a new archive: that of the only item, else of the folder the items are in.
fn default_name(sources: &[PathBuf]) -> String {
    let name = match sources {
        // Folders keep what looks like an extension: "Project v1.2".
        [one] if one.is_dir() => one.file_name(),
        [one] => one.file_stem(),
        many => many.first().and_then(|p| p.parent()).and_then(Path::file_name),
    };
    name.map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "archive".into())
}

impl App {
    fn ui(&self) -> &Ui {
        self.ui.as_ref().expect("created")
    }

    fn format(&self) -> Format {
        CREATE_FORMATS[self.settings.format % CREATE_FORMATS.len()]
    }

    fn password(&self) -> Option<String> {
        let p = self.ui().password.text();
        (!p.is_empty()).then_some(p)
    }

    /// Shows what belongs to the mode and state, and lays it out.
    fn refresh(&self, w: Win) {
        let ui = self.ui();
        let (idle, create) = (self.busy.is_none(), self.mode == Mode::Create);
        for c in [ui.open, ui.new, ui.create, ui.format] {
            c.enable(idle);
        }
        let ready = idle && self.mode == Mode::Archive && matches!(self.contents, Contents::Known | Contents::Locked);
        for c in [ui.extract_here, ui.extract_to, ui.test] {
            c.show(!create);
            c.enable(ready);
        }
        ui.format.show(create);
        ui.create.show(create);
        ui.format.set_text(&format!("{} {} ▾", tr("format"), lbf_i18n::ltr(&format!(".{}", self.format().extension()))));
        // A password that would not be used must not look as if it were.
        let protects = !create || self.format().supports_password();
        if !protects {
            ui.password.set_text("");
        }
        ui.password.set_cue(&tr(if protects { "password-cue" } else { "password-not" }));
        ui.password.enable(idle && protects);
        ui.show.enable(protects);
        ui.progress.show(!idle);
        ui.cancel.show(!idle);
        ui.open_folder.show(idle && self.last_folder.is_some());
        self.arrange(w);
    }

    fn say(&self, text: &str, color: TextColor) {
        let ui = self.ui();
        ui.status.set_text(text);
        ui.status.set_color(Some(color));
    }

    fn open_archive(&mut self, w: Win, p: PathBuf, then_extract: bool) {
        self.archive = Some(p.clone());
        self.entries.clear();
        self.last_folder = None;
        self.mode = Mode::Archive;
        self.then_extract = then_extract;
        let ui = self.ui();
        ui.password.set_text("");
        ui.title.set_text(&path_text(&p));
        ui.list.set_item_count(0);
        ui.list.set_columns(&[
            (tr("col-name"), w.s(440), Align::Start),
            (tr("col-size"), w.s(110), Align::End),
            (tr("col-packed"), w.s(110), Align::End),
            (String::new(), w.s(40), Align::Start),
        ]);
        w.set_title(&format!("{} — {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), tr("app-title")));
        self.read_contents(w);
    }

    fn read_contents(&mut self, w: Win) {
        let Some(p) = self.archive.clone() else { return };
        self.contents = Contents::Reading;
        self.listing += 1;
        self.say(&tr("reading"), TextColor::Muted);
        self.refresh(w);
        let (pw, h, id) = (self.password(), w.handle(), self.listing);
        std::thread::spawn(move || {
            h.post(MSG_LISTED, (id, arc::list(&p, pw.as_deref())));
        });
    }

    fn show_entries(&mut self, entries: Vec<Entry>) {
        self.entries = entries;
        self.contents = Contents::Known;
        self.ui().list.set_item_count(self.entries.len());
        let total: u64 = self.entries.iter().map(|e| e.size).sum();
        let [n, shown] = counted(self.entries.iter().filter(|e| !e.is_dir).count());
        let mut text = tr_args("contents", &[n, shown]);
        // Single compressed files do not say how large they will be.
        if total > 0 {
            text = format!("{text} · {}", format_size(total));
        }
        self.say(&text, TextColor::Muted);
    }

    fn cell(&self, row: usize, col: i32) -> String {
        if self.mode == Mode::Create {
            let (Some(p), Some(size)) = (self.sources.get(row), self.sizes.get(row)) else { return String::new() };
            return match col {
                0 => lbf_i18n::ltr(&p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())),
                1 => size.map_or_else(|| tr("folder"), format_size),
                _ => p.parent().map(path_text).unwrap_or_default(),
            };
        }
        let Some(e) = self.entries.get(row) else { return String::new() };
        match col {
            0 => lbf_i18n::ltr(&e.name),
            1 if !e.is_dir && (e.size > 0 || self.entries.len() > 1) => format_size(e.size),
            2 if !e.is_dir && e.packed > 0 => format_size(e.packed),
            3 if e.encrypted => "🔒".into(),
            _ => String::new(),
        }
    }

    fn start_create(&mut self, w: Win, items: Vec<PathBuf>) {
        if self.mode != Mode::Create || self.packed {
            self.sources.clear();
            self.sizes.clear();
            self.ui().password.set_text("");
            w.set_title(&tr("app-title"));
        }
        let mut seen: std::collections::HashSet<PathBuf> = self.sources.iter().cloned().collect();
        for p in items {
            if seen.insert(p.clone()) {
                self.sizes.push(std::fs::metadata(&p).ok().filter(|m| m.is_file()).map(|m| m.len()));
                self.sources.push(p);
            }
        }
        self.mode = Mode::Create;
        (self.archive, self.last_folder, self.packed) = (None, None, false);
        self.listing += 1;
        let ui = self.ui();
        ui.title.set_text(&tr("new-title"));
        ui.list.set_columns(&[(tr("col-to-add"), w.s(300), Align::Start), (tr("col-size"), w.s(110), Align::End), (tr("col-folder"), w.s(340), Align::Start)]);
        ui.list.set_item_count(self.sources.len());
        self.say(&tr("create-hint"), TextColor::Muted);
        self.refresh(w);
    }

    /// Runs `work` on a thread; the window shows its progress.
    fn begin(&mut self, w: Win, text: &str, work: impl FnOnce(&Job) -> Done + Send + 'static) {
        let job = Job::default();
        self.busy = Some(job.clone());
        self.last_folder = None;
        self.ui().progress.set_progress(0);
        self.say(&tr(text), TextColor::Muted);
        self.refresh(w);
        w.set_timer(TIMER_PROGRESS, 100);
        let h = w.handle();
        std::thread::spawn(move || {
            h.post(MSG_DONE, work(&job));
        });
    }

    /// Extracts to `dest`, or next to the archive.
    fn extract(&mut self, w: Win, dest: Option<PathBuf>) {
        let (Some(a), pw) = (self.archive.clone(), self.password()) else { return };
        let known = (self.contents == Contents::Known).then(|| self.entries.clone());
        self.begin(w, "extracting", move |job| {
            let (entries, new) = match known {
                Some(e) => (e, false),
                None => match arc::list(&a, pw.as_deref()) {
                    Ok(e) => (e, true),
                    Err(e) => return Done { what: What::Failed(e), listed: None },
                },
            };
            let dest = dest.unwrap_or_else(|| arc::smart_dest(&a, &entries, a.parent().unwrap_or(Path::new("."))));
            let what = match arc::unpack(&a, &dest, pw.as_deref(), &mut |d, t| job.step(d, t)) {
                Ok(r) => What::Extracted(r.top.clone().filter(|t| t.is_dir()).unwrap_or(dest), r),
                Err(e) => What::Failed(e),
            };
            Done { what, listed: new.then_some(entries) }
        });
    }

    fn test(&mut self, w: Win) {
        let (Some(a), pw) = (self.archive.clone(), self.password()) else { return };
        self.begin(w, "testing", move |job| Done {
            what: arc::test(&a, pw.as_deref(), &mut |d, t| job.step(d, t)).map_or_else(What::Failed, What::Tested),
            listed: None,
        });
    }

    fn create(&mut self, w: Win) {
        if self.sources.is_empty() {
            return;
        }
        let fmt = self.format();
        let (ext, filter) = (fmt.extension(), format!("*.{}", fmt.extension()));
        let default = format!("{}.{ext}", default_name(&self.sources));
        let folder = self.sources[0].parent().map(Path::to_path_buf);
        let Some(dest) = dialogs::save_file_in(Some(w.hwnd), &tr("save-as"), folder.as_deref(), &default, &[(ext, filter.as_str())], ext) else { return };
        let pw = if fmt.supports_password() { self.password() } else { None };
        let sources = self.sources.clone();
        self.begin(w, "creating", move |job| Done {
            what: match arc::create(&sources, &dest, fmt, pw.as_deref(), &mut |d, t| job.step(d, t)) {
                Ok(links) => What::Created(dest, links),
                Err(e) => What::Failed(e),
            },
            listed: None,
        });
    }

    fn handle_args(&mut self, w: Win, args: &[String]) {
        match args.first().map(String::as_str) {
            Some("x") => {
                if let Some(a) = args.get(1).map(PathBuf::from) {
                    self.open_archive(w, a, true);
                }
            }
            Some("a") => {
                self.pending.extend(args[1..].iter().map(PathBuf::from));
                w.set_timer(TIMER_BATCH, 300);
            }
            Some(p) => {
                let p = PathBuf::from(p);
                if is_archive(&p) {
                    self.open_archive(w, p, false);
                } else {
                    self.start_create(w, args.iter().map(PathBuf::from).collect());
                }
            }
            None => {}
        }
    }

    fn finished(&mut self, w: Win, done: Done) {
        w.kill_timer(TIMER_PROGRESS);
        self.busy = None;
        if self.closing {
            w.close();
            return;
        }
        if let Some(e) = done.listed {
            self.show_entries(e);
        }
        let (mut text, mut color) = (String::new(), TextColor::Ok);
        match done.what {
            What::Extracted(d, r) => {
                let [n, shown] = counted(r.files);
                text = tr_args(
                    "extracted",
                    &[
                        n,
                        shown,
                        ("folder", Arg::from(lbf_i18n::ltr(&d.file_name().map_or_else(|| d.display().to_string(), |n| n.to_string_lossy().into_owned())))),
                    ],
                );
                if r.renamed {
                    text = format!("{text} · {}", tr("kept"));
                }
                if !r.skipped.is_empty() {
                    text = format!("{text} · {}", tr_args("left-out", &counted(r.skipped.len())));
                    color = TextColor::Accent;
                }
                self.last_folder = Some(d);
                self.then_extract = false;
            }
            What::Tested(n) => text = tr_args("tested", &counted(n)),
            What::Created(p, links) => {
                let size = std::fs::metadata(&p).map(|m| format_size(m.len())).unwrap_or_default();
                text = tr_args("created", &[("file", Arg::from(path_text(&p))), ("size", Arg::from(size))]);
                if !links.is_empty() {
                    text = format!("{text} · {}", tr_args("links-out", &counted(links.len())));
                    color = TextColor::Accent;
                }
                self.last_folder = p.parent().map(Path::to_path_buf);
                self.packed = true;
            }
            What::Failed(e) => self.failed(&e),
        }
        if !text.is_empty() {
            self.say(&text, color);
        }
        self.refresh(w);
        if !self.pending.is_empty() {
            w.set_timer(TIMER_BATCH, 300);
        }
    }

    fn failed(&self, e: &Error) {
        self.say(&error_text(e), if *e == Error::Cancelled { TextColor::Muted } else { TextColor::Bad });
        if matches!(e, Error::NeedPassword | Error::WrongPassword) {
            let p = self.ui().password;
            p.enable(true);
            p.focus();
            p.select_all();
        }
    }

    fn arrange(&self, w: Win) {
        let (ui, client) = (self.ui(), w.client_rect());
        let mut f = Flow::new(client, w.dpi(), 12, 8);
        let lh = f.line_h();
        for b in [&ui.open, &ui.new] {
            f.place_auto(b);
        }
        f.x += f.s(10);
        let create = self.mode == Mode::Create;
        if create {
            f.place_auto(&ui.format);
        } else {
            for b in [&ui.extract_here, &ui.extract_to, &ui.test] {
                f.place_auto(b);
            }
        }
        let (pw, sw) = (f.s(170), ui.show.preferred_width() + f.s(24));
        let cw = if create { ui.create.preferred_width() + f.s(24) + f.gap } else { 0 };
        f.x = (f.right - pw - f.gap - sw - cw).max(f.x);
        f.place_edit(&ui.password, pw);
        f.place(&ui.show, sw, lh);
        if create {
            f.place_auto(&ui.create);
        }
        f.newline();
        f.place_fill(&ui.title, lh);
        f.newline();
        let rows = if self.busy.is_some() { 3 } else { 2 };
        let h = client.h - f.y - (lh + f.gap) * rows - f.s(12);
        f.place_fill(&ui.list.ctl(), h.max(f.s(60)));
        f.newline();
        if self.busy.is_some() {
            let cw = ui.cancel.preferred_width() + f.s(24);
            let bw = f.remaining() - cw - f.gap;
            f.place(&ui.progress, bw, f.s(18));
            f.place(&ui.cancel, cw, lh);
            f.newline();
        }
        let ow = if self.busy.is_none() && self.last_folder.is_some() { ui.open_folder.preferred_width() + f.s(24) } else { 0 };
        let sw = f.remaining() - ow - f.gap;
        f.place(&ui.status, sw, lh);
        f.place(&ui.open_folder, ow, lh);
        f.newline();
        f.place_fill(&ui.integrate, lh);
    }
}

/// Dots instead of the password, or the password itself.
fn mask(password: Ctl, on: bool) {
    const ES_PASSWORD: i32 = 0x20;
    // SAFETY: style change and message on our own edit.
    unsafe {
        let st = GetWindowLongW(password.0, GWL_STYLE);
        SetWindowLongW(password.0, GWL_STYLE, if on { st | ES_PASSWORD } else { st & !ES_PASSWORD });
        SendMessageW(password.0, 0x00CC /* EM_SETPASSWORDCHAR */, Some(WPARAM(if on { 0x25CF } else { 0 })), Some(LPARAM(0)));
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(password.0), None, true);
    }
}

impl Handler for App {
    fn on_create(&mut self, w: Win) {
        let password = Ctl::edit(w, ID_PASSWORD, "", EditOpts::default());
        mask(password, true);
        let title = Ctl::label(w, ID_TITLE, &tr("empty-title"));
        title.set_font_kind(w.dpi(), lbf_ui::font::FontKind::Bold);
        let status = Ctl::label(w, ID_STATUS, &tr("empty-hint"));
        status.set_color(Some(TextColor::Muted));
        self.ui = Some(Ui {
            open: Ctl::button(w, ID_OPEN, &tr("open")),
            extract_here: Ctl::default_button(w, ID_EXTRACT_HERE, &tr("extract-here")),
            extract_to: Ctl::button(w, ID_EXTRACT_TO, &tr("extract-to")),
            test: Ctl::button(w, ID_TEST, &tr("test")),
            new: Ctl::button(w, ID_NEW, &tr("new")),
            format: Ctl::button(w, ID_FORMAT, ""),
            password,
            show: Ctl::checkbox(w, ID_SHOW, &tr("show-password"), false),
            create: Ctl::default_button(w, ID_CREATE, &tr("create")),
            cancel: Ctl::button(w, ID_CANCEL, &tr("cancel")),
            title,
            list: ListView::create_virtual(w, ID_LIST),
            progress: Ctl::progress(w, ID_PROGRESS),
            status,
            open_folder: Ctl::button(w, ID_OPEN_FOLDER, &tr("open-folder")),
            integrate: Ctl::checkbox(w, ID_INTEGRATE, &tr("integrate"), integrated()),
        });
        self.refresh(w);
        let args = std::mem::take(&mut self.start_args);
        self.handle_args(w, &args);
    }

    fn layout(&mut self, w: Win, _client: Rect) {
        if self.ui.is_some() {
            self.arrange(w);
        }
    }

    fn on_command(&mut self, w: Win, id: u16, _code: u16) {
        match id {
            ID_CANCEL => {
                if let Some(job) = &self.busy {
                    job.cancel();
                }
                return;
            }
            ID_SHOW => return mask(self.ui().password, !self.ui().show.checked()),
            ID_INTEGRATE => return set_integration(self.ui().integrate.checked()),
            _ if self.busy.is_some() => return, // Enter still arrives while the buttons are off
            _ => {}
        }
        let archive = self.mode == Mode::Archive;
        match id {
            ID_OPEN => {
                let filter = EXTRACT_EXTS.iter().map(|e| format!("*{e}")).collect::<Vec<_>>().join(";");
                let (names, all) = (tr("filter-archives"), tr("filter-all"));
                let filters = [(names.as_str(), filter.as_str()), (all.as_str(), "*.*")];
                if let Some(p) = dialogs::open_files(Some(w.hwnd), &tr("open"), &filters, false).into_iter().next() {
                    self.open_archive(w, p, false);
                }
            }
            ID_NEW => {
                let files = dialogs::open_files(Some(w.hwnd), &tr("new"), &[], true);
                if !files.is_empty() {
                    self.start_create(w, files);
                }
            }
            // Enter with hidden names: first show them.
            1 if archive && self.contents == Contents::Locked && self.password().is_some() => self.read_contents(w),
            ID_EXTRACT_HERE | 1 if archive && matches!(self.contents, Contents::Known | Contents::Locked) => self.extract(w, None),
            ID_EXTRACT_TO if archive => {
                let start = self.archive.as_deref().and_then(Path::parent);
                if let Some(d) = dialogs::pick_folder_in(Some(w.hwnd), &tr("extract-to"), start) {
                    self.extract(w, Some(d));
                }
            }
            ID_TEST if archive => self.test(w),
            ID_CREATE | 1 if self.mode == Mode::Create => self.create(w),
            ID_FORMAT => {
                let items: Vec<(u16, String)> = CREATE_FORMATS
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        (900 + i as u16, format!("{}{}", lbf_i18n::ltr(&format!(".{}", f.extension())), if f.supports_password() { "  🔒" } else { "" }))
                    })
                    .collect();
                let refs: Vec<tray::MenuItem> = items.iter().map(|(id, s)| Some((*id, s.as_str()))).collect();
                if let Some(c) = tray::popup_menu(w.hwnd, &refs) {
                    self.settings.format = (c - 900) as usize;
                    let _ = cfg::save(&self.paths.settings_file(), &self.settings);
                    self.refresh(w);
                }
            }
            ID_OPEN_FOLDER => {
                if let Some(f) = &self.last_folder {
                    let _ = lbf_win::process::open_with_shell(&f.display().to_string());
                }
            }
            _ => {}
        }
    }

    fn on_notify(&mut self, _w: Win, nm: &NMHDR, lparam: LPARAM) -> Option<LRESULT> {
        if nm.idFrom != ID_LIST as usize {
            return None;
        }
        match nm.code {
            LVN_GETDISPINFOW => {
                ListView::fill_dispinfo(lparam, |r, c| self.cell(r, c));
                Some(LRESULT(0))
            }
            NM_CUSTOMDRAW => Some(self.ui().list.custom_draw(lparam, None)),
            _ => None,
        }
    }

    fn on_timer(&mut self, w: Win, id: usize) {
        if id == TIMER_BATCH {
            w.kill_timer(id);
            // While something is running, new files wait for its end.
            if self.busy.is_none() {
                let p = std::mem::take(&mut self.pending);
                self.start_create(w, p);
                w.activate();
            }
            return;
        }
        if let Some(job) = &self.busy {
            let (d, t) = (job.0.0.load(Ordering::Relaxed) as u64, job.0.1.load(Ordering::Relaxed) as u64);
            let ui = self.ui();
            ui.progress.set_marquee(t == 0);
            if let Some(p) = (d * 1000).checked_div(t) {
                ui.progress.set_progress(p as u32);
            }
        }
    }

    fn on_app(&mut self, w: Win, msg: u32, _wparam: WPARAM, lparam: LPARAM) {
        match msg {
            MSG_LISTED => {
                // SAFETY: posted with (usize, Listed).
                let (id, listed) = unsafe { lbf_ui::post::take::<(usize, Listed)>(lparam) };
                if id != self.listing {
                    return;
                }
                match listed {
                    Ok(e) => {
                        self.show_entries(e);
                        self.refresh(w);
                        if self.then_extract {
                            self.extract(w, None);
                        }
                    }
                    Err(e) => {
                        self.contents = if matches!(e, Error::NeedPassword | Error::WrongPassword) { Contents::Locked } else { Contents::Unreadable };
                        self.refresh(w);
                        self.failed(&e);
                    }
                }
            }
            MSG_DONE => {
                // SAFETY: posted with Done.
                let done = unsafe { lbf_ui::post::take::<Done>(lparam) };
                self.finished(w, done);
            }
            _ => {}
        }
    }

    fn on_drop_files(&mut self, w: Win, files: Vec<PathBuf>) {
        if self.busy.is_some() {
            return;
        }
        if files.len() == 1 && is_archive(&files[0]) && (self.mode != Mode::Create || self.packed) {
            self.open_archive(w, files[0].clone(), false);
        } else {
            self.start_create(w, files);
        }
    }

    fn on_forwarded_args(&mut self, w: Win, args: Vec<String>) {
        self.handle_args(w, &args);
    }

    /// Closing during a job stops it first, so that no half-written file stays behind.
    fn on_close(&mut self, _w: Win) -> bool {
        if let Some(job) = &self.busy {
            job.cancel();
            self.closing = true;
        }
        self.busy.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_for_new_archives() {
        let t = std::env::temp_dir().join(format!("lbfpack-name-{}", std::process::id()));
        std::fs::create_dir_all(t.join("Project v1.2")).unwrap();
        assert_eq!(default_name(&[t.join("Project v1.2")]), "Project v1.2");
        assert_eq!(default_name(&[t.join("letter.txt")]), "letter");
        assert_eq!(default_name(&[t.join("Project v1.2/a.txt"), t.join("Project v1.2/b.txt")]), "Project v1.2");
        let _ = std::fs::remove_dir_all(&t);
        assert_eq!(default_name(&[PathBuf::from("D:\\")]), "archive");
    }

    #[test]
    fn every_text_exists() {
        for (_, ftl) in crate::FTL {
            for key in [
                "damaged",
                "unsupported",
                "failed",
                "kept",
                "left-out",
                "links-out",
                "password-not",
                "show-password",
                "filter-archives",
                "filter-all",
                "col-folder",
            ] {
                assert!(ftl.lines().any(|l| l.starts_with(&format!("{key} ="))), "{key}");
            }
        }
    }
}
