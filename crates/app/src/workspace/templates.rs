//! Today's entry in the journal, and notes that start from a template.

use super::organise::is_inside;
use super::*;
use crate::dates;
use crate::finder::{Kind, Template};
use notanib_core::capture;
use notanib_core::templates::{self, BUILT_IN, DAY, JOURNAL, is_for_templates};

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
        let make = move || templates::open_day(&root, &day, &dates::now());
        self.start("Can't open today's entry", make, window, cx);
    }

    /// The entry for a day, if it is on screen.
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

    /// Adds a thought to today's entry while that is open, where it can be
    /// undone and meets whatever isn't saved yet. False if it isn't open.
    pub(super) fn add_to_today(&mut self, words: &str, cx: &mut Context<Self>) -> Option<PathBuf> {
        let path = self.today_on_screen(&dates::file_name())?;
        let mut shown = self.notes_shown();
        let file = shown.find(|note| note.path == path)?.file.clone();
        drop(shown);
        self.on_file(&file, |this| {
            if let Some(note) = &this.note {
                note.editor.update(cx, |editor, cx| {
                    let added = capture::addition(editor.text(), words, &dates::now());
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

    /// The files, or ours until there are any.
    fn all_templates(&self) -> Vec<Template> {
        let files = self.notes.iter().filter(|entry| !is_listed(entry));
        let mut all: Vec<_> = files
            .map(|entry| Template {
                name: entry.title.clone(),
                folder: entry
                    .folder
                    .split_once('/')
                    .map_or("", |(_, inside)| inside)
                    .to_owned(),
                path: Some(entry.path.clone()),
            })
            .collect();
        if all.is_empty() {
            let ours = |(name, _): (&str, _)| Template {
                name: name.to_owned(),
                folder: String::new(),
                path: None,
            };
            all = BUILT_IN.map(ours).into();
        }
        all.sort_by_cached_key(|it| (it.folder.to_lowercase(), it.name.to_lowercase()));
        all
    }

    pub(super) fn new_from_template(
        &mut self,
        _: &NewFromTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_template(false, window, cx);
    }

    pub(super) fn edit_template(
        &mut self,
        _: &EditTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_template(true, window, cx);
    }

    fn pick_template(&mut self, change: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder.is_none() {
            return self.open_folder(&OpenFolder, window, cx);
        }
        let all = self.all_templates();
        self.open_finder(Kind::Templates { all, change }, window, cx);
    }

    pub(super) fn start_from(
        &mut self,
        template: &Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if template.folder.is_empty() && template.name.eq_ignore_ascii_case(DAY) {
            // There is one entry for a day, however it is asked for.
            return self.open_today(&OpenToday, window, cx);
        }
        let (Some(root), Some(mut folder)) = (self.folder.clone(), self.place_for_new(cx)) else {
            return;
        };
        if self.is_template(&folder.join("note")) {
            // A template was open. What starts from it isn't one.
            folder = root.clone();
        }
        let Template { name, path, .. } = template.clone();
        // Its file may be behind what is on screen.
        let open = self
            .notes_shown()
            .find(|note| Some(&note.path) == path.as_ref());
        let on_screen = open.map(|note| note.editor.read(cx).text().to_string());
        let make = move || {
            let text = match (on_screen, &path) {
                (Some(text), _) => text,
                (None, Some(path)) => store::load(path)?.text.to_string(),
                (None, None) => templates::read(&root, &name)?,
            };
            let made = templates::start(&folder, &name, &text, &dates::now());
            let (path, gap) = made.map_err(LoadError::Io)?;
            Ok((path, Some(gap)))
        };
        self.start("Can't start from this template", make, window, cx);
    }

    pub(super) fn change_template(
        &mut self,
        template: &Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let Template { name, path, .. } = template.clone();
        let make = move || {
            let path = match path {
                Some(path) => path,
                None => templates::to_change(&root, &name).map_err(LoadError::Io)?,
            };
            Ok((path, None))
        };
        self.start("Can't open this template", make, window, cx);
    }

    pub(super) fn save_as_template(
        &mut self,
        _: &SaveAsTemplate,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(root), Some(note)) = (self.folder.clone(), &self.note) else {
            return;
        };
        let name = store::title(&note.path);
        let text = note.editor.read(cx).text().to_string();
        let keep = cx.background_spawn(async move { templates::keep(&root, &name, &text) });
        cx.spawn(async move |this, cx| {
            let kept = keep.await;
            this.update(cx, |this, cx| {
                match kept {
                    Ok(path) => {
                        let name = store::title(&path);
                        this.say(format!("\u{201c}{name}\u{201d} is now a template."));
                        this.scan(cx);
                    }
                    Err(error) => {
                        this.say(format!("Can't save the template: {}", store::why(&error)));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
