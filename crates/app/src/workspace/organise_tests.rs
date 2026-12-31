use super::tests::Desk;
use super::*;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

impl Desk {
    /// Waits for the notes to be read and the finder to catch up.
    fn read_all(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }

    fn press(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(&crate::keys::here(keys));
        cx.run_until_parked();
    }

    fn open_name(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.workspace.read_with(cx, |this, _| {
            let path = &this.note.as_ref()?.path;
            let root = this.state.folder.as_ref()?;
            Some(store::with_slashes(path.strip_prefix(root).ok()?))
        })
    }

    fn selected(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.workspace.read_with(cx, |this, cx| {
            this.note.as_ref()?.editor.read(cx).selected_words()
        })
    }

    fn listed(&self, cx: &mut VisualTestContext) -> Vec<String> {
        self.workspace.read_with(cx, |this, _| {
            let titles = this.listed.iter().map(|ix| this.notes[*ix].title.clone());
            let mut titles: Vec<_> = titles.collect();
            titles.sort();
            titles
        })
    }

    fn message(&self, cx: &mut VisualTestContext) -> String {
        self.workspace.read_with(cx, |this, _| {
            this.message
                .as_ref()
                .map(|(_, text)| text.to_string())
                .unwrap_or_default()
        })
    }

    fn page_has_the_keyboard(&self, cx: &mut VisualTestContext) -> bool {
        self.workspace.update_in(cx, |this, window, cx| {
            let note = this.note.as_ref().unwrap();
            note.editor.focus_handle(cx).is_focused(window)
        })
    }
}

#[gpui::test]
async fn a_remembered_phrase_opens_its_note_there(cx: &mut TestAppContext) {
    let long = format!(
        "{}\nMột chiếc *thuyền* giấy\n{}",
        "x\n".repeat(200),
        "y\n".repeat(99)
    );
    let (desk, cx) = Desk::open(&[("a.md", "first"), ("b.md", &long)], cx);
    desk.show("a.md", cx);
    // Faster than the notes are read, and with Return right behind.
    cx.simulate_keystrokes(&crate::keys::here("cmd-shift-f"));
    cx.simulate_input("thuyen giay");
    cx.simulate_keystrokes("enter");
    Desk::read_all(cx);
    assert_eq!(desk.open_name(cx).unwrap(), "b.md");
    assert_eq!(desk.selected(cx).unwrap(), "thuyền* giấy");
    assert!(desk.page_has_the_keyboard(cx));
    let line = desk.workspace.read_with(cx, |this, cx| {
        this.note.as_ref().unwrap().editor.read(cx).place().1.line
    });
    assert!((150..=201).contains(&line), "{line}");
}

#[gpui::test]
async fn searching_goes_to_a_note_or_back_to_the_words(cx: &mut TestAppContext) {
    let files = [("a.md", "one two"), ("b.md", "two"), ("c.md", "two, too")];
    let (desk, cx) = Desk::open(&files, cx);
    Desk::read_all(cx);
    desk.show("a.md", cx);
    Desk::press("cmd-right left left", cx);
    let at = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, cx| {
            let note = this.note.as_ref().unwrap();
            kept(&note.path, &note.editor, cx).head
        })
    };
    assert_eq!(at(cx), 5);
    let shown = |cx: &mut VisualTestContext| {
        let shown = |this: &Workspace, _: &App| (this.list_shown(), this.search.is_some());
        desk.workspace.read_with(cx, shown)
    };
    for list in [true, false] {
        // The arrows only look. Escape goes back to the very place.
        Desk::press("cmd-p", cx);
        assert_eq!(shown(cx), (true, true));
        cx.simulate_input("two");
        Desk::read_all(cx);
        Desk::press("down down", cx);
        let other = desk.open_name(cx).unwrap();
        Desk::press("up", cx);
        assert_ne!(desk.open_name(cx).unwrap(), other);
        Desk::press("down escape", cx);
        assert_eq!(desk.open_name(cx).unwrap(), "a.md");
        assert_eq!((at(cx), shown(cx)), (5, (list, false)));
        // Pressed again it is the same field, and Return with nothing in it
        // leaves it.
        Desk::press("cmd-p cmd-shift-f cmd-p enter", cx);
        assert_eq!((at(cx), shown(cx)), (5, (list, false)));
        if list {
            Desk::press("cmd-\\", cx);
        }
    }
    // Return goes to the note, and a list that was away goes again.
    Desk::press("cmd-p", cx);
    cx.simulate_input("too");
    Desk::press("enter", cx);
    Desk::read_all(cx);
    assert_eq!(desk.open_name(cx).unwrap(), "c.md");
    assert_eq!(shown(cx), (false, false));
    assert_eq!(desk.selected(cx).unwrap(), "too");
    cx.simulate_input("also");
    assert_eq!(desk.text(cx), "two, also");
}

#[gpui::test]
async fn unsaved_words_are_found(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "")], cx);
    desk.show("a.md", cx);
    Desk::read_all(cx);
    cx.simulate_input("just written");
    Desk::press("cmd-p", cx);
    cx.simulate_input("written");
    Desk::press("enter", cx);
    assert_eq!(desk.open_name(cx).unwrap(), "a.md");
    assert_eq!(desk.selected(cx).unwrap(), "written");
}

#[gpui::test]
async fn finds_in_a_note(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "đẹp one dep two Đẹp"), ("b.md", "dep")], cx);
    desk.show("a.md", cx);
    Desk::press("cmd-f", cx);
    cx.simulate_input("dep");
    let count = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, cx| {
            this.note.as_ref().unwrap().editor.read(cx).found()
        })
    };
    assert_eq!(count(cx), Some((1, 3)));
    Desk::press("enter", cx);
    assert_eq!(desk.selected(cx).unwrap(), "dep");
    Desk::press("shift-enter shift-enter", cx);
    assert_eq!(count(cx), Some((3, 3)));
    cx.dispatch_action(FindNext);
    cx.run_until_parked();
    assert_eq!(count(cx), Some((1, 3)));
    // Back to the page with the words selected, where typing replaces them.
    Desk::press("escape", cx);
    assert_eq!(count(cx), None);
    cx.simulate_input("x");
    assert_eq!(desk.text(cx), "x one dep two Đẹp");
    // Without the bar the shortcut goes on, and marks follow what is written.
    cx.dispatch_action(FindNext);
    cx.run_until_parked();
    assert_eq!(count(cx), Some((1, 2)));
    cx.simulate_input("dep dep");
    assert_eq!(count(cx).unwrap().1, 3);
    // And they go along to the next note.
    desk.show("b.md", cx);
    assert_eq!(count(cx).unwrap().1, 1);
    Desk::press("escape", cx);
    assert_eq!(count(cx), None);
}

#[gpui::test]
async fn replaces_in_a_note(cx: &mut TestAppContext) {
    let text = "Garden, a garden and gardens";
    let (desk, cx) = Desk::open(&[("a.md", text), ("b.md", "none")], cx);
    desk.show("a.md", cx);
    let says = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, cx| this.find_line(cx).unwrap().says.to_string())
    };
    // Nothing to look for yet, so the keyboard is in the first field.
    Desk::press("cmd-alt-f", cx);
    cx.simulate_input("garden");
    assert_eq!(says(cx), "1 of 3");
    // With words to look for it goes to the second.
    Desk::press("cmd-alt-f", cx);
    cx.simulate_input("orchard");
    Desk::press("enter", cx);
    assert_eq!(desk.text(cx), "Orchard, a garden and gardens");
    assert_eq!(says(cx), "1 of 2");
    Desk::press("cmd-enter", cx);
    assert_eq!(desk.text(cx), "Orchard, a orchard and orchards");
    assert_eq!(says(cx), "2 replaced");
    // From the bar the same keys take back all of them, and then the first.
    Desk::press("cmd-z", cx);
    assert_eq!(desk.text(cx), "Orchard, a garden and gardens");
    assert!(
        says(cx).ends_with("2") || says(cx) == "2 places",
        "{}",
        says(cx)
    );
    Desk::press("cmd-z", cx);
    assert_eq!(desk.text(cx), text);
    // After that they are about the field again.
    Desk::press("cmd-z", cx);
    assert_eq!(desk.text(cx), text);
    // In the first field Return only goes on.
    Desk::press("cmd-f enter enter", cx);
    assert_eq!(desk.text(cx), text);
    Desk::press("escape", cx);
    assert!(desk.page_has_the_keyboard(cx));
    // Only the bar for finding, until it is asked for the other row.
    Desk::press("cmd-f", cx);
    let replacing = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.find_bar.as_ref().unwrap().replacing)
    };
    assert!(!replacing(cx));
    // Nothing found, nothing replaced.
    desk.show("b.md", cx);
    Desk::press("cmd-alt-f cmd-enter enter", cx);
    assert!(replacing(cx));
    assert_eq!(desk.text(cx), "none");
    assert_eq!(says(cx), "Not found");
}

#[gpui::test]
async fn comes_back_to_the_same_place(cx: &mut TestAppContext) {
    let long = "line\n".repeat(300);
    let (desk, cx) = Desk::open(&[("a.md", &long), ("b.md", &long)], cx);
    let place = |desk: &Desk, cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, cx| {
            this.note.as_ref().unwrap().editor.read(cx).place()
        })
    };
    desk.show("b.md", cx);
    Desk::press("cmd-down up up", cx);
    let in_b = place(&desk, cx);
    desk.show("a.md", cx);
    Desk::press("cmd-down up up up up", cx);
    let in_a = place(&desk, cx);
    assert!(in_a.1.line > 200 && in_a != in_b);
    desk.workspace
        .update_in(cx, |this, window, cx| assert!(this.closing(window, cx)));
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(desk.open_name(cx).unwrap(), "a.md");
    assert_eq!(place(&desk, cx), in_a);
    desk.show("b.md", cx);
    assert_eq!(place(&desk, cx), in_b);
}

#[gpui::test]
async fn moves_a_note_with_everything_it_holds(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "old"), ("b.md", "")], cx);
    desk.show("a.md", cx);
    Desk::press("cmd-down", cx);
    cx.simulate_input(" new");
    // To a folder that isn't there yet, before the words were saved.
    Desk::press("cmd-shift-m", cx);
    cx.simulate_input("work/ideas");
    Desk::press("enter", cx);
    desk.wait(cx);
    assert_eq!(desk.open_name(cx).unwrap(), "work/ideas/a.md");
    assert_eq!(desk.read("work/ideas/a.md"), "old new");
    assert!(!desk.path("a.md").exists());
    cx.simulate_input("er");
    desk.wait(cx);
    assert_eq!(desk.read("work/ideas/a.md"), "old newer");
    // It never takes the place of another note.
    fs::write(desk.path("a.md"), "another").unwrap();
    Desk::press("cmd-shift-m", cx);
    cx.simulate_input("top");
    Desk::press("enter", cx);
    assert_eq!(desk.open_name(cx).unwrap(), "work/ideas/a.md");
    assert!(
        desk.message(cx).contains("same name"),
        "{}",
        desk.message(cx)
    );
    assert_eq!(desk.read("a.md"), "another");
}

#[gpui::test]
async fn the_list_shows_a_folder_or_a_tag(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "#nhật-ký words"), ("b.md", "plain")], cx);
    fs::create_dir_all(desk.path("work/deep")).unwrap();
    fs::write(desk.path("work/c.md"), "").unwrap();
    fs::write(desk.path("work/deep/d.md"), "").unwrap();
    fs::create_dir_all(desk.path("workshop")).unwrap();
    fs::write(desk.path("workshop/e.md"), "").unwrap();
    desk.look(cx);
    Desk::read_all(cx);
    assert_eq!(desk.listed(cx).len(), 5);
    Desk::press("cmd-shift-o", cx);
    cx.simulate_input("work");
    Desk::press("enter", cx);
    assert_eq!(desk.listed(cx), ["c", "d"]);
    // A new note goes where the writer is looking.
    Desk::press("cmd-n", cx);
    assert_eq!(desk.open_name(cx).unwrap(), "work/Untitled.md");
    Desk::press("cmd-shift-o", cx);
    cx.simulate_input("nhat ky");
    Desk::press("enter", cx);
    assert_eq!(desk.listed(cx), ["a"]);
    // Opening what isn't in the list brings the whole list back, once the
    // search is over.
    Desk::press("cmd-p", cx);
    cx.simulate_input("plain");
    Desk::press("enter", cx);
    assert_eq!(desk.open_name(cx).unwrap(), "b.md");
    Desk::press("cmd-p escape", cx);
    assert_eq!(desk.listed(cx).len(), 6);
    // So does the last note leaving the folder.
    Desk::press("cmd-shift-o", cx);
    cx.simulate_input("workshop");
    Desk::press("enter", cx);
    assert_eq!(desk.listed(cx), ["e"]);
    fs::rename(desk.path("workshop/e.md"), desk.path("e.md")).unwrap();
    desk.look(cx);
    Desk::read_all(cx);
    assert_eq!(desk.listed(cx).len(), 6);
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn a_note_goes_to_the_trash_and_comes_back(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("notanib test a.md", "old"), ("b.md", "b")], cx);
    desk.show("notanib test a.md", cx);
    Desk::press("cmd-down", cx);
    cx.simulate_input(" new");
    cx.dispatch_action(TrashNote);
    cx.run_until_parked();
    assert!(!desk.path("notanib test a.md").exists());
    assert_eq!(desk.open_name(cx).unwrap(), "b.md");
    assert!(desk.message(cx).contains(crate::commands::BIN));
    cx.dispatch_action(PutBack);
    cx.run_until_parked();
    assert_eq!(desk.open_name(cx).unwrap(), "notanib test a.md");
    // With the last words written before it went.
    assert_eq!(desk.read("notanib test a.md"), "old new");
    // And with its versions.
    let kept = desk.workspace.read_with(cx, |this, _| {
        this.keeper.ask(|history| history.all().to_vec())
    });
    let kept = kept.recv().unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].state, notanib_core::history::State::Here);
}

#[gpui::test]
async fn a_note_in_trouble_is_not_thrown_away(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "old")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("mine ");
    fs::write(desk.path("a.md"), "theirs").unwrap();
    cx.dispatch_action(TrashNote);
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "theirs");
    assert_eq!(desk.text(cx), "mine old");
    assert_eq!(desk.trouble(cx).unwrap(), "Changed");
}

#[gpui::test]
async fn the_note_being_written_keeps_its_place(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", ""), ("c.md", "")], cx);
    let day = Duration::from_secs(86400);
    for (days, name) in [(1, "a.md"), (2, "b.md"), (3, "c.md")] {
        let file = fs::File::options().write(true).open(desk.path(name));
        file.unwrap()
            .set_modified(SystemTime::now() - day * days)
            .unwrap();
    }
    desk.look(cx);
    let at = |name: &str, cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.place_in_list(&desk.path(name)))
    };
    desk.show("c.md", cx);
    cx.simulate_input("words");
    desk.wait(cx);
    desk.look(cx);
    assert_eq!(desk.read("c.md"), "words");
    assert_eq!(at("c.md", cx), Some(2));
    // Left, it is the newest.
    Desk::press("cmd-alt-up", cx);
    assert_eq!(desk.open_name(cx).unwrap(), "b.md");
    assert_eq!(at("c.md", cx), Some(0));
}

#[gpui::test]
async fn the_list_goes_to_its_ends(cx: &mut TestAppContext) {
    let names: Vec<String> = (10..40).map(|n| format!("{n}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "")).collect();
    let (desk, cx) = Desk::open(&files, cx);
    let at = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.place_in_list(this.current().unwrap()))
    };
    Desk::press("cmd-1 end", cx);
    assert_eq!(at(cx), Some(29));
    Desk::press("pageup", cx);
    assert_eq!(at(cx), Some(19));
    Desk::press("home", cx);
    assert_eq!(at(cx), Some(0));
}

#[gpui::test]
fn a_folder_counts_the_notes_of_those_in_it(cx: &mut TestAppContext) {
    let notes = [("a.md", "#tag"), ("Work/b.md", ""), ("Work/Deep/c.md", "")];
    let more = [("Work/Deep/d.md", ""), ("Workshop/e.md", "")];
    let all: Vec<_> = notes.into_iter().chain(more).collect();
    let (desk, cx) = Desk::open(&all, cx);
    cx.run_until_parked();
    let places = desk
        .workspace
        .read_with(cx, |this, _| this.places_to_show());
    let count = |place: Shown| places.iter().find(|it| it.0 == place).map(|it| it.2);
    assert_eq!(count(Shown::All), Some(5));
    for (folder, notes) in [("Work", 3), ("Work/Deep", 2), ("Workshop", 1)] {
        assert_eq!(count(Shown::Folder(desk.path(folder))), Some(notes));
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn words_written_while_a_note_goes_to_the_trash_stay(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "old"), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    let editor = desk
        .workspace
        .read_with(cx, |this, _| this.note.as_ref().unwrap().editor.clone());
    let throw = |this: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        this.throw(&desk.path("a.md"), window, cx);
    };
    desk.workspace.update_in(cx, throw);
    // It is in the trash, and the window doesn't know yet.
    while desk.path("a.md").exists() {
        assert!(cx.executor().tick());
    }
    editor.update(cx, |editor, cx| editor.put(0..0, "new ", cx));
    desk.wait(cx);
    assert_eq!(desk.open_name(cx).unwrap(), "a.md");
    assert_eq!(desk.text(cx), "new old");
    assert!(desk.trouble(cx).is_some());
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn a_note_that_could_not_be_put_back_can_be_later(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "mine"), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(TrashNote);
    cx.run_until_parked();
    fs::write(desk.path("a.md"), "another").unwrap();
    cx.dispatch_action(PutBack);
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "another");
    fs::remove_file(desk.path("a.md")).unwrap();
    cx.dispatch_action(PutBack);
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "mine");
}
