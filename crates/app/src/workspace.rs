//! The window: a list of notes, the note being written, and the rules for
//! keeping what is on screen and what is on disk the same.

use crate::config::{Paths, Settings, State, Typography};
use crate::editor::{Editor, EditorEvent, Scroll};
use crate::theme::Theme;
use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight,
    PathPromptOptions, Render, Role, ScrollStrategy, SharedString, Subscription, Task,
    UniformListScrollHandle, Window, actions, div, prelude::*, px, uniform_list,
};
use notanib_core::note::{Disk, NoteFile};
use notanib_core::store::{self, NoteEntry, SaveError};
use notanib_core::{Rope, Selection, recovery, watch};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

actions!(
    notanib,
    [
        OpenFolder,
        NewNote,
        Save,
        SaveAs,
        RenameNote,
        RevealNote,
        PreviousNote,
        NextNote,
        GoToList,
        GoToPage,
        FocusNext,
        FocusPrevious,
        ToggleSidebar,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        OpenSettings,
        ConfirmName,
        CancelName,
    ]
);

/// How long after the last keystroke a note is saved.
const SAVE_AFTER: Duration = Duration::from_secs(1);
/// And the longest typing without a pause can put that off.
const SAVE_WITHIN: Duration = Duration::from_secs(5);
/// How soon to try again when the disk refuses, doubling up to the longest.
const RETRY_AFTER: Duration = Duration::from_secs(2);
const RETRY_WITHIN: Duration = Duration::from_secs(30);
/// File events come in bursts.
const SETTLE: Duration = Duration::from_millis(250);
const SIDEBAR_WIDTH: f32 = 240.;
/// The narrowest window that has room for the list, 320 px of text and margins.
const ROOM_FOR_LIST: f32 = SIDEBAR_WIDTH + 320. + 2. * 24.;
const TITLEBAR_HEIGHT: f32 = 38.;
const ROW_HEIGHT: f32 = 30.;

/// Why the note on screen isn't being saved.
#[derive(Debug, PartialEq)]
enum Trouble {
    /// Another program changed the file while this one had unsaved edits.
    Changed,
    /// The file was moved or deleted.
    Missing,
    /// Unsaved text from an earlier run, now on screen but not in the file.
    Recovered,
    /// The same, and the file is gone or can't be read.
    Orphaned,
    /// The file can't be read right now, and nothing written here is unsaved.
    Unreadable(String),
    Failed(String),
}

impl Trouble {
    /// Saving waits for the writer to choose. The others just try again.
    fn needs_a_choice(&self) -> bool {
        !matches!(self, Self::Failed(_) | Self::Unreadable(_))
    }
}

/// How writing the text somewhere safe went.
#[derive(Default)]
struct Outcome {
    /// Why it isn't in the file.
    trouble: Option<Trouble>,
    /// Why it isn't in the recovery folder either: it is only in memory.
    unkept: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum About {
    Folder,
    Settings,
    Other,
}

struct OpenNote {
    path: PathBuf,
    file: Arc<Mutex<NoteFile>>,
    editor: Entity<Editor>,
    /// The buffer version the file holds.
    saved: u64,
    dirty_since: Option<Instant>,
    trouble: Option<Trouble>,
    /// What else went wrong while in trouble, as a sentence.
    aside: Option<String>,
    autosave: Option<Task<()>>,
    retry: Option<Task<()>>,
    tries: u32,
    _edits: Subscription,
}

impl OpenNote {
    fn file(&self) -> MutexGuard<'_, NoteFile> {
        lock(&self.file)
    }

    fn dirty(&self, cx: &App) -> bool {
        self.editor.read(cx).version() != self.saved
    }
}

/// A panic in another thread leaves the file record as it was before the write,
/// which is still a safe thing to compare against.
fn lock(file: &Mutex<NoteFile>) -> MutexGuard<'_, NoteFile> {
    file.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Renaming {
    path: PathBuf,
    editor: Entity<Editor>,
    _blur: Subscription,
}

pub struct Workspace {
    paths: Paths,
    settings: Settings,
    state: State,
    folder: Option<PathBuf>,
    notes: Vec<NoteEntry>,
    note: Option<OpenNote>,
    renaming: Option<Renaming>,
    /// The window has no room for the list beside a note, so it hides by itself.
    narrow: bool,
    /// The writer asked for the list anyway.
    list_over: bool,
    /// Where the writer was in notes opened earlier.
    places: HashMap<PathBuf, (Selection, Scroll)>,
    /// Something to say that isn't about saving the open note.
    message: Option<(About, SharedString)>,
    /// Notes whose unsaved text is in the recovery folder and not on screen.
    kept: Vec<PathBuf>,
    list: UniformListScrollHandle,
    focus: FocusHandle,
    /// The list and its button, the notes in it, and the message.
    sidebar_focus: FocusHandle,
    list_focus: FocusHandle,
    notice_focus: FocusHandle,
    /// The message whose buttons have the keyboard.
    in_notice: Option<SharedString>,
    watch: Option<watch::Watch>,
    watching: Option<Task<()>>,
    scanning: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Workspace {
    /// `open` is a note or folder named on the command line.
    pub fn new(
        paths: Paths,
        settings: Result<Settings, String>,
        state: State,
        open: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                cx.set_global(Theme::for_appearance(window.appearance()));
                window.refresh();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.reload_settings(window, cx);
                    this.look_at_disk(cx);
                } else {
                    this.save(cx);
                }
            }),
            cx.on_app_quit(|this, cx| {
                this.flush(cx);
                async {}
            }),
        ];
        let message = settings
            .as_ref()
            .err()
            .map(|error| (About::Settings, settings_error(error)));
        let mut this = Self {
            paths,
            settings: settings.unwrap_or_default(),
            folder: None,
            notes: Vec::new(),
            note: None,
            renaming: None,
            narrow: false,
            list_over: false,
            places: HashMap::new(),
            message,
            kept: Vec::new(),
            list: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            sidebar_focus: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_stop(true),
            notice_focus: cx.focus_handle(),
            in_notice: None,
            watch: None,
            watching: None,
            scanning: None,
            state,
            _subscriptions: subscriptions,
        };
        window.focus(&this.focus, cx);
        let remembered = (this.state.folder.clone(), this.state.note.clone());
        let (folder, note) = match open {
            Some(path) if path.is_dir() => (Some(path), None),
            Some(path) => (path.parent().map(Path::to_owned), Some(path)),
            None => remembered,
        };
        if let Some(folder) = folder.filter(|folder| folder.is_dir()) {
            // Show the note first. The list can follow a moment later.
            let kept = |note: &Path| recovery::read(&this.paths.recovery, note).is_some();
            if let Some(note) = note.filter(|note| note.is_file() || kept(note)) {
                this.open_note(&note, window, cx);
            }
            this.show_folder(folder, window, cx);
        }
        this.find_kept(cx);
        this
    }

    /// Says something went wrong. While the note is in trouble its own notice is
    /// showing, so it is said there.
    fn say(&mut self, text: String) {
        match &mut self.note {
            Some(note) if note.trouble.is_some() => note.aside = Some(format!("{text}.")),
            _ => self.message = Some((About::Other, text.into())),
        }
    }

    /// Takes a message away once it is no longer true.
    fn over(&mut self, about: About) -> bool {
        self.message.take_if(|(it, _)| *it == about).is_some()
    }

    // The folder.

    fn show_folder(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (sender, mut receiver) = mpsc::unbounded();
        self.watch = match watch::watch(&folder, move || {
            let _ = sender.unbounded_send(());
        }) {
            Ok(watch) => Some(watch),
            Err(error) => {
                // Coming back to the window still checks for changes.
                log::warn!("can't watch the folder: {error}");
                None
            }
        };
        self.watching = Some(cx.spawn_in(window, async move |this, cx| {
            while receiver.next().await.is_some() {
                cx.background_executor().timer(SETTLE).await;
                while receiver.try_recv().is_ok() {}
                let alive = this.update(cx, |this, cx| this.look_at_disk(cx));
                if alive.is_err() {
                    return;
                }
            }
        }));
        self.folder = Some(folder.clone());
        self.state.folder = Some(folder);
        self.remember();
        self.scan(cx);
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let scan = cx.background_spawn(async move { store::scan(&folder) });
        self.scanning = Some(cx.spawn(async move |this, cx| {
            let notes = scan.await;
            this.update(cx, |this, cx| {
                match notes {
                    Ok(notes) => {
                        let over = this.over(About::Folder);
                        if notes == this.notes && !over {
                            return;
                        }
                        this.notes = notes;
                    }
                    Err(error) => {
                        let text = format!("Can't read the folder: {error}");
                        this.message = Some((About::Folder, text.into()));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn open_folder(&mut self, _: &OpenFolder, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let folder = match answer.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    log::error!("the folder prompt failed: {error}");
                    None
                }
                _ => None,
            };
            let Some(folder) = folder else { return };
            this.update_in(cx, |this, window, cx| {
                if this.close_note(cx) {
                    this.notes.clear();
                    this.show_folder(folder, window, cx);
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // Unsaved writing from earlier.

    /// Looks for recovery copies, so none is left for the writer to discover.
    fn find_kept(&mut self, cx: &mut Context<Self>) {
        let recovery = self.paths.recovery.clone();
        let find = cx.background_spawn(async move { recovery::list(&recovery) });
        cx.spawn(async move |this, cx| {
            let found = find.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(notes) => {
                        let open = this.note.as_ref().map(|note| &note.path);
                        this.kept = notes;
                        this.kept.retain(|path| Some(path) != open);
                    }
                    Err(error) => {
                        this.say(format!(
                            "Can't look for unsaved writing from last time: {error}"
                        ));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show_kept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.kept.first().cloned() {
            self.open_note(&path, window, cx);
        }
    }

    /// Puts text whose file is gone back into a file, asking where if its folder
    /// is gone too. It never replaces one: a file that can't be read is still
    /// somebody's.
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        if !note.path.parent().is_some_and(Path::is_dir) {
            self.save_as(&SaveAs, window, cx);
        } else if note.path.symlink_metadata().is_ok() {
            self.keep_both(window, cx);
        } else {
            self.keep_mine(cx);
            self.scan(cx);
        }
    }

    // Opening and closing a note.

    pub fn open_note(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = &self.note
            && note.path == path
        {
            window.focus(&note.editor.focus_handle(cx), cx);
            return;
        }
        if !self.close_note(cx) {
            return;
        }
        let recovered = recovery::read(&self.paths.recovery, path);
        let mut trouble = None;
        let file = match NoteFile::open(path) {
            Ok(file) => file,
            Err(_) if recovered.is_some() => {
                trouble = Some(Trouble::Orphaned);
                NoteFile::without_a_file(path)
            }
            Err(error) => {
                let title = store::title(path);
                self.say(format!("Can't open \u{201c}{title}\u{201d}: {error}"));
                cx.notify();
                return;
            }
        };
        self.over(About::Other);
        let editor = cx.new(|cx| {
            let mut editor = Editor::note(file.text().clone(), window, cx);
            editor.set_placeholder("Start writing");
            if let Some(place) = self.places.get(path) {
                editor.restore_place(*place);
            }
            editor
        });
        self.kept.retain(|kept| kept != path);
        match recovered {
            Some(text) if text != *file.text() => {
                editor.update(cx, |editor, cx| editor.reload(&text, cx));
                trouble.get_or_insert(Trouble::Recovered);
            }
            Some(_) => recovery::clear(&self.paths.recovery, path),
            None => {}
        }
        let edits = cx.subscribe(&editor, |this, _, event, cx| match event {
            EditorEvent::Edited => this.schedule_save(cx),
        });
        window.focus(&editor.focus_handle(cx), cx);
        self.note = Some(OpenNote {
            path: path.to_owned(),
            file: Arc::new(Mutex::new(file)),
            editor,
            saved: 0,
            dirty_since: None,
            trouble,
            aside: None,
            autosave: None,
            retry: None,
            tries: 0,
            _edits: edits,
        });
        self.path_changed(window);
        cx.notify();
    }

    fn path_changed(&mut self, window: &mut Window) {
        let path = self.note.as_ref().map(|note| note.path.clone());
        match &path {
            Some(path) => window.set_window_title(&store::title(path)),
            None => window.set_window_title("notanib"),
        }
        window.set_document_path(path.as_deref());
        self.state.note = path;
        self.remember();
    }

    /// Saves and lets go of the note. Text that can't be saved goes to the
    /// recovery folder; if even that fails, the note stays open.
    fn close_note(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.flush(cx) {
            return false;
        }
        if let Some(note) = self.note.take() {
            let place = note.editor.read(cx).place();
            if recovery::read(&self.paths.recovery, &note.path).is_some() {
                self.kept.push(note.path.clone());
            }
            self.places.insert(note.path, place);
        }
        true
    }

    // Saving.

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let since = *note.dirty_since.get_or_insert_with(Instant::now);
        let wait = SAVE_AFTER.min(SAVE_WITHIN.saturating_sub(since.elapsed()));
        note.autosave = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| this.save(cx)).ok();
        }));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let version = note.editor.read(cx).version();
        if version == note.saved {
            return;
        }
        note.dirty_since = None;
        let text = note.editor.read(cx).text().clone();
        let path = note.path.clone();
        let file = note.file.clone();
        let recovery = self.paths.recovery.clone();
        let blocked = note.trouble.as_ref().is_some_and(Trouble::needs_a_choice);
        let work = cx.background_spawn(async move {
            if blocked {
                return keep_copy(&recovery, &path, &text, None);
            }
            write(&mut lock(&file), &recovery, &path, &text, version)
        });
        let path = note.path.clone();
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            this.update(cx, |this, cx| {
                let Some(note) = this.note.as_mut().filter(|note| note.path == path) else {
                    return;
                };
                note.settle(outcome, version, blocked);
                this.try_again_later(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Saves before returning, for when the note or the app is going away.
    /// False means the text is still nowhere but in memory.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(note) = &mut self.note else {
            return true;
        };
        note.autosave = None;
        let version = note.editor.read(cx).version();
        if version == note.saved {
            return true;
        }
        let text = note.editor.read(cx).text().clone();
        let blocked = note.trouble.as_ref().is_some_and(Trouble::needs_a_choice);
        let recovery = &self.paths.recovery;
        let outcome = if blocked {
            keep_copy(recovery, &note.path, &text, None)
        } else {
            write(&mut lock(&note.file), recovery, &note.path, &text, version)
        };
        let safe = outcome.unkept.is_none();
        note.settle(outcome, version, blocked);
        self.try_again_later(cx);
        cx.notify();
        safe
    }

    /// Keeps trying while the disk refuses, less and less often. A timer, because
    /// a failed save can itself touch the folder: trying on every change there
    /// would never stop.
    fn try_again_later(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let refused = matches!(
            note.trouble,
            Some(Trouble::Failed(_) | Trouble::Unreadable(_))
        );
        if !refused && note.aside.is_none() {
            note.tries = 0;
            note.retry = None;
            return;
        }
        let wait = (RETRY_AFTER * 2_u32.pow(note.tries.min(10))).min(RETRY_WITHIN);
        note.tries += 1;
        note.retry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                let reading = this
                    .note
                    .as_ref()
                    .is_some_and(|note| matches!(note.trouble, Some(Trouble::Unreadable(_))));
                if reading {
                    this.look_at_note(cx);
                } else {
                    this.save(cx);
                }
            })
            .ok();
        }));
    }

    fn save_now(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
    }

    fn save_as(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let folder = note.path.parent().unwrap_or(Path::new("."));
        let name = note.path.file_name().unwrap_or_default().to_string_lossy();
        let answer = cx.prompt_for_new_path(folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut path))) = answer.await else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension("md");
            }
            this.update_in(cx, |this, window, cx| this.write_as(&path, window, cx))
                .ok();
        })
        .detach();
    }

    fn write_as(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let version = note.editor.read(cx).version();
        let text = note.editor.read(cx).text().clone();
        let old = note.path.clone();
        let result = note.file().save_as(path, &text, version);
        match result {
            Ok(()) => {
                note.path = path.to_owned();
                note.saved = version;
                note.calm();
                note.autosave = None;
                recovery::clear(&self.paths.recovery, &old);
                self.path_changed(window);
                self.scan(cx);
            }
            Err(error) => {
                self.say(format!("Couldn't save there: {error}"));
            }
        }
        cx.notify();
    }

    // What other programs do.

    /// Checks the folder and the open note against the disk.
    fn look_at_disk(&mut self, cx: &mut Context<Self>) {
        self.scan(cx);
        self.look_at_note(cx);
    }

    fn look_at_note(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let (path, file) = (note.path.clone(), note.file.clone());
        let executor = cx.background_executor().clone();
        let look = cx.background_spawn(async move {
            let found = lock(&file).look();
            if !matches!(found, Disk::Missing) {
                return found;
            }
            // Many programs save by removing the file and putting a new one
            // in its place. Give them time to finish.
            executor.timer(SETTLE).await;
            lock(&file).look()
        });
        cx.spawn(async move |this, cx| {
            let found = look.await;
            this.update(cx, |this, cx| this.found(&path, found, cx))
                .ok();
        })
        .detach();
    }

    fn found(&mut self, path: &Path, disk: Disk, cx: &mut Context<Self>) {
        let Some(note) = self.note.as_mut().filter(|note| note.path == path) else {
            return;
        };
        let dirty = note.dirty(cx);
        match disk {
            Disk::Same => {
                // Put back the way it was, by hand or by a sync service.
                if matches!(
                    note.trouble,
                    Some(Trouble::Missing | Trouble::Unreadable(_))
                ) {
                    note.calm();
                    if dirty {
                        self.schedule_save(cx);
                    }
                }
            }
            Disk::Changed(contents) if !dirty || contents.text == *note.editor.read(cx).text() => {
                let editor = note.editor.clone();
                editor.update(cx, |editor, cx| editor.reload(&contents.text, cx));
                let version = editor.read(cx).version();
                note.file().accept(contents, version);
                note.saved = version;
                note.calm();
                recovery::clear(&self.paths.recovery, path);
            }
            Disk::Changed(_) => {
                if !matches!(note.trouble, Some(Trouble::Recovered)) {
                    note.trouble = Some(Trouble::Changed);
                }
                self.save(cx);
            }
            // Nothing new: there was no file to begin with.
            Disk::Missing | Disk::Unreadable(_)
                if matches!(note.trouble, Some(Trouble::Orphaned)) => {}
            Disk::Missing => {
                note.trouble = Some(Trouble::Missing);
                self.save(cx);
            }
            // Saving will find out what is wrong, and keep a copy.
            Disk::Unreadable(_) if dirty => self.save(cx),
            Disk::Unreadable(error) => {
                note.trouble = Some(Trouble::Unreadable(error.to_string()));
                self.try_again_later(cx);
            }
        }
        cx.notify();
    }

    fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let version = note.editor.read(cx).version();
        let text = note.editor.read(cx).text().clone();
        let result = note.file().overwrite(&text, version);
        match result {
            Ok(()) => {
                note.saved = version;
                note.calm();
                recovery::clear(&self.paths.recovery, &note.path);
            }
            Err(error) => note.aside = Some(format!("Couldn't save: {error}.")),
        }
        cx.notify();
    }

    /// The writer's own version stays one undo away.
    fn use_disk(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        match store::load(&note.path) {
            Ok(contents) => {
                let editor = note.editor.clone();
                editor.update(cx, |editor, cx| editor.reload(&contents.text, cx));
                let version = editor.read(cx).version();
                note.file().accept(contents, version);
                note.saved = version;
                note.calm();
                recovery::clear(&self.paths.recovery, &note.path);
            }
            Err(error) => {
                self.say(format!("Can't read the file: {error}"));
            }
        }
        cx.notify();
    }

    /// Mine goes to a new note beside the original, and stays on screen.
    fn keep_both(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let text = note.editor.read(cx).text().clone();
        let place = note.editor.read(cx).place();
        let original = note.path.clone();
        let copy = note.file().save_beside(&text);
        match copy {
            Ok(copy) => {
                recovery::clear(&self.paths.recovery, &original);
                self.note = None;
                self.places.insert(copy.clone(), place);
                self.open_note(&copy, window, cx);
                self.scan(cx);
            }
            Err(error) => {
                self.say(format!("Couldn't save a copy: {error}"));
                cx.notify();
            }
        }
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.note.take() {
            recovery::clear(&self.paths.recovery, &note.path);
        }
        self.path_changed(window);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    // Naming and making notes.

    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            self.open_folder(&OpenFolder, window, cx);
            return;
        };
        match store::create(&folder) {
            Ok(path) => {
                self.open_note(&path, window, cx);
                self.scan(cx);
            }
            Err(error) => {
                self.say(format!("Can't make a note here: {error}"));
                cx.notify();
            }
        }
    }

    fn rename_open_note(&mut self, _: &RenameNote, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.note.as_ref().map(|note| note.path.clone()) {
            if !self.narrow {
                self.state.sidebar_hidden = false;
            }
            self.start_renaming(path, window, cx);
        }
    }

    fn start_renaming(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| Editor::field(&store::title(&path), window, cx));
        let focus = editor.focus_handle(cx);
        window.focus(&focus, cx);
        let blur = cx.on_blur(&focus, window, |this, window, cx| {
            this.finish_renaming(window, cx);
        });
        if let Some(ix) = self.notes.iter().position(|entry| entry.path == path) {
            self.list.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        self.renaming = Some(Renaming {
            path,
            editor,
            _blur: blur,
        });
        cx.notify();
    }

    fn finish_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Renaming { path, editor, .. }) = self.renaming.take() else {
            return;
        };
        self.focus_note(window, cx);
        cx.notify();
        let title = editor.read(cx).text().to_string();
        if title.trim() == store::title(&path) {
            return;
        }
        let result = match self.note.as_mut().filter(|note| note.path == path) {
            Some(note) => {
                let mut file = lock(&note.file);
                file.rename(&title).map(|()| file.path().to_owned())
            }
            None => store::rename(&path, &title),
        };
        match result {
            Ok(renamed) => {
                if let Some(text) = recovery::read(&self.paths.recovery, &path)
                    && recovery::write(&self.paths.recovery, &renamed, &text).is_ok()
                {
                    recovery::clear(&self.paths.recovery, &path);
                }
                if let Some(entry) = self.notes.iter_mut().find(|entry| entry.path == path) {
                    entry.path = renamed.clone();
                    entry.title = store::title(&renamed);
                }
                if let Some(note) = self.note.as_mut().filter(|note| note.path == path) {
                    note.path = renamed;
                    self.path_changed(window);
                }
                self.scan(cx);
            }
            Err(error) => {
                self.say(format!("Couldn't rename: {error}"));
            }
        }
    }

    fn confirm_name(&mut self, _: &ConfirmName, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_renaming(window, cx);
    }

    fn cancel_name(&mut self, _: &CancelName, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        self.focus_note(window, cx);
        cx.notify();
    }

    fn focus_note(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = match &self.note {
            Some(note) => note.editor.focus_handle(cx),
            None => self.focus.clone(),
        };
        window.focus(&focus, cx);
    }

    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.is_empty() {
            return;
        }
        let current = self
            .note
            .as_ref()
            .and_then(|note| self.notes.iter().position(|entry| entry.path == note.path));
        let next = match current {
            Some(ix) => ix
                .saturating_add_signed(by)
                .min(self.notes.len().saturating_sub(1)),
            None => 0,
        };
        self.list.scroll_to_item(next, ScrollStrategy::Nearest);
        let path = self.notes[next].path.clone();
        let from_list = self.list_focus.is_focused(window);
        self.open_note(&path, window, cx);
        if from_list {
            window.focus(&self.list_focus.clone(), cx);
        }
    }

    fn go_to_list(&mut self, _: &GoToList, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder.is_none() {
            return;
        }
        if self.narrow {
            self.list_over = true;
        } else {
            self.state.sidebar_hidden = false;
        }
        window.focus(&self.list_focus.clone(), cx);
        cx.notify();
    }

    fn go_to_page(&mut self, _: &GoToPage, window: &mut Window, cx: &mut Context<Self>) {
        if self.note.is_none() && self.list_focus.is_focused(window) {
            // Return on a list with nothing chosen yet.
            self.step(0, window, cx);
        }
        self.focus_note(window, cx);
    }

    /// Gives the keyboard back to the page when what had it is about to go: the
    /// list hides, or a message is settled.
    fn keep_focus(
        &mut self,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.notice_focus.contains_focused(window, cx) {
            let before = self
                .in_notice
                .get_or_insert_with(|| notice.clone().unwrap_or_default());
            if notice.as_ref() != Some(before) {
                self.in_notice = None;
                self.focus_note(window, cx);
            }
        } else {
            self.in_notice = None;
        }
        if !self.list_shown() && self.sidebar_focus.contains_focused(window, cx) {
            self.focus_note(window, cx);
        }
    }

    // Settings and state.

    fn reload_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Settings::load(&self.paths) {
            Ok(settings) if settings == self.settings => {
                if self.over(About::Settings) {
                    cx.notify();
                }
            }
            Ok(settings) => {
                self.settings = settings;
                self.over(About::Settings);
                self.set_type(window, cx);
            }
            Err(error) => {
                self.message = Some((About::Settings, settings_error(&error)));
                cx.notify();
            }
        }
    }

    fn set_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.set_global(Typography::new(&self.settings, self.state.zoom));
        window.refresh();
        cx.notify();
    }

    fn zoom(&mut self, zoom: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.state.zoom = zoom.clamp(-10, 40);
        self.set_type(window, cx);
        self.remember();
    }

    fn open_settings(&mut self, _: &OpenSettings, _: &mut Window, cx: &mut Context<Self>) {
        match self.paths.ensure_settings() {
            Ok(path) => cx.open_with_system(path),
            Err(error) => {
                self.say(format!("Can't make the settings file: {error}"));
                cx.notify();
            }
        }
    }

    fn remember(&self) {
        if let Err(error) = self.state.save(&self.paths) {
            log::warn!("couldn't remember the window: {error}");
        }
    }

    /// For the window's own close button.
    pub fn closing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let bounds = window.window_bounds().get_bounds();
        self.state.window = Some([
            bounds.origin.x.into(),
            bounds.origin.y.into(),
            bounds.size.width.into(),
            bounds.size.height.into(),
        ]);
        self.remember();
        self.flush(cx)
    }
}

impl OpenNote {
    fn calm(&mut self) {
        self.trouble = None;
        self.aside = None;
        self.retry = None;
        self.tries = 0;
    }

    /// Takes in how a save ended.
    fn settle(&mut self, outcome: Outcome, version: u64, blocked: bool) {
        let choosing = self.trouble.as_ref().is_some_and(Trouble::needs_a_choice);
        match outcome.trouble {
            // Kept as a recovery copy. The choice is still open.
            None if blocked => {}
            None => {
                self.saved = self.saved.max(version);
                // A conflict noticed while this was being written still stands.
                if !choosing {
                    self.trouble = None;
                }
            }
            Some(Trouble::Failed(_)) if choosing => {}
            trouble => self.trouble = trouble,
        }
        self.aside = outcome.unkept.map(|error| {
            format!("Keep this window open: your writing couldn't be kept anywhere else ({error}).")
        });
    }
}

/// Saves, or keeps a recovery copy when it can't.
fn write(file: &mut NoteFile, recovery: &Path, path: &Path, text: &Rope, version: u64) -> Outcome {
    let trouble = match file.save(text, version) {
        Ok(()) => {
            recovery::clear(recovery, path);
            return Outcome::default();
        }
        Err(SaveError::Changed) => Trouble::Changed,
        Err(SaveError::Missing) => Trouble::Missing,
        Err(SaveError::Io(error)) => Trouble::Failed(error.to_string()),
    };
    keep_copy(recovery, path, text, Some(trouble))
}

fn keep_copy(recovery: &Path, path: &Path, text: &Rope, trouble: Option<Trouble>) -> Outcome {
    let unkept = recovery::write(recovery, path, text)
        .err()
        .map(|error| error.to_string());
    Outcome { trouble, unkept }
}

fn settings_error(error: &str) -> SharedString {
    format!("The settings file has a mistake, so it isn't in use: {error}").into()
}

// Drawing.

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let dirty = self.note.as_ref().is_some_and(|note| note.dirty(cx));
        window.set_window_edited(dirty);
        self.narrow = self.note.is_some() && window.viewport_size().width < px(ROOM_FOR_LIST);
        self.list_over &= self.narrow;
        let notice = self.notice(theme, cx);
        self.keep_focus(notice.as_ref().map(|(text, _)| text.clone()), window, cx);
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label("notanib")
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::new_note))
            .on_action(cx.listener(Self::save_now))
            .on_action(cx.listener(Self::save_as))
            .on_action(cx.listener(Self::rename_open_note))
            .on_action(cx.listener(Self::confirm_name))
            .on_action(cx.listener(Self::cancel_name))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(|this, _: &RevealNote, _, cx| {
                if let Some(note) = &this.note {
                    cx.reveal_path(&note.path);
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousNote, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextNote, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(Self::go_to_list))
            .on_action(cx.listener(Self::go_to_page))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                if this.narrow {
                    this.list_over = !this.list_over;
                } else {
                    this.state.sidebar_hidden = !this.state.sidebar_hidden;
                    this.remember();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                this.zoom(this.state.zoom + 1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.zoom(this.state.zoom - 1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom(0, window, cx)))
            .flex()
            .size_full()
            .bg(theme.paper)
            .font_family(".SystemUIFont")
            .text_size(px(13.))
            .text_color(theme.ink)
            .when(self.folder.is_some() && self.list_shown(), |el| {
                el.child(self.sidebar(theme, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(notice.map(|(_, notice)| notice))
                    .child(div().flex_1().min_h_0().child(match &self.note {
                        Some(note) => note.editor.clone().into_any_element(),
                        None => self.empty(theme, cx),
                    })),
            )
    }
}

impl Workspace {
    fn list_shown(&self) -> bool {
        if self.narrow {
            // A name is changed in the list.
            self.list_over || self.renaming.is_some()
        } else {
            !self.state.sidebar_hidden
        }
    }

    fn sidebar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = self
            .folder
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let titlebar = if cfg!(target_os = "macos") {
            TITLEBAR_HEIGHT
        } else {
            8.
        };
        let chosen = self
            .note
            .as_ref()
            .is_some_and(|note| self.notes.iter().any(|entry| entry.path == note.path));
        div()
            .id("sidebar")
            .track_focus(&self.sidebar_focus)
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .bg(theme.sidebar)
            .pt(px(titlebar))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(36.))
                    .pl(px(20.))
                    .pr(px(10.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(
                        button("new-note", "New", theme)
                            .aria_label("New note")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.new_note(&NewNote, window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .id("list")
                    .key_context("List")
                    .track_focus(&self.list_focus)
                    .role(Role::ListBox)
                    .aria_label("Notes")
                    .aria_size_of_set(self.notes.len())
                    .flex()
                    .flex_1()
                    .min_h_0()
                    // The open note wears the ring, when there is one.
                    .when(!chosen, |el| focus_ring(el, theme))
                    .child(
                        uniform_list(
                            "notes",
                            self.notes.len(),
                            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                                range
                                    .filter_map(|ix| this.row(ix, theme, window, cx))
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&self.list)
                        .size_full()
                        .px(px(8.))
                        .pt(px(4.)),
                    ),
            )
    }

    fn row(
        &self,
        ix: usize,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let entry = self.notes.get(ix)?;
        let open = self
            .note
            .as_ref()
            .is_some_and(|note| note.path == entry.path);
        let row = div()
            .id(("note", ix))
            .flex()
            .items_center()
            .gap(px(8.))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(px(10.))
            .border_2()
            .border_color(gpui::transparent_black())
            .rounded(px(6.))
            .line_height(px(20.));
        if let Some(renaming) = self.renaming.as_ref().filter(|r| r.path == entry.path) {
            return Some(
                row.bg(theme.paper)
                    .child(renaming.editor.clone())
                    .into_any_element(),
            );
        }
        let path = entry.path.clone();
        let mut row = row
            .role(Role::ListBoxOption)
            .aria_label(entry.title.clone())
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.notes.len())
            .aria_selected(open)
            .when(!entry.folder.is_empty(), |el| {
                el.aria_description(format!("in {}", entry.folder))
            })
            .when(open, |el| el.aria_active_descendant())
            .when(open && self.list_focus.is_focused(window), |el| {
                el.border_color(theme.accent)
            })
            .cursor_pointer()
            .when(open, |el| el.bg(theme.row))
            .when(!open, |el| {
                el.text_color(theme.ink_soft)
                    .hover(|el| el.bg(theme.row_hover))
            })
            .child(div().flex_shrink_0().max_w_full().truncate().child(
                // A name of only spaces would leave nothing to click.
                SharedString::from(entry.title.clone()),
            ));
        if !entry.folder.is_empty() {
            row = row.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(theme.ink_soft)
                    .child(entry.folder.clone()),
            );
        }
        Some(
            row.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.start_renaming(path.clone(), window, cx);
                } else {
                    this.open_note(&path, window, cx);
                }
            }))
            .into_any_element(),
        )
    }

    /// One quiet line above the note, only when there is something to decide or
    /// to know.
    fn notice(&self, theme: Theme, cx: &mut Context<Self>) -> Option<(SharedString, AnyElement)> {
        let trouble = self.note.as_ref().and_then(|note| note.trouble.as_ref());
        let aside = self.note.as_ref().and_then(|note| note.aside.as_ref());
        let text: SharedString = match trouble {
            Some(Trouble::Changed) => {
                "This note was changed by another program while you were writing.".into()
            }
            Some(Trouble::Recovered) => {
                "This is unsaved writing from last time. The file holds something else.".into()
            }
            Some(Trouble::Orphaned) => {
                "This is writing that was never saved. Its file is gone or can't be read.".into()
            }
            Some(Trouble::Missing) => "This note's file was moved or deleted.".into(),
            Some(Trouble::Unreadable(error)) => {
                format!("This note's file can't be read right now: {error}. Nothing is unsaved.")
                    .into()
            }
            Some(Trouble::Failed(error)) if aside.is_some() => {
                format!("Not saved: {error}. Saving will be tried again.").into()
            }
            Some(Trouble::Failed(error)) => {
                format!("Not saved: {error}. Your writing is kept, and saving will be tried again.")
                    .into()
            }
            None => match (&self.message, self.kept.as_slice()) {
                (Some((_, message)), _) => message.clone(),
                (None, []) => return None,
                (None, [path]) => {
                    let title = store::title(path);
                    format!("Unsaved writing from \u{201c}{title}\u{201d} was kept.").into()
                }
                (None, paths) => {
                    format!("Unsaved writing from {} notes was kept.", paths.len()).into()
                }
            },
        };
        let text = match aside {
            Some(aside) => format!("{aside} {text}").into(),
            None => text,
        };
        let mut buttons = Vec::new();
        match trouble {
            Some(Trouble::Changed | Trouble::Recovered) => {
                buttons.push(
                    button("keep-mine", "Keep mine", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.keep_mine(cx))),
                );
                buttons.push(
                    button("use-file", "Use the file", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.use_disk(cx))),
                );
                buttons.push(
                    button("keep-both", "Keep both", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.keep_both(window, cx))),
                );
            }
            Some(Trouble::Missing) => {
                buttons.push(
                    button("save-again", "Save it again", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.restore(window, cx))),
                );
                buttons.push(
                    button("discard", "Close it", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.discard(window, cx))),
                );
            }
            Some(Trouble::Orphaned) => {
                buttons.push(
                    button("restore", "Save it", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.restore(window, cx))),
                );
                buttons.push(
                    button("delete-kept", "Delete it", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.discard(window, cx))),
                );
            }
            Some(Trouble::Failed(_)) => buttons.push(
                button("try-again", "Try now", theme)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            ),
            Some(Trouble::Unreadable(_)) => buttons.push(
                button("look-again", "Look again", theme)
                    .on_click(cx.listener(|this, _, _, cx| this.look_at_note(cx))),
            ),
            None if self.message.is_none() => {
                buttons.push(
                    button("show-kept", "Show it", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.show_kept(window, cx))),
                );
                buttons.push(button("later", "Later", theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.kept.clear();
                        cx.notify();
                    },
                )));
            }
            None => buttons.push(button("dismiss", "Dismiss", theme).on_click(cx.listener(
                |this, _, _, cx| {
                    this.message = None;
                    cx.notify();
                },
            ))),
        }
        // Clear of the window's own buttons when the sidebar is away.
        let left = if cfg!(target_os = "macos") && !self.list_shown() {
            84.
        } else {
            24.
        };
        Some((
            text.clone(),
            div()
                .id("notice")
                .track_focus(&self.notice_focus)
                .role(Role::Alert)
                .aria_label(text.clone())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .min_h(px(TITLEBAR_HEIGHT))
                .py(px(6.))
                .pl(px(left))
                .pr(px(14.))
                .bg(theme.notice)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(theme.ink_soft)
                        .child(text.clone()),
                )
                .children(buttons)
                .into_any_element(),
        ))
    }

    fn empty(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let (text, id, label) = if self.folder.is_none() {
            (
                "Your notes stay in a folder you choose.",
                "open",
                "Open a folder",
            )
        } else {
            ("Pick a note, or start one.", "start", "New note")
        };
        let folder = self.folder.is_none();
        div()
            .flex()
            .flex_col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(div().text_color(theme.ink_soft).child(text))
            .child(
                button(id, label, theme).on_click(cx.listener(move |this, _, window, cx| {
                    if folder {
                        this.open_folder(&OpenFolder, window, cx);
                    } else {
                        this.new_note(&NewNote, window, cx);
                    }
                })),
            )
            .into_any_element()
    }
}

/// Room for the ring is always there, so nothing moves when it shows.
fn focus_ring(el: gpui::Stateful<gpui::Div>, theme: Theme) -> gpui::Stateful<gpui::Div> {
    el.border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(|el| el.border_color(theme.accent))
}

fn button(id: &'static str, label: &'static str, theme: Theme) -> gpui::Stateful<gpui::Div> {
    let el = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .tab_index(0)
        .px(px(8.))
        .py(px(2.))
        .rounded(px(6.))
        .text_color(theme.accent)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|el| el.bg(theme.row_hover))
        .child(label);
    focus_ring(el, theme)
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
