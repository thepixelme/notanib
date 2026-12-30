use super::outline::Listed;
use super::tests::Desk;
use super::*;
use gpui::{TestAppContext, VisualTestContext, size};
use std::fs;

const NOTE: &str =
    "# House\n\nwords\n\n## Rooms\n\nwords\n\n### Kitchen\n\nwords\n\n## Garden\n\nend";

fn wait(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_millis(700));
        cx.run_until_parked();
    }
}

fn act(action: impl Action, cx: &mut VisualTestContext) {
    cx.dispatch_action(action);
    wait(cx);
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::keys::here(keys));
    wait(cx);
}

fn listed(desk: &Desk, cx: &mut VisualTestContext) -> Listed {
    desk.workspace
        .read_with(cx, |this, _| this.outline.listed())
}

fn shown(desk: &Desk, cx: &mut VisualTestContext) -> (bool, bool, bool) {
    desk.workspace.update_in(cx, |this, window, _| {
        let over = this.outline_shown() && this.outline_over(window);
        (this.outline_shown(), over, this.list_shown())
    })
}

fn name(desk: &Desk, cx: &mut VisualTestContext) -> String {
    desk.workspace.read_with(cx, |this, _| {
        store::title(&this.note.as_ref().unwrap().path)
    })
}

fn caret(desk: &Desk, cx: &mut VisualTestContext) -> usize {
    desk.workspace.read_with(cx, |this, cx| {
        let editor = &this.note.as_ref().unwrap().editor;
        editor.read(cx).place().0.head
    })
}

fn writes(desk: &Desk, cx: &mut VisualTestContext) -> bool {
    desk.workspace.update_in(cx, |this, window, cx| {
        let editor = &this.note.as_ref().unwrap().editor;
        editor.focus_handle(cx).is_focused(window)
    })
}

#[gpui::test]
async fn it_lists_the_headings_and_what_links_here(cx: &mut TestAppContext) {
    let notes = [
        ("a.md", NOTE),
        (
            "b.md",
            "First. I live in [this house](a.md#rooms), mostly. Last.",
        ),
        ("c.md", "nothing"),
    ];
    let (desk, cx) = Desk::open(&notes, cx);
    cx.simulate_resize(size(px(1300.), px(800.)));
    desk.show("a.md", cx);
    wait(cx);
    assert_eq!(shown(&desk, cx), (false, false, true));
    act(ToggleOutline, cx);
    assert_eq!(shown(&desk, cx), (true, false, true));
    let (headings, under, backs) = listed(&desk, cx);
    assert_eq!(headings, ["House", " Rooms", "  Kitchen", " Garden"]);
    assert_eq!(under, Some(0));
    let says = "I live in this house, mostly. Last.".to_owned();
    assert_eq!(backs, [("b".into(), says, "this house".into())]);

    // The keyboard is in it, on the heading the writer is under.
    press("down down enter", cx);
    let end = NOTE.find("Kitchen").unwrap() + "Kitchen".len();
    assert_eq!(caret(&desk, cx), end);
    assert!(writes(&desk, cx));
    assert_eq!(listed(&desk, cx).1, Some(2));

    // It keeps up with what is written.
    cx.simulate_input(" and more");
    wait(cx);
    assert_eq!(listed(&desk, cx).0[2], "  Kitchen and more");
    fs::write(desk.path("c.md"), "see [[a]]").unwrap();
    desk.look(cx);
    wait(cx);
    let backs = listed(&desk, cx).2;
    assert_eq!(backs.len(), 2, "{backs:?}");

    // The same command goes back to it, and then puts it away.
    act(ToggleOutline, cx);
    assert!(shown(&desk, cx).0 && !writes(&desk, cx));
    press("escape", cx);
    assert!(shown(&desk, cx).0 && writes(&desk, cx));
    act(ToggleOutline, cx);
    act(ToggleOutline, cx);
    assert!(!shown(&desk, cx).0 && writes(&desk, cx));

    // With nothing to say it says that.
    desk.show("c.md", cx);
    act(ToggleOutline, cx);
    let (headings, under, _) = listed(&desk, cx);
    assert_eq!((headings.len(), under), (0, None));
}

#[gpui::test]
async fn a_backlink_opens_its_note(cx: &mut TestAppContext) {
    let notes = [("a.md", "# x"), ("b.md", "[to a](a.md)")];
    let (desk, cx) = Desk::open(&notes, cx);
    cx.simulate_resize(size(px(1300.), px(800.)));
    desk.show("a.md", cx);
    wait(cx);
    act(ToggleOutline, cx);
    press("end enter", cx);
    assert_eq!(name(&desk, cx), "b");
    act(GoBack, cx);
    assert_eq!(name(&desk, cx), "a");
    act(ToggleOutline, cx);
    press("end cmd-enter", cx);
    assert_eq!(name(&desk, cx), "b");
    // Now there are two, and the list of notes makes room.
    assert_eq!(shown(&desk, cx), (true, false, false));
    act(ToggleSidebar, cx);
    assert_eq!(shown(&desk, cx), (false, false, true));
    act(ToggleOutline, cx);
    assert_eq!(shown(&desk, cx), (true, false, false));
    act(ToggleOutline, cx);
    assert_eq!(shown(&desk, cx), (false, false, true));
}

#[gpui::test]
async fn it_lies_over_a_page_without_the_room(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", NOTE)], cx);
    cx.simulate_resize(size(px(560.), px(800.)));
    desk.show("a.md", cx);
    wait(cx);
    act(ToggleOutline, cx);
    assert_eq!(shown(&desk, cx), (true, true, false));
    // Only one of the two lies there, and choosing closes it.
    act(ToggleSidebar, cx);
    assert_eq!(shown(&desk, cx), (false, false, true));
    act(ToggleOutline, cx);
    assert_eq!(shown(&desk, cx), (true, true, false));
    press("end enter", cx);
    assert_eq!(shown(&desk, cx), (false, false, false));
    assert_eq!(caret(&desk, cx), NOTE.find("Garden").unwrap() + 6);
    // Focus and Version History don't have it, and leave it as it was.
    cx.simulate_resize(size(px(1300.), px(800.)));
    act(ToggleOutline, cx);
    press("escape", cx);
    act(ToggleFocus, cx);
    assert!(!shown(&desk, cx).0);
    act(ToggleFocus, cx);
    assert!(shown(&desk, cx).0);
    act(ShowVersions, cx);
    assert!(!shown(&desk, cx).0);
    press("escape", cx);
    assert!(shown(&desk, cx).0);
}

#[gpui::test]
async fn it_marks_what_is_being_read(cx: &mut TestAppContext) {
    let part = |ix: usize| format!("## Part {ix}\n\n{}", "words\n\n".repeat(30));
    let text: String = (0..12).map(part).collect();
    let (desk, cx) = Desk::open(&[("a.md", &text)], cx);
    cx.simulate_resize(size(px(1300.), px(800.)));
    desk.show("a.md", cx);
    act(ToggleOutline, cx);
    press("end enter", cx);
    assert_eq!(listed(&desk, cx).1, Some(11));
    let line = |desk: &Desk, cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, cx| {
            let editor = &this.note.as_ref().unwrap().editor;
            editor.read(cx).place().1.line
        })
    };
    // It went there with a little above it.
    let heading = text[..text.find("## Part 11").unwrap()].lines().count();
    let top = line(&desk, cx);
    assert!((heading - 3..=heading).contains(&top), "{top} {heading}");
    // Scrolling back goes through the others, and the caret stays.
    let at = gpui::point(px(700.), px(400.));
    for _ in 0..20 {
        cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(400.))),
            ..Default::default()
        });
        cx.run_until_parked();
    }
    let under = listed(&desk, cx).1.unwrap();
    assert!(under < 9, "{under}");
}
