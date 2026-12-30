use super::settings_tests::keys;
use super::tests::Desk;
use super::*;
use crate::editor::Editor;
use gpui::{Modifiers, MouseMoveEvent, Pixels, Point, TestAppContext, VisualTestContext, point};
use std::fs;

const WAIT: Duration = Duration::from_millis(1200);

fn wait(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(WAIT);
    cx.run_until_parked();
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::keys::here(keys));
    cx.run_until_parked();
}

fn write(words: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(words);
    cx.run_until_parked();
}

fn act(action: impl Action, cx: &mut VisualTestContext) {
    cx.dispatch_action(action);
    cx.run_until_parked();
}

fn name(desk: &Desk, cx: &mut VisualTestContext) -> String {
    let path = desk
        .workspace
        .read_with(cx, |this, _| this.note.as_ref().unwrap().path.clone());
    store::title(&path)
}

fn beside(desk: &Desk, cx: &mut VisualTestContext) -> Option<String> {
    desk.workspace.read_with(cx, |this, _| {
        this.other.as_ref().map(|note| store::title(&note.path))
    })
}

fn listed(desk: &Desk, cx: &mut VisualTestContext) -> Option<Vec<String>> {
    desk.workspace.read_with(cx, |this, _| this.links.listed())
}

fn card(desk: &Desk, cx: &mut VisualTestContext) -> Option<(String, bool)> {
    desk.workspace.read_with(cx, |this, _| this.links.card())
}

fn message(desk: &Desk, cx: &mut VisualTestContext) -> String {
    desk.workspace.read_with(cx, |this, _| {
        let message = this.message.as_ref();
        message.map_or(String::new(), |(_, text)| text.to_string())
    })
}

fn editor(desk: &Desk, cx: &mut VisualTestContext) -> Entity<Editor> {
    desk.workspace
        .read_with(cx, |this, _| this.note.as_ref().unwrap().editor.clone())
}

/// Puts the caret into some words, after their first letter.
fn caret(desk: &Desk, words: &str, cx: &mut VisualTestContext) {
    let at = desk.text(cx).find(words).unwrap() + 1;
    editor(desk, cx).update(cx, |editor, cx| {
        let place = Selection::caret(at);
        editor.restore_place((place, Scroll::default()));
        cx.notify();
    });
    cx.run_until_parked();
}

/// The middle of some words of the note.
fn spot(desk: &Desk, words: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
    let editor = editor(desk, cx);
    editor.read_with(cx, |editor, _| {
        let at = editor.text().to_string().find(words).unwrap();
        let place = editor.place_of(&(at..at + words.len())).unwrap();
        point(place.center().x, place.center().y)
    })
}

/// ⌘, or Ctrl where that is the main one.
fn main(cx: &mut VisualTestContext) -> Modifiers {
    cx.update(|_, cx| Modifiers::secondary_key(cx))
}

fn click(at: Point<Pixels>, modifiers: Modifiers, cx: &mut VisualTestContext) {
    cx.simulate_click(at, modifiers);
    cx.run_until_parked();
    wait(cx);
}

fn point_at(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers: Modifiers::none(),
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn brackets_find_a_note_to_link_to(cx: &mut TestAppContext) {
    let notes = [("a.md", ""), ("Rose garden.md", "x"), ("Old roses.md", "y")];
    let (desk, cx) = Desk::open(&notes, cx);
    desk.show("a.md", cx);
    write("See [", cx);
    assert_eq!(listed(&desk, cx), None);
    write("[", cx);
    // The note itself isn't among them.
    let mut all = listed(&desk, cx).unwrap();
    all.sort();
    assert_eq!(all, ["Old roses", "Rose garden"]);
    write("rose", cx);
    let found = listed(&desk, cx).unwrap();
    assert_eq!(found, ["Rose garden", "Old roses", "+rose"]);
    press("down enter", cx);
    assert_eq!(desk.text(cx), "See [Old roses](Old%20roses.md) ");
    assert_eq!(listed(&desk, cx), None);
    write("now", cx);
    assert_eq!(desk.text(cx), "See [Old roses](Old%20roses.md) now");
    // It is one step.
    press("cmd-z cmd-z", cx);
    assert_eq!(desk.text(cx), "See [[rose");

    // Escape leaves what is typed, and the list stays away from it.
    press("escape", cx);
    write(" x", cx);
    assert_eq!(listed(&desk, cx), None);
    press("enter", cx);
    assert!(desk.text(cx).starts_with("See [[rose x\n"));
    write("[[", cx);
    assert!(listed(&desk, cx).is_some());
    press("left left", cx);
    assert_eq!(listed(&desk, cx), None);
}

#[gpui::test]
async fn a_link_can_make_its_note(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("T/a.md", ""), ("b.md", "")], cx);
    desk.show("T/a.md", cx);
    act(ToggleSource, cx);
    write("[[Plan B", cx);
    assert_eq!(listed(&desk, cx).unwrap(), ["+Plan B"]);
    press("tab", cx);
    wait(cx);
    assert_eq!(desk.text(cx), "[Plan B](Plan%20B.md) ");
    assert_eq!(desk.read("T/Plan B.md"), "");
    assert_eq!(name(&desk, cx), "a");
    // Something no file can be called makes none.
    write("[[a/b", cx);
    assert_eq!(listed(&desk, cx), None);
    // In code it is what it is.
    desk.show("b.md", cx);
    write("`` ", cx);
    press("left left", cx);
    write("[[", cx);
    wait(cx);
    assert_eq!(listed(&desk, cx), None);
}

#[gpui::test]
async fn a_press_goes_where_a_link_leads(cx: &mut TestAppContext) {
    let notes = [
        (
            "a.md",
            "one [two words](b.md) three\n\n[[c]] and [w](https://a.b)",
        ),
        ("b.md", "# b\n\nthe start of it"),
        ("c.md", ""),
    ];
    let (desk, cx) = Desk::open(&notes, cx);
    desk.show("a.md", cx);
    wait(cx);
    let at = spot(&desk, "two words", cx);
    // With ⌘ beside this one, and again only goes there.
    click(at, main(cx), cx);
    assert_eq!(name(&desk, cx), "b");
    assert_eq!(beside(&desk, cx).unwrap(), "a");
    act(LeftPage, cx);
    let at = spot(&desk, "two words", cx);
    click(at, main(cx), cx);
    assert_eq!(name(&desk, cx), "b");
    act(LeftPage, cx);
    act(TwoPages, cx);
    wait(cx);
    assert_eq!(name(&desk, cx), "a");
    let at = spot(&desk, "two words", cx);
    click(at, Modifiers::none(), cx);
    assert_eq!(name(&desk, cx), "b");
    act(GoBack, cx);
    wait(cx);
    assert_eq!(name(&desk, cx), "a");
    // From the keyboard, at the caret.
    caret(&desk, "c]]", cx);
    act(OpenLink, cx);
    wait(cx);
    assert_eq!(name(&desk, cx), "c");

    // Where the Markdown shows a press is for writing.
    desk.show("a.md", cx);
    act(ToggleSource, cx);
    let at = spot(&desk, "two words", cx);
    click(at, Modifiers::none(), cx);
    assert_eq!(name(&desk, cx), "a");
    click(at, main(cx), cx);
    assert_eq!(name(&desk, cx), "b");
}

#[gpui::test]
async fn resting_on_a_link_shows_its_note(cx: &mut TestAppContext) {
    let notes = [
        ("a.md", "one [two words](b.md) three [gone](d.md)"),
        ("b.md", "# b\n\nthe start of it"),
    ];
    let (desk, cx) = Desk::open(&notes, cx);
    desk.show("a.md", cx);
    wait(cx);
    let at = spot(&desk, "two words", cx);
    point_at(at, cx);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(card(&desk, cx), None);
    wait(cx);
    assert_eq!(card(&desk, cx), Some(("b".into(), false)));
    // Onto the card it stays, and away from both it goes.
    point_at(at + point(px(0.), px(40.)), cx);
    wait(cx);
    assert!(card(&desk, cx).is_some());
    point_at(at + point(px(0.), px(420.)), cx);
    wait(cx);
    assert_eq!(card(&desk, cx), None);

    // A link to nothing says so at once when it is pressed.
    let at = spot(&desk, "gone", cx);
    click(at, Modifiers::none(), cx);
    assert_eq!(card(&desk, cx), Some(("d".into(), true)));
    assert_eq!(name(&desk, cx), "a");
    write("x", cx);
    assert_eq!(card(&desk, cx), None);
}

#[gpui::test]
async fn a_link_to_nothing_can_be_settled_from_the_keyboard(cx: &mut TestAppContext) {
    let text = "[gone](d.md) x [[Old|that]] y [z](e.md)";
    let (desk, cx) = Desk::open(&[("a.md", text), ("new one.md", "")], cx);
    desk.show("a.md", cx);
    wait(cx);
    // Create It is where the keyboard comes.
    let to = |words: &str, cx: &mut VisualTestContext| {
        caret(&desk, words, cx);
        act(OpenLink, cx);
    };
    to("gone", cx);
    assert_eq!(card(&desk, cx), Some(("d".into(), true)));
    press("escape", cx);
    assert_eq!(card(&desk, cx), None);
    act(OpenLink, cx);
    keys("enter", cx);
    wait(cx);
    assert_eq!(desk.read("d.md"), "");
    assert_eq!(name(&desk, cx), "a");
    act(OpenLink, cx);
    wait(cx);
    assert_eq!(name(&desk, cx), "d");
    act(GoBack, cx);
    wait(cx);

    // Another note for it, with the words as they were.
    to("that", cx);
    assert_eq!(card(&desk, cx), Some(("Old".into(), true)));
    keys("tab enter", cx);
    let open = desk
        .workspace
        .read_with(cx, |this, _| this.finder.is_some());
    assert!(open, "{:?}", card(&desk, cx));
    write("new one", cx);
    press("enter", cx);
    wait(cx);
    assert!(
        desk.text(cx).contains("x [[new one|that]] y"),
        "{}",
        desk.text(cx)
    );
    assert_eq!(name(&desk, cx), "a");

    to("z](", cx);
    keys("tab tab enter", cx);
    assert!(desk.text(cx).ends_with("y z"), "{}", desk.text(cx));
}

#[gpui::test]
async fn links_follow_a_note_that_is_renamed(cx: &mut TestAppContext) {
    let notes = [
        ("a.md", "see [b](b.md) and [[b]]"),
        ("c.md", "to [b](b.md)"),
        ("T/d.md", "[b](../b.md)"),
        ("b.md", "[me](b.md)"),
    ];
    let (desk, cx) = Desk::open(&notes, cx);
    desk.show("b.md", cx);
    desk.workspace.update_in(cx, |this, window, cx| {
        let path = this.note.as_ref().unwrap().path.clone();
        this.open_at(&path.with_file_name("a.md"), Spot::Beside, true, window, cx);
    });
    wait(cx);
    write("new ", cx);
    let from = desk.path("b.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(from, Change::Title("n m".into()), window, cx);
    });
    cx.run_until_parked();
    let says = message(&desk, cx);
    assert_eq!(says, "Updated links in 4 notes.");
    assert_eq!(
        desk.text(cx),
        "new see [n m](n%20m.md) and [[n m]]".replace("[n m](", "[b](")
    );
    assert_eq!(desk.read("c.md"), "to [b](n%20m.md)");
    assert_eq!(desk.read("T/d.md"), "[b](../n%20m.md)");
    // Both that are open are saved in their own time.
    desk.wait(cx);
    assert_eq!(desk.read("n m.md"), "[me](n%20m.md)");
    assert_eq!(desk.read("a.md"), desk.text(cx));

    desk.workspace
        .update_in(cx, |this, window, cx| this.undo_links(window, cx));
    cx.run_until_parked();
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "new see [b](b.md) and [[b]]");
    assert_eq!(desk.read("c.md"), "to [b](b.md)");
    assert_eq!(desk.read("n m.md"), "[me](b.md)");
    assert!(!fs::exists(desk.path("b.md")).unwrap());
}

#[gpui::test]
async fn links_go_back_in_a_note_that_was_opened_since(cx: &mut TestAppContext) {
    let notes = [("a.md", "a"), ("c.md", "to [b](b.md)"), ("b.md", "")];
    let (desk, cx) = Desk::open(&notes, cx);
    desk.show("a.md", cx);
    let from = desk.path("b.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(from, Change::Title("n".into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(desk.read("c.md"), "to [b](n.md)");
    desk.show("c.md", cx);
    write("more ", cx);
    desk.workspace
        .update_in(cx, |this, window, cx| this.undo_links(window, cx));
    cx.run_until_parked();
    desk.wait(cx);
    assert_eq!(desk.read("c.md"), "more to [b](b.md)");
    assert_eq!(desk.trouble(cx), None);
}

#[gpui::test]
async fn a_new_link_never_goes_over_other_words(cx: &mut TestAppContext) {
    let notes = [("a.md", "x [[Old|that]] y"), ("new one.md", "")];
    let (desk, cx) = Desk::open(&notes, cx);
    desk.show("a.md", cx);
    wait(cx);
    caret(&desk, "that", cx);
    act(OpenLink, cx);
    keys("tab enter", cx);
    write("new one", cx);
    // Another program writes the note while the other one is looked for.
    let theirs = "Words that stand where the link was before.";
    fs::write(desk.path("a.md"), theirs).unwrap();
    desk.look(cx);
    assert_eq!(desk.text(cx), theirs);
    press("enter", cx);
    wait(cx);
    assert_eq!(desk.text(cx), theirs);
}
