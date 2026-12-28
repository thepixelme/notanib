use super::*;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

struct Desk {
    dir: tempfile::TempDir,
    workspace: Entity<Workspace>,
}

impl Desk {
    /// A folder of notes in a window, with nothing else the app remembers.
    fn open<'a>(
        files: &[(&str, &str)],
        cx: &'a mut TestAppContext,
    ) -> (Self, &'a mut VisualTestContext) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("notes")).unwrap();
        for (name, text) in files {
            fs::write(dir.path().join("notes").join(name), text).unwrap();
        }
        Self::reopen(dir, cx)
    }

    fn reopen(dir: tempfile::TempDir, cx: &mut TestAppContext) -> (Self, &mut VisualTestContext) {
        cx.executor().allow_parking();
        let paths = Paths::new(&dir.path().join("config"), &dir.path().join("data"));
        let mut state = State::load(&paths);
        state.folder = Some(dir.path().join("notes"));
        cx.update(|cx| {
            cx.set_global(Theme::light());
            cx.set_global(Typography::new(&Settings::default(), 0));
            crate::keys::bind(cx);
        });
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            let mut this = Workspace::new(paths, Ok(Settings::default()), state, None, window, cx);
            // Tests look at the disk when they mean to, not when it says so.
            this.watch = None;
            this
        });
        cx.run_until_parked();
        (Self { dir, workspace }, cx)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join("notes").join(name)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn show(&self, name: &str, cx: &mut VisualTestContext) {
        let path = self.path(name);
        self.workspace
            .update_in(cx, |this, window, cx| this.open_note(&path, window, cx));
        cx.run_until_parked();
    }

    fn look(&self, cx: &mut VisualTestContext) {
        self.workspace.update(cx, |this, cx| this.look_at_disk(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(SETTLE * 2);
        cx.run_until_parked();
    }

    fn wait(&self, cx: &mut VisualTestContext) {
        cx.executor().advance_clock(SAVE_AFTER * 2);
        cx.run_until_parked();
    }

    fn text(&self, cx: &mut VisualTestContext) -> String {
        self.workspace.read_with(cx, |this, cx| {
            let note = this.note.as_ref().unwrap();
            note.editor.read(cx).text().to_string()
        })
    }

    fn trouble(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.workspace.read_with(cx, |this, _| {
            let trouble = this.note.as_ref()?.trouble.as_ref()?;
            Some(format!("{trouble:?}"))
        })
    }
}

#[gpui::test]
async fn writes_a_new_note_and_finds_it_again(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    cx.dispatch_action(NewNote);
    cx.run_until_parked();
    cx.simulate_input("# Buổi sáng");
    desk.wait(cx);
    assert_eq!(desk.read("Untitled.md"), "# Buổi sáng");
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(desk.text(cx), "# Buổi sáng");
}

#[gpui::test]
async fn switching_notes_saves_the_first(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("words");
    desk.show("b.md", cx);
    assert_eq!(desk.read("a.md"), "words");
    assert_eq!(desk.read("b.md"), "b");
    desk.show("a.md", cx);
    cx.simulate_input("!");
    desk.wait(cx);
    // The caret came back to where it was.
    assert_eq!(desk.read("a.md"), "words!");
}

#[gpui::test]
async fn long_typing_is_saved_before_it_pauses(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("x");
    // Real time passes between keystrokes, not only the test's clock.
    desk.workspace.update(cx, |this, _| {
        let note = this.note.as_mut().unwrap();
        note.dirty_since = Instant::now().checked_sub(SAVE_WITHIN);
    });
    cx.simulate_input("y");
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "xy");
}

#[gpui::test]
async fn an_outside_change_reloads_a_note_with_no_edits(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "old")], cx);
    desk.show("a.md", cx);
    fs::write(desk.path("a.md"), "new").unwrap();
    desk.look(cx);
    assert_eq!(desk.text(cx), "new");
    assert_eq!(desk.trouble(cx), None);
    cx.simulate_input("x");
    desk.wait(cx);
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(desk.read("a.md").len(), 4);
}

/// Unsaved "mine" on screen, "theirs" in the file.
async fn conflict(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("mine");
    fs::write(desk.path("a.md"), "theirs").unwrap();
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "theirs");
    assert_eq!(desk.trouble(cx).as_deref(), Some("Changed"));
    // Writing on doesn't change that.
    cx.simulate_input("!");
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "theirs");
    assert_eq!(desk.trouble(cx).as_deref(), Some("Changed"));
    (desk, cx)
}

#[gpui::test]
async fn a_conflict_can_keep_mine(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    desk.workspace.update(cx, |this, cx| this.keep_mine(cx));
    assert_eq!(desk.read("a.md"), "mine!");
    cx.simulate_input("!");
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "mine!!");
    assert_eq!(desk.trouble(cx), None);
}

#[gpui::test]
async fn a_conflict_can_use_the_file_and_undo_that(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    desk.workspace.update(cx, |this, cx| this.use_disk(cx));
    assert_eq!(desk.text(cx), "theirs");
    cx.dispatch_action(crate::editor::Undo);
    assert_eq!(desk.text(cx), "mine!");
}

#[gpui::test]
async fn a_conflict_can_keep_both(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    desk.workspace
        .update_in(cx, |this, window, cx| this.keep_both(window, cx));
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "theirs");
    assert_eq!(desk.read("a (my version).md"), "mine!");
    assert_eq!(desk.text(cx), "mine!");
    assert_eq!(desk.trouble(cx), None);
}

#[gpui::test]
async fn an_unresolved_conflict_survives_a_restart(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    cx.simulate_input("?");
    assert!(desk.workspace.update(cx, |this, cx| this.flush(cx)));
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(desk.text(cx), "mine!?");
    assert_eq!(desk.read("a.md"), "theirs");
    assert_eq!(desk.trouble(cx).as_deref(), Some("Recovered"));
}

#[gpui::test]
async fn a_deleted_note_keeps_its_text_and_can_be_saved_again(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "words")], cx);
    desk.show("a.md", cx);
    fs::remove_file(desk.path("a.md")).unwrap();
    desk.look(cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Missing"));
    assert_eq!(desk.text(cx), "words");
    assert!(!desk.path("a.md").exists());
    desk.workspace.update(cx, |this, cx| this.keep_mine(cx));
    assert_eq!(desk.read("a.md"), "words");
    assert_eq!(desk.trouble(cx), None);
}

#[cfg(unix)]
#[gpui::test]
async fn a_failed_save_keeps_a_copy_and_tries_again(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    fs::set_permissions(desk.path("a.md"), fs::Permissions::from_mode(0o444)).unwrap();
    cx.simulate_input("x");
    desk.wait(cx);
    assert!(desk.trouble(cx).unwrap().starts_with("Failed"));
    let copy = desk.workspace.read_with(cx, |this, _| {
        recovery::read(&this.paths.recovery, &desk.path("a.md"))
    });
    assert_eq!(copy.unwrap(), "x");
    fs::set_permissions(desk.path("a.md"), fs::Permissions::from_mode(0o644)).unwrap();
    cx.simulate_input("y");
    desk.wait(cx);
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(desk.read("a.md"), "xy");
}

#[gpui::test]
async fn renames_the_open_note_and_keeps_saving_to_it(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("1");
    cx.dispatch_action(RenameNote);
    cx.run_until_parked();
    cx.simulate_input("Bút máy");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_input("2");
    desk.wait(cx);
    assert_eq!(desk.read("Bút máy.md"), "12");
    assert!(!desk.path("a.md").exists());
    // A name in use is refused, and nothing is replaced.
    cx.dispatch_action(RenameNote);
    cx.run_until_parked();
    cx.simulate_input("b");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.read("b.md"), "b");
    assert_eq!(desk.read("Bút máy.md"), "12");
    assert!(
        desk.workspace
            .read_with(cx, |this, _| this.message.is_some())
    );
}

#[gpui::test]
async fn save_as_moves_to_the_new_file(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("1");
    cx.dispatch_action(SaveAs);
    let target = desk.path("c");
    cx.simulate_new_path_selection(|_| Some(target));
    cx.run_until_parked();
    cx.simulate_input("2");
    desk.wait(cx);
    assert_eq!(desk.read("c.md"), "12");
}

#[gpui::test]
async fn refuses_a_file_that_is_not_text(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    fs::write(desk.path("bad.md"), [0xff, 0xfe, 0x00]).unwrap();
    desk.show("bad.md", cx);
    assert!(desk.workspace.read_with(cx, |this, _| {
        this.note.is_none() && this.message.is_some()
    }));
    assert_eq!(fs::read(desk.path("bad.md")).unwrap(), [0xff, 0xfe, 0x00]);
}

/// "mine!" was typed after the note's file was deleted, then the app was quit.
async fn orphan(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    fs::remove_file(desk.path("a.md")).unwrap();
    cx.simulate_input("mine!");
    desk.wait(cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Missing"));
    assert!(desk.workspace.update(cx, |this, cx| this.flush(cx)));
    (desk, cx)
}

fn kept(desk: &Desk, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    desk.workspace.read_with(cx, |this, _| this.kept.clone())
}

#[gpui::test]
async fn unsaved_text_comes_back_though_its_file_is_gone(cx: &mut TestAppContext) {
    let (desk, cx) = orphan(cx).await;
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(desk.text(cx), "mine!");
    assert_eq!(desk.trouble(cx).as_deref(), Some("Orphaned"));
    // Looking at the disk or writing on changes nothing about that.
    desk.look(cx);
    cx.simulate_input("?");
    desk.wait(cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Orphaned"));
    assert!(!desk.path("a.md").exists());
    let words = desk.text(cx);
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore(window, cx));
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), words);
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(kept(&desk, cx), Vec::<PathBuf>::new());
}

#[gpui::test]
async fn offers_unsaved_text_of_a_note_that_was_not_open(cx: &mut TestAppContext) {
    let (desk, cx) = orphan(cx).await;
    // Offered at once on leaving the note, and again at the next launch.
    desk.show("b.md", cx);
    assert_eq!(kept(&desk, cx), [desk.path("a.md")]);
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(desk.text(cx), "b");
    assert_eq!(kept(&desk, cx), [desk.path("a.md")]);
    desk.workspace
        .update_in(cx, |this, window, cx| this.show_kept(window, cx));
    cx.run_until_parked();
    assert_eq!(desk.text(cx), "mine!");
    assert_eq!(kept(&desk, cx), Vec::<PathBuf>::new());
}

#[gpui::test]
async fn saving_kept_text_never_replaces_a_file(cx: &mut TestAppContext) {
    let (desk, cx) = orphan(cx).await;
    // Something unreadable now has the name.
    fs::write(desk.path("a.md"), [0xff, 0xfe]).unwrap();
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Orphaned"));
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore(window, cx));
    cx.run_until_parked();
    assert_eq!(fs::read(desk.path("a.md")).unwrap(), [0xff, 0xfe]);
    assert_eq!(desk.read("a (my version).md"), "mine!");
    assert_eq!(desk.trouble(cx), None);
}

#[gpui::test]
async fn kept_text_from_a_folder_that_is_gone_asks_where_to_go(cx: &mut TestAppContext) {
    let (desk, cx) = orphan(cx).await;
    let dir = desk.dir;
    fs::rename(dir.path().join("notes"), dir.path().join("moved")).unwrap();
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(kept(&desk, cx), [desk.path("a.md")]);
    desk.workspace
        .update_in(cx, |this, window, cx| this.show_kept(window, cx));
    cx.run_until_parked();
    assert_eq!(desk.text(cx), "mine!");
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore(window, cx));
    let target = desk.dir.path().join("moved/found.md");
    let chosen = target.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(target).unwrap(), "mine!");
    assert_eq!(desk.trouble(cx), None);
}

#[cfg(unix)]
fn allow(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn aside(desk: &Desk, cx: &mut VisualTestContext) -> Option<String> {
    desk.workspace
        .read_with(cx, |this, _| this.note.as_ref()?.aside.clone())
}

#[cfg(unix)]
#[gpui::test]
async fn a_failed_save_is_retried_with_nobody_there(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    allow(&desk.path("a.md"), 0o444);
    cx.simulate_input("words");
    desk.wait(cx);
    assert!(desk.trouble(cx).unwrap().starts_with("Failed"));
    // Long enough to have slowed all the way down.
    for _ in 0..8 {
        cx.executor().advance_clock(RETRY_WITHIN);
        cx.run_until_parked();
    }
    assert!(desk.trouble(cx).unwrap().starts_with("Failed"));
    allow(&desk.path("a.md"), 0o644);
    cx.executor().advance_clock(RETRY_WITHIN);
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "words");
    assert_eq!(desk.trouble(cx), None);
}

#[cfg(unix)]
#[gpui::test]
async fn a_file_that_cannot_be_read_is_not_a_failed_save(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "words")], cx);
    desk.show("a.md", cx);
    allow(&desk.path("a.md"), 0o000);
    desk.look(cx);
    assert!(desk.trouble(cx).unwrap().starts_with("Unreadable"));
    allow(&desk.path("a.md"), 0o644);
    // It goes away by itself.
    cx.executor().advance_clock(RETRY_WITHIN);
    cx.run_until_parked();
    assert_eq!(desk.trouble(cx), None);
    // With unsaved words, it is a failed save, and they are kept.
    cx.simulate_input("x");
    allow(&desk.path("a.md"), 0o000);
    desk.look(cx);
    assert!(desk.trouble(cx).unwrap().starts_with("Failed"));
    assert_eq!(aside(&desk, cx), None);
    allow(&desk.path("a.md"), 0o644);
    cx.executor().advance_clock(RETRY_WITHIN);
    cx.run_until_parked();
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(desk.read("a.md").len(), 6);
}

#[gpui::test]
async fn a_choice_stays_open_when_no_copy_can_be_kept(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    assert!(desk.workspace.update(cx, |this, cx| this.flush(cx)));
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Recovered"));
    // A file where the recovery folder should be.
    let recovery = desk
        .workspace
        .read_with(cx, |this, _| this.paths.recovery.clone());
    fs::remove_dir_all(&recovery).unwrap();
    fs::write(&recovery, "").unwrap();
    for _ in 0..3 {
        cx.simulate_input("?");
        desk.wait(cx);
    }
    assert_eq!(desk.trouble(cx).as_deref(), Some("Recovered"));
    assert!(aside(&desk, cx).unwrap().contains("Keep this window open"));
    // Nothing chose to replace this.
    assert_eq!(desk.read("a.md"), "theirs");
    // Nor will the window close over words that are nowhere else.
    assert!(!desk.workspace.update(cx, |this, cx| this.flush(cx)));
    fs::remove_file(&recovery).unwrap();
    cx.executor().advance_clock(RETRY_WITHIN);
    cx.run_until_parked();
    assert_eq!(aside(&desk, cx), None);
    assert!(desk.workspace.update(cx, |this, cx| this.flush(cx)));
}

#[gpui::test]
async fn messages_go_when_they_are_over(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let said = |desk: &Desk, cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.message.is_some())
    };
    let settings = desk
        .workspace
        .read_with(cx, |this, _| this.paths.settings.clone());
    let reload = |desk: &Desk, cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.reload_settings(window, cx));
    };
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, "not = [settings").unwrap();
    reload(&desk, cx);
    assert!(said(&desk, cx));
    fs::write(&settings, "").unwrap();
    reload(&desk, cx);
    assert!(!said(&desk, cx));

    let away = desk.dir.path().join("away");
    fs::rename(desk.dir.path().join("notes"), &away).unwrap();
    desk.look(cx);
    assert!(said(&desk, cx));
    fs::rename(&away, desk.dir.path().join("notes")).unwrap();
    desk.look(cx);
    assert!(!said(&desk, cx));
}
