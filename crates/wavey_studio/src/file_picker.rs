//! wavey: Wavey's own file picker, in place of Windows' dialog. Places and
//! drives down the side; back, forward, up, refresh and New folder; a path
//! bar to type into; search; Name/Modified/Size columns that sort; Ctrl
//! and Shift multi-select and the keyboard; an image preview; a name field
//! when saving, which asks before replacing a file. It opens where the last
//! pick was made, and answers exactly as GPUI's `prompt_for_paths` and
//! `prompt_for_new_path` do, so a caller only changes the call.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use futures::channel::oneshot;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Root};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::launcher::ui::{self, Weight};
use crate::tokens;

type Paths = anyhow::Result<Option<Vec<PathBuf>>>;
type NewPath = anyhow::Result<Option<PathBuf>>;

/// The folder the last pick was made in: where the next one opens.
static LAST: Mutex<Option<PathBuf>> = Mutex::new(None);

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\"))
}

fn last_folder() -> PathBuf {
    LAST.lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(|| {
            let documents = home().join("Documents");
            if documents.is_dir() {
                documents
            } else {
                home()
            }
        })
}

/// Pick files or folders, as `options` says, starting where the last pick was.
pub(crate) fn prompt_for_paths(cx: &mut App, options: PathPromptOptions) -> oneshot::Receiver<Paths> {
    prompt_for_paths_in(cx, options, last_folder())
}

/// [`prompt_for_paths`] starting in `folder`.
pub(crate) fn prompt_for_paths_in(
    cx: &mut App,
    options: PathPromptOptions,
    folder: PathBuf,
) -> oneshot::Receiver<Paths> {
    let (tx, rx) = oneshot::channel();
    let mode = Mode::Open {
        files: options.files,
        directories: options.directories,
        multiple: options.multiple,
    };
    let title = options.prompt.unwrap_or_else(|| t!("wavey-picker-open").into());
    open(cx, mode, title, folder, None, Reply::Paths(tx));
    rx
}

/// A name for a new file in `directory`, `suggested` filled in.
pub(crate) fn prompt_for_new_path(
    cx: &mut App,
    directory: &Path,
    suggested: Option<&str>,
) -> oneshot::Receiver<NewPath> {
    let (tx, rx) = oneshot::channel();
    let folder = if directory.is_dir() {
        directory.to_path_buf()
    } else {
        last_folder()
    };
    open(
        cx,
        Mode::Save,
        t!("wavey-picker-save").into(),
        folder,
        suggested.map(str::to_owned),
        Reply::New(tx),
    );
    rx
}

fn open(cx: &mut App, mode: Mode, title: SharedString, folder: PathBuf, name: Option<String>, reply: Reply) {
    cx.defer(move |cx| {
        let options = WindowOptions {
            app_id: Some(crate::APP_ID.to_owned()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(tokens::scaled_width(900.), tokens::scaled_width(580.)),
                cx,
            ))),
            is_resizable: true,
            window_min_size: Some(size(px(620.), px(400.))),
            app_owns_titlebar_drag: true,
            titlebar: Some(TitlebarOptions {
                title: Some(title.clone()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_background: crate::theme::active().effects.window,
            ..Default::default()
        };
        let reply = std::cell::RefCell::new(Some(reply));
        let opened = cx.open_window(options, |window, cx| {
            let reply = reply.borrow_mut().take().expect("opened once");
            let view = cx.new(|cx| FilePicker::new(mode, title, folder, name, reply, window, cx));
            cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
        });
        // No window, no pick: the caller hears "cancelled".
        if opened.is_err() {
            if let Some(reply) = reply.borrow_mut().take() {
                reply.send_none();
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Open { files: bool, directories: bool, multiple: bool },
    Save,
}

enum Reply {
    Paths(oneshot::Sender<Paths>),
    New(oneshot::Sender<NewPath>),
}

impl Reply {
    fn send_none(self) {
        match self {
            Reply::Paths(tx) => drop(tx.send(Ok(None))),
            Reply::New(tx) => drop(tx.send(Ok(None))),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    name: String,
    path: PathBuf,
    dir: bool,
    hidden: bool,
    size: u64,
    modified: Option<SystemTime>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sort {
    Name,
    Modified,
    Size,
}

/// `dir`'s entries, folders first, sorted by `sort` (`ascending` or not).
fn read_entries(dir: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        #[cfg(windows)]
        let hidden = {
            use std::os::windows::fs::MetadataExt as _;
            meta.file_attributes() & 0x2 != 0 || name.starts_with('.')
        };
        #[cfg(not(windows))]
        let hidden = name.starts_with('.');
        entries.push(Entry {
            path: entry.path(),
            dir: meta.is_dir(),
            hidden,
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: meta.modified().ok(),
            name,
        });
    }
    Ok(entries)
}

/// What the list shows: hidden entries only when asked, files only when
/// files can be picked, `query` matched case aside, folders first.
fn shown<'a>(entries: &'a [Entry], mode: Mode, query: &str, hidden: bool, sort: (Sort, bool)) -> Vec<&'a Entry> {
    let query = query.trim().to_lowercase();
    let files = !matches!(mode, Mode::Open { files: false, .. });
    let mut list: Vec<&Entry> = entries
        .iter()
        .filter(|e| hidden || !e.hidden)
        .filter(|e| e.dir || files)
        .filter(|e| query.is_empty() || e.name.to_lowercase().contains(&query))
        .collect();
    list.sort_by(|a, b| {
        b.dir.cmp(&a.dir).then_with(|| {
            let order = match sort.0 {
                Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                Sort::Modified => a.modified.cmp(&b.modified),
                Sort::Size => a.size.cmp(&b.size),
            };
            let order = if order == Ordering::Equal {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            } else {
                order
            };
            if sort.1 {
                order
            } else {
                order.reverse()
            }
        })
    });
    list
}

/// `New folder`, or `New folder 2`, … whichever `dir` hasn't got.
fn free_name(dir: &Path, base: &str) -> PathBuf {
    let first = dir.join(base);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{base} {n}")))
        .find(|p| !p.exists())
        .expect("some number is free")
}

fn byte_size(bytes: u64) -> String {
    match bytes {
        b if b < 1000 => format!("{b} B"),
        b if b < 1_000_000 => format!("{:.1} KB", b as f64 / 1e3),
        b if b < 1_000_000_000 => format!("{:.1} MB", b as f64 / 1e6),
        b => format!("{:.1} GB", b as f64 / 1e9),
    }
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp"))
}

fn glyph(entry: &Entry) -> &'static str {
    if entry.dir {
        return "folder";
    }
    let ext = entry
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "tga" | "dds" => "image",
        "ogg" | "mp3" | "wav" | "flac" => "music",
        "mp4" | "webm" | "mov" => "film",
        "fbx" | "obj" | "gltf" | "glb" | "mesh" | "rbxm" | "rbxmx" | "stl" => "box",
        "lua" | "luau" | "json" | "toml" | "rs" => "file-code",
        "rbxl" | "rbxlx" | "wavey" => "file-box",
        "txt" | "md" => "file-text",
        _ => "file",
    }
}

struct FilePicker {
    mode: Mode,
    title: SharedString,
    dir: PathBuf,
    entries: Vec<Entry>,
    selected: Vec<PathBuf>,
    anchor: Option<PathBuf>,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    sort: (Sort, bool),
    hidden: bool,
    notice: Option<String>,
    confirm_replace: Option<PathBuf>,
    address: Entity<InputState>,
    address_stale: bool,
    search: Entity<InputState>,
    name: Option<Entity<InputState>>,
    new_folder: Option<Entity<InputState>>,
    places: Vec<(&'static str, &'static str, PathBuf)>,
    drives: Vec<PathBuf>,
    reply: Option<Reply>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Drop for FilePicker {
    fn drop(&mut self) {
        // Closed without a pick: the caller hears "cancelled".
        if let Some(reply) = self.reply.take() {
            reply.send_none();
        }
    }
}

impl FilePicker {
    fn new(
        mode: Mode,
        title: SharedString,
        folder: PathBuf,
        name: Option<String>,
        reply: Reply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let address = cx.new(|cx| InputState::new(window, cx));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t!("wavey-picker-search")));
        let mut subscriptions = vec![
            cx.subscribe_in(&address, window, |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let text = input.read(cx).value().trim().to_owned();
                    this.go_to_typed(PathBuf::from(text), window, cx);
                }
            }),
            cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let name = (mode == Mode::Save).then(|| {
            let input = cx.new(|cx| {
                let mut state = InputState::new(window, cx);
                state.set_value(name.unwrap_or_default(), window, cx);
                state
            });
            subscriptions.push(cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.confirm(window, cx);
                }
            }));
            input
        });
        let home = home();
        let places = [
            (t!("wavey-picker-home"), "house", home.clone()),
            (t!("wavey-picker-desktop"), "monitor", home.join("Desktop")),
            (t!("wavey-picker-documents"), "file-text", home.join("Documents")),
            (t!("wavey-picker-downloads"), "download", home.join("Downloads")),
            (t!("wavey-picker-pictures"), "image", home.join("Pictures")),
            (t!("wavey-picker-music"), "music", home.join("Music")),
            (t!("wavey-picker-videos"), "film", home.join("Videos")),
        ]
        .into_iter()
        .filter(|(_, _, path)| path.is_dir())
        .collect();
        let drives = (b'A'..=b'Z')
            .map(|letter| PathBuf::from(format!("{}:\\", letter as char)))
            .filter(|drive| drive.is_dir())
            .collect();
        let focus = cx.focus_handle();
        if let Some(name) = &name {
            name.update(cx, |state, cx| state.focus(window, cx));
        } else {
            focus.focus(window, cx);
        }
        let mut picker = FilePicker {
            mode,
            title,
            dir: folder.clone(),
            entries: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            back: Vec::new(),
            forward: Vec::new(),
            sort: (Sort::Name, true),
            hidden: false,
            notice: None,
            confirm_replace: None,
            address,
            address_stale: true,
            search,
            name,
            new_folder: None,
            places,
            drives,
            reply: Some(reply),
            focus,
            scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        picker.load(folder);
        picker
    }

    /// Reads `dir`, which becomes the folder shown.
    fn load(&mut self, dir: PathBuf) {
        match read_entries(&dir) {
            Ok(entries) => {
                self.entries = entries;
                self.dir = dir;
                self.notice = None;
            }
            Err(err) => self.notice = Some(t!("wavey-picker-unreadable", path = dir.display().to_string(), why = err.to_string())),
        }
        self.selected.clear();
        self.anchor = None;
        self.confirm_replace = None;
        self.address_stale = true;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn navigate(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if dir != self.dir {
            self.back.push(self.dir.clone());
            self.forward.clear();
        }
        self.load(dir);
        cx.notify();
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = self.back.pop() {
            self.forward.push(self.dir.clone());
            self.load(dir);
            cx.notify();
        }
    }

    fn go_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = self.forward.pop() {
            self.back.push(self.dir.clone());
            self.load(dir);
            cx.notify();
        }
    }

    fn go_up(&mut self, cx: &mut Context<Self>) {
        if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
            self.navigate(parent, cx);
        }
    }

    /// The path bar's Enter: a folder opens, a file is picked.
    fn go_to_typed(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let path = if path.is_relative() { self.dir.join(path) } else { path };
        if path.is_dir() {
            self.navigate(path, cx);
        } else if path.is_file() && matches!(self.mode, Mode::Open { files: true, .. }) {
            self.finish(vec![path], window, cx);
        } else {
            self.notice = Some(t!("wavey-picker-not-found", path = path.display().to_string()));
            cx.notify();
        }
    }

    fn shown(&self, cx: &App) -> Vec<Entry> {
        let query = self.search.read(cx).value().to_string();
        shown(&self.entries, self.mode, &query, self.hidden, self.sort)
            .into_iter()
            .cloned()
            .collect()
    }

    fn multiple(&self) -> bool {
        matches!(self.mode, Mode::Open { multiple: true, .. })
    }

    /// A row's click: one selected, or Ctrl/Shift for several.
    fn click(&mut self, entry: &Entry, modifiers: Modifiers, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        if count >= 2 {
            return self.activate(entry, window, cx);
        }
        let path = entry.path.clone();
        if self.multiple() && modifiers.shift {
            let list = self.shown(cx);
            let at = |p: &Path| list.iter().position(|e| e.path == p);
            if let (Some(a), Some(b)) = (self.anchor.as_deref().and_then(at), at(&path)) {
                let (lo, hi) = (a.min(b), a.max(b));
                self.selected = list[lo..=hi].iter().map(|e| e.path.clone()).collect();
            }
        } else if self.multiple() && (modifiers.control || modifiers.platform) {
            if let Some(i) = self.selected.iter().position(|p| *p == path) {
                self.selected.remove(i);
            } else {
                self.selected.push(path.clone());
            }
            self.anchor = Some(path);
        } else {
            self.selected = vec![path.clone()];
            self.anchor = Some(path);
        }
        if let (Some(name), false) = (&self.name, entry.dir) {
            let file = entry.name.clone();
            name.update(cx, |state, cx| state.set_value(file, window, cx));
        }
        self.confirm_replace = None;
        cx.notify();
    }

    /// Double-click or Enter on a row: into a folder, or pick a file.
    fn activate(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        if entry.dir {
            self.navigate(entry.path.clone(), cx);
        } else if matches!(self.mode, Mode::Open { files: true, .. }) {
            self.finish(vec![entry.path.clone()], window, cx);
        } else if self.mode == Mode::Save {
            self.selected = vec![entry.path.clone()];
            self.confirm(window, cx);
        }
    }

    /// Open / Select folder / Save.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Save => {
                let typed = self
                    .name
                    .as_ref()
                    .map(|n| n.read(cx).value().trim().to_owned())
                    .unwrap_or_default();
                if typed.is_empty() {
                    self.notice = Some(t!("wavey-picker-name-needed").to_owned());
                    return cx.notify();
                }
                let path = self.dir.join(&typed);
                if path.is_dir() {
                    return self.navigate(path, cx);
                }
                if path.exists() && self.confirm_replace.as_ref() != Some(&path) {
                    self.notice = Some(t!("wavey-picker-replace", name = typed));
                    self.confirm_replace = Some(path);
                    return cx.notify();
                }
                self.finish(vec![path], window, cx);
            }
            Mode::Open { files, directories, .. } => {
                let picked: Vec<PathBuf> = self.selected.clone();
                let only_dir = picked.len() == 1 && picked[0].is_dir();
                if files && !directories && only_dir {
                    return self.navigate(picked[0].clone(), cx);
                }
                let picked: Vec<PathBuf> = picked
                    .into_iter()
                    .filter(|p| if p.is_dir() { directories } else { files })
                    .collect();
                if !picked.is_empty() {
                    self.finish(picked, window, cx);
                } else if directories {
                    let dir = self.dir.clone();
                    self.finish(vec![dir], window, cx);
                }
            }
        }
    }

    fn finish(&mut self, mut paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.dir.clone());
        match self.reply.take() {
            Some(Reply::Paths(tx)) => drop(tx.send(Ok(Some(paths)))),
            Some(Reply::New(tx)) => drop(tx.send(Ok(paths.pop()))),
            None => {}
        }
        cx.notify();
        window.defer(cx, |window, _| window.remove_window());
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(reply) = self.reply.take() {
            reply.send_none();
        }
        window.defer(cx, |window, _| window.remove_window());
    }

    fn start_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(t!("wavey-picker-new-folder-name"), window, cx);
            state
        });
        input.update(cx, |state, cx| state.focus(window, cx));
        let sub = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } => {
                let name = input.read(cx).value().trim().to_owned();
                this.new_folder = None;
                if name.is_empty() {
                    return cx.notify();
                }
                let path = free_name(&this.dir, &name);
                match std::fs::create_dir(&path) {
                    Ok(()) => {
                        let dir = this.dir.clone();
                        this.load(dir);
                        this.selected = vec![path.clone()];
                        this.anchor = Some(path);
                    }
                    Err(err) => this.notice = Some(err.to_string()),
                }
                cx.notify();
            }
            InputEvent::Blur => {
                this.new_folder = None;
                cx.notify();
            }
            _ => {}
        });
        self._subscriptions.push(sub);
        self.new_folder = Some(input);
        cx.notify();
    }

    /// Up/Down move the selection, Enter opens or picks, Backspace goes up,
    /// Escape cancels, Ctrl+A selects all.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let list = self.shown(cx);
        let at = self
            .selected
            .last()
            .and_then(|p| list.iter().position(|e| e.path == *p));
        match key {
            "escape" => self.cancel(window, cx),
            "enter" => match at.map(|i| list[i].clone()) {
                Some(entry) if self.selected.len() == 1 => self.activate(&entry, window, cx),
                _ => self.confirm(window, cx),
            },
            "backspace" => self.go_up(cx),
            "up" | "down" if !list.is_empty() => {
                let next = match (key, at) {
                    ("up", Some(i)) => i.saturating_sub(1),
                    ("down", Some(i)) => (i + 1).min(list.len() - 1),
                    _ => 0,
                };
                let entry = list[next].clone();
                self.click(&entry, Modifiers::default(), 1, window, cx);
                self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
            }
            "a" if event.keystroke.modifiers.control && self.multiple() => {
                self.selected = list.iter().map(|e| e.path.clone()).collect();
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

fn tool(id: &'static str, glyph: &'static str, tip: &'static str, enabled: bool) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .size(px(28.))
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .text_color(if enabled { tokens::text() } else { tokens::text3() })
        .when(enabled, |this| this.cursor_pointer().hover(|this| this.bg(tokens::hover())))
        .child(ui::icon(glyph, 15.))
        .tooltip(move |window, cx| crate::shell::tooltip::text(tip, window, cx))
}

fn field(input: &Entity<InputState>, glyph: &'static str) -> Div {
    h_flex()
        .h(px(28.))
        .px(px(8.))
        .gap(px(6.))
        .items_center()
        .rounded(px(5.))
        .border_1()
        .border_color(tokens::border2())
        .bg(tokens::field_select())
        .text_color(tokens::text3())
        .child(ui::icon(glyph, 13.).flex_none())
        .child(div().flex_1().min_w_0().child(Input::new(input).appearance(false).text_size(px(12.))))
}

impl Render for FilePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.address_stale {
            self.address_stale = false;
            let text = self.dir.display().to_string();
            self.address.update(cx, |state, cx| state.set_value(text, window, cx));
        }
        let list = self.shown(cx);
        let count = list.len();
        let preview = match self.selected.as_slice() {
            [one] if is_image(one) => Some(one.clone()),
            _ => None,
        };
        let confirm_label = match self.mode {
            Mode::Save => t!("wavey-picker-save"),
            Mode::Open { files: false, .. } => t!("wavey-picker-select-folder"),
            Mode::Open { .. } => t!("wavey-picker-open"),
        };
        let can_back = !self.back.is_empty();
        let can_forward = !self.forward.is_empty();
        let can_up = self.dir.parent().is_some();
        let toolbar = h_flex()
            .px(px(10.))
            .py(px(8.))
            .gap(px(4.))
            .items_center()
            .border_b_1()
            .border_color(tokens::border())
            .child(tool("picker-back", "arrow-left", t!("wavey-picker-back"), can_back).on_click(cx.listener(|this, _, _, cx| this.go_back(cx))))
            .child(tool("picker-forward", "arrow-right", t!("wavey-picker-forward"), can_forward).on_click(cx.listener(|this, _, _, cx| this.go_forward(cx))))
            .child(tool("picker-up", "arrow-up", t!("wavey-picker-up"), can_up).on_click(cx.listener(|this, _, _, cx| this.go_up(cx))))
            .child(tool("picker-refresh", "refresh-cw", t!("wavey-picker-refresh"), true).on_click(cx.listener(|this, _, _, cx| {
                let dir = this.dir.clone();
                this.load(dir);
                cx.notify();
            })))
            .child(div().flex_1().min_w_0().child(field(&self.address, "folder-open")))
            .child(div().w(px(200.)).flex_none().child(field(&self.search, "search")))
            .child(tool("picker-new-folder", "folder-plus", t!("wavey-picker-new-folder"), true).on_click(cx.listener(|this, _, window, cx| this.start_new_folder(window, cx))))
            .child(
                tool(
                    "picker-hidden",
                    if self.hidden { "eye" } else { "eye-off" },
                    t!("wavey-picker-hidden"),
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.hidden = !this.hidden;
                    cx.notify();
                })),
            );
        let place = |id: SharedString, glyph: &'static str, label: SharedString, path: PathBuf, here: bool, cx: &mut Context<Self>| {
            h_flex()
                .id(id)
                .h(px(28.))
                .px(px(10.))
                .gap(px(8.))
                .items_center()
                .rounded(px(5.))
                .cursor_pointer()
                .text_color(if here { tokens::check_on() } else { tokens::text2() })
                .when(here, |d| d.bg(tokens::accent_soft()))
                .when(!here, |d| d.hover(|h| h.bg(tokens::hover())))
                .child(ui::icon(glyph, 14.))
                .child(div().overflow_hidden().text_ellipsis().whitespace_nowrap().child(label))
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(path.clone(), cx)))
        };
        let mut side = v_flex()
            .w(px(190.))
            .flex_none()
            .h_full()
            .p(px(8.))
            .gap(px(2.))
            .bg(tokens::black())
            .border_r_1()
            .border_color(tokens::border())
            .text_size(px(12.5));
        for (i, (label, glyph, path)) in self.places.clone().into_iter().enumerate() {
            let here = path == self.dir;
            side = side.child(place(format!("picker-place-{i}").into(), glyph, label.into(), path, here, cx));
        }
        side = side.child(
            div()
                .pt(px(10.))
                .pb(px(4.))
                .px(px(10.))
                .text_size(px(10.5))
                .font_weight(FontWeight::BOLD)
                .text_color(tokens::text3())
                .child(t!("wavey-picker-drives").to_uppercase()),
        );
        for (i, drive) in self.drives.clone().into_iter().enumerate() {
            let here = drive == self.dir;
            let label: SharedString = drive.display().to_string().trim_end_matches('\\').to_owned().into();
            side = side.child(place(format!("picker-drive-{i}").into(), "hard-drive", label, drive, here, cx));
        }
        let header_cell = |id: &'static str, label: &'static str, sort: Sort, width: Option<f32>, cx: &mut Context<Self>| {
            let (current, ascending) = self.sort;
            h_flex()
                .id(id)
                .when_some(width, |d, w| d.w(px(w)).flex_none())
                .when(width.is_none(), |d| d.flex_1().min_w_0())
                .gap(px(4.))
                .items_center()
                .cursor_pointer()
                .hover(|h| h.text_color(tokens::text()))
                .child(label)
                .when(current == sort, |d| d.child(ui::icon(if ascending { "chevron-up" } else { "chevron-down" }, 12.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sort = if this.sort.0 == sort { (sort, !this.sort.1) } else { (sort, true) };
                    cx.notify();
                }))
        };
        let header = h_flex()
            .px(px(12.))
            .h(px(28.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(tokens::border())
            .text_size(px(11.5))
            .text_color(tokens::text3())
            .child(div().w(px(18.)).flex_none())
            .child(header_cell("picker-sort-name", t!("wavey-picker-name"), Sort::Name, None, cx))
            .child(header_cell("picker-sort-modified", t!("wavey-picker-modified"), Sort::Modified, Some(140.), cx))
            .child(header_cell("picker-sort-size", t!("wavey-picker-size"), Sort::Size, Some(80.), cx));
        let body = if count == 0 {
            div()
                .flex_1()
                .p(px(16.))
                .text_size(px(12.))
                .text_color(tokens::text3())
                .child(t!("wavey-picker-empty"))
                .into_any_element()
        } else {
            uniform_list(
                "picker-list",
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    let list = this.shown(cx);
                    range
                        .filter_map(|i| list.get(i).cloned().map(|e| (i, e)))
                        .map(|(i, entry)| this.row(i, entry, cx))
                        .collect()
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .into_any_element()
        };
        let list_pane = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .children(self.new_folder.as_ref().map(|input| {
                div().px(px(12.)).py(px(6.)).child(field(input, "folder-plus"))
            }))
            .child(body);
        let preview_pane = preview.map(|path| {
            let meta = std::fs::metadata(&path).ok();
            v_flex()
                .w(px(220.))
                .flex_none()
                .h_full()
                .p(px(10.))
                .gap(px(8.))
                .border_l_1()
                .border_color(tokens::border())
                .child(
                    div()
                        .w_full()
                        .h(px(200.))
                        .rounded(px(6.))
                        .bg(tokens::black())
                        .overflow_hidden()
                        .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                )
                .children(meta.map(|m| {
                    div()
                        .text_size(px(11.))
                        .text_color(tokens::text2())
                        .child(byte_size(m.len()))
                }))
        });
        let footer = h_flex()
            .px(px(12.))
            .py(px(10.))
            .gap(px(8.))
            .items_center()
            .border_t_1()
            .border_color(tokens::border())
            .children(self.name.as_ref().map(|name| {
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(12.)).text_color(tokens::text2()).child(t!("wavey-picker-file-name")))
                    .child(div().flex_1().min_w_0().child(field(name, "file")))
            }))
            .when(self.name.is_none(), |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.))
                        .text_color(tokens::text2())
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(match self.selected.len() {
                            0 => t!("wavey-picker-items", count = count),
                            1 => self.selected[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                            n => t!("wavey-picker-selected", count = n),
                        }),
                )
            })
            .children(self.notice.clone().map(|notice| {
                div().max_w(px(360.)).text_size(px(12.)).text_color(ui::red()).child(notice)
            }))
            .child(
                ui::button("picker-cancel", t!("wavey-picker-cancel"), Weight::Secondary, false)
                    .on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx))),
            )
            .child(
                ui::button("picker-confirm", confirm_label, Weight::Primary, false)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm(window, cx))),
            );
        v_flex()
            .id("file-picker")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.key(event, window, cx)))
            .size_full()
            .bg(tokens::dock())
            .font_family(tokens::font_ui())
            .text_size(px(13.))
            .text_color(tokens::text())
            .child(crate::shell::chrome::window_topbar(self.title.clone(), true, |window, cx| {
                window.defer(cx, |window, _| window.remove_window())
            }))
            .child(toolbar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(side)
                    .child(list_pane)
                    .children(preview_pane),
            )
            .child(footer)
    }
}

impl FilePicker {
    fn row(&self, index: usize, entry: Entry, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected.contains(&entry.path);
        let modified = entry
            .modified
            .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        let size = if entry.dir { String::new() } else { byte_size(entry.size) };
        let glyph = glyph(&entry);
        let name = entry.name.clone();
        let hidden = entry.hidden;
        h_flex()
            .id(("picker-row", index))
            .w_full()
            .h(px(26.))
            .px(px(12.))
            .gap(px(10.))
            .items_center()
            .text_size(px(12.5))
            .cursor_pointer()
            .when(selected, |d| d.bg(tokens::accent_soft()).text_color(tokens::check_on()))
            .when(!selected, |d| d.hover(|h| h.bg(tokens::hover())))
            .when(hidden, |d| d.opacity(0.6))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.click(&entry, event.modifiers(), event.click_count(), window, cx)
            }))
            .child(div().w(px(18.)).flex_none().text_color(tokens::text2()).child(ui::icon(glyph, 14.)))
            .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(name))
            .child(div().w(px(140.)).flex_none().text_size(px(11.5)).text_color(tokens::text2()).child(modified))
            .child(div().w(px(80.)).flex_none().text_size(px(11.5)).text_color(tokens::text2()).child(size))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{free_name, read_entries, shown, Mode, Sort};

    #[test]
    fn folders_come_first_and_search_and_mode_filter() {
        let dir = std::env::temp_dir().join(format!("wavey-picker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Zeta")).unwrap();
        std::fs::write(dir.join("alpha.png"), b"x").unwrap();
        std::fs::write(dir.join("beta.txt"), b"xyz").unwrap();
        std::fs::write(dir.join(".secret"), b"").unwrap();
        let entries = read_entries(&dir).unwrap();
        let open = Mode::Open { files: true, directories: false, multiple: true };
        let names = |list: Vec<&super::Entry>| list.into_iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(shown(&entries, open, "", false, (Sort::Name, true))), ["Zeta", "alpha.png", "beta.txt"]);
        assert_eq!(names(shown(&entries, open, "", false, (Sort::Name, false))), ["Zeta", "beta.txt", "alpha.png"]);
        assert_eq!(names(shown(&entries, open, "", false, (Sort::Size, false))), ["Zeta", "beta.txt", "alpha.png"]);
        assert_eq!(names(shown(&entries, open, "ALP", false, (Sort::Name, true))), ["alpha.png"]);
        assert_eq!(shown(&entries, open, "", true, (Sort::Name, true)).len(), 4);
        let folders = Mode::Open { files: false, directories: true, multiple: false };
        assert_eq!(names(shown(&entries, folders, "", false, (Sort::Name, true))), ["Zeta"]);
        assert_eq!(free_name(&dir, "Zeta"), dir.join("Zeta 2"));
        assert_eq!(free_name(&dir, "New"), dir.join("New"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
