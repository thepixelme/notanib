//! Notes that start from a template, and the templates themselves. The daily
//! note is one of them: there is one a day, and it starts from the template
//! that is chosen for it.

use super::organise::is_inside;
use super::*;
use crate::dates;
use crate::finder::Kind;
use crate::sheets;
use notanib_core::capture;
use notanib_core::templates::{self, JOURNAL, is_for_templates};

/// Whether a note is one of those that were written, and not only one to start
/// others from. Those are in the folders, and out of the way everywhere else.
pub(super) fn is_listed(entry: &NoteEntry) -> bool {
    !is_for_templates(&entry.folder)
}

/// A note that was made or found, and where to start writing if it is new.
type Started = (PathBuf, Option<Range<usize>>);

impl Workspace {
    pub(super) fn is_template(&self, path: &Path) -> bool {
        let root = self.folder.as_deref();
        let inside = root.and_then(|root| path.strip_prefix(root).ok()?.parent());
        inside.is_some_and(|folder| is_for_templates(&folder.to_string_lossy()))
    }

    pub(super) fn open_today(
        &mut self,
        _: &OpenToday,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.folder.clone() else {
            return self.open_folder(&OpenFolder, window, cx);
        };
        let day = dates::file_name();
        // On screen already, even if its file is gone: then its words are here.
        if let Some(path) = self.today_on_screen(&day) {
            return self.open_note(&path, window, cx);
        }
        let (chosen, now) = (self.settings.daily_template.clone(), self.moment());
        let make = move || templates::open_day(&root, &day, &chosen, &now);
        self.start("Can't open today's note", make, window, cx);
    }

    /// The date and the time as the writer has chosen to have them.
    fn moment(&self) -> templates::Now {
        dates::now(self.settings.date_format)
    }

    /// The note for a day, if it is on screen.
    fn today_on_screen(&self, day: &str) -> Option<PathBuf> {
        let root = self.folder.as_deref()?;
        let is_it = |path: &&PathBuf| {
            let journal = path.parent().filter(|it| it.parent() == Some(root));
            let journal = journal.and_then(Path::file_name);
            journal.is_some_and(|it| it.eq_ignore_ascii_case(JOURNAL)) && store::title(path) == day
        };
        self.notes_shown()
            .map(|note| &note.path)
            .find(is_it)
            .cloned()
    }

    /// Adds a thought to today's note while that is open, where it can be
    /// undone and meets whatever isn't saved yet. False if it isn't open.
    pub(super) fn add_to_today(&mut self, words: &str, cx: &mut Context<Self>) -> Option<PathBuf> {
        let path = self.today_on_screen(&dates::file_name())?;
        let mut shown = self.notes_shown();
        let file = shown.find(|note| note.path == path)?.file.clone();
        drop(shown);
        let now = self.moment();
        self.on_file(&file, |this| {
            if let Some(note) = &this.note {
                note.editor.update(cx, |editor, cx| {
                    let added = capture::addition(editor.text(), words, &now);
                    editor.add_at_end(&added, cx);
                });
            }
            this.save(cx);
        });
        Some(path)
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
                        this.make_visible(&path, gap.is_some(), cx);
                        this.open_note(&path, window, cx);
                        if let Some(opening) = &mut this.opening {
                            opening.found = gap;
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
    fn make_visible(&mut self, path: &Path, new: bool, cx: &mut Context<Self>) {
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
            (View::Bookmarks, _) | (_, Shown::Tag(_)) if new => self.show_only(Shown::All, cx),
            (View::Timeline, Shown::Folder(shown)) if !is_inside(&folder, shown) => {
                self.show_only(Shown::All, cx);
            }
            (View::Timeline, Shown::Tag(_)) if self.place_in_list(path).is_none() => {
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
                let sheets = sheets.collect::<Vec<_>>();
                if sheets != this.sheets {
                    this.sheets = sheets;
                    this.tell_finder(cx);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn tell_finder(&self, cx: &mut Context<Self>) {
        if let Some(open) = &self.finder {
            let (sheets, daily) = (self.sheets.clone(), self.daily_sheet());
            open.finder
                .update(cx, |finder, cx| finder.set_sheets(sheets, daily, cx));
        }
    }

    fn text_on_screen(&self, path: Option<&Path>, cx: &App) -> Option<String> {
        let mut shown = self.notes_shown();
        let note = shown.find(|note| Some(note.path.as_path()) == path)?;
        Some(note.editor.read(cx).text().to_string())
    }

    /// Which of them the daily note starts from.
    pub(super) fn daily_sheet(&self) -> Option<usize> {
        let all: Vec<_> = self.sheets.iter().map(|it| it.template.clone()).collect();
        let daily = templates::daily(&all, &self.settings.daily_template)?;
        all.iter().position(|it| it == daily)
    }

    /// Has the daily note start from this one, by its key.
    pub(super) fn set_daily(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.change_settings(window, cx, |settings| {
            settings.daily_template = key.to_owned();
        });
    }

    /// Its key, if it is a file among the templates.
    fn key_of(&self, path: &Path) -> Option<String> {
        let folder = self.folder.as_deref()?;
        let inside = path.strip_prefix(folder).ok()?.parent()?;
        let mut inside = inside.components();
        inside.next();
        let folder = inside.as_path().to_string_lossy().into_owned();
        let template = Template {
            name: store::title(path),
            folder,
            path: None,
        };
        self.is_template(path).then(|| template.key())
    }

    pub(super) fn new_from_template(
        &mut self,
        _: &NewFromTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.folder.clone() else {
            return self.open_folder(&OpenFolder, window, cx);
        };
        self.read_sheets(cx);
        let day = dates::file_name();
        let started = self.today_on_screen(&day).is_some()
            || self.notes.iter().any(|entry| {
                entry.folder.eq_ignore_ascii_case(JOURNAL)
                    && entry.title == day
                    && entry.path.starts_with(&root)
            });
        let kind = Kind::Templates {
            all: self.sheets.clone(),
            daily: self.daily_sheet(),
            started,
        };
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

    pub(super) fn start_from(
        &mut self,
        template: &Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let daily = self.daily_sheet().map(|ix| &self.sheets[ix].template);
        if daily == Some(template) {
            // There is one note for a day, however it is asked for.
            return self.open_today(&OpenToday, window, cx);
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
            let (path, gap) = made.map_err(LoadError::Io)?;
            Ok((path, Some(gap)))
        };
        self.start("Can't start from this template", make, window, cx);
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
        let then = |this: &mut Self, path, window: &mut Window, cx: &mut Context<Self>| {
            this.name_next = true;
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
        let make = move || templates::copy(&root, &template, text);
        let then = move |this: &mut Self, path, window: &mut Window, cx: &mut Context<Self>| {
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

    /// A template is in the trash. Says so, and which one it was if the daily
    /// note started from it, for that has gone on to the next.
    pub(super) fn template_thrown(
        &mut self,
        was: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (String, Option<String>) {
        let name = store::title(was);
        let says = format!("{name} is in the Trash.");
        let key = self.key_of(was).unwrap_or_default();
        let daily = self.daily_sheet().map(|ix| self.sheets[ix].template.key());
        let was_daily = daily.is_some_and(|daily| daily.eq_ignore_ascii_case(&key));
        self.sheets.retain(|sheet| {
            let it = &sheet.template;
            it.path.as_deref() != Some(was) && !(it.path.is_none() && it.key() == key)
        });
        if !was_daily {
            return (says, None);
        }
        match self.sheets.first().map(|sheet| sheet.template.clone()) {
            Some(next) => {
                self.set_daily(&next.key(), window, cx);
                let says = format!("{says} Your daily note now starts with {}.", next.name);
                (says, Some(key))
            }
            None => (says, Some(key)),
        }
    }

    /// A file has another name or place. If the daily note starts from it, it
    /// still does.
    pub(super) fn template_renamed(
        &mut self,
        was: &Path,
        now: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((one, _)) = &mut self.before_template
            && one == was
        {
            *one = now.to_owned();
        }
        if !self.is_template(was) && !self.is_template(now) {
            return;
        }
        let daily = self.daily_sheet().map(|ix| self.sheets[ix].template.key());
        self.read_sheets(cx);
        let Some(before) = self.key_of(was) else {
            return;
        };
        if daily.is_some_and(|daily| daily.eq_ignore_ascii_case(&before))
            && let Some(key) = self.key_of(now)
        {
            self.set_daily(&key, window, cx);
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
