//! One page, or two side by side, each with its notes in tabs. Only the notes
//! that show are read and in memory. `note` is the one that is written in, and
//! `other` the one beside it.

use super::*;
use crate::open::{LEFT, RIGHT};
use futures::future::join_all;

/// What the tabs become, once the notes that will show are there. The tabs may
/// change meanwhile, so it is worked out again then.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    Open(PathBuf, Spot),
    /// The tab it has on this page goes somewhere else.
    Move(usize, PathBuf, Spot),
    /// The tab it has on this page.
    CloseTab(usize, PathBuf),
    /// All its tabs.
    Close(PathBuf),
    ClosePage(usize),
    /// The tabs stay, and the notes in them come.
    Restore,
    /// These, whatever there was.
    All(Open),
}

impl Step {
    fn from(&self, open: &Open) -> Open {
        let mut open = open.clone();
        match self {
            Self::Open(note, spot) => open.open(note, *spot),
            Self::Move(from, note, spot) => open.move_tab(*from, note, *spot),
            Self::CloseTab(side, note) => open.close_tab(*side, note),
            Self::Close(note) => {
                open.close(note);
            }
            Self::ClosePage(side) => open.close_page(*side),
            Self::Restore => {}
            Self::All(all) => return all.clone(),
        }
        open
    }
}

/// A note on its way to the screen. The one before it stays until then.
pub(super) struct Opening {
    pub step: Step,
    /// The note that will be written in.
    pub path: PathBuf,
    /// The keyboard goes to the page with it.
    pub to_page: bool,
    /// What to select in it.
    pub found: Option<Range<usize>>,
    _task: Task<()>,
}

/// What has to happen before the pages can be as they are planned.
struct Before {
    /// These go, so their words have to be safe.
    leaving: Vec<Arc<Mutex<NoteFile>>>,
    /// These have to be read.
    missing: Vec<PathBuf>,
}

type Read = Vec<(PathBuf, Loaded)>;

impl Workspace {
    /// The note on a page. It can be the same one on both.
    pub(super) fn note_on(&self, side: usize) -> Option<&OpenNote> {
        if side == self.state.open.at() {
            self.note.as_ref()
        } else {
            let twice = self.note.as_ref().filter(|note| note.twin.is_some());
            self.other.as_ref().or(twice)
        }
    }

    pub(super) fn editor_on(&self, side: usize) -> Option<&Entity<Editor>> {
        let note = self.note_on(side)?;
        match &note.twin {
            Some(twin) if side != self.state.open.at() => Some(&twin.editor),
            _ => Some(&note.editor),
        }
    }

    pub(super) fn editors_shown(&self) -> impl Iterator<Item = &Entity<Editor>> {
        self.notes_shown().flat_map(OpenNote::editors)
    }

    /// The notes on screen, the one that is written in first.
    pub(super) fn notes_shown(&self) -> impl Iterator<Item = &OpenNote> {
        self.note.iter().chain(&self.other)
    }

    /// What is on screen and not in its file yet.
    pub(super) fn ahead(&self, cx: &App) -> Vec<Ahead> {
        let ahead = self.notes_shown().filter(|note| note.dirty(cx));
        ahead
            .map(|note| {
                let text = note.editor.read(cx).text().to_string();
                (note.path.clone(), text.into())
            })
            .collect()
    }

    // Doing something with the note beside.

    /// What a note's saving and changing do is written for the one that is
    /// written in. The other takes its place for as long as that lasts.
    fn on_other<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> R {
        let at = self.state.open.at();
        let was = std::mem::replace(&mut self.behind, true);
        std::mem::swap(&mut self.note, &mut self.other);
        self.state.open.turn(1 - at);
        let done = act(self);
        // A note that got another file may be the only one now.
        self.state.open.turn(at);
        if self.state.open.is_two() {
            std::mem::swap(&mut self.note, &mut self.other);
        }
        self.behind = was;
        if !was && std::mem::take(&mut self.remember_soon) {
            self.remember();
        }
        done
    }

    pub(super) fn on_each(&mut self, mut act: impl FnMut(&mut Self)) {
        act(self);
        if self.other.is_some() {
            self.on_other(act);
        }
    }

    /// Does it with the note that has this file, if it is still on screen. A
    /// path can change while the disk works, and so can the page.
    pub(super) fn on_file<R>(
        &mut self,
        file: &Arc<Mutex<NoteFile>>,
        act: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        let has = |note: &OpenNote| Arc::ptr_eq(&note.file, file);
        if self.note.as_ref().is_some_and(has) {
            Some(act(self))
        } else if self.other.as_ref().is_some_and(has) {
            Some(self.on_other(act))
        } else {
            None
        }
    }

    pub(super) fn on_editor<R>(
        &mut self,
        editor: &Entity<Editor>,
        act: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        let mut shown = self.notes_shown();
        let file = shown
            .find(|note| note.editors().any(|it| it == editor))?
            .file
            .clone();
        drop(shown);
        self.on_file(&file, act)
    }

    // Opening, closing and turning.

    pub(super) fn open_at(
        &mut self,
        path: &Path,
        spot: Spot,
        to_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.arrange(Step::Open(path.to_owned(), spot), to_page, window, cx);
    }

    /// Reads the notes that will show and puts them on screen. Until they are
    /// there, and until the words of those that go are safe, everything stays,
    /// and can still be written in.
    pub(super) fn arrange(
        &mut self,
        step: Step,
        to_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(opening) = &mut self.opening
            && opening.step == step
        {
            opening.to_page |= to_page;
            return;
        }
        self.opening = None;
        self.picked &= matches!(step, Step::Open(_, Spot::Beside));
        let plan = step.from(&self.state.open);
        let before = self.before(&plan, cx);
        if before.leaving.is_empty() && before.missing.is_empty() {
            self.set_pages(plan, Vec::new(), to_page, None, window, cx);
            return;
        }
        let path = plan.current().unwrap_or(Path::new("")).to_owned();
        let task = cx.spawn_in(window, {
            let step = step.clone();
            async move |this, cx| Self::bring(&this, step, cx).await
        });
        self.opening = Some(Opening {
            step,
            path,
            to_page,
            found: None,
            _task: task,
        });
        cx.notify();
    }

    async fn bring(this: &WeakEntity<Self>, step: Step, cx: &mut AsyncWindowContext) {
        loop {
            let before = this.update(cx, |this, cx| {
                let plan = step.from(&this.state.open);
                this.before(&plan, cx)
            });
            let Ok(Before { leaving, missing }) = before else {
                return;
            };
            for file in &leaving {
                if !Self::put_away(this, file, cx).await {
                    let stay = |this: &mut Self, cx: &mut Context<Self>| {
                        this.opening = None;
                        cx.notify();
                    };
                    this.update(cx, stay).ok();
                    return;
                }
            }
            let Ok(load) = this.update(cx, |this, cx| this.load(missing, cx)) else {
                return;
            };
            let read = load.await;
            let done = this.update_in(cx, |this, window, cx| this.finish(&step, read, window, cx));
            if done.unwrap_or(true) {
                return;
            }
        }
    }

    fn before(&self, plan: &Open, cx: &App) -> Before {
        let shown = [LEFT, RIGHT].map(|side| plan.shown(side));
        let leaving = self
            .notes_shown()
            .filter(|note| !shown.contains(&Some(&note.path)));
        // One that the disk refused gets another chance first.
        let refused = |note: &OpenNote| matches!(note.trouble, Some(Trouble::Failed(_)));
        let leaving = leaving.filter(|note| !note.can_go(cx) || refused(note));
        let live = |path: &Path| self.notes_shown().any(|note| note.path == path);
        let mut missing: Vec<PathBuf> = shown
            .into_iter()
            .flatten()
            .filter(|path| !live(path))
            .map(Path::to_owned)
            .collect();
        missing.dedup();
        Before {
            leaving: leaving.map(|note| note.file.clone()).collect(),
            missing,
        }
    }

    fn load(&self, paths: Vec<PathBuf>, cx: &mut Context<Self>) -> Task<Read> {
        let recovery = self.paths.recovery.clone();
        let keeper = self.keeper.clone();
        let each = paths.into_iter().map(|path| {
            let (recovery, keeper) = (recovery.clone(), keeper.clone());
            cx.background_spawn(async move {
                let loaded = Loaded {
                    recovered: recovery::read(&recovery, &path),
                    file: NoteFile::open(&path).map(|file| file.kept_by(&keeper)),
                };
                (path, loaded)
            })
        });
        let each: Vec<_> = each.collect();
        cx.background_spawn(async move { join_all(each).await })
    }

    /// Puts what was read on screen. False if more has to be done first.
    fn finish(
        &mut self,
        step: &Step,
        read: Read,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut wanted = false;
        let mut again = false;
        for (path, loaded) in &read {
            let Err(error) = &loaded.file else { continue };
            if loaded.recovered.is_some() {
                continue;
            }
            let title = store::title(path);
            self.say(format!("Can't open \u{201c}{title}\u{201d}: {error}"));
            // Its tab goes, and whatever else was asked for is still wanted.
            again |= self.state.open.close(path);
            wanted |= matches!(step, Step::Open(asked, _) if asked == path);
        }
        if wanted {
            self.opening = None;
            self.remember();
            cx.notify();
            return true;
        }
        let plan = step.from(&self.state.open);
        let missing = self.before(&plan, cx).missing;
        // More may have been written in the meantime, or a tab changed.
        let shown = [LEFT, RIGHT].map(|side| plan.shown(side));
        let is_ready = |note: &OpenNote| shown.contains(&Some(&note.path)) || note.can_go(cx);
        let ready = self.notes_shown().all(is_ready)
            && missing
                .iter()
                .all(|path| read.iter().any(|it| it.0 == *path));
        if again || !ready {
            return false;
        }
        let opening = self.opening.take();
        let found = opening.as_ref().and_then(|opening| opening.found.clone());
        let to_page = opening.is_none_or(|opening| opening.to_page);
        self.set_pages(plan, read, to_page, found, window, cx);
        true
    }

    /// The notes the window opens with, there from the first frame unless the
    /// disk is slow.
    pub(super) fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let missing = self.before(&self.state.open, cx).missing;
        let load = self.load(missing, cx);
        let executor = cx.foreground_executor().clone();
        match executor.block_with_timeout(FIRST_NOTE_WITHIN, load) {
            Ok(read) => {
                if !self.finish(&Step::Restore, read, window, cx) {
                    self.arrange(Step::Restore, true, window, cx);
                }
            }
            Err(_) => self.arrange(Step::Restore, true, window, cx),
        }
    }

    /// Everything is there: the pages become what was planned.
    fn set_pages(
        &mut self,
        mut plan: Open,
        read: Read,
        to_page: bool,
        found: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        plan.or_markdown(self.state.source);
        let focused = self
            .editors_shown()
            .any(|editor| editor.focus_handle(cx).is_focused(window));
        // The finder keeps the keyboard, and gives it to the page when it closes.
        // So do the settings.
        let to_page = (to_page || focused) && self.finder.is_none() && self.screen.is_none();
        let same = plan == self.state.open && read.is_empty();
        if same {
            if to_page && let Some(note) = &self.note {
                window.focus(&note.editor.focus_handle(cx), cx);
            }
            cx.notify();
            return;
        }
        let was = self.note.as_ref().map(|note| note.editor.clone());
        let was_markdown = self.state.is_markdown();
        self.keep_places(cx);
        self.follow_pages(&plan, cx);
        let before = std::mem::replace(&mut self.state.open, plan);
        let plan = &self.state.open;
        if before.side_in(LEFT, plan) == Some(RIGHT) || before.side_in(RIGHT, plan) == Some(LEFT) {
            self.state.page_places.swap(LEFT, RIGHT);
        }
        let plan = plan.clone();
        let shows = |side: Option<usize>, path: &Path| {
            side.is_some_and(|side| plan.shown(side) == Some(path))
        };
        let (here, there) = (plan.at(), 1 - plan.at());
        // What stays, each with the page that it is on by now.
        let mut live: Vec<(OpenNote, usize)> = Vec::new();
        let pages = [before.at(), 1 - before.at()];
        for (note, was_on) in [self.note.take(), self.other.take()].into_iter().zip(pages) {
            let Some(mut note) = note else { continue };
            if !shows(Some(LEFT), &note.path) && !shows(Some(RIGHT), &note.path) {
                self.let_go_of(note, cx);
                continue;
            }
            let mut side = before.side_in(was_on, &plan);
            if note.twin.is_some() {
                let twin = before.side_in(1 - was_on, &plan);
                if !shows(side, &note.path) {
                    note.swap_views();
                    side = twin;
                    self.drop_twin(&mut note, cx);
                } else if !shows(twin, &note.path) {
                    self.drop_twin(&mut note, cx);
                }
            }
            live.push((note, side.unwrap_or(there)));
        }
        if !read.is_empty() {
            self.over(About::Other);
        }
        for (path, loaded) in read {
            let known = live.iter().any(|(note, _)| note.path == path);
            let side = [here, there]
                .into_iter()
                .find(|side| shows(Some(*side), &path));
            if let Some(side) = side.filter(|_| !known) {
                let made = self.make_note(&path, side, loaded, window, cx);
                live.extend(made.map(|note| (note, side)));
            }
        }
        let mut take = |path: Option<&Path>| {
            let ix = live
                .iter()
                .position(|(note, _)| Some(&*note.path) == path)?;
            Some(live.swap_remove(ix))
        };
        let note = take(plan.current());
        self.other = take(plan.shown(there).filter(|_| plan.is_two())).map(|(note, _)| note);
        self.note = note.map(|(mut note, side)| {
            if plan.is_two() && plan.shown(there) == Some(&note.path) {
                if note.twin.is_none() {
                    note.twin = Some(self.make_twin(&note, 1 - side, window, cx));
                }
                if side != here {
                    note.swap_views();
                }
            }
            note
        });
        for side in [LEFT, RIGHT] {
            if let Some(editor) = self.editor_on(side) {
                let formatted = !plan.is_markdown(side);
                editor.update(cx, |editor, cx| editor.set_formatted(formatted, cx));
            }
        }
        if self.state.is_markdown() != was_markdown {
            self.set_menus(cx);
        }
        let now = self.note.as_ref().map(|note| note.editor.clone());
        if was != now {
            self.link_bar = None;
            self.tools = None;
            if self.find_bar.is_some() {
                if let Some(was) = was {
                    was.update(cx, |editor, cx| editor.stop_finding(cx));
                }
                if let Some(now) = &now {
                    let query = Query::new(&self.words);
                    now.update(cx, |editor, cx| editor.find(query, None, cx));
                }
            }
        }
        if let (Some(place), Some(now)) = (&found, &now) {
            now.update(cx, |editor, _| editor.go_to_place(place));
        }
        if to_page && let Some(now) = &now {
            window.focus(&now.focus_handle(cx), cx);
        }
        // Those before go to where their dates put them.
        self.sort();
        self.relist();
        if let Some(path) = self.note.as_ref().map(|note| note.path.clone()) {
            self.scroll_to(&path, ScrollStrategy::Nearest);
        }
        self.path_changed(window, cx);
        cx.notify();
    }

    fn make_note(
        &mut self,
        path: &Path,
        side: usize,
        loaded: Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<OpenNote> {
        let Loaded { file, recovered } = loaded;
        let mut trouble = None;
        let file = match file {
            Ok(file) => file,
            Err(_) if recovered.is_some() => {
                trouble = Some(Trouble::Orphaned);
                NoteFile::without_a_file(path).kept_by(&self.keeper)
            }
            Err(_) => return None,
        };
        let editor = cx.new(|cx| {
            let mut editor = Editor::note(file.text().clone(), window, cx);
            self.set_up(&mut editor, path, side, cx);
            if let Some(place) = self.state.place(path, side) {
                editor.restore_place(as_kept(place));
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
        let follows = self.follow(&editor, window, cx);
        Some(OpenNote {
            path: path.to_owned(),
            file: Arc::new(Mutex::new(file)),
            editor,
            twin: None,
            saved: 0,
            safe: 0,
            settled: 0,
            dirty_since: None,
            trouble,
            aside: None,
            autosave: None,
            retry: None,
            tries: 0,
            _follows: follows,
        })
    }

    /// The same note for the page beside it.
    fn make_twin(
        &mut self,
        note: &OpenNote,
        side: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Twin {
        let editor = cx.new(|cx| {
            let mut editor = Editor::beside(&note.editor, window, cx);
            self.set_up(&mut editor, &note.path, side, cx);
            if let Some(place) = self.state.place_on(&note.path, side) {
                editor.restore_place(as_kept(place));
            }
            editor
        });
        Editor::pair(&note.editor, &editor, cx);
        Twin {
            _follows: self.follow(&editor, window, cx),
            editor,
        }
    }

    fn drop_twin(&self, note: &mut OpenNote, cx: &mut Context<Self>) {
        let twin = note.twin.take().map(|twin| twin.editor);
        for editor in twin.iter().chain([&note.editor]) {
            editor.update(cx, |editor, _| editor.unpair());
        }
    }

    pub(super) fn set_up(
        &self,
        editor: &mut Editor,
        path: &Path,
        side: usize,
        cx: &mut Context<Editor>,
    ) {
        editor.set_placeholder("Start writing");
        editor.set_formatted(!self.state.open.is_markdown(side), cx);
        editor.set_quiet(self.quiet, cx);
        // Its pictures are beside it.
        let folder = path.parent().map(Path::to_owned);
        editor.set_folder(folder, self.root_of(path), cx);
        editor.set_around(self.around(path), cx);
    }

    fn follow(
        &self,
        editor: &Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        let edits = cx.subscribe_in(
            editor,
            window,
            |this, editor, event, window, cx| match event {
                EditorEvent::Edited => {
                    this.on_editor(editor, |this| {
                        this.show_all();
                        this.schedule_save(cx);
                    });
                    this.ask_for_link(editor, window, cx);
                }
                EditorEvent::Found | EditorEvent::Styled => cx.notify(),
                EditorEvent::Pictures(pictures) => {
                    this.take_pictures(pictures.clone(), editor, cx);
                }
                EditorEvent::Pointed(link) => {
                    this.link_pointed(editor, link.as_ref(), window, cx);
                }
                EditorEvent::Follow { link, beside } => {
                    this.follow_link(editor, link, *beside, false, window, cx);
                }
                EditorEvent::Scrolled => this.close_card(cx),
                EditorEvent::Reading if this.outline_shown() => cx.notify(),
                EditorEvent::Reading => {}
            },
        );
        // The keyboard may come to it without the mouse.
        let id = editor.entity_id();
        let turns = cx.on_focus(&editor.focus_handle(cx), window, move |this, window, cx| {
            let other = 1 - this.state.open.at();
            if this.editor_on(other).is_some_and(|it| it.entity_id() == id) {
                this.turn(other, window, cx);
            }
        });
        [edits, turns]
    }

    /// The tabs as they will be, once what is on its way is there.
    pub(super) fn tabs_soon(&self) -> Open {
        let opening = self.opening.as_ref();
        opening.map_or_else(
            || self.state.open.clone(),
            |opening| opening.step.from(&self.state.open),
        )
    }

    /// To the next tab of this page, or the one before.
    pub(super) fn step_tabs(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let mut open = self.tabs_soon();
        open.step(by);
        if let Some(next) = open.current() {
            self.open_at(next, Spot::There(open.at()), true, window, cx);
        }
    }

    /// The other page is the one to write on. The keyboard stays where it is.
    pub(super) fn turn(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut plan = self.state.open.clone();
        if side == plan.at() || !plan.turn(side) {
            return;
        }
        self.opening = None;
        self.set_pages(plan, Vec::new(), false, None, window, cx);
    }

    /// And the keyboard goes with it.
    pub(super) fn go_to_side(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.turn(side, window, cx);
        self.focus_note(window, cx);
    }

    /// Takes a note off the screen, once its words are safe.
    pub(super) fn let_go_of(&mut self, note: OpenNote, cx: &mut Context<Self>) {
        if note.dirty(cx) {
            // In the recovery folder, and not in the file.
            self.kept.push(note.path);
        }
    }

    /// Lets go of every note, for another folder.
    pub(super) fn close_all(&mut self, cx: &mut Context<Self>) {
        self.opening = None;
        self.keep_places(cx);
        for note in [self.note.take(), self.other.take()].into_iter().flatten() {
            self.let_go_of(note, cx);
        }
        self.state.open = Open::default();
        self.gone = None;
    }

    /// A note that isn't there any more goes with its tab, and what is left takes
    /// its place. False if nothing is.
    pub(super) fn drop_note(
        &mut self,
        path: &Path,
        to_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.note.take_if(|note| note.path == path);
        self.other.take_if(|note| note.path == path);
        let mut plan = self.state.open.clone();
        plan.close(path);
        if plan.is_empty() {
            self.state.open = plan;
            self.path_changed(window, cx);
            return false;
        }
        self.arrange(Step::Close(path.to_owned()), to_page, window, cx);
        true
    }

    // Keeping words safe.

    /// Saves a note until nothing in it is unsaved. Text that can't be saved
    /// goes to the recovery folder. If even that fails the answer is no, and the
    /// note has to stay.
    pub(super) async fn put_away(
        this: &WeakEntity<Self>,
        file: &Arc<Mutex<NoteFile>>,
        cx: &mut AsyncWindowContext,
    ) -> bool {
        let mut tried = false;
        loop {
            let saving = this.update(cx, |this, cx| {
                this.on_file(file, |this| {
                    let note = this.note.as_ref()?;
                    // Text the disk refused before gets one more chance.
                    let refused = matches!(note.trouble, Some(Trouble::Failed(_)));
                    let done = note.can_go(cx) && (tried || !refused);
                    if done { None } else { this.write_out(cx) }
                })
                .flatten()
            });
            match saving {
                Ok(Some(saved)) => {
                    if !saved.await.unwrap_or(false) {
                        return false;
                    }
                }
                Ok(None) => return true,
                Err(_) => return false,
            }
            tried = true;
        }
    }

    /// Puts every note away, then does something else with the window.
    pub(super) async fn when_put_away(
        this: &WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        let mut then = Some(then);
        while then.is_some() {
            let files = this.update(cx, |this, _| {
                let files = this.notes_shown().map(|note| note.file.clone());
                files.collect::<Vec<_>>()
            });
            let Ok(files) = files else { return };
            for file in &files {
                if !Self::put_away(this, file, cx).await {
                    return;
                }
            }
            let went = this.update_in(cx, |this, window, cx| {
                if this.notes_shown().all(|note| note.can_go(cx))
                    && let Some(then) = then.take()
                {
                    then(this, window, cx);
                }
            });
            if went.is_err() {
                return;
            }
        }
    }
}
