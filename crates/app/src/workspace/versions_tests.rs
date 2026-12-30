use super::tests::Desk;
use super::*;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

const LONG: &str = "A sentence that is long enough to be missed by someone.";

/// What the versions of a note say, the oldest first.
fn versions(desk: &Desk, name: &str, cx: &mut VisualTestContext) -> Vec<String> {
    let note = desk.path(name);
    let asked = desk.workspace.read_with(cx, |this, _| {
        this.keeper.ask(move |history| {
            let mut all = Vec::new();
            if let Some(id) = history.of(&note) {
                history.read(&id).unwrap().each(|_, text| {
                    all.push(text.to_owned());
                    true
                });
            }
            all
        })
    });
    asked.recv().unwrap()
}

#[gpui::test]
async fn what_was_deleted_is_kept(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", LONG), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    // Looking at a note doesn't make a version.
    assert_eq!(versions(&desk, "a.md", cx), [""; 0]);
    cx.dispatch_action(crate::editor::SelectAll);
    cx.simulate_input("x");
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "x");
    assert_eq!(versions(&desk, "a.md", cx), [LONG, "x"]);
    assert_eq!(versions(&desk, "b.md", cx), [""; 0]);
    // Nothing of it is among the notes.
    let there = fs::read_dir(desk.dir.path().join("notes")).unwrap();
    assert_eq!(there.count(), 2);
}

#[gpui::test]
async fn versions_go_along_with_a_new_name(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "start")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("1");
    desk.wait(cx);
    let before = versions(&desk, "a.md", cx);
    assert_eq!(before.len(), 2);
    cx.dispatch_action(RenameNote);
    cx.run_until_parked();
    cx.simulate_input("b");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(versions(&desk, "a.md", cx), [""; 0]);
    assert_eq!(versions(&desk, "b.md", cx), before);
}

#[gpui::test]
async fn both_sides_of_a_choice_are_kept(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "start")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(crate::editor::SelectAll);
    cx.simulate_input("mine");
    fs::write(desk.path("a.md"), "theirs").unwrap();
    desk.wait(cx);
    desk.workspace.update(cx, |this, cx| this.use_disk(cx));
    cx.run_until_parked();
    assert_eq!(desk.text(cx), "theirs");
    assert_eq!(versions(&desk, "a.md", cx), ["start", "mine", "theirs"]);
}

#[gpui::test]
async fn the_last_words_are_kept_when_the_app_quits(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("words");
    desk.workspace.update(cx, |this, cx| this.flush(cx));
    let finished = desk
        .workspace
        .read_with(cx, |this, _| this.keeper.finish(Duration::from_secs(10)));
    assert!(finished);
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(versions(&desk, "a.md", cx), ["words"]);
}

const FIRST: &str =
    "Ferry\n\nWe left early in the morning.\n\nThe pleasure of writing is slow.\n\nLast words.\n";
const SECOND: &str = "Ferry\n\nWe left late in the morning.\n\nLast words.\n";

/// A note with a version that says more, one hour old, and Version History open.
fn with_history(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
    let (desk, cx) = Desk::open(&[("a.md", SECOND), ("b.md", "b")], cx);
    keep(&desk, "a.md", FIRST, 3600, cx);
    desk.show("a.md", cx);
    cx.dispatch_action(ShowVersions);
    settle(&desk, cx);
    (desk, cx)
}

fn keep(desk: &Desk, name: &str, text: &'static str, ago: u64, cx: &mut VisualTestContext) {
    let note = desk.path(name);
    let at = SystemTime::now() - Duration::from_secs(ago);
    let asked = desk.workspace.read_with(cx, |this, _| {
        this.keeper
            .ask(move |history| history.add(&note, text, Why::Written, at))
    });
    asked.recv().unwrap().unwrap();
}

/// Until the thread that has the versions has answered, and it is drawn.
fn settle(desk: &Desk, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        desk.workspace
            .read_with(cx, |this, _| this.keeper.ask(|_| ()))
            .recv()
            .unwrap();
        cx.run_until_parked();
    }
}

fn texts(desk: &Desk, cx: &mut VisualTestContext) -> Vec<String> {
    desk.workspace.read_with(cx, |this, cx| {
        this.version_view()
            .map(|it| it.texts(cx))
            .unwrap_or_default()
    })
}

fn is_open(desk: &Desk, cx: &mut VisualTestContext) -> bool {
    desk.workspace
        .read_with(cx, |this, _| this.version_view().is_some())
}

fn says(desk: &Desk, cx: &mut VisualTestContext) -> String {
    desk.workspace.read_with(cx, |this, _| {
        this.message
            .as_ref()
            .map(|(_, says)| says.to_string())
            .unwrap_or_default()
    })
}

#[gpui::test]
async fn version_history_opens_with_the_version_before(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    assert_eq!(texts(&desk, cx), [FIRST]);
    let counts = desk
        .workspace
        .read_with(cx, |this, _| this.version_view().unwrap().counts());
    assert_eq!(counts, [15]);
    // Nothing can be written in it, and the keys go through the versions.
    cx.simulate_input("x");
    cx.simulate_keystrokes("up");
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [SECOND]);
    cx.simulate_keystrokes("down enter");
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [FIRST]);
    cx.simulate_input("x");
    cx.simulate_keystrokes("backspace enter");
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [FIRST]);
    cx.simulate_keystrokes("escape");
    settle(&desk, cx);
    assert!(!is_open(&desk, cx));
    assert_eq!(desk.text(cx), SECOND);
    // And the keyboard is in the note again.
    cx.simulate_input("x");
    assert_ne!(desk.text(cx), SECOND);
}

#[gpui::test]
async fn one_paragraph_comes_back_and_can_go_again(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    let changed = desk
        .workspace
        .read_with(cx, |this, _| this.version_view().unwrap().changed());
    assert_eq!(changed, [1, 2]);
    desk.workspace.update_in(cx, |this, window, cx| {
        this.restore_row(2, window, cx);
    });
    settle(&desk, cx);
    let with = "Ferry\n\nWe left late in the morning.\n\nThe pleasure of writing is slow.\n\nLast words.\n";
    assert_eq!(desk.text(cx), with);
    assert_eq!(says(&desk, cx), "Paragraph restored.");
    // What the note said before is a version, and it stays open.
    assert!(is_open(&desk, cx));
    assert!(versions(&desk, "a.md", cx).contains(&SECOND.to_owned()));
    desk.workspace
        .update_in(cx, |this, window, cx| this.undo_restoring(window, cx));
    settle(&desk, cx);
    assert_eq!(desk.text(cx), SECOND);
    assert_eq!(says(&desk, cx), "");
}

#[gpui::test]
async fn the_whole_note_comes_back(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore_version(window, cx));
    settle(&desk, cx);
    assert_eq!(desk.text(cx), FIRST);
    assert!(!is_open(&desk, cx));
    let said = says(&desk, cx);
    assert!(said.starts_with("Restored from "), "{said}");
    assert!(said.ends_with("What you had is in Version History."));
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), FIRST);
    assert!(versions(&desk, "a.md", cx).contains(&SECOND.to_owned()));
    desk.workspace
        .update_in(cx, |this, window, cx| this.undo_restoring(window, cx));
    settle(&desk, cx);
    assert_eq!(desk.text(cx), SECOND);
    // Back to where it was pressed.
    assert!(is_open(&desk, cx));
}

#[gpui::test]
async fn there_is_nothing_to_undo_once_more_is_written(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore_version(window, cx));
    settle(&desk, cx);
    cx.simulate_input("x");
    cx.run_until_parked();
    assert_eq!(says(&desk, cx), "");
    let now = desk.text(cx);
    desk.workspace
        .update_in(cx, |this, window, cx| this.undo_restoring(window, cx));
    assert_eq!(desk.text(cx), now);
}

#[gpui::test]
async fn two_versions_are_compared(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    desk.workspace.update(cx, |this, cx| {
        this.compare_versions(cx);
    });
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [FIRST, SECOND]);
}

#[gpui::test]
async fn deleting_asks_first(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    let question = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, _| {
            let asked = this.questions.asked();
            asked.map(|(title, says)| (title.to_owned(), says.to_owned()))
        })
    };
    cx.dispatch_action(DeleteVersions);
    cx.run_until_parked();
    let (title, _) = question(cx).unwrap();
    assert_eq!(title, "Delete this note\u{2019}s history?");
    // Return says no, and so does Escape.
    cx.simulate_keystrokes("escape");
    settle(&desk, cx);
    assert_eq!(question(cx), None);
    assert!(is_open(&desk, cx));
    assert_eq!(versions(&desk, "a.md", cx), [FIRST]);
    cx.dispatch_action(DeleteVersions);
    cx.run_until_parked();
    desk.workspace
        .update_in(cx, |this, window, cx| this.answer_yes(window, cx));
    settle(&desk, cx);
    assert_eq!(says(&desk, cx), "History deleted.");
    assert!(!is_open(&desk, cx));
    assert_eq!(versions(&desk, "a.md", cx), [""; 0]);
    assert_eq!(desk.text(cx), SECOND);
}

#[gpui::test]
async fn a_passage_goes_from_every_version(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", SECOND)], cx);
    keep(&desk, "a.md", FIRST, 7200, cx);
    keep(
        &desk,
        "a.md",
        "The pleasure of writing is slow.\n\nMore.\n",
        3600,
        cx,
    );
    desk.show("a.md", cx);
    cx.dispatch_action(ShowVersions);
    settle(&desk, cx);
    cx.dispatch_action(DeletePassage);
    cx.run_until_parked();
    let asked = desk.workspace.read_with(cx, |this, _| {
        this.questions.asked().map(|(_, says)| says.to_owned())
    });
    let asked = asked.unwrap();
    assert!(
        asked.starts_with("\u{201c}The pleasure of writing is slow.\u{201d} will be deleted for good from 2 previous versions"),
        "{asked}"
    );
    desk.workspace
        .update_in(cx, |this, window, cx| this.answer_yes(window, cx));
    settle(&desk, cx);
    assert!(
        versions(&desk, "a.md", cx)
            .iter()
            .all(|it| !it.contains("pleasure"))
    );
    assert!(texts(&desk, cx).iter().all(|it| !it.contains("pleasure")));
}

#[gpui::test]
async fn a_deleted_note_comes_back_from_its_versions(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", SECOND), ("b.md", "b")], cx);
    keep(&desk, "a.md", FIRST, 3600, cx);
    desk.show("b.md", cx);
    fs::remove_file(desk.path("a.md")).unwrap();
    let note = desk.path("a.md");
    let asked = desk.workspace.read_with(cx, |this, _| {
        this.keeper.ask({
            let note = note.clone();
            move |history| {
                let id = history.of(&note);
                history.trashed(&note, SystemTime::now()).unwrap();
                id
            }
        })
    });
    let id = asked.recv().unwrap();
    desk.workspace.update_in(cx, |this, window, cx| {
        this.show_version(&note, id, None, None, window, cx);
    });
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [FIRST]);
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore_version(window, cx));
    settle(&desk, cx);
    desk.wait(cx);
    assert_eq!(says(&desk, cx), "Note restored.");
    assert_eq!(desk.read("a.md"), FIRST);
    assert_eq!(desk.text(cx), FIRST);
    assert_eq!(versions(&desk, "a.md", cx), [FIRST]);
}

#[gpui::test]
async fn another_note_ends_it(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    desk.show("b.md", cx);
    settle(&desk, cx);
    assert!(!is_open(&desk, cx));
}

/// Which passages a search found: whose they are, and the words shown.
fn found(desk: &Desk, cx: &mut VisualTestContext) -> Vec<(String, String)> {
    desk.workspace.read_with(cx, |this, _| {
        let hits = this.search.iter().flat_map(|it| it.past.hits.iter());
        hits.map(|hit| (store::title(&hit.note), hit.snippet.text.clone()))
            .collect()
    })
}

fn look_for(words: &str, desk: &Desk, cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.dispatch_action(SearchNotes);
    cx.simulate_input(words);
    settle(desk, cx);
}

#[gpui::test]
async fn a_search_finds_what_was_deleted_and_goes_there(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", SECOND), ("b.md", "writing")], cx);
    keep(&desk, "a.md", FIRST, 3600, cx);
    keep(&desk, "a.md", SECOND, 1800, cx);
    desk.show("a.md", cx);
    look_for("writing", &desk, cx);
    assert_eq!(desk.rows(cx), ["b"]);
    let passage = "The pleasure of writing is slow.";
    assert_eq!(found(&desk, cx), [("a".into(), passage.into())]);
    // The arrow keys go from the notes to the versions, and Return opens one.
    cx.simulate_keystrokes("down down");
    settle(&desk, cx);
    assert!(!is_open(&desk, cx));
    cx.simulate_keystrokes("enter");
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [FIRST]);
    // Back in the search, where it was.
    cx.simulate_keystrokes("escape");
    settle(&desk, cx);
    assert!(!is_open(&desk, cx));
    assert_eq!(found(&desk, cx).len(), 1);
    assert_eq!(
        desk.workspace.read_with(cx, |this, _| this.on_past()),
        Some(0)
    );
    // What a note says isn't among them, nor what it says again.
    look_for("words", &desk, cx);
    assert_eq!(found(&desk, cx), []);
    cx.simulate_keystrokes("escape");
    desk.show("a.md", cx);
    cx.dispatch_action(crate::editor::SelectAll);
    cx.simulate_input(passage);
    look_for("writing", &desk, cx);
    assert_eq!(found(&desk, cx), []);
}

#[gpui::test]
async fn a_search_finds_notes_that_are_gone_until_they_are_deleted(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("b.md", "b")], cx);
    keep(&desk, "gone.md", FIRST, 3600, cx);
    let gone = desk.path("gone.md");
    desk.workspace
        .read_with(cx, |this, _| {
            this.keeper
                .ask(move |history| history.trashed(&gone, SystemTime::now()))
        })
        .recv()
        .unwrap()
        .unwrap();
    look_for("morning", &desk, cx);
    assert!(desk.rows(cx).is_empty());
    assert_eq!(found(&desk, cx).len(), 1);
    // With no notes, Return opens the first of them.
    cx.simulate_keystrokes("enter");
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [FIRST]);
    cx.dispatch_action(DeleteVersions);
    cx.run_until_parked();
    desk.workspace
        .update_in(cx, |this, window, cx| this.answer_yes(window, cx));
    settle(&desk, cx);
    assert!(!is_open(&desk, cx));
    assert_eq!(found(&desk, cx), []);
}

fn question(desk: &Desk, cx: &mut VisualTestContext) -> Option<(String, String)> {
    desk.workspace.read_with(cx, |this, _| {
        let asked = this.questions.asked();
        asked.map(|(title, says)| (title.to_owned(), says.to_owned()))
    })
}

#[gpui::test]
async fn keeping_versions_for_less_asks_before_it_deletes(cx: &mut TestAppContext) {
    const DAY: u64 = 24 * 60 * 60;
    let (desk, cx) = Desk::open(&[("a.md", SECOND)], cx);
    keep(&desk, "a.md", FIRST, 200 * DAY, cx);
    keep(&desk, "a.md", "Ferry\n", 100 * DAY, cx);
    keep(&desk, "a.md", SECOND, DAY, cx);
    cx.dispatch_action(ShowVersionSettings);
    settle(&desk, cx);
    let choose = |on, keep, cx: &mut VisualTestContext| {
        desk.workspace.update_in(cx, |this, window, cx| {
            this.keep_versions(on, keep, window, cx);
        });
        settle(&desk, cx);
    };
    let kept = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, _| {
            let settings = &this.settings;
            (settings.version_history, settings.keep_versions)
        })
    };
    // Nothing is too old for this, so there is nothing to ask.
    choose(true, Keep::HalfYear, cx);
    assert_eq!(question(&desk, cx), None);
    assert_eq!(kept(cx), (true, Keep::HalfYear));
    choose(true, Keep::Month, cx);
    let (title, says) = question(&desk, cx).unwrap();
    assert_eq!(title, "Keep versions for 1 month?");
    assert!(says.starts_with("1 older version will be"), "{says}");
    // No is no.
    cx.simulate_keystrokes("escape");
    settle(&desk, cx);
    assert_eq!(kept(cx), (true, Keep::HalfYear));
    assert_eq!(versions(&desk, "a.md", cx).len(), 3);
    // Off deletes nothing, and on again asks as well.
    choose(false, Keep::Month, cx);
    assert_eq!(kept(cx), (false, Keep::Month));
    assert_eq!(versions(&desk, "a.md", cx).len(), 3);
    choose(true, Keep::Month, cx);
    assert!(question(&desk, cx).is_some());
    desk.workspace
        .update_in(cx, |this, window, cx| this.answer_yes(window, cx));
    settle(&desk, cx);
    assert_eq!(kept(cx), (true, Keep::Month));
    // The original settings leave this alone.
    desk.workspace
        .update_in(cx, |this, window, cx| this.turn_back(window, cx));
    assert_eq!(kept(cx), (true, Keep::Month));
}

#[gpui::test]
async fn every_version_can_be_deleted_in_settings(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", SECOND)], cx);
    keep(&desk, "a.md", FIRST, 3600, cx);
    keep(&desk, "gone.md", FIRST, 3600, cx);
    let gone = desk.path("gone.md");
    let asked = desk.workspace.read_with(cx, |this, _| {
        this.keeper
            .ask(move |history| history.trashed(&gone, SystemTime::now()))
    });
    asked.recv().unwrap().unwrap();
    cx.dispatch_action(ShowVersionSettings);
    settle(&desk, cx);
    let totals = |cx: &mut VisualTestContext| {
        let totals = desk.workspace.read_with(cx, |this, _| this.totals.unwrap());
        (totals.notes, totals.gone_notes, totals.versions)
    };
    assert_eq!(totals(cx), (2, 1, 2));
    let yes = |cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.answer_yes(window, cx));
        settle(&desk, cx);
    };
    desk.workspace
        .update_in(cx, |this, window, cx| this.delete_gone(window, cx));
    let (_, asked) = question(&desk, cx).unwrap();
    assert!(asked.starts_with("1 version of 1 note will be"), "{asked}");
    assert_eq!(totals(cx), (2, 1, 2));
    yes(cx);
    assert_eq!(totals(cx), (1, 0, 1));
    desk.workspace
        .update_in(cx, |this, window, cx| this.delete_all_versions(window, cx));
    // From the keyboard: Cancel comes first, and the other after it.
    cx.run_until_parked();
    super::settings_tests::keys("tab enter", cx);
    settle(&desk, cx);
    assert_eq!(totals(cx), (0, 0, 0));
    assert_eq!(says(&desk, cx), "All previous versions deleted.");
    assert_eq!(desk.read("a.md"), SECOND);
}

#[gpui::test]
async fn discarding_lets_go_of_the_copy_once_there_is_a_version(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "start"), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("not saved ");
    fs::remove_file(desk.path("a.md")).unwrap();
    desk.wait(cx);
    assert_eq!(desk.trouble(cx).as_deref(), Some("Missing"));
    let (recovery, keeper) = desk.workspace.read_with(cx, |this, _| {
        (this.paths.recovery.clone(), this.keeper.clone())
    });
    let path = desk.path("a.md");
    let copy = || recovery::read(&recovery, &path);
    assert!(copy().is_some());
    // The versions are busy with something else.
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let busy = keeper.ask(move |_| wait.recv());
    desk.workspace
        .update_in(cx, |this, window, cx| this.discard(window, cx));
    cx.run_until_parked();
    assert!(copy().is_some(), "gone before there was a version");
    go.send(()).unwrap();
    let _ = busy.recv();
    let id = path.clone();
    let last = keeper.ask(move |history| {
        let id = history.of(&id).unwrap();
        history.read(&id).unwrap().last().unwrap().1.to_string()
    });
    assert!(last.recv().unwrap().contains("not saved"));
    assert_eq!(copy(), None);
}

/// The year they are kept for by default isn't what this writer chose.
#[gpui::test]
async fn settings_that_cannot_be_read_delete_no_versions(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", SECOND)], cx);
    let day = 24 * 60 * 60;
    let settings = desk
        .workspace
        .read_with(cx, |this, _| this.paths.settings.clone());
    keep(&desk, "a.md", FIRST, 3 * 365 * day, cx);
    keep(&desk, "a.md", SECOND, 2 * 365 * day, cx);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(settings, "keep = = forever").unwrap();
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    settle(&desk, cx);
    assert_eq!(versions(&desk, "a.md", cx), [FIRST, SECOND]);
}

fn put_ahead(desk: &Desk, words: &str, cx: &mut VisualTestContext) {
    let editor = desk
        .workspace
        .read_with(cx, |this, _| this.note.as_ref().unwrap().editor.clone());
    editor.update(cx, |editor, cx| editor.put(0..0, words, cx));
}

#[gpui::test]
async fn words_that_no_file_has_yet_are_a_version_before_another_comes_back(
    cx: &mut TestAppContext,
) {
    let (desk, cx) = with_history(cx);
    put_ahead(&desk, "Just now. ", cx);
    desk.workspace
        .update_in(cx, |this, window, cx| this.restore_version(window, cx));
    settle(&desk, cx);
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), FIRST);
    let now = format!("Just now. {SECOND}");
    assert!(versions(&desk, "a.md", cx).contains(&now));
}

#[gpui::test]
async fn a_paragraph_never_comes_back_over_other_words(cx: &mut TestAppContext) {
    let (desk, cx) = with_history(cx);
    // The page beside it is still of the note as it was.
    desk.workspace.update_in(cx, |this, window, cx| {
        let editor = this.note.as_ref().unwrap().editor.clone();
        editor.update(cx, |editor, cx| editor.put(0..0, "New at the top.\n\n", cx));
        this.restore_row(1, window, cx);
    });
    settle(&desk, cx);
    assert_eq!(desk.text(cx), format!("New at the top.\n\n{SECOND}"));
}

#[gpui::test]
async fn one_version_goes_and_the_others_stay(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", SECOND)], cx);
    keep(&desk, "a.md", LONG, 7200, cx);
    keep(&desk, "a.md", FIRST, 3600, cx);
    desk.show("a.md", cx);
    cx.dispatch_action(ShowVersions);
    settle(&desk, cx);
    assert_eq!(texts(&desk, cx), [FIRST]);
    cx.dispatch_action(DeleteVersion);
    cx.run_until_parked();
    desk.workspace
        .update_in(cx, |this, window, cx| this.answer_yes(window, cx));
    settle(&desk, cx);
    assert_eq!(says(&desk, cx), "Version deleted.");
    assert_eq!(versions(&desk, "a.md", cx), [LONG]);
}
