use super::*;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

pub(super) struct Desk {
    pub dir: tempfile::TempDir,
    pub workspace: Entity<Workspace>,
}

impl Desk {
    /// A folder of notes in a window, with nothing else the app remembers.
    pub(super) fn open<'a>(
        files: &[(&str, &str)],
        cx: &'a mut TestAppContext,
    ) -> (Self, &'a mut VisualTestContext) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("notes")).unwrap();
        for (name, text) in files {
            let path = dir.path().join("notes").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self::reopen(dir, cx)
    }

    pub(super) fn reopen(
        dir: tempfile::TempDir,
        cx: &mut TestAppContext,
    ) -> (Self, &mut VisualTestContext) {
        cx.executor().allow_parking();
        let paths = Paths::new(&dir.path().join("config"), &dir.path().join("data"));
        let mut state = State::load(&paths);
        let themes = Themes::load(&paths.themes, state.theme.as_deref());
        state.folder = Some(dir.path().join("notes"));
        cx.update(|cx| {
            cx.set_global(themes.at(gpui::WindowAppearance::Light));
            cx.set_global(Typography::new(&Settings::default(), 0, cx.text_system()));
            crate::keys::bind(cx);
        });
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            let settings = Settings::load(&paths);
            let mut this = Workspace::new(paths, settings, themes, state, None, window, cx);
            // Tests look at the disk when they mean to, not when it says so.
            this.folders.watching = None;
            this
        });
        cx.run_until_parked();
        (Self { dir, workspace }, cx)
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join("notes").join(name)
    }

    pub(super) fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    pub(super) fn show(&self, name: &str, cx: &mut VisualTestContext) {
        let path = self.path(name);
        self.workspace
            .update_in(cx, |this, window, cx| this.open_note(&path, window, cx));
        cx.run_until_parked();
    }

    pub(super) fn look(&self, cx: &mut VisualTestContext) {
        self.workspace.update(cx, |this, cx| this.look_at_disk(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(SETTLE * 2);
        cx.run_until_parked();
    }

    pub(super) fn wait(&self, cx: &mut VisualTestContext) {
        cx.executor().advance_clock(SAVE_AFTER * 2);
        cx.run_until_parked();
    }

    pub(super) fn text(&self, cx: &mut VisualTestContext) -> String {
        self.workspace.read_with(cx, |this, cx| {
            let note = this.note.as_ref().unwrap();
            note.editor.read(cx).text().to_string()
        })
    }

    pub(super) fn trouble(&self, cx: &mut VisualTestContext) -> Option<String> {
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
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "mine!");
    cx.simulate_input("!");
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "mine!!");
    assert_eq!(desk.trouble(cx), None);
}

#[cfg(unix)]
#[gpui::test]
async fn keeping_mine_keeps_the_copy_until_the_file_has_it(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    let recovery = desk
        .workspace
        .read_with(cx, |this, _| this.paths.recovery.clone());
    let copy = || recovery::read(&recovery, &desk.path("a.md"));
    assert_eq!(copy(), Some(Rope::from("mine!")));
    allow(&desk.path("a.md"), 0o444);
    desk.workspace.update(cx, |this, cx| this.keep_mine(cx));
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "theirs");
    assert_eq!(copy(), Some(Rope::from("mine!")));
    allow(&desk.path("a.md"), 0o644);
    desk.workspace.update(cx, |this, cx| this.keep_mine(cx));
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "mine!");
    assert_eq!(copy(), None);
}

#[gpui::test]
async fn a_conflict_can_use_the_file_and_undo_that(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    desk.workspace.update(cx, |this, cx| this.use_disk(cx));
    cx.run_until_parked();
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
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore(window, cx));
    cx.run_until_parked();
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
    // It is on the page again, though its folder can't be reached.
    assert_eq!(desk.text(cx), "mine!");
    assert_eq!(desk.trouble(cx).as_deref(), Some("Orphaned"));
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore(window, cx));
    cx.run_until_parked();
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
    let is_away = |desk: &Desk, cx: &mut VisualTestContext| {
        let folder = desk.dir.path().join("notes");
        desk.workspace
            .read_with(cx, |this, _| this.is_away(&folder))
    };
    // The list says so of a folder, and it comes back by itself.
    desk.look(cx);
    assert!(is_away(&desk, cx));
    fs::rename(&away, desk.dir.path().join("notes")).unwrap();
    desk.look(cx);
    assert!(!is_away(&desk, cx));
}

/// Types into `a.md` while `path` refuses, then lets go of it. The words must
/// be kept at once, said to be unsaved, and end up in the file unprompted.
#[cfg(unix)]
fn refused_then_allowed(
    desk: &Desk,
    refuse: impl FnOnce(),
    allow: impl FnOnce(),
    cx: &mut VisualTestContext,
) {
    desk.show("a.md", cx);
    refuse();
    cx.simulate_input("words");
    desk.wait(cx);
    let trouble = desk.trouble(cx);
    let copy = desk.workspace.read_with(cx, |this, _| {
        recovery::read(&this.paths.recovery, &desk.path("a.md"))
    });
    allow();
    assert!(trouble.unwrap().starts_with("Failed"));
    assert_eq!(copy.unwrap(), "words");
    assert_eq!(desk.read("a.md"), "");
    cx.executor().advance_clock(RETRY_WITHIN);
    cx.run_until_parked();
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(desk.read("a.md"), "words");
    // Nothing of ours is left lying about.
    let names: Vec<_> = fs::read_dir(desk.dir.path().join("notes"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["a.md"]);
}

#[cfg(unix)]
#[gpui::test]
async fn survives_a_folder_that_cannot_be_written(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    let folder = desk.dir.path().join("notes");
    refused_then_allowed(
        &desk,
        || allow(&folder, 0o555),
        || allow(&folder, 0o755),
        cx,
    );
}

#[cfg(target_os = "macos")]
fn run(program: &str, args: &[&str]) {
    let done = std::process::Command::new(program)
        .args(args)
        .output()
        .unwrap();
    assert!(done.status.success(), "{program} {args:?}: {done:?}");
}

/// "Locked" in the Finder's Get Info. The file's permissions don't show it.
#[cfg(target_os = "macos")]
#[gpui::test]
async fn survives_a_locked_file(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    let path = desk.path("a.md");
    let path = path.to_str().unwrap();
    refused_then_allowed(
        &desk,
        || run("chflags", &["uchg", path]),
        || run("chflags", &["nouchg", path]),
        cx,
    );
}

#[gpui::test]
async fn a_folder_that_moves_keeps_the_words(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    let folder = desk.dir.path().join("notes");
    let away = desk.dir.path().join("away");
    fs::rename(&folder, &away).unwrap();
    cx.simulate_input("words");
    desk.wait(cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Missing"));
    // The folder isn't made again behind the writer's back.
    assert!(!folder.exists());
    // Back where it was, the note carries on.
    fs::rename(&away, &folder).unwrap();
    desk.look(cx);
    desk.wait(cx);
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(desk.read("a.md"), "words");
}

#[cfg(unix)]
#[gpui::test]
async fn writes_through_a_link(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let real = desk.dir.path().join("real.md");
    fs::write(&real, "").unwrap();
    std::os::unix::fs::symlink(&real, desk.path("a.md")).unwrap();
    desk.show("a.md", cx);
    cx.simulate_input("words");
    desk.wait(cx);
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(fs::read_to_string(&real).unwrap(), "words");
    assert!(desk.path("a.md").is_symlink());
}

/// A small disk of its own, thrown out when done.
#[cfg(target_os = "macos")]
struct SmallDisk {
    at: PathBuf,
}

#[cfg(target_os = "macos")]
impl SmallDisk {
    fn insert(dir: &Path) -> Self {
        let image = dir.join("small.dmg");
        let at = dir.join("notes");
        fs::create_dir_all(&at).unwrap();
        let (image, mount) = (image.to_str().unwrap(), at.to_str().unwrap());
        let create = ["create", "-quiet", "-size", "4m", "-fs", "HFS+", image];
        run("hdiutil", &create);
        let attach = ["attach", "-quiet", "-nobrowse", "-mountpoint", mount, image];
        run("hdiutil", &attach);
        Self { at }
    }

    fn eject(&self) {
        let at = self.at.to_str().unwrap();
        run("hdiutil", &["detach", "-quiet", "-force", at]);
    }
}

#[cfg(target_os = "macos")]
impl Drop for SmallDisk {
    fn drop(&mut self) {
        let _ = std::process::Command::new("hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(&self.at)
            .output();
    }
}

/// Slow, and it mounts a disk, so it runs only when asked:
/// `cargo test -- --include-ignored`. CI asks.
#[cfg(target_os = "macos")]
#[ignore = "mounts a disk image"]
#[gpui::test]
async fn survives_a_full_disk_and_an_ejected_one(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let disk = SmallDisk::insert(dir.path());
    fs::write(disk.at.join("a.md"), "old").unwrap();
    let (desk, cx) = Desk::reopen(dir, cx);
    desk.show("a.md", cx);
    let words = "word ".repeat(100_000);
    let filler = disk.at.join("filler");
    let mut file = fs::File::create(&filler).unwrap();
    while std::io::Write::write_all(&mut file, &[0; 4096]).is_ok() {}
    drop(file);

    let paste = |text: &str, cx: &mut VisualTestContext| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
        cx.dispatch_action(crate::editor::Paste);
        desk.wait(cx);
    };
    paste(&words, cx);
    assert!(desk.trouble(cx).unwrap().starts_with("Failed"));
    assert_eq!(aside(&desk, cx), None);
    assert_eq!(desk.read("a.md"), "old");

    fs::remove_file(&filler).unwrap();
    cx.executor().advance_clock(RETRY_WITHIN);
    cx.run_until_parked();
    assert_eq!(desk.trouble(cx), None);
    assert_eq!(desk.read("a.md").len(), words.len() + 3);

    disk.eject();
    paste("more", cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Missing"));
    let copy = desk.workspace.read_with(cx, |this, _| {
        recovery::read(&this.paths.recovery, &desk.path("a.md"))
    });
    assert_eq!(copy.unwrap().byte_len(), words.len() + 7);
}

#[gpui::test]
fn the_list_makes_way_in_a_narrow_window(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "one"), ("b.md", "two")], cx);
    let resize = |width: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(gpui::size(px(width), px(500.)));
        cx.run_until_parked();
    };
    let shown =
        |cx: &mut VisualTestContext| desk.workspace.read_with(cx, |this, _| this.list_shown());
    // With no note open, the list is what there is to use.
    resize(420., cx);
    assert!(shown(cx));
    desk.show("a.md", cx);
    assert!(!shown(cx));
    cx.dispatch_action(ToggleSidebar);
    assert!(shown(cx));
    cx.dispatch_action(ToggleSidebar);
    assert!(!shown(cx));
    // A new name is typed in the list, so it comes for that, and goes.
    cx.dispatch_action(RenameNote);
    assert!(shown(cx));
    cx.simulate_keystrokes("escape");
    assert!(!shown(cx));
    // None of that is what the writer wants in a wide window.
    let room = SIDEBAR_WIDTH + ROOM_FOR_PAGE;
    for width in [room - 1., room, 900.] {
        resize(width, cx);
        assert_eq!(shown(cx), width >= room);
    }
    cx.dispatch_action(ToggleSidebar);
    assert!(!shown(cx));
    resize(420., cx);
    resize(900., cx);
    assert!(!shown(cx));
}

/// What has the keyboard, in words.
/// Out of the words, to what is before them. Elsewhere than on a Mac the keys for
/// it go to another tab, and the list is the way out: see below.
fn around_the_window(cx: &mut VisualTestContext) {
    if cfg!(target_os = "macos") {
        cx.simulate_keystrokes("ctrl-shift-tab");
    } else {
        cx.dispatch_action(FocusPrevious);
    }
}

fn keyboard(desk: &Desk, cx: &mut VisualTestContext) -> &'static str {
    cx.run_until_parked();
    let workspace = desk.workspace.clone();
    cx.update(|window, cx| {
        let this = workspace.read(cx);
        let page = this.note.as_ref().map(|note| note.editor.focus_handle(cx));
        if this.list_focus.is_focused(window) {
            "list"
        } else if this.sidebar_focus.contains_focused(window, cx) {
            "new"
        } else if this.notice_focus.contains_focused(window, cx) {
            "message"
        } else if page.is_some_and(|page| page.is_focused(window)) {
            "page"
        } else {
            "nothing"
        }
    })
}

#[gpui::test]
fn the_keyboard_reaches_the_list_and_comes_back(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "one"), ("b.md", "two"), ("c.md", "three")], cx);
    let open = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.workspace.read_with(cx, |this, _| {
            this.note.as_ref().map(|note| store::title(&note.path))
        })
    };
    let titles = desk.workspace.read_with(cx, |this, _| {
        this.notes
            .iter()
            .map(|n| n.title.clone())
            .collect::<Vec<_>>()
    });
    // Nothing is open yet. Return picks the first.
    cx.dispatch_action(GoToList);
    assert_eq!(keyboard(&desk, cx), "list");
    cx.simulate_keystrokes("enter");
    assert_eq!(keyboard(&desk, cx), "page");
    assert_eq!(open(cx).as_ref(), Some(&titles[0]));
    cx.dispatch_action(GoToList);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    assert_eq!(keyboard(&desk, cx), "list");
    assert_eq!(open(cx).as_ref(), Some(&titles[2]));
    cx.simulate_keystrokes("down");
    assert_eq!(keyboard(&desk, cx), "list");
    cx.simulate_keystrokes("up");
    assert_eq!(open(cx).as_ref(), Some(&titles[1]));
    cx.simulate_keystrokes("escape");
    assert_eq!(keyboard(&desk, cx), "page");
    // Everything is within reach from the list as well.
    cx.simulate_keystrokes(&crate::keys::here("cmd-1"));
    assert_eq!(keyboard(&desk, cx), "list");
    cx.simulate_keystrokes("tab");
    assert_eq!(keyboard(&desk, cx), "new");
    cx.simulate_keystrokes("escape");
    // Around the window, and a tab in the note is still a tab, where that
    // wouldn't turn words into code behind the writer's back.
    cx.dispatch_action(ToggleSource);
    around_the_window(cx);
    // Settings, under the notes.
    assert_eq!(keyboard(&desk, cx), "new");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(keyboard(&desk, cx), "list");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(keyboard(&desk, cx), "new");
    cx.simulate_keystrokes("tab");
    assert_eq!(keyboard(&desk, cx), "list");
    cx.simulate_keystrokes("tab");
    assert_eq!(keyboard(&desk, cx), "new");
    cx.simulate_keystrokes("tab");
    assert_eq!(keyboard(&desk, cx), "page");
    cx.simulate_keystrokes("shift-tab tab");
    assert_eq!(keyboard(&desk, cx), "page");
    desk.workspace.read_with(cx, |this, cx| {
        let text = this
            .note
            .as_ref()
            .unwrap()
            .editor
            .read(cx)
            .text()
            .to_string();
        assert!(text.starts_with('\t'), "{text:?}");
    });
    // Hiding the list doesn't take the keyboard with it.
    cx.dispatch_action(GoToList);
    cx.run_until_parked();
    cx.dispatch_action(ToggleSidebar);
    assert_eq!(keyboard(&desk, cx), "page");
    cx.dispatch_action(GoToList);
    assert_eq!(keyboard(&desk, cx), "list");
}

#[gpui::test]
fn a_message_is_settled_from_the_keyboard(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "one")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("mine ");
    fs::write(desk.path("a.md"), "theirs").unwrap();
    desk.look(cx);
    let trouble = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.note.as_ref().unwrap().trouble.is_some())
    };
    assert!(trouble(cx));
    assert_eq!(keyboard(&desk, cx), "page");
    around_the_window(cx);
    assert_eq!(keyboard(&desk, cx), "message");
    // Keep both, use the file, keep mine.
    cx.simulate_keystrokes("shift-tab");
    cx.run_until_parked();
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(keyboard(&desk, cx), "message");
    let key = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: key.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke: key });
    desk.wait(cx);
    assert!(!trouble(cx));
    assert_eq!(desk.read("a.md"), "mine one");
    assert_eq!(keyboard(&desk, cx), "page");
}

#[gpui::test]
async fn words_written_while_the_next_note_opens_are_kept(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "bee")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("one");
    let path = desk.path("b.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.open_note(&path, window, cx);
        // The disk hasn't answered. The list has moved on, and the page has not.
        assert_eq!(this.current(), Some(path.as_path()));
        let editor = this.note.as_ref().unwrap().editor.clone();
        editor.update(cx, |editor, cx| editor.reload(&Rope::from("one two"), cx));
    });
    cx.run_until_parked();
    assert_eq!(desk.text(cx), "bee");
    assert_eq!(desk.read("a.md"), "one two");
}

#[gpui::test]
async fn a_note_stays_while_its_words_are_nowhere_else(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    fs::write(desk.path("b.md"), "bee").unwrap();
    let recovery = desk
        .workspace
        .read_with(cx, |this, _| this.paths.recovery.clone());
    fs::remove_dir_all(&recovery).unwrap();
    fs::write(&recovery, "").unwrap();
    cx.simulate_input("?");
    desk.show("b.md", cx);
    assert_eq!(desk.text(cx), "mine!?");
    assert!(aside(&desk, cx).unwrap().contains("Keep this window open"));
    fs::remove_file(&recovery).unwrap();
    desk.show("b.md", cx);
    assert_eq!(desk.text(cx), "bee");
    assert_eq!(kept(&desk, cx), [desk.path("a.md")]);
}

#[gpui::test]
async fn our_own_save_lists_nothing(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "")], cx);
    let scans = |cx: &mut VisualTestContext| desk.workspace.read_with(cx, |this, _| this.scans);
    let last = desk
        .workspace
        .read_with(cx, |this, _| this.notes[1].path.clone());
    let name = last.file_name().unwrap().to_str().unwrap();
    desk.show(name, cx);
    let before = scans(cx);
    cx.simulate_input("words");
    desk.wait(cx);
    let changed = |path: &Path, cx: &mut VisualTestContext| {
        let paths = Some(vec![path.canonicalize().unwrap()]);
        desk.workspace
            .update(cx, |this, cx| this.noticed(paths, cx));
        cx.run_until_parked();
    };
    changed(&last, cx);
    assert_eq!(scans(cx), before);
    // Another program's change to the same note is news, and so is another note.
    fs::write(&last, "theirs").unwrap();
    changed(&last, cx);
    assert_eq!(scans(cx), before + 1);
    assert_eq!(desk.text(cx), "theirs");
    changed(&desk.path("a.md"), cx);
    assert_eq!(scans(cx), before + 2);
}

/// Real programs, each of which replaces files in its own way.
#[cfg(target_os = "macos")]
#[gpui::test]
async fn follows_git_and_other_editors(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "main one\n"), ("b.md", "other\n")], cx);
    let folder = desk.dir.path().join("notes");
    let git = |args: &str| {
        let folder = folder.to_str().unwrap();
        let who = "-C|-c|user.name=t|-c|user.email=t@example.com|-c|commit.gpgsign=false";
        let mut all: Vec<&str> = who.split('|').collect();
        all.insert(1, folder);
        all.extend(args.split(' '));
        run("git", &all);
    };
    git("init -q -b main");
    git("add .");
    git("commit -qm one");
    git("checkout -qb draft");
    fs::write(desk.path("a.md"), "draft one\n").unwrap();
    fs::rename(desk.path("b.md"), desk.path("c.md")).unwrap();
    git("add -A");
    git("commit -qm two");
    git("checkout -q main");
    let names = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, _| {
            let mut names: Vec<_> = this.notes.iter().map(|n| n.title.clone()).collect();
            names.sort();
            names.join(" ")
        })
    };
    desk.look(cx);
    desk.show("a.md", cx);

    // With nothing unsaved, the page follows the file.
    git("checkout -q draft");
    desk.look(cx);
    assert_eq!(desk.text(cx), "draft one\n");
    assert_eq!(names(cx), "a c");
    let path = desk.path("a.md");
    let path = path.to_str().unwrap();
    run(
        "vim",
        &[
            "-u",
            "NONE",
            "-es",
            "-c",
            "normal ggIvim ",
            "-c",
            "wq",
            path,
        ],
    );
    desk.look(cx);
    assert_eq!(desk.text(cx), "vim draft one\n");
    run("sed", &["-i.bak", "s/vim/sed/", path]);
    desk.look(cx);
    assert_eq!(desk.text(cx), "sed draft one\n");
    assert_eq!(desk.trouble(cx), None);

    // With unsaved words, neither version is lost.
    cx.simulate_input("mine ");
    git("checkout -qf main");
    desk.wait(cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Changed"));
    assert_eq!(desk.read("a.md"), "main one\n");
    assert_eq!(desk.text(cx), "mine sed draft one\n");
    desk.workspace
        .update_in(cx, |this, window, cx| this.keep_both(window, cx));
    cx.run_until_parked();
    assert_eq!(desk.read("a.md"), "main one\n");
    assert_eq!(desk.read("a (my version).md"), "mine sed draft one\n");

    // A note git takes away keeps its text, and is well again when it returns.
    desk.show("a.md", cx);
    git("rm -q a.md");
    desk.look(cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Missing"));
    assert_eq!(desk.text(cx), "main one\n");
    git("reset -q --hard");
    desk.look(cx);
    assert_eq!(desk.trouble(cx), None);
}

/// What the strip above the note says, and whether it is an alarm.
fn strip(desk: &Desk, cx: &mut VisualTestContext) -> Option<String> {
    desk.workspace.update(cx, |this, _| {
        this.notice().map(|notice| notice.text.to_string())
    })
}

const PINE: &str = r##"
notanib-theme = 1
name = "Pine"
[light]
paper = "#ffffff"
ink = "#1f2a24"
accent = "#1f5a3c"
"##;

#[gpui::test]
async fn a_theme_is_installed_used_and_remembered(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let file = desk.dir.path().join("sent to me.toml");
    fs::write(&file, PINE).unwrap();
    let before = cx.update(|_, cx| Theme::get(cx));
    desk.workspace
        .update_in(cx, |this, window, cx| this.install(&file, window, cx));
    let theme = |cx: &mut VisualTestContext| {
        super::sidebar_tests::come_to_rest(cx);
        cx.update(|_, cx| Theme::get(cx))
    };
    let after = theme(cx);
    assert_ne!(before, after);
    assert_eq!(strip(&desk, cx), None);
    let (saved, themes) = desk.workspace.read_with(cx, |this, _| {
        (State::load(&this.paths), this.paths.themes.clone())
    });
    assert_eq!(saved.theme.as_deref(), Some("Pine theme.toml"));

    // Broken while in use: the colours stay, and it says why.
    let installed = themes.join("Pine theme.toml");
    fs::write(&installed, "oops").unwrap();
    let reload = |cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.reload_themes(window, cx));
    };
    reload(cx);
    assert!(theme(cx) == after);
    assert!(strip(&desk, cx).unwrap().contains("can't be used"));
    fs::write(&installed, PINE.replace("#ffffff", "#f0fff0")).unwrap();
    reload(cx);
    assert_eq!(strip(&desk, cx), None);
    assert!(theme(cx) != after);

    // Picking a broken one says so, until a good one is picked.
    fs::write(themes.join("bad.toml"), "oops").unwrap();
    cx.dispatch_action(UseTheme {
        id: "bad.toml".into(),
    });
    assert!(strip(&desk, cx).unwrap().contains("can't be used"));
    cx.dispatch_action(UseTheme {
        id: "original".into(),
    });
    assert_eq!(strip(&desk, cx), None);
    let saved = desk
        .workspace
        .read_with(cx, |this, _| State::load(&this.paths));
    assert_eq!(saved.theme.as_deref(), Some("original"));
}

#[gpui::test]
async fn a_theme_never_hides_a_warning_about_words(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("notes")).unwrap();
    let paths = Paths::new(&dir.path().join("config"), &dir.path().join("data"));
    fs::create_dir_all(&paths.themes).unwrap();
    fs::write(paths.themes.join("bad.toml"), "oops").unwrap();
    let gone = dir.path().join("notes/gone.md");
    recovery::write(&paths.recovery, &gone, &Rope::from("words")).unwrap();
    State {
        theme: Some("bad.toml".into()),
        ..State::default()
    }
    .save(&paths)
    .unwrap();
    let (desk, cx) = Desk::reopen(dir, cx);
    let said = strip(&desk, cx).unwrap();
    assert!(said.starts_with("Unsaved writing from"), "{said}");
    assert!(said.contains("can't be used"), "{said}");

    // Nor does a message about a theme that couldn't be installed.
    let bad = desk.dir.path().join("config/themes/bad.toml");
    desk.workspace
        .update_in(cx, |this, window, cx| this.install(&bad, window, cx));
    let said = strip(&desk, cx).unwrap();
    assert!(said.starts_with("Unsaved writing from"), "{said}");
    assert!(said.contains("couldn't be added"), "{said}");
}

#[gpui::test]
async fn a_pasted_picture_is_kept_beside_the_notes(cx: &mut TestAppContext) {
    /// One white dot.
    const DOT: &[u8] = include_bytes!("../tests/dot.png");
    let (desk, cx) = Desk::open(&[("a.md", "Words\n")], cx);
    desk.show("a.md", cx);
    let copied = gpui::Image::from_bytes(gpui::ImageFormat::Png, DOT.to_vec());
    cx.write_to_clipboard(gpui::ClipboardItem::new_image(&copied));
    desk.workspace.update_in(cx, |this, window, cx| {
        let editor = this.note.as_ref().unwrap().editor.focus_handle(cx);
        window.focus(&editor, cx);
    });
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-down cmd-v"
    } else {
        "ctrl-end ctrl-v"
    });
    cx.run_until_parked();
    assert_eq!(fs::read(desk.path("Pictures/Picture.png")).unwrap(), DOT);
    assert_eq!(
        desk.text(cx).trim_end(),
        "Words\n\n![Picture](Pictures/Picture.png)"
    );
    desk.wait(cx);
    assert!(
        desk.read("a.md")
            .contains("![Picture](Pictures/Picture.png)")
    );
}

/// A file where the recovery folder should be, so that no copy can be kept.
fn no_copies(desk: &Desk, cx: &mut VisualTestContext) -> PathBuf {
    let recovery = desk
        .workspace
        .read_with(cx, |this, _| this.paths.recovery.clone());
    let _ = fs::remove_dir_all(&recovery);
    fs::create_dir_all(recovery.parent().unwrap()).unwrap();
    fs::write(&recovery, "").unwrap();
    recovery
}

#[gpui::test]
async fn nothing_closes_over_words_that_are_nowhere_else(cx: &mut TestAppContext) {
    let (desk, cx) = conflict(cx).await;
    let recovery = no_copies(&desk, cx);
    cx.simulate_input("?");
    let closing = |cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.closing(window, cx))
    };
    assert!(!closing(cx));
    assert!(!cx.cx.update(crate::may_quit));
    fs::remove_file(&recovery).unwrap();
    assert!(cx.cx.update(crate::may_quit));
    assert!(closing(cx));
}

#[gpui::test]
async fn quitting_saves_the_last_words(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("last words");
    // The system can end the app without asking its window.
    cx.cx.update(App::shutdown);
    assert_eq!(desk.read("a.md"), "last words");
}

#[gpui::test]
async fn words_written_while_it_saves_are_saved_too(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("one");
    let version = desk.workspace.read_with(cx, |this, cx| {
        let editor = &this.note.as_ref().unwrap().editor;
        editor.read(cx).version()
    });
    cx.simulate_input(" two");
    // The first word is in the file, and nothing is written after the second.
    desk.workspace
        .update(cx, |this, cx| this.now_saved(version, cx));
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "one two");
}

#[gpui::test]
async fn going_to_another_program_saves_both_pages(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "")], cx);
    desk.show("a.md", cx);
    cx.update(|window, _| window.activate_window());
    cx.simulate_input("one");
    let b = desk.path("b.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.open_at(&b, Spot::Beside, true, window, cx);
    });
    cx.run_until_parked();
    let pages = desk.workspace.read_with(cx, |this, _| {
        [&this.note, &this.other].map(|note| note.as_ref().unwrap().editor.clone())
    });
    for page in pages {
        page.update(cx, |editor, cx| editor.put(0..0, "new ", cx));
    }
    cx.deactivate_window();
    assert_eq!(desk.read("a.md"), "new one");
    assert_eq!(desk.read("b.md"), "new ");
}
