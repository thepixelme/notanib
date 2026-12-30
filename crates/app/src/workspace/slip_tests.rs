use super::slip::Slip;
use super::tests::Desk;
use super::*;
use crate::{dates, ready};
use gpui::{AnyWindowHandle, TestAppContext, VisualTestContext};
use std::fs;

/// Everything open that isn't notanib's own window.
fn others<T: 'static>(cx: &mut VisualTestContext) -> Vec<AnyWindowHandle> {
    cx.update(|_, cx| {
        let all = cx.windows().into_iter();
        all.filter(|window| window.downcast::<T>().is_some())
            .collect()
    })
}

fn hang(cx: &mut VisualTestContext) -> VisualTestContext {
    cx.update(|_, cx| {
        ready::listen(cx);
        ready::think(cx);
    });
    cx.run_until_parked();
    let slips = others::<Slip>(cx);
    assert_eq!(slips.len(), 1);
    VisualTestContext::from_window(slips[0], cx)
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    for _ in 0..3 {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(400));
    }
    cx.run_until_parked();
}

fn names(desk: &Desk, folder: &str) -> Vec<String> {
    let all = fs::read_dir(desk.path(folder)).unwrap();
    let names = all.map(|it| it.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|name| name.ends_with(".md")).collect();
    names.sort();
    names
}

#[gpui::test]
async fn a_thought_becomes_a_note(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    let slip = &mut hang(cx);
    slip.simulate_input("Buy ink");
    press("enter", slip);
    slip.simulate_input("Blue-black");
    press("cmd-enter", slip);
    assert_eq!(desk.read("Buy ink.md"), "Buy ink\nBlue-black\n");
    assert!(others::<Slip>(cx).is_empty());
    // What was being written is still there, and the thought is in the list.
    assert_eq!(desk.text(cx), "a");
    let titles = desk.workspace.read_with(cx, |this, _| {
        this.notes
            .iter()
            .map(|it| it.title.clone())
            .collect::<Vec<_>>()
    });
    assert!(titles.contains(&"Buy ink".to_owned()), "{titles:?}");
    // The next one begins empty.
    let slip = &mut hang(cx);
    press("cmd-enter", slip);
    assert!(others::<Slip>(cx).is_empty());
    assert_eq!(names(&desk, ""), ["Buy ink.md", "a.md"]);
}

#[gpui::test]
async fn a_slip_put_away_keeps_its_words(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let slip = &mut hang(cx);
    slip.simulate_input("half a tho");
    press("escape", slip);
    assert!(others::<Slip>(cx).is_empty());
    assert!(names(&desk, "").is_empty());
    let slip = &mut hang(cx);
    slip.simulate_input("ught");
    press("cmd-enter", slip);
    assert_eq!(desk.read("half a thought.md"), "half a thought\n");
}

#[gpui::test]
async fn asking_twice_gives_the_same_slip(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let slip = &mut hang(cx);
    slip.simulate_input("one ");
    let slip = &mut hang(cx);
    slip.simulate_input("two");
    // Called back while it is on its way out.
    slip.simulate_keystrokes("escape");
    let slip = &mut hang(cx);
    slip.simulate_input("!");
    press("cmd-enter", slip);
    assert_eq!(desk.read("one two!.md"), "one two!\n");
}

#[gpui::test]
async fn a_thought_joins_today(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let today = format!("Journal/{}.md", dates::file_name());
    let slip = &mut hang(cx);
    slip.simulate_input("walked");
    // On to New note, and then to Today's note.
    press("ctrl-tab ctrl-tab space", slip);
    let keystroke = gpui::Keystroke::parse("space").unwrap();
    slip.simulate_event(gpui::KeyUpEvent { keystroke });
    press("cmd-enter", slip);
    let first = desk.read(&today);
    assert!(
        first.starts_with("# ") && first.ends_with("* walked\n"),
        "{first}"
    );
    // It goes there again, and into the page if that is open, unsaved words
    // and all.
    desk.show(&today, cx);
    cx.simulate_input("typed ");
    let slip = &mut hang(cx);
    slip.simulate_input("read");
    press("cmd-enter", slip);
    desk.wait(cx);
    let both = desk.read(&today);
    assert_eq!(both, desk.text(cx));
    assert!(
        both.contains("typed ") && both.contains("* walked\n\n*"),
        "{both}"
    );
    assert!(both.ends_with("* read\n"), "{both}");
    assert_eq!(names(&desk, "Journal").len(), 1);
}

#[gpui::test]
async fn words_stay_on_the_slip_when_they_cannot_be_saved(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let slip = &mut hang(cx);
    slip.simulate_input("keep me");
    let (folder, away) = (desk.path(""), desk.dir.path().join("away"));
    fs::rename(&folder, &away).unwrap();
    press("cmd-enter", slip);
    assert_eq!(others::<Slip>(cx).len(), 1);
    fs::rename(&away, &folder).unwrap();
    press("cmd-enter", slip);
    assert_eq!(desk.read("keep me.md"), "keep me\n");
}
