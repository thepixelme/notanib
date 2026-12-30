use super::settings_tests::keys;
use super::sidebar_tests::come_to_rest;
use super::tests::Desk;
use super::under_tabs::SortBy;
use super::*;
use crate::config::{Dated, Sort, View};
use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px, size};
use std::fs;

impl Desk {
    /// A folder beside the first one, with one note in it that has its name.
    fn beside(&self, name: &str) -> PathBuf {
        let folder = self.dir.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        let note = format!("{}.md", folder.file_name().unwrap().display());
        fs::write(folder.join(note), "words").unwrap();
        folder
    }

    fn folders(&self, cx: &mut VisualTestContext) -> Vec<String> {
        self.workspace.read_with(cx, |this, _| {
            let all = this.state.folders.iter();
            let all = all.map(|it| it.strip_prefix(self.dir.path()).unwrap());
            all.map(|it| it.display().to_string()).collect()
        })
    }

    fn says(&self, cx: &mut VisualTestContext) -> String {
        self.workspace.read_with(cx, |this, _| {
            let says = this.message.as_ref().map(|(_, text)| text.to_string());
            says.unwrap_or_default()
        })
    }

    fn page(&self, cx: &mut VisualTestContext) -> Option<settings::Kind> {
        self.workspace
            .read_with(cx, |this, _| this.screen.as_ref().map(|it| it.kind))
    }

    fn new_notes_go_in(&self, cx: &mut VisualTestContext) -> Option<PathBuf> {
        self.workspace
            .read_with(cx, |this, _| this.state.folder.clone())
    }

    fn remove(&self, folder: &Path, cx: &mut VisualTestContext) {
        self.workspace.update_in(cx, |this, window, cx| {
            this.remove_folder(folder, window, cx)
        });
        come_to_rest(cx);
    }

    fn undo(&self, cx: &mut VisualTestContext) {
        self.workspace
            .update_in(cx, |this, window, cx| this.put_folder_back(window, cx));
        come_to_rest(cx);
    }
}

fn act(action: impl gpui::Action, cx: &mut VisualTestContext) {
    cx.dispatch_action(action);
    come_to_rest(cx);
}

/// Answers the system's window.
fn choose(folders: &[&Path], cx: &mut VisualTestContext) {
    assert!(cx.did_prompt_for_paths());
    let folders = folders.iter().map(|it| it.to_path_buf()).collect();
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && options.multiple && !options.files);
        Some(folders)
    });
    come_to_rest(cx);
}

fn cancel(cx: &mut VisualTestContext) {
    cx.simulate_path_prompt_response(|_| None);
    come_to_rest(cx);
}

fn add(folders: &[&Path], cx: &mut VisualTestContext) {
    act(OpenFolder, cx);
    choose(folders, cx);
}

#[gpui::test]
fn one_press_asks_for_a_folder(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let letters = desk.beside("Letters");
    act(OpenFolder, cx);
    assert!(cx.did_prompt_for_paths());
    assert_eq!(desk.page(cx), Some(settings::Kind::Folders));
    // Asking again while it asks doesn't open a second window.
    act(OpenFolder, cx);
    choose(&[&letters], cx);
    assert!(!cx.did_prompt_for_paths());
    assert_eq!(desk.folders(cx), ["notes", "Letters"]);
    assert_eq!(desk.says(cx), "Letters added.");
    // It stays there, to show the new one, with the keyboard on the button.
    assert_eq!(desk.page(cx), Some(settings::Kind::Folders));
    let on_add = desk
        .workspace
        .update_in(cx, |this, window, _| this.add_focus.is_focused(window));
    assert!(on_add);
    keys("space", cx);
    assert!(cx.did_prompt_for_paths());
    cancel(cx);
    assert_eq!(desk.page(cx), Some(settings::Kind::Folders));
    act(CloseSettings, cx);
    let kept = State::load(&desk.workspace.read_with(cx, |this, _| this.paths.clone()));
    assert_eq!(kept.folders.last(), Some(&letters));
}

#[gpui::test]
fn who_changes_their_mind_is_back_in_the_list(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.workspace
        .update(cx, |this, _| this.state.view = View::Folders);
    act(OpenFolder, cx);
    cancel(cx);
    assert_eq!(desk.page(cx), None);
    assert_eq!(desk.folders(cx), ["notes"]);
    assert_eq!(desk.says(cx), "");
}

#[gpui::test]
fn a_folder_is_added_once(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("Stories/a.md", "a")], cx);
    let (letters, recipes) = (desk.beside("Letters"), desk.beside("Recipes"));
    add(&[&letters, &recipes], cx);
    assert_eq!(desk.says(cx), "2 folders added.");
    add(&[&letters], cx);
    assert_eq!(desk.says(cx), "Letters is already here.");
    add(&[&desk.path("Stories")], cx);
    assert_eq!(desk.says(cx), "Stories is already here, inside notes.");
    let more = desk.beside("More");
    add(&[&letters, &more], cx);
    assert_eq!(desk.says(cx), "More added. Letters is already here.");
    let around = desk.dir.path().to_owned();
    add(&[&around], cx);
    assert!(desk.says(cx).starts_with("notes is inside "));
    assert_eq!(desk.folders(cx), ["notes", "Letters", "Recipes", "More"]);
}

#[gpui::test]
fn the_last_folder_can_go_and_come_back(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    let notes = desk.path("");
    let notes = notes.components().collect::<PathBuf>();
    desk.remove(&notes, cx);
    assert!(desk.folders(cx).is_empty());
    assert_eq!(desk.new_notes_go_in(cx), None);
    assert!(desk.says(cx).starts_with("notes is out of notanib."));
    assert_eq!(desk.read("a.md"), "a");
    desk.undo(cx);
    assert_eq!(desk.folders(cx), ["notes"]);
    assert_eq!(desk.new_notes_go_in(cx), Some(notes));
    assert_eq!(desk.text(cx), "a");
}

#[gpui::test]
fn what_is_written_is_safe_when_its_folder_goes(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    let letters = desk.beside("Letters");
    add(&[&letters], cx);
    act(CloseSettings, cx);
    desk.show("a.md", cx);
    cx.simulate_input("not saved yet");
    let notes: PathBuf = desk.path("").components().collect();
    desk.remove(&notes, cx);
    assert_eq!(desk.read("a.md"), "not saved yet");
    assert_eq!(desk.folders(cx), ["Letters"]);
    // New notes go in one that is left, and in the first again once it is back.
    assert_eq!(desk.new_notes_go_in(cx), Some(letters));
    desk.undo(cx);
    assert_eq!(desk.folders(cx), ["notes", "Letters"]);
    assert_eq!(desk.new_notes_go_in(cx), Some(notes));
    assert_eq!(desk.text(cx), "not saved yet");
}

#[gpui::test]
fn removing_goes_on_to_the_next(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let (letters, recipes) = (desk.beside("Letters"), desk.beside("Recipes"));
    add(&[&letters, &recipes], cx);
    // Past the menu, the first with its way to Finder, and that of the second.
    keys("tab tab tab tab tab space", cx);
    assert_eq!(desk.folders(cx), ["notes", "Recipes"]);
    keys("space", cx);
    assert_eq!(desk.folders(cx), ["notes"]);
    desk.undo(cx);
    assert_eq!(desk.folders(cx), ["notes", "Recipes"]);
}

#[gpui::test]
fn a_folder_that_is_away_keeps_its_place(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let drive = desk.beside("Drive");
    add(&[&drive], cx);
    act(CloseSettings, cx);
    desk.workspace.update(cx, |this, cx| {
        this.use_for_new(drive.clone(), cx);
        this.state.bookmarks.push(drive.join("Drive.md"));
    });
    let gone = desk.dir.path().join("elsewhere");
    fs::rename(&drive, &gone).unwrap();
    desk.look(cx);
    assert!(desk.workspace.read_with(cx, |this, _| this.is_away(&drive)));
    assert_eq!(desk.folders(cx), ["notes", "Drive"]);
    // Nothing is taken for deleted, and a new note goes where it can.
    let marks = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.state.bookmarks.clone())
    };
    assert_eq!(marks(cx), [drive.join("Drive.md")]);
    act(NewNote, cx);
    assert!(desk.path("Untitled.md").is_file());
    assert_eq!(
        desk.says(cx),
        "Drive can\u{2019}t be found, so this note is in notes."
    );
    assert_eq!(desk.new_notes_go_in(cx), Some(drive.clone()));

    fs::rename(&gone, &drive).unwrap();
    desk.look(cx);
    assert!(!desk.workspace.read_with(cx, |this, _| this.is_away(&drive)));
    assert_eq!(desk.says(cx), "Drive is back.");
    assert_eq!(marks(cx), [drive.join("Drive.md")]);
}

#[gpui::test]
fn a_folder_is_found_where_it_went(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let drive = desk.beside("Drive");
    add(&[&drive], cx);
    act(CloseSettings, cx);
    desk.workspace.update(cx, |this, _| {
        this.state.bookmarks.push(drive.join("Drive.md"))
    });
    let moved = desk.dir.path().join("Moved");
    let (was, now) = (drive.join("Drive.md"), moved.join("Drive.md"));
    // Words that couldn't be saved, and a version.
    let recovery = desk.workspace.read_with(cx, |this, _| {
        this.keeper.saved(&was, &"before".into(), &"after".into());
        this.paths.recovery.clone()
    });
    notanib_core::recovery::write(&recovery, &was, &"unsaved".into()).unwrap();
    fs::rename(&drive, &moved).unwrap();
    desk.look(cx);
    desk.workspace.update_in(cx, |this, window, cx| {
        this.find_folder(drive.clone(), window, cx);
    });
    let there = moved.clone();
    cx.simulate_path_prompt_response(|_| Some(vec![there]));
    come_to_rest(cx);
    assert_eq!(desk.folders(cx), ["notes", "Moved"]);
    let marks = desk
        .workspace
        .read_with(cx, |this, _| this.state.bookmarks.clone());
    assert_eq!(marks, [moved.join("Drive.md")]);
    let unsaved = notanib_core::recovery::read(&recovery, &now);
    assert_eq!(unsaved, Some("unsaved".into()));
    let kept = desk.workspace.read_with(cx, |this, _| {
        this.keeper.ask(move |history| history.of(&now).is_some())
    });
    assert!(kept.recv().unwrap());
}

#[gpui::test]
fn folders_with_one_name_say_where_they_are(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let other = desk.beside("Old/notes");
    add(&[&other], cx);
    let name = |folder: &Path, cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| (this.name_of(folder), this.in_words(folder)))
    };
    let (name, in_words) = name(&other, cx);
    assert!(name.starts_with("notes, ") && name.ends_with("Old"));
    assert_eq!(name.replacen(", ", " in ", 1), in_words);
}

#[gpui::test]
fn bookmarks_keep_the_order_they_are_put_in(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a"), ("b.md", "b"), ("c.md", "c")], cx);
    for name in ["c.md", "b.md", "a.md"] {
        desk.show(name, cx);
        act(ToggleBookmark, cx);
    }
    act(ShowBookmarks, cx);
    // A new one comes first.
    assert_eq!(desk.rows(cx), ["a", "b", "c"]);
    act(GoToList, cx);
    keys("alt-down", cx);
    assert_eq!(desk.rows(cx), ["b", "a", "c"]);
    keys("alt-down alt-down", cx);
    assert_eq!(desk.rows(cx), ["b", "c", "a"]);
    keys("alt-up", cx);
    assert_eq!(desk.rows(cx), ["b", "a", "c"]);
    act(SortBy::Bookmarks(Some(Sort::Name)), cx);
    assert_eq!(desk.rows(cx), ["a", "b", "c"]);
    // Only the writer's own order is changed by hand.
    keys("alt-down", cx);
    assert_eq!(desk.rows(cx), ["a", "b", "c"]);
    act(SortBy::Bookmarks(None), cx);
    assert_eq!(desk.rows(cx), ["b", "a", "c"]);
}

#[gpui::test]
fn the_timeline_is_sorted_as_asked(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("b.md", "b"), ("a.md", "a"), ("c.md", "c")], cx);
    let now = std::time::SystemTime::now();
    // b was changed last, then c, then a. They were made in the order c, a, b.
    desk.workspace.update(cx, |this, _| {
        for note in &mut this.notes {
            let (changed, made) = match note.title.as_str() {
                "a" => (30, 60),
                "b" => (10, 50),
                _ => (20, 70),
            };
            note.modified = now - Duration::from_secs(changed);
            note.created = now - Duration::from_secs(made);
        }
        this.notes
            .sort_by_key(|note| std::cmp::Reverse(note.modified));
        this.state.view = View::Timeline;
        this.relist();
    });
    assert_eq!(desk.rows(cx), ["b", "c", "a"]);
    act(SortBy::Timeline(Sort::Oldest), cx);
    assert_eq!(desk.rows(cx), ["a", "c", "b"]);
    act(SortBy::Date(Dated::Created), cx);
    assert_eq!(desk.rows(cx), ["c", "a", "b"]);
    act(SortBy::Timeline(Sort::Newest), cx);
    assert_eq!(desk.rows(cx), ["b", "a", "c"]);
    act(SortBy::Timeline(Sort::Name), cx);
    assert_eq!(desk.rows(cx), ["a", "b", "c"]);
    let state = State::load(&desk.workspace.read_with(cx, |this, _| this.paths.clone()));
    assert_eq!(state.timeline_sort, Sort::Name);
    assert_eq!(state.timeline_date, Dated::Created);
}

#[gpui::test]
fn everything_closes_and_opens_at_once(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("One/Two/a.md", "a"), ("b.md", "b")], cx);
    let letters = desk.beside("Letters");
    add(&[&letters], cx);
    act(CloseSettings, cx);
    act(ShowFolders, cx);
    act(ExpandFolders, cx);
    assert_eq!(desk.rows(cx).len(), 7);
    act(CollapseFolders, cx);
    assert_eq!(desk.rows(cx), ["notes", "Letters"]);
    let turned = desk
        .workspace
        .read_with(cx, |this, _| this.folders_turned());
    assert_eq!(turned, (false, true));
}

/// The first press there is, with the keyboard and with the mouse.
#[gpui::test]
fn the_first_folder_is_made_and_written_in(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let notes: PathBuf = desk.path("").components().collect();
    desk.remove(&notes, cx);
    let new = desk.dir.path().join("First");
    let suggested = new.clone();
    desk.workspace
        .update(cx, |this, _| this.paths.suggested = suggested);
    desk.workspace
        .update_in(cx, |this, window, cx| this.make_first_folder(window, cx));
    come_to_rest(cx);
    cx.simulate_input("Hello");
    desk.wait(cx);
    assert_eq!(
        fs::read_to_string(new.join("Untitled.md")).unwrap(),
        "Hello"
    );
    assert_eq!(desk.new_notes_go_in(cx), Some(new));
}

/// Whatever the size, the way to add one, the way back and the line under the
/// tabs can be pressed without scrolling.
#[gpui::test]
fn nothing_is_out_of_reach_in_the_smallest_window(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let many: Vec<PathBuf> = (0..12).map(|ix| desk.beside(&format!("F{ix}"))).collect();
    let many: Vec<&Path> = many.iter().map(PathBuf::as_path).collect();
    add(&many, cx);
    cx.simulate_resize(size(px(420.), px(320.)));
    come_to_rest(cx);
    cx.simulate_click(point(px(350.), px(167.)), Modifiers::default());
    come_to_rest(cx);
    assert!(cx.did_prompt_for_paths());
    cancel(cx);
    assert_eq!(desk.page(cx), Some(settings::Kind::Folders));
    act(CloseSettings, cx);
    let shown = desk.workspace.read_with(cx, |this, _| this.list_shown());
    if !shown {
        act(ToggleSidebar, cx);
    }
    act(ShowFolders, cx);
    let spot = desk
        .workspace
        .read_with(cx, |this, _| this.under_line_button().unwrap());
    assert!(spot.y < px(260.));
}
