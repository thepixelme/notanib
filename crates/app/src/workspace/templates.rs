//! Notes that start from a template, and the templates themselves.

use super::organise::is_inside;
use super::*;
use crate::dates;
use crate::finder::Kind;
use crate::sheets;
use notanib_core::templates::{self, is_for_templates};

/// Whether a note is one of those that were written, and not only one to start
/// others from. Those are in the folders, and out of the way everywhere else.
pub(super) fn is_listed(entry: &NoteEntry) -> bool {
    !is_for_templates(&entry.folder)
}

/// A note that was made, and where to start writing.
type Started = (PathBuf, Range<usize>);

impl Workspace {
    pub(super) fn is_template(&self, path: &Path) -> bool {
        let root = self.folder.as_deref();
        let inside = root.and_then(|root| path.strip_prefix(root).ok()?.parent());
        inside.is_some_and(|folder| is_for_templates(&folder.to_string_lossy()))
    }

    /// The date and the time as the writer has chosen to have them.
    pub(super) fn moment(&self) -> templates::Now {
        dates::now(self.settings.date_format)
    }

    /// Makes a note away from the window's thread, then opens it.
    fn start(
        &mut self,
        trouble: &'static str,
        make: impl FnOnce() -> Result<Started, LoadError> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let make = cx.background_spawn(async move { make() });
        cx.spawn_in(window, async move |this, cx| {
            let made = make.await;
            this.update_in(cx, |this, window, cx| {
                match made {
                    Ok((path, gap)) => {
                        this.make_visible(&path, cx);
                        this.open_note(&path, window, cx);
                        if let Some(opening) = &mut this.opening {
                            opening.found = Some(gap);
                        }
                        this.scan(cx);
                    }
                    Err(error) => this.say(format!("{trouble}: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Lets the list show a note that may not be in it yet.
    fn make_visible(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.drop_search(cx).is_some() {
            self.relist();
        }
        let root = self.folder.as_deref();
        let folder = root.and_then(|root| path.strip_prefix(root).ok()?.parent());
        let Some(folder) = folder.map(|folder| folder.to_string_lossy().into_owned()) else {
            return;
        };
        match (self.state.view, &self.state.shown) {
            (View::Folders, _) => {
                self.open_folders_to(&folder);
                self.relist();
            }
            // It has no bookmark or tag yet.
            (View::Bookmarks, _) | (_, Shown::Tag(_)) => self.show_only(Shown::All, cx),
            (View::Timeline, Shown::Folder(shown)) if !is_inside(&folder, shown) => {
                self.show_only(Shown::All, cx);
            }
            _ => {}
        }
    }

    // What there is to start from.

    /// Reads what the templates say, for the sheets that show them.
    pub(super) fn read_sheets(&mut self, cx: &mut Context<Self>) {
        let all = templates::among(self.notes.iter(), self.has_templates);
        // What is on screen may be ahead of its file.
        let all = all.into_iter().map(|template| {
            let text = self.text_on_screen(template.path.as_deref(), cx);
            (template, text)
        });
        let all = all.collect::<Vec<_>>();
        let read = cx.background_spawn(async move {
            let read = all.into_iter().map(|(template, text)| {
                let text = text.map_or_else(|| template.text(), Ok);
                let read = sheets::read(&text.unwrap_or_default());
                (template, read)
            });
            read.collect::<Vec<_>>()
        });
        self.reading_sheets = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                let sheets = read.into_iter().map(|(it, read)| Sheet::new(it, read));
                let mut sheets = sheets.collect::<Vec<_>>();
                this.put_in_order(&mut sheets);
                if sheets != this.sheets {
                    this.sheets = sheets;
                    this.tell_finder(cx);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(super) fn tell_finder(&self, cx: &mut Context<Self>) {
        if let Some(open) = &self.finder {
            let sheets = self.sheets.clone();
            open.finder
                .update(cx, |finder, cx| finder.set_sheets(sheets, cx));
        }
    }

    pub(super) fn text_on_screen(&self, path: Option<&Path>, cx: &App) -> Option<String> {
        let mut shown = self.notes_shown();
        let note = shown.find(|note| Some(note.path.as_path()) == path)?;
        Some(note.editor.read(cx).text().to_string())
    }

    pub(super) fn new_from_template(
        &mut self,
        _: &NewFromTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.folder.is_none() {
            return self.open_folder(&OpenFolder, window, cx);
        }
        self.read_sheets(cx);
        let kind = Kind::Templates(self.sheets.clone());
        self.open_finder(kind, window, cx);
    }

    /// Shows the templates where they are managed.
    pub(super) fn edit_template(
        &mut self,
        _: &EditTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_sheets(cx);
        if self.screen.is_some() {
            self.show_kind(settings::Kind::Templates, window, cx);
        } else {
            self.open_screen(settings::Kind::Templates, window, cx);
        }
    }

    /// Fills the note that is open if there is nothing in it, and otherwise
    /// starts another.
    pub(super) fn start_from(
        &mut self,
        template: &Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let here = self.opening.is_none() && !self.picked;
        if here && self.is_empty_note(self.state.open.at(), cx) {
            return self.fill_from(template, window, cx);
        }
        let (Some(root), Some(mut folder)) = (self.folder.clone(), self.place_for_new(cx)) else {
            return;
        };
        if self.is_template(&folder.join("note")) {
            // A template was open. What starts from it isn't one.
            folder = root;
        }
        // Its file may be behind what is on screen.
        let on_screen = self.text_on_screen(template.path.as_deref(), cx);
        let (template, now) = (template.clone(), self.moment());
        let make = move || {
            let text = on_screen.map_or_else(|| template.text(), Ok)?;
            let made = templates::start(&folder, &template.name, &text, &now);
            made.map_err(LoadError::Io)
        };
        self.start("Can't start from this template", make, window, cx);
    }

    fn is_empty_note(&self, side: usize, cx: &App) -> bool {
        self.note_on(side).is_some_and(|note| {
            note.trouble.is_none()
                && !self.is_template(&note.path)
                && note.editor.read(cx).text().byte_len() == 0
        })
    }

    /// Puts what a template says in the empty note that is open. One that has
    /// anything in it is never touched.
    fn fill_from(&mut self, template: &Template, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_note(window, cx);
        let on_screen = self.text_on_screen(template.path.as_deref(), cx);
        let Some(note) = &self.note else { return };
        let (editor, template) = (note.editor.clone(), template.clone());
        let read = cx.background_spawn(async move {
            let text = on_screen.map_or_else(|| template.text(), Ok);
            (template.name, text)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (name, text) = read.await;
            this.update_in(cx, |this, window, cx| {
                let side = this.state.open.at();
                let same = this.note.as_ref().is_some_and(|note| note.editor == editor);
                if !same || !this.is_empty_note(side, cx) {
                    return;
                }
                match text {
                    Ok(text) => this.fill(&name, &text, window, cx),
                    Err(error) => this.say(format!("Can't start from this template: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn fill(&mut self, name: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let (path, editor) = (note.path.clone(), note.editor.clone());
        // Without a name of its own it gets the one it would have had.
        let title = store::title(&path);
        let named = store::is_unnamed(&title).then(|| self.free_title(&path, name));
        let title = named.as_ref().unwrap_or(&title);
        let text = templates::fill(text, title, &self.moment());
        editor.update(cx, |editor, cx| {
            editor.begin_with(&text, templates::first_gap(&text), cx);
        });
        if let Some(title) = named {
            self.change_place(path, Change::Title(title), window, cx);
        }
    }

    /// This title, or the next one that no other note in the folder has.
    fn free_title(&self, path: &Path, name: &str) -> String {
        let folder = path.parent();
        let taken = |title: &str| {
            let beside = self.notes.iter().filter(|it| it.path.parent() == folder);
            let mut titles = beside.map(|it| it.title.to_lowercase());
            titles.any(|it| it == title.to_lowercase())
        };
        let more = (2..).map(|number| format!("{name} {number}"));
        let mut all = std::iter::once(name.to_owned()).chain(more);
        all.find(|title| !taken(title)).unwrap_or_default()
    }

    // Managing them.

    /// Does something about a template, or makes one, away from the window's
    /// thread. One of ours becomes a file first.
    fn with_template(
        &mut self,
        trouble: &'static str,
        make: impl FnOnce() -> Result<PathBuf, LoadError> + Send + 'static,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let make = cx.background_spawn(async move { make() });
        cx.spawn_in(window, async move |this, cx| {
            let made = make.await;
            this.update_in(cx, |this, window, cx| {
                match made {
                    Ok(path) => then(this, path, window, cx),
                    Err(error) => this.say(format!("{trouble}: {error}")),
                }
                this.scan(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Where its file is, which is made if it is one of ours.
    fn file_of(
        &self,
        template: &Template,
    ) -> Option<impl FnOnce() -> Result<PathBuf, LoadError> + Send + 'static> {
        let root = self.folder.clone()?;
        let Template { name, path, .. } = template.clone();
        Some(move || match path {
            Some(path) => Ok(path),
            None => templates::to_change(&root, &name).map_err(LoadError::Io),
        })
    }

    pub(super) fn change_template(
        &mut self,
        template: &Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(make) = self.file_of(template) {
            let then = Self::go_to_template;
            self.with_template("Can't open this template", make, then, window, cx);
        }
    }

    /// Puts it on the page to be written in. The note that was there comes back
    /// when that is done.
    fn go_to_template(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.current().map(Path::to_owned);
        let before = match self.before_template.take() {
            // From one template to another, as with a copy.
            Some((one, before)) if now.as_ref() == Some(&one) => before,
            _ => now.filter(|now| *now != path),
        };
        self.before_template = Some((path.clone(), before));
        if self.screen.is_some() {
            self.close_settings(&CloseSettings, window, cx);
        }
        self.open_note(&path, window, cx);
    }

    pub(super) fn new_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return self.open_folder(&OpenFolder, window, cx);
        };
        let make = move || templates::keep(&root, "New template", "").map_err(LoadError::Io);
        let then = |this: &mut Self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>| {
            this.name_next = true;
            this.place_template(&path, None);
            this.go_to_template(path, window, cx);
        };
        self.with_template("Can't make a template", make, then, window, cx);
    }

    /// Makes another like it. `open` it with its name to be typed, or leave it
    /// among the others.
    pub(super) fn copy_template(
        &mut self,
        template: &Template,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let text = self.text_on_screen(template.path.as_deref(), cx);
        let template = template.clone();
        let original = template.key();
        let make = move || templates::copy(&root, &template, text);
        let then =
            move |this: &mut Self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>| {
                this.place_template(&path, Some(&original));
                if open {
                    this.name_next = true;
                    this.go_to_template(path, window, cx);
                }
            };
        self.with_template("Can't copy the template", make, then, window, cx);
    }

    pub(super) fn throw_template(
        &mut self,
        template: &Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(make) = self.file_of(template) {
            let then =
                |this: &mut Self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>| {
                    this.throw(&path, window, cx);
                };
            self.with_template("Can't delete this template", make, then, window, cx);
        }
    }

    /// A template is in the trash. Says so.
    pub(super) fn template_thrown(&mut self, was: &Path) -> String {
        let name = store::title(was);
        self.sheets.retain(|sheet| match &sheet.template.path {
            Some(path) => path != was,
            // One of ours, which became a file only to go.
            None => sheet.template.name != name,
        });
        // What is being read may still have it. The next look at the folder reads
        // them all again.
        self.reading_sheets = None;
        format!("{name} is in the Trash.")
    }

    /// A file has another name or place.
    pub(super) fn template_renamed(&mut self, was: &Path, now: &Path, cx: &mut Context<Self>) {
        if let Some((one, _)) = &mut self.before_template
            && one == was
        {
            *one = now.to_owned();
        }
        self.follow_template(was, now);
        if self.is_template(was) || self.is_template(now) {
            self.read_sheets(cx);
        }
    }

    pub(super) fn save_as_template(
        &mut self,
        _: &SaveAsTemplate,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.note.as_ref().map(|note| note.path.clone()) {
            self.save_note_as_template(path, cx);
        }
    }

    pub(super) fn save_note_as_template(&mut self, note: PathBuf, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let on_screen = self.text_on_screen(Some(&note), cx);
        let keep = cx.background_spawn(async move {
            let text = match on_screen {
                Some(text) => text,
                None => store::load(&note)?.text.to_string(),
            };
            templates::keep(&root, &store::title(&note), &text).map_err(LoadError::Io)
        });
        cx.spawn(async move |this, cx| {
            let kept = keep.await;
            this.update(cx, |this, cx| {
                match kept {
                    Ok(path) => {
                        this.place_template(&path, None);
                        let name = store::title(&path);
                        let says = format!("\u{201c}{name}\u{201d} is now a template.");
                        this.message = Some((About::Template, says.into()));
                        this.made = Some(path);
                        this.offer_for_a_while(About::Template, cx);
                        this.scan(cx);
                    }
                    Err(error) => this.say(format!("Can't save the template: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Opens the template that was just made of a note.
    pub(super) fn open_made(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.over(About::Template);
        if let Some(path) = self.made.take() {
            self.go_to_template(path, window, cx);
        }
        cx.notify();
    }
}
