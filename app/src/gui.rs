// SPDX-License-Identifier: MIT
//! Archive window: contents list, extract/test, and a create panel.

use crate::WINDOW_CLASS;
use lbf_archive::{self as arc, Entry, Error, Format};
use lbf_core::{AppPaths, settings as cfg};
use lbf_i18n::{Arg, format_size, num, tr, tr_args};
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
use windows::Win32::UI::Controls::NM_CUSTOMDRAW;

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
const MSG_DONE: u32 = lbf_ui::WM_TOOL + 1;
const MSG_LISTED: u32 = lbf_ui::WM_TOOL + 2;
const TIMER_PROGRESS: usize = 1;
const TIMER_BATCH: usize = 2;
const CREATE_FORMATS: [Format; 5] = [Format::Zip, Format::SevenZ, Format::TarGz, Format::TarXz, Format::TarZst];
const EXTRACT_EXTS: &[&str] = &[".zip", ".7z", ".tar", ".gz", ".tgz", ".xz", ".txz", ".zst", ".cab", ".lzh", ".lha"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Settings {
    format: usize,
}

enum Done {
    Extracted(PathBuf, usize),
    Tested(usize),
    Created(PathBuf),
    Failed(Error),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Empty,
    Archive,
    Create,
}

struct Ui {
    open: Ctl,
    extract_here: Ctl,
    extract_to: Ctl,
    test: Ctl,
    new: Ctl,
    format: Ctl,
    password: Ctl,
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
    entries: Vec<Entry>,
    sources: Vec<PathBuf>,
    busy: Option<(Arc<AtomicUsize>, Arc<AtomicUsize>, Arc<AtomicBool>)>,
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
        entries: vec![],
        sources: vec![],
        busy: None,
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
        min_width: 560,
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
    match e {
        Error::NeedPassword => tr("need-password"),
        Error::WrongPassword => tr("wrong-password"),
        Error::Cancelled => tr("cancelled"),
        other => format!("{} {other}", tr("failed")),
    }
}

impl App {
    fn ui(&self) -> &Ui {
        self.ui.as_ref().expect("created")
    }

    fn password(&self) -> Option<String> {
        let p = self.ui().password.text();
        (!p.is_empty()).then_some(p)
    }

    fn set_mode(&mut self, w: Win, m: Mode) {
        self.mode = m;
        let ui = self.ui();
        let arch = m == Mode::Archive;
        for c in [ui.extract_here, ui.extract_to, ui.test] {
            c.enable(arch && self.busy.is_none());
        }
        let create = m == Mode::Create;
        ui.format.show(create);
        ui.create.show(create);
        ui.format.set_text(&format!("{} .{} ▾", tr("format"), CREATE_FORMATS[self.settings.format % CREATE_FORMATS.len()].extension()));
        let r = w.client_rect();
        self.layout(w, r);
    }

    fn open_archive(&mut self, w: Win, p: PathBuf) {
        self.archive = Some(p.clone());
        self.entries.clear();
        self.ui().list.clear();
        self.ui().title.set_text(&lbf_i18n::ltr(&p.display().to_string()));
        self.ui().status.set_text(&tr("reading"));
        self.set_mode(w, Mode::Archive);
        w.set_title(&format!("{} — {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), tr("app-title")));
        let pw = self.password();
        let h = w.handle();
        std::thread::spawn(move || {
            h.post(MSG_LISTED, arc::list(&p, pw.as_deref()));
        });
    }

    fn fill_entries(&self) {
        let ui = self.ui();
        ui.list.set_columns(&[
            (tr("col-name"), 380, Align::Start),
            (tr("col-size"), 110, Align::End),
            (tr("col-packed"), 110, Align::End),
            (String::new(), 40, Align::Start),
        ]);
        ui.list.clear();
        let mut total = 0u64;
        for e in &self.entries {
            total += e.size;
            let size = if e.is_dir { String::new() } else { format_size(e.size) };
            let packed = if e.packed > 0 && !e.is_dir { format_size(e.packed) } else { String::new() };
            ui.list.push_row(&[&lbf_i18n::ltr(&e.name), &size, &packed, if e.encrypted { "🔒" } else { "" }]);
        }
        let files = self.entries.iter().filter(|e| !e.is_dir).count();
        ui.status.set_text(&tr_args("contents", &[("files", Arg::Str(num(files))), ("size", Arg::from(format_size(total)))]));
        ui.status.set_color(Some(TextColor::Muted));
    }

    fn start_create(&mut self, w: Win, items: Vec<PathBuf>) {
        let mut seen: std::collections::HashSet<PathBuf> = self.sources.iter().cloned().collect();
        if self.mode != Mode::Create {
            self.sources.clear();
            seen.clear();
        }
        for p in items {
            if seen.insert(p.clone()) {
                self.sources.push(p);
            }
        }
        self.archive = None;
        let ui = self.ui();
        ui.title.set_text(&tr("new-title"));
        ui.list.set_columns(&[(tr("col-to-add"), 560, Align::Start), (tr("col-size"), 110, Align::End)]);
        ui.list.clear();
        for s in &self.sources {
            let size = if s.is_file() { std::fs::metadata(s).map(|m| format_size(m.len())).unwrap_or_default() } else { tr("folder") };
            ui.list.push_row(&[&lbf_i18n::ltr(&s.display().to_string()), &size]);
        }
        ui.status.set_text(&tr("create-hint"));
        ui.status.set_color(Some(TextColor::Muted));
        self.set_mode(w, Mode::Create);
    }

    fn begin(&mut self, w: Win) -> (Arc<AtomicUsize>, Arc<AtomicUsize>, Arc<AtomicBool>) {
        let t = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        self.busy = Some((Arc::clone(&t.0), Arc::clone(&t.1), Arc::clone(&t.2)));
        let ui = self.ui();
        ui.progress.show(true);
        ui.progress.set_progress(0);
        ui.cancel.show(true);
        ui.open_folder.show(false);
        for c in [ui.extract_here, ui.extract_to, ui.test, ui.create, ui.new, ui.open] {
            c.enable(false);
        }
        w.set_timer(TIMER_PROGRESS, 150);
        let r = w.client_rect();
        self.layout(w, r);
        t
    }

    fn extract(&mut self, w: Win, dest: Option<PathBuf>, test: bool) {
        let Some(a) = self.archive.clone() else { return };
        let dest = match (dest, test) {
            (_, true) => std::env::temp_dir().join(format!("lbfpack-test-{}", std::process::id())),
            (Some(d), _) => d,
            (None, _) => arc::smart_dest(&a, &self.entries, a.parent().unwrap_or(Path::new("."))),
        };
        let pw = self.password();
        let (done, total, cancel) = self.begin(w);
        self.ui().status.set_text(&tr(if test { "testing" } else { "extracting" }));
        let h = w.handle();
        std::thread::spawn(move || {
            let r = arc::extract(&a, &dest, pw.as_deref(), &mut |d, t| {
                done.store(d, Ordering::Relaxed);
                total.store(t, Ordering::Relaxed);
                !cancel.load(Ordering::Relaxed)
            });
            let msg = match (r, test) {
                (Ok(n), true) => {
                    let _ = std::fs::remove_dir_all(&dest);
                    Done::Tested(n)
                }
                (Ok(n), false) => Done::Extracted(dest, n),
                (Err(e), _) => {
                    if test {
                        let _ = std::fs::remove_dir_all(&dest);
                    }
                    Done::Failed(e)
                }
            };
            h.post(MSG_DONE, msg);
        });
    }

    fn create(&mut self, w: Win) {
        if self.sources.is_empty() {
            return;
        }
        let fmt = CREATE_FORMATS[self.settings.format % CREATE_FORMATS.len()];
        let first = &self.sources[0];
        let stem = if self.sources.len() == 1 {
            first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "archive".into())
        } else {
            first.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "archive".into())
        };
        let default = format!("{stem}.{}", fmt.extension());
        let filter = format!("*.{}", fmt.extension());
        let Some(dest) = dialogs::save_file(Some(w.hwnd), &tr("save-as"), &default, &[(fmt.extension(), filter.as_str())], fmt.extension()) else { return };
        let pw = if fmt.supports_password() { self.password() } else { None };
        let sources = self.sources.clone();
        let (done, total, cancel) = self.begin(w);
        self.ui().status.set_text(&tr("creating"));
        let h = w.handle();
        std::thread::spawn(move || {
            let r = arc::create(&sources, &dest, fmt, pw.as_deref(), &mut |d, t| {
                done.store(d, Ordering::Relaxed);
                total.store(t, Ordering::Relaxed);
                !cancel.load(Ordering::Relaxed)
            });
            h.post(
                MSG_DONE,
                match r {
                    Ok(()) => Done::Created(dest),
                    Err(e) => Done::Failed(e),
                },
            );
        });
    }

    fn handle_args(&mut self, w: Win, args: &[String]) {
        match args.first().map(String::as_str) {
            Some("x") => {
                if let Some(a) = args.get(1).map(PathBuf::from) {
                    let pw = self.password();
                    match arc::list(&a, pw.as_deref()) {
                        Ok(entries) => {
                            self.archive = Some(a.clone());
                            self.entries = entries;
                            self.fill_entries();
                            self.ui().title.set_text(&lbf_i18n::ltr(&a.display().to_string()));
                            self.set_mode(w, Mode::Archive);
                            self.extract(w, None, false);
                        }
                        Err(_) => self.open_archive(w, a),
                    }
                }
            }
            Some("a") => {
                self.pending.extend(args[1..].iter().map(PathBuf::from));
                w.set_timer(TIMER_BATCH, 300);
            }
            Some(p) => {
                let p = PathBuf::from(p);
                if is_archive(&p) {
                    self.open_archive(w, p);
                } else {
                    self.start_create(w, args.iter().map(PathBuf::from).collect());
                }
            }
            None => {}
        }
    }
}

impl Handler for App {
    fn on_create(&mut self, w: Win) {
        let password = Ctl::edit(w, ID_PASSWORD, "", EditOpts::default());
        password.set_cue(&tr("password-cue"));
        // ES_PASSWORD
        // SAFETY: style change on our own edit.
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::*;
            let st = GetWindowLongW(password.0, GWL_STYLE) | 0x20;
            SetWindowLongW(password.0, GWL_STYLE, st);
            SendMessageW(password.0, 0x00CC /* EM_SETPASSWORDCHAR */, Some(WPARAM(0x25CF)), Some(LPARAM(0)));
        }
        let title = Ctl::label(w, ID_TITLE, &tr("empty-title"));
        title.set_font_kind(w.dpi(), lbf_ui::font::FontKind::Bold);
        let status = Ctl::label(w, ID_STATUS, &tr("empty-hint"));
        status.set_color(Some(TextColor::Muted));
        let progress = Ctl::progress(w, ID_PROGRESS);
        progress.show(false);
        let cancel = Ctl::button(w, ID_CANCEL, &tr("cancel"));
        cancel.show(false);
        let open_folder = Ctl::button(w, ID_OPEN_FOLDER, &tr("open-folder"));
        open_folder.show(false);
        self.ui = Some(Ui {
            open: Ctl::button(w, ID_OPEN, &tr("open")),
            extract_here: Ctl::default_button(w, ID_EXTRACT_HERE, &tr("extract-here")),
            extract_to: Ctl::button(w, ID_EXTRACT_TO, &tr("extract-to")),
            test: Ctl::button(w, ID_TEST, &tr("test")),
            new: Ctl::button(w, ID_NEW, &tr("new")),
            format: Ctl::button(w, ID_FORMAT, ""),
            password,
            create: Ctl::default_button(w, ID_CREATE, &tr("create")),
            cancel,
            title,
            list: ListView::create(w, ID_LIST),
            progress,
            status,
            open_folder,
            integrate: Ctl::checkbox(w, ID_INTEGRATE, &tr("integrate"), integrated()),
        });
        self.set_mode(w, Mode::Empty);
        let args = std::mem::take(&mut self.start_args);
        self.handle_args(w, &args);
    }

    fn layout(&mut self, w: Win, client: Rect) {
        let Some(ui) = &self.ui else { return };
        let mut f = Flow::new(client, w.dpi(), 12, 8);
        let lh = f.line_h();
        for b in [&ui.open, &ui.new] {
            f.place_auto(b);
        }
        f.x += f.s(10);
        if self.mode == Mode::Create {
            f.place_auto(&ui.format);
        } else {
            for b in [&ui.extract_here, &ui.extract_to, &ui.test] {
                f.place_auto(b);
            }
        }
        let pw = f.s(170);
        let cw = if self.mode == Mode::Create { ui.create.preferred_width() + f.s(24) + f.gap } else { 0 };
        f.x = (f.right - pw - cw).max(f.x);
        f.place_edit(&ui.password, pw);
        if self.mode == Mode::Create {
            f.place_auto(&ui.create);
        }
        f.newline();
        f.place_fill(&ui.title, lh);
        f.newline();
        let h = client.h - f.y - (lh + f.gap) * 2 - f.s(12);
        f.place_fill(&ui.list.ctl(), h.max(f.s(60)));
        f.newline();
        if self.busy.is_some() {
            let cw = ui.cancel.preferred_width() + f.s(24);
            let bw = f.remaining() - cw - f.gap;
            f.place(&ui.progress, bw, f.s(18));
            f.place(&ui.cancel, cw, lh);
            f.newline();
        }
        let ow = if ui.open_folder.is_enabled() { ui.open_folder.preferred_width() + f.s(24) } else { 0 };
        let sw = f.remaining() - ow - f.gap;
        f.place(&ui.status, sw, lh);
        f.place(&ui.open_folder, ow, lh);
        f.newline();
        f.place_fill(&ui.integrate, lh);
    }

    fn on_command(&mut self, w: Win, id: u16, _code: u16) {
        match id {
            ID_OPEN => {
                let filter = EXTRACT_EXTS.iter().map(|e| format!("*{e}")).collect::<Vec<_>>().join(";");
                if let Some(p) = dialogs::open_files(Some(w.hwnd), &tr("open"), &[("Archives", filter.as_str())], false).into_iter().next() {
                    self.open_archive(w, p);
                }
            }
            ID_NEW => {
                let files = dialogs::open_files(Some(w.hwnd), &tr("new"), &[], true);
                if !files.is_empty() {
                    self.start_create(w, files);
                }
            }
            ID_EXTRACT_HERE | 1 if self.mode == Mode::Archive => self.extract(w, None, false),
            ID_EXTRACT_TO => {
                if let Some(d) = dialogs::pick_folder(Some(w.hwnd), &tr("extract-to")) {
                    self.extract(w, Some(d), false);
                }
            }
            ID_TEST => self.extract(w, None, true),
            ID_CREATE | 1 if self.mode == Mode::Create => self.create(w),
            ID_FORMAT => {
                let items: Vec<Option<(u16, String)>> = CREATE_FORMATS
                    .iter()
                    .enumerate()
                    .map(|(i, f)| Some((900 + i as u16, format!(".{}{}", f.extension(), if f.supports_password() { "  🔒" } else { "" }))))
                    .collect();
                let refs: Vec<tray::MenuItem> = items.iter().map(|i| i.as_ref().map(|(id, s)| (*id, s.as_str()))).collect();
                if let Some(c) = tray::popup_menu(w.hwnd, &refs) {
                    self.settings.format = (c - 900) as usize;
                    let _ = cfg::save(&self.paths.settings_file(), &self.settings);
                    let m = self.mode;
                    self.set_mode(w, m);
                }
            }
            ID_CANCEL => {
                if let Some((_, _, c)) = &self.busy {
                    c.store(true, Ordering::Relaxed);
                }
            }
            ID_OPEN_FOLDER => {
                if let Some(f) = &self.last_folder {
                    let _ = lbf_win::process::open_with_shell(&f.display().to_string());
                }
            }
            ID_INTEGRATE => set_integration(self.ui().integrate.checked()),
            _ => {}
        }
    }

    fn on_notify(&mut self, _w: Win, nm: &NMHDR, lparam: LPARAM) -> Option<LRESULT> {
        (nm.idFrom == ID_LIST as usize && nm.code == NM_CUSTOMDRAW).then(|| self.ui().list.custom_draw(lparam, None))
    }

    fn on_timer(&mut self, w: Win, id: usize) {
        if id == TIMER_BATCH {
            w.kill_timer(id);
            let p = std::mem::take(&mut self.pending);
            self.start_create(w, p);
            w.activate();
            return;
        }
        if let Some((d, t, _)) = &self.busy {
            let (d, t) = (d.load(Ordering::Relaxed), t.load(Ordering::Relaxed));
            let ui = self.ui();
            if t > 0 {
                ui.progress.set_marquee(false);
                ui.progress.set_progress((d * 1000 / t.max(1)) as u32);
            } else {
                ui.progress.set_marquee(true);
            }
        }
    }

    fn on_app(&mut self, w: Win, msg: u32, _wparam: WPARAM, lparam: LPARAM) {
        match msg {
            MSG_LISTED => {
                // SAFETY: posted with Result<Vec<Entry>, Error>.
                match unsafe { lbf_ui::post::take::<Result<Vec<Entry>, Error>>(lparam) } {
                    Ok(e) => {
                        self.entries = e;
                        self.fill_entries();
                    }
                    Err(e) => {
                        let ui = self.ui();
                        ui.status.set_text(&error_text(&e));
                        ui.status.set_color(Some(TextColor::Bad));
                        if e == Error::NeedPassword {
                            ui.password.focus();
                        }
                    }
                }
            }
            MSG_DONE => {
                // SAFETY: posted with Done.
                let done = unsafe { lbf_ui::post::take::<Done>(lparam) };
                w.kill_timer(TIMER_PROGRESS);
                self.busy = None;
                let (text, color, folder) = match done {
                    Done::Extracted(d, n) => (
                        tr_args("extracted", &[("count", Arg::Str(num(n))), ("folder", Arg::from(lbf_i18n::ltr(&d.display().to_string())))]),
                        TextColor::Ok,
                        Some(d),
                    ),
                    Done::Tested(n) => (tr_args("tested", &[("count", Arg::Str(num(n)))]), TextColor::Ok, None),
                    Done::Created(p) => {
                        let size = std::fs::metadata(&p).map(|m| format_size(m.len())).unwrap_or_default();
                        let folder = p.parent().map(Path::to_path_buf);
                        (tr_args("created", &[("file", Arg::from(lbf_i18n::ltr(&p.display().to_string()))), ("size", Arg::from(size))]), TextColor::Ok, folder)
                    }
                    Done::Failed(e) => (error_text(&e), TextColor::Bad, None),
                };
                let ui = self.ui();
                ui.progress.show(false);
                ui.cancel.show(false);
                ui.status.set_text(&text);
                ui.status.set_color(Some(color));
                ui.open_folder.show(folder.is_some());
                ui.open_folder.enable(folder.is_some());
                for c in [ui.new, ui.open, ui.create] {
                    c.enable(true);
                }
                self.last_folder = folder;
                let m = self.mode;
                self.set_mode(w, m);
            }
            _ => {}
        }
    }

    fn on_drop_files(&mut self, w: Win, files: Vec<PathBuf>) {
        if self.busy.is_some() {
            return;
        }
        if files.len() == 1 && is_archive(&files[0]) && self.mode != Mode::Create {
            self.open_archive(w, files[0].clone());
        } else {
            self.start_create(w, files);
        }
    }

    fn on_forwarded_args(&mut self, w: Win, args: Vec<String>) {
        self.handle_args(w, &args);
    }

    fn on_close(&mut self, _w: Win) -> bool {
        if let Some((_, _, c)) = &self.busy {
            c.store(true, Ordering::Relaxed);
        }
        true
    }
}
