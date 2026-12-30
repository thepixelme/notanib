//! The folders with notes: which there are, which can be reached, and what can
//! be done about them. Nothing here ever touches the files in them.

use super::context_menu::{Command, command};
use super::*;
use crate::config::{Dated, Sort, View};
use crate::motion::Moving;
use crate::roots::Roots;
use notanib_core::folders::{self, Fits};

/// How often it looks for a folder that is away, or on a disk that can be
/// unplugged. Only while the window is in front.
const CHECK_EVERY: Duration = Duration::from_secs(3);

const SORTS: [(&str, Sort); 3] = [
    ("Newest first", Sort::Newest),
    ("Oldest first", Sort::Oldest),
    ("Name, A to Z", Sort::Name),
];
const DATES: [(&str, Dated); 2] = [("Last edited", Dated::Edited), ("Created", Dated::Created)];

/// The folders of notes, as this window has them. The list of them is in the
/// state.
pub(super) struct Folders {
    /// These can't be reached.
    pub away: Vec<PathBuf>,
    /// What waits for changes in each. None in tests, which look at the disk
    /// when they mean to.
    pub watching: Option<HashMap<PathBuf, Task<()>>>,
    checking: Option<Task<()>>,
    /// The system is asking which to add.
    asking: bool,
    /// The window is in front.
    pub active: bool,
    removed: Option<Removed>,
    /// Those that were just added, and how much of a light is on them.
    landed: Vec<PathBuf>,
    light: Moving,
    pub lit: f32,
    /// To be brought into view in the settings.
    pub seek: Option<PathBuf>,
    /// The list hasn't shown them yet, behind the settings.
    unseen: bool,
    /// One was removed from this place in the settings, and the keyboard goes to
    /// the one that has it now.
    pub next: Option<usize>,
    pub remove_focus: Vec<FocusHandle>,
}

impl Default for Folders {
    fn default() -> Self {
        Self {
            away: Vec::new(),
            watching: Some(HashMap::new()),
            checking: None,
            asking: false,
            active: true,
            removed: None,
            landed: Vec::new(),
            light: Moving::at(0.),
            lit: 0.,
            seek: None,
            unseen: false,
            next: None,
            remove_focus: Vec::new(),
        }
    }
}

/// One that was taken out, for as long as it can be put back.
struct Removed {
    folder: PathBuf,
    at: usize,
    was_default: bool,
    /// The tabs there were, and those that were left.
    tabs: Open,
    left: Open,
}

/// Something in the menu of a folder.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = notanib, no_json)]
pub struct ForFolder {
    pub folder: PathBuf,
    pub what: Asked,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    NewNote,
    Default,
    Reveal,
    Find,
    Remove,
}

/// Why its notes aren't there: the disk it is on, or the folder itself.
pub(super) fn why_away(folder: &Path) -> String {
    match folders::disk(folder) {
        Some(disk) => format!("{disk} isn\u{2019}t connected"),
        None => format!("{} can\u{2019}t be found", folders::name(folder)),
    }
}

/// What brings them back.
pub(super) fn how_back(folder: &Path) -> String {
    match folders::disk(folder) {
        Some(disk) => format!("Plug in {disk} and your notes come back."),
        None => "Put it back where it was and your notes come back.".to_owned(),
    }
}

pub(super) fn away_word(folder: &Path) -> &'static str {
    match folders::disk(folder) {
        Some(_) => "Not connected",
        None => "Not found",
    }
}

impl Workspace {
    pub(super) fn has_folders(&self) -> bool {
        !self.state.folders.is_empty()
    }

    pub(super) fn is_away(&self, folder: &Path) -> bool {
        self.folders
            .away
            .iter()
            .any(|away| folder.starts_with(away))
    }

    /// Those that can be reached.
    pub(super) fn folders_here(&self) -> Vec<PathBuf> {
        let all = self.state.folders.iter();
        all.filter(|folder| !self.is_away(folder))
            .cloned()
            .collect()
    }

    pub(super) fn roots(&self) -> Roots {
        Roots::new(&self.state.folders)
    }

    /// The folder of ours that a note is in.
    pub(super) fn root_of(&self, path: &Path) -> Option<PathBuf> {
        folders::holding(path, &self.state.folders).map(Path::to_owned)
    }

    /// Where new notes go: the folder that was chosen for them, or while that is
    /// away the next one.
    pub(super) fn usable_folder(&self) -> Option<PathBuf> {
        let chosen = self.state.folder.as_ref();
        let chosen = chosen.filter(|folder| !self.is_away(folder)).cloned();
        chosen.or_else(|| self.folders_here().into_iter().next())
    }

    /// The same, and says so if there is none.
    pub(super) fn folder_for_new(&mut self, cx: &mut Context<Self>) -> Option<PathBuf> {
        let folder = self.usable_folder();
        if folder.is_none() && self.has_folders() {
            let text = match self.state.folders.as_slice() {
                [one] => format!("{}.", why_away(one)),
                _ => "None of your folders is connected.".to_owned(),
            };
            self.tell_about_folders(text, cx);
        }
        folder
    }

    /// A note went somewhere else than was asked for, which has to be said.
    pub(super) fn say_where_it_went(&mut self, folder: &Path, cx: &mut Context<Self>) {
        let Some(chosen) = self.state.folder.clone() else {
            return;
        };
        if self.is_away(&chosen) && self.usable_folder().as_deref() == Some(folder) {
            let place = self.in_words(folder);
            let text = format!("{}, so this note is in {place}.", why_away(&chosen));
            self.tell_about_folders(text, cx);
        }
    }

    /// What one of the folders is called.
    pub(super) fn name_of(&self, folder: &Path) -> String {
        let roots = self.roots();
        let known = roots.iter().find(|(root, _)| root == folder);
        known.map_or_else(|| folders::name(folder), |(_, name)| name.clone())
    }

    /// The same inside a sentence, where a comma would read as a list.
    pub(super) fn in_words(&self, folder: &Path) -> String {
        let name = folders::name(folder);
        let whole = self.name_of(folder);
        match whole.strip_prefix(&format!("{name}, ")) {
            Some(place) => format!("{name} in {place}"),
            None => whole,
        }
    }

    fn tell_about_folders(&mut self, text: String, cx: &mut Context<Self>) {
        self.message = Some((About::Folders, text.into()));
        self.offer_for_a_while(About::Folders, cx);
        cx.notify();
    }

    /// Some of these were away, and may be there again.
    pub(super) fn say_who_is_back(&mut self, away: &[PathBuf], cx: &mut Context<Self>) {
        let back = self.state.folders.iter();
        let back = back.filter(|it| away.contains(it) && !self.is_away(it));
        let back: Vec<&PathBuf> = back.collect();
        let text = match back.as_slice() {
            [] => return,
            [one] => format!("{} is back.", self.in_words(one)),
            many => format!("{} folders are back.", many.len()),
        };
        self.tell_about_folders(text, cx);
    }

    // Which are there.

    /// Waits for changes in the folders that are there, and in no others.
    pub(super) fn watch_folders(&mut self, cx: &mut Context<Self>) {
        let here = self.folders_here();
        let Some(watching) = &mut self.folders.watching else {
            return;
        };
        watching.retain(|folder, _| here.contains(folder));
        for folder in here {
            watching
                .entry(folder)
                .or_insert_with_key(|folder| Self::watch_folder(folder.clone(), cx));
        }
    }

    fn watch_folder(folder: PathBuf, cx: &mut Context<Self>) -> Task<()> {
        let (sender, mut receiver) = mpsc::unbounded();
        let watch = cx.background_spawn(async move {
            watch::watch(&folder, move |paths| {
                let _ = sender.unbounded_send(paths);
            })
        });
        cx.spawn(async move |this, cx| {
            let _watch = match watch.await {
                Ok(watch) => watch,
                Err(error) => {
                    // Coming back to the window still checks for changes.
                    log::warn!("can't watch a folder: {error}");
                    return;
                }
            };
            while let Some(mut changed) = receiver.next().await {
                cx.background_executor().timer(SETTLE).await;
                while let Ok(more) = receiver.try_recv() {
                    changed = changed.zip(more).map(|(mut changed, more)| {
                        changed.extend(more);
                        changed
                    });
                }
                let alive = this.update(cx, |this, cx| this.noticed(changed, cx));
                if alive.is_err() {
                    return;
                }
            }
        })
    }

    /// Looks now and then whether a disk came or went, while there is one that
    /// could.
    pub(super) fn check_folders(&mut self, cx: &mut Context<Self>) {
        let may_change = |folder: &PathBuf| {
            self.folders.away.contains(folder) || folders::disk(folder).is_some()
        };
        let wanted: Vec<PathBuf> = self
            .state
            .folders
            .iter()
            .filter(|it| may_change(it))
            .cloned()
            .collect();
        if !self.folders.active || wanted.is_empty() {
            self.folders.checking = None;
            return;
        }
        let away: Vec<bool> = wanted
            .iter()
            .map(|folder| self.folders.away.contains(folder))
            .collect();
        self.folders.checking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK_EVERY).await;
                let look = cx.background_spawn({
                    let wanted = wanted.clone();
                    async move { wanted.iter().map(|it| !it.is_dir()).collect::<Vec<_>>() }
                });
                if look.await != away {
                    // It starts this again with what it finds.
                    this.update(cx, |this, cx| this.look_at_disk(cx)).ok();
                    return;
                }
            }
        }));
    }

    // Adding one.

    /// Goes to where the folders are kept, and has the system ask for another
    /// over it. Who changes their mind is back where they were.
    pub(super) fn open_folder(
        &mut self,
        _: &OpenFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_folders() {
            return self.ask_for_folders(false, window, cx);
        }
        let came = self.screen.is_none();
        self.manage_folders(&RemoveFolder, window, cx);
        self.ask_for_folders(came, window, cx);
    }

    pub(super) fn manage_folders(
        &mut self,
        _: &RemoveFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.screen.is_some() {
            self.show_kind(settings::Kind::Folders, window, cx);
        } else {
            self.open_screen(settings::Kind::Folders, window, cx);
        }
    }

    /// Has the system ask which. With `came` the settings are only there for
    /// this, and go again when nothing is chosen.
    pub(super) fn ask_for_folders(
        &mut self,
        came: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.folders.asking {
            return;
        }
        self.folders.asking = true;
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |this, window, cx| {
                this.folders.asking = false;
                match answer {
                    Ok(Ok(Some(folders))) => {
                        this.add_folders(folders, window, cx);
                        if this.screen.is_some() {
                            window.focus(&this.add_focus.clone(), cx);
                        }
                    }
                    Ok(Err(error)) => {
                        log::error!("the folder prompt failed: {error}");
                        this.say("Can't ask for a folder.".to_owned());
                        cx.notify();
                    }
                    _ if came => this.close_settings(&CloseSettings, window, cx),
                    _ => {}
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn add_folders(
        &mut self,
        mut folders: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let first = !self.has_folders();
        let mut said = Vec::new();
        let mut added = Vec::new();
        let mut there = Vec::new();
        // One before those that are inside it.
        folders.sort_by_key(|folder| folder.iter().count());
        for folder in folders {
            match folders::fits(&folder, &self.state.folders) {
                Fits::Yes => {
                    self.state.folders.push(folder.clone());
                    self.state.open_folders.push(folder.clone());
                    added.push(folder);
                }
                not => {
                    said.extend(self.why_not(&folder, &not));
                    if let Fits::Same(it) | Fits::Inside(it) | Fits::Around(it) = not {
                        there.push(it);
                    }
                }
            }
        }
        if !added.is_empty() {
            self.state.settle_folders();
            self.folders.removed = None;
            self.come_in(added.clone(), cx);
        } else if !there.is_empty() {
            self.show_folders(there, cx);
        }
        if first && self.has_folders() && self.screen.is_none() {
            self.focus_note(window, cx);
        }
        match added.as_slice() {
            [] | [_] if first && said.is_empty() => {}
            [] => {}
            _ if first => {}
            [one] => said.insert(0, format!("{} added.", self.in_words(one))),
            many => said.insert(0, format!("{} folders added.", many.len())),
        }
        if !said.is_empty() {
            self.tell_about_folders(said.join(" "), cx);
        }
    }

    /// Why a folder can't be one of them.
    fn why_not(&self, folder: &Path, fits: &Fits) -> Option<String> {
        let name = folders::name(folder);
        Some(match fits {
            Fits::Yes => return None,
            Fits::Same(there) => format!("{} is already here.", self.in_words(there)),
            Fits::Inside(there) => {
                format!("{name} is already here, inside {}.", self.in_words(there))
            }
            Fits::Around(there) => {
                let there = self.in_words(there);
                format!("{there} is inside {name}. Remove {there} first to add {name}.")
            }
        })
    }

    /// These are there from now on, and are shown.
    fn come_in(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.show_folders(folders, cx);
        self.folders_changed(cx);
    }

    /// Goes to where they are and lights them for a moment.
    fn show_folders(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.folders.unseen = true;
        self.folders.seek = folders.last().cloned();
        self.folders.landed = folders;
        self.folders.light = Moving::at(1.);
        self.folders.light.go(0., motion::SETTLE, cx);
        cx.notify();
    }

    pub(super) fn folders_changed(&mut self, cx: &mut Context<Self>) {
        self.watch_folders(cx);
        self.relist();
        self.remember();
        self.scan(cx);
        cx.notify();
    }

    /// Before the settings are drawn: every row has its own place for the
    /// keyboard, and after one is gone the next has it.
    pub(super) fn focus_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.state.folders.len();
        let known = &mut self.folders.remove_focus;
        known.resize_with(count, || cx.focus_handle().tab_stop(true));
        if let Some(next) = self.folders.next.take() {
            let last = count.checked_sub(1);
            let next = last.and_then(|last| self.folders.remove_focus.get(next.min(last)));
            window.focus(&next.unwrap_or(&self.add_focus).clone(), cx);
        }
    }

    /// How much of a light is on a folder in this frame. It fades by itself.
    pub(super) fn light_folders(&mut self, window: &Window, cx: &App) {
        if self.folders.landed.is_empty() {
            return;
        }
        if self.folders.unseen && self.screen.is_none() && self.state.view == View::Folders {
            // Seen for the first time in the list, so it is lit there as well.
            self.folders.unseen = false;
            self.folders.light = Moving::at(1.);
            self.folders.light.go(0., motion::SETTLE, cx);
            let folder = self.folders.landed.first();
            let is_it = |branch: &sidebar::Branch| matches!(branch, sidebar::Branch::Folder { path, .. } if Some(path) == folder);
            if let Some(row) = self.tree.iter().position(is_it) {
                self.list.scroll_to_item(row, ScrollStrategy::Top);
            }
        }
        self.folders.lit = self.folders.light.now(window, cx);
        // Behind the settings the list still has it to show.
        if !self.folders.light.is_moving() && !(self.folders.unseen && self.screen.is_some()) {
            self.folders.landed.clear();
        }
    }

    pub(super) fn light_on(&self, folder: &Path) -> f32 {
        let landed = self.folders.landed.iter().any(|it| it == folder);
        if landed { self.folders.lit } else { 0. }
    }

    /// The folder that is offered to who has none, made if it isn't there, and
    /// an empty page in it.
    pub(super) fn make_first_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.paths.suggested.clone();
        let make =
            cx.background_spawn(async move { std::fs::create_dir_all(&folder).map(|()| folder) });
        cx.spawn_in(window, async move |this, cx| {
            let made = make.await;
            this.update_in(cx, |this, window, cx| match made {
                Ok(folder) if !this.has_folders() => {
                    this.add_folders(vec![folder], window, cx);
                    this.new_note(&NewNote, window, cx);
                }
                Ok(_) => {}
                Err(error) => {
                    this.say(format!("Can't make that folder: {}", store::why(&error)));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // Removing one.

    /// Takes a folder out of notanib. Its files stay as they are.
    pub(super) fn remove_folder(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.state.folders.iter().any(|it| it == folder) {
            return;
        }
        self.finish_renaming(window, cx);
        let mut left = self.state.open.clone();
        left.leave(folder);
        let folder = folder.to_owned();
        if left == self.state.open {
            self.take_out(&folder, left, window, cx);
        } else if left.is_empty() {
            cx.spawn_in(window, async move |this, cx| {
                Self::when_put_away(&this, cx, |this, window, cx| {
                    let tabs = this.state.open.clone();
                    this.close_all(cx);
                    this.path_changed(window, cx);
                    this.take_out(&folder, tabs, window, cx);
                })
                .await;
            })
            .detach();
        } else {
            let tabs = self.state.open.clone();
            // What is in them stays on the page until it is safe.
            self.arrange(pages::Step::All(left), false, window, cx);
            self.take_out(&folder, tabs, window, cx);
        }
    }

    fn take_out(&mut self, folder: &Path, tabs: Open, _: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.state.folders.iter().position(|it| it == folder) else {
            return;
        };
        let place = folders::place(folder, dirs::home_dir().as_deref());
        let name = self.in_words(folder);
        let mut left = tabs.clone();
        left.leave(folder);
        self.state.folders.remove(at);
        let was_default = self.state.folder.as_deref() == Some(folder);
        if was_default {
            // Not itself again, which would bring it back when it was the last.
            self.state.folder = None;
            self.state.folder = self.usable_folder();
        }
        self.state.settle_folders();
        let was_away = self.is_away(folder);
        self.folders.away.retain(|away| away != folder);
        self.folders.removed = Some(Removed {
            folder: folder.to_owned(),
            at,
            was_default,
            tabs,
            left,
        });
        let inside = |path: &Path| path.starts_with(folder);
        self.notes.retain(|note| !inside(&note.path));
        self.on_folder.take_if(|on| inside(on));
        self.leave_versions_in(folder, cx);
        self.drop_search(cx);
        let text = if !was_away {
            format!("{name} is out of notanib. Its files are still in {place}.")
        } else {
            format!("{name} is out of notanib.")
        };
        self.folders_changed(cx);
        self.read_notes(cx);
        self.tell_about_folders(text, cx);
        self.folders.next = self.screen.is_some().then_some(at);
    }

    pub(super) fn can_put_folder_back(&self) -> bool {
        self.folders.removed.is_some() && matches!(self.message, Some((About::Folders, _)))
    }

    pub(super) fn put_folder_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(removed) = self.folders.removed.take() else {
            return;
        };
        self.over(About::Folders);
        let Removed { folder, at, .. } = removed;
        if folders::fits(&folder, &self.state.folders) != Fits::Yes {
            return cx.notify();
        }
        let at = at.min(self.state.folders.len());
        self.state.folders.insert(at, folder.clone());
        if removed.was_default || self.state.folder.is_none() {
            self.state.folder = Some(folder.clone());
        }
        if self.state.open.has_the_tabs_of(&removed.left) {
            self.arrange(pages::Step::All(removed.tabs), false, window, cx);
        }
        self.come_in(vec![folder], cx);
    }

    // One that is somewhere else now.

    pub(super) fn find_folder(
        &mut self,
        lost: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Use This Folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(found))) = answer.await else {
                return;
            };
            if let Some(found) = found.into_iter().next() {
                Self::follow_folder(&this, lost, found, cx).await;
            }
        })
        .detach();
    }

    /// Everything that is remembered about the notes in one folder is about
    /// those in the other from now on.
    pub(super) async fn follow_folder(
        this: &WeakEntity<Self>,
        lost: PathBuf,
        found: PathBuf,
        cx: &mut AsyncWindowContext,
    ) {
        let fits = this.update(cx, |this, cx| {
            if !this.state.folders.contains(&lost) {
                return false;
            }
            let others = this.state.folders.iter().filter(|it| **it != lost);
            let others: Vec<PathBuf> = others.cloned().collect();
            let not = this.why_not(&found, &folders::fits(&found, &others));
            let fits = not.is_none();
            if let Some(not) = not {
                this.tell_about_folders(not, cx);
            }
            fits
        });
        if !fits.unwrap_or(false) {
            return;
        }
        Self::when_put_away(this, cx, |this, window, cx| {
            let mut tabs = this.state.open.clone();
            tabs.folder_moved(&lost, &found);
            this.close_all(cx);
            for note in &mut this.kept {
                if let Ok(inside) = note.strip_prefix(&lost) {
                    *note = found.join(inside);
                }
            }
            // What was written while it was away goes along.
            let recovery = this.paths.recovery.clone();
            for note in recovery::list(&recovery).unwrap_or_default() {
                if let Ok(inside) = note.strip_prefix(&lost)
                    && let Some(text) = recovery::read(&recovery, &note)
                    && recovery::write(&recovery, &found.join(inside), &text).is_ok()
                {
                    recovery::clear(&recovery, &note);
                }
            }
            this.keeper.folder_moved(&lost, &found);
            this.state.folder_moved(&lost, &found);
            this.folders.away.retain(|away| *away != lost);
            tabs.keep(|note| note.is_file() || recovery::read(&recovery, note).is_some());
            let name = this.in_words(&found);
            this.come_in(vec![found.clone()], cx);
            if !tabs.is_empty() {
                this.arrange(pages::Step::All(tabs), false, window, cx);
            }
            this.tell_about_folders(format!("{name} is back."), cx);
        })
        .await;
    }

    // The menus.

    pub(super) fn do_for_folder(
        &mut self,
        asked: &ForFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = &asked.folder;
        match asked.what {
            Asked::NewNote => self.new_note_in(folder.clone(), window, cx),
            Asked::Default => {
                self.use_for_new(folder.clone(), cx);
                let text = format!("New notes now go in {}.", self.in_words(folder));
                self.tell_about_folders(text, cx);
            }
            Asked::Reveal => cx.reveal_path(folder),
            Asked::Find => self.find_folder(folder.clone(), window, cx),
            Asked::Remove => self.remove_folder(folder, window, cx),
        }
    }

    pub(super) fn use_for_new(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.state.folder = Some(folder);
        self.remember();
        cx.notify();
    }

    pub(super) fn show_folder_menu(
        &mut self,
        folder: &Path,
        spot: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let of = |name: &'static str, what| {
            let folder = folder.to_owned();
            command(name, ForFolder { folder, what })
        };
        let top = self.state.folders.iter().any(|it| it == folder);
        let mut commands = Vec::new();
        if self.is_away(folder) {
            commands.push(of("Find Folder\u{2026}", Asked::Find));
        } else {
            commands.push(of("New Note Here", Asked::NewNote));
            if top {
                let now = self.state.folder.as_deref() == Some(folder);
                commands.push(of("Use for New Notes", Asked::Default).ticked(now));
            }
            commands.push(of(crate::commands::REVEAL, Asked::Reveal));
        }
        if top {
            commands.push(Command::Line);
            commands.push(of("Remove from notanib", Asked::Remove));
        }
        self.finish_renaming(window, cx);
        let back = window.focused(cx).map(|focus| focus.downgrade());
        self.open_context_menu(commands, None, back, spot, window, cx);
    }

    /// The menu of the line under the tabs.
    pub(super) fn show_line_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spot) = self.under_line_button() else {
            return;
        };
        let commands = match self.state.view {
            View::Folders => {
                let (open, closed) = self.folders_turned();
                vec![
                    command("Collapse All", CollapseFolders).dimmed_if(!open),
                    command("Expand All", ExpandFolders).dimmed_if(!closed),
                    Command::Line,
                    command("Add Folder\u{2026}", OpenFolder),
                    command("Remove Folder\u{2026}", RemoveFolder),
                ]
            }
            View::Timeline => {
                let now = self.state.timeline_sort;
                let by = |(name, sort)| command(name, SortBy::Timeline(sort)).ticked(now == sort);
                let now = self.state.timeline_date;
                let of = |(name, date)| command(name, SortBy::Date(date)).ticked(now == date);
                let mut commands: Vec<Command> = SORTS.into_iter().map(by).collect();
                commands.push(Command::Line);
                commands.push(Command::Head("Use the date it was"));
                commands.extend(DATES.into_iter().map(of));
                commands
            }
            View::Bookmarks => {
                let now = self.state.bookmark_sort;
                let by = |(name, sort)| command(name, SortBy::Bookmarks(sort)).ticked(now == sort);
                let sorts = SORTS.into_iter().map(|(name, sort)| (name, Some(sort)));
                std::iter::once(("My order", None))
                    .chain(sorts)
                    .map(by)
                    .collect()
            }
        };
        self.finish_renaming(window, cx);
        self.open_line_menu(commands, spot, window, cx);
    }

    /// Every folder that has notes, however deep. Those that are away have none.
    fn every_folder(&self) -> Vec<PathBuf> {
        let mut all = self.folders_here();
        all.extend(self.folders_inside());
        all
    }

    pub(super) fn turn_all(&mut self, open: bool, cx: &mut Context<Self>) {
        let all = self.every_folder();
        self.state.open_folders.retain(|it| !all.contains(it));
        if open {
            self.state.open_folders.extend(all);
        } else {
            self.on_folder = None;
        }
        self.relist();
        self.remember();
        cx.notify();
    }

    /// Whether one is open, and whether one is closed.
    pub(super) fn folders_turned(&self) -> (bool, bool) {
        let open: HashSet<&PathBuf> = self.state.open_folders.iter().collect();
        let all = self.every_folder();
        let is_open = |folder: &PathBuf| open.contains(folder);
        (all.iter().any(is_open), !all.iter().all(is_open))
    }
}
