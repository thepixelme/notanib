//! Notes that get another path, or another note's, while something else goes on.

use super::tests::Desk;
use super::*;
use gpui::TestAppContext;
use std::fs;

#[gpui::test]
async fn kept_words_are_shown_after_a_new_name(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "b")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("mine");
    fs::write(desk.path("a.md"), "theirs").unwrap();
    desk.wait(cx);
    desk.show("b.md", cx);
    let kept = |desk: &Desk, cx: &mut gpui::VisualTestContext| {
        desk.workspace.read_with(cx, |this, _| this.kept.clone())
    };
    assert_eq!(kept(&desk, cx), [desk.path("a.md")]);
    let path = desk.path("a.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(path, Change::Title("c".into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(kept(&desk, cx), [desk.path("c.md")]);
    desk.workspace
        .update_in(cx, |this, window, cx| this.show_kept(window, cx));
    cx.run_until_parked();
    assert_eq!(desk.text(cx), "mine");
}

/// It is opened just as its new name is on its way to the disk.
#[gpui::test(iterations = 40)]
async fn a_note_opened_while_it_gets_a_name(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a"), ("b.md", "b")], cx);
    desk.show("b.md", cx);
    let path = desk.path("a.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(path.clone(), Change::Title("c".into()), window, cx);
        this.open_note(&path, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(desk.text(cx), "a");
    cx.simulate_input("words ");
    desk.wait(cx);
    desk.look(cx);
    let now = desk.path("c.md");
    desk.workspace.read_with(cx, |this, _| {
        assert_eq!(this.note.as_ref().unwrap().path, now);
        assert_eq!(this.state.open.current(), Some(now.as_path()));
    });
    assert_eq!(desk.trouble(cx), None);
    assert!(desk.read("c.md").contains("words "));
    assert!(!desk.path("a.md").exists());
}

#[gpui::test]
async fn saving_over_the_note_beside_keeps_its_last_words(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a"), ("b.md", "b")], cx);
    desk.show("b.md", cx);
    let (a, b) = (desk.path("a.md"), desk.path("b.md"));
    desk.workspace.update_in(cx, |this, window, cx| {
        this.open_at(&a, Spot::Beside, true, window, cx);
    });
    cx.run_until_parked();
    let beside = desk
        .workspace
        .read_with(cx, |this, _| this.other.as_ref().unwrap().editor.clone());
    beside.update(cx, |editor, cx| editor.put(0..0, "last words ", cx));
    let keeper = desk.workspace.read_with(cx, |this, _| this.keeper.clone());
    let to = b.clone();
    desk.workspace
        .update_in(cx, |this, window, cx| this.write_as(&to, window, cx));
    cx.run_until_parked();
    assert_eq!(desk.read("b.md"), "a");
    let said = keeper.ask(move |history| {
        let id = history.of(&b).unwrap();
        let mut all = String::new();
        history.read(&id).unwrap().each(|_, text| {
            all += text;
            true
        });
        all
    });
    assert!(said.recv().unwrap().contains("last words "));
}

/// Words that are nowhere but in the recovery folder.
fn aside(desk: &Desk, cx: &mut gpui::VisualTestContext) -> PathBuf {
    desk.workspace
        .read_with(cx, |this, _| this.paths.recovery.clone())
}

#[gpui::test]
async fn unsaved_words_go_along_to_a_new_name(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a"), ("b.md", "b")], cx);
    desk.show("b.md", cx);
    let (from, to) = (desk.path("a.md"), desk.path("c.md"));
    let recovery = aside(&desk, cx);
    recovery::write(&recovery, &from, &Rope::from("unsaved")).unwrap();
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(from.clone(), Change::Title("c".into()), window, cx);
    });
    cx.run_until_parked();
    assert!(to.exists());
    assert_eq!(recovery::read(&recovery, &to), Some(Rope::from("unsaved")));
    assert_eq!(recovery::read(&recovery, &from), None);
}

/// Nothing else can tell which versions are whose: the file says something new.
#[gpui::test]
async fn versions_go_along_to_a_new_name_whatever_the_file_says(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "today"), ("b.md", "b")], cx);
    desk.show("b.md", cx);
    let (from, to) = (desk.path("a.md"), desk.path("c.md"));
    let keeper = desk.workspace.read_with(cx, |this, _| this.keeper.clone());
    let note = from.clone();
    let added = keeper.ask(move |it| it.add(&note, "last week", Why::Written, SystemTime::now()));
    assert!(added.recv().unwrap().unwrap());
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(from, Change::Title("c".into()), window, cx);
    });
    cx.run_until_parked();
    assert!(to.exists());
    let there = keeper.ask(move |history| history.of(&to).is_some());
    assert!(there.recv().unwrap());
}

#[gpui::test]
async fn one_page_that_is_safe_does_not_answer_for_the_other(cx: &mut TestAppContext) {
    for first in [true, false] {
        let cx = &mut cx.clone();
        let (desk, cx) = Desk::open(&[("a.md", "a"), ("b.md", "b")], cx);
        desk.show("a.md", cx);
        let b = desk.path("b.md");
        desk.workspace.update_in(cx, |this, window, cx| {
            this.open_at(&b, Spot::Beside, true, window, cx);
        });
        cx.run_until_parked();
        let recovery = aside(&desk, cx);
        let _ = fs::remove_dir_all(&recovery);
        fs::write(&recovery, "").unwrap();
        let (editor, path) = desk.workspace.read_with(cx, |this, _| {
            let note = if first { &this.note } else { &this.other };
            let note = note.as_ref().unwrap();
            (note.editor.clone(), note.path.clone())
        });
        editor.update(cx, |editor, cx| editor.put(0..0, "only here ", cx));
        fs::write(&path, "theirs").unwrap();
        let flush =
            |cx: &mut gpui::VisualTestContext| desk.workspace.update(cx, |this, cx| this.flush(cx));
        assert!(!flush(cx));
        fs::remove_file(&recovery).unwrap();
        assert!(flush(cx));
    }
}
