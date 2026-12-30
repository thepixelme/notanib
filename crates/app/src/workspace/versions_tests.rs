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
