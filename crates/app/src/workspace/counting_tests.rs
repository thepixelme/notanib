use super::counting::{Found, says};
use super::sidebar_tests::come_to_rest;
use super::tests::Desk;
use super::*;
use crate::config::Counting;
use gpui::{TestAppContext, VisualTestContext};
use notanib_core::count::Count;
use std::fs;

fn show(desk: &Desk, cx: &mut VisualTestContext, what: Counting) {
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_settings(window, cx, |settings| settings.word_count = what);
    });
    cx.run_until_parked();
}

fn line(desk: &Desk, cx: &mut VisualTestContext) -> Option<String> {
    cx.run_until_parked();
    let line = desk.workspace.read_with(cx, |this, _| this.counted());
    line.map(|line| line.to_string())
}

fn pause(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

#[test]
fn numbers_are_easy_to_read() {
    let some = |words, characters| Count { words, characters };
    let said = |what, all, part| says(what, Found::Count(all, part)).unwrap().to_string();
    assert_eq!(said(Counting::Words, some(1, 4), None), "1 word");
    assert_eq!(said(Counting::Words, some(0, 0), None), "0 words");
    let (all, part) = (some(1_204, 1_006_012), Some(some(1, 60)));
    let characters = said(Counting::Characters, all, None);
    assert_eq!(characters, "1,006,012 characters");
    assert_eq!(
        said(Counting::Both, all, part),
        "60 of 1,006,012 characters, 1 of 1,204 words"
    );
}

#[gpui::test]
async fn nothing_is_counted_until_it_is_asked_for(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "# One\n\n**two** three")], cx);
    desk.show("a.md", cx);
    assert_eq!(line(&desk, cx), None);
    show(&desk, cx, Counting::Words);
    assert_eq!(line(&desk, cx).unwrap(), "3 words");
    show(&desk, cx, Counting::Characters);
    assert_eq!(line(&desk, cx).unwrap(), "12 characters");
    show(&desk, cx, Counting::Both);
    assert_eq!(line(&desk, cx).unwrap(), "12 characters, 3 words");
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    let kept = fs::read_to_string(&paths.settings).unwrap();
    assert!(kept.contains("word-count = \"both\""), "{kept}");
    show(&desk, cx, Counting::Off);
    assert_eq!(line(&desk, cx), None);
}

#[gpui::test]
async fn typing_is_counted_after_a_pause(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "one two")], cx);
    desk.show("a.md", cx);
    show(&desk, cx, Counting::Words);
    assert_eq!(line(&desk, cx).unwrap(), "0 words");
    for _ in 0..4 {
        cx.simulate_input("so ");
        cx.executor().advance_clock(Duration::from_millis(600));
        assert_eq!(line(&desk, cx), None);
    }
    pause(cx);
    assert_eq!(line(&desk, cx).unwrap(), "4 words");
    // A part of it, and then all of it again at once.
    cx.simulate_keystrokes("cmd-a");
    pause(cx);
    assert_eq!(line(&desk, cx).unwrap(), "4 of 4 words");
    cx.simulate_keystrokes("left");
    assert_eq!(line(&desk, cx).unwrap(), "4 words");
    // Another note doesn't wait, and is never told the numbers of the last.
    cx.simulate_input("so ");
    desk.show("b.md", cx);
    assert_eq!(line(&desk, cx).unwrap(), "2 words");
}

#[gpui::test]
async fn numbers_come_and_go_and_then_nothing_is_drawn(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "one two")], cx);
    desk.show("a.md", cx);
    cx.update(|window, cx| window.blur(cx));
    come_to_rest(cx);
    for what in [Counting::Words, Counting::Both, Counting::Off] {
        show(&desk, cx, what);
        let frames = come_to_rest(cx);
        assert!((5..=40).contains(&frames), "{what:?}: {frames}");
        assert_eq!(come_to_rest(cx), 0, "{what:?}");
    }
}

#[gpui::test]
async fn a_reading_level_is_only_for_english(cx: &mut TestAppContext) {
    let english = "The cat sat on the mat and it was happy. ".repeat(5);
    let vietnamese = "Một buổi sáng yên tĩnh, tôi mở trang giấy trắng. ".repeat(5);
    let files = [("a.md", english.as_str()), ("b.md", &vietnamese)];
    let (desk, cx) = Desk::open(&files, cx);
    desk.show("a.md", cx);
    show(&desk, cx, Counting::Words);
    assert_eq!(line(&desk, cx).unwrap(), "50 words");
    show(&desk, cx, Counting::ReadingLevel);
    assert_eq!(line(&desk, cx).unwrap(), "Very easy to read");
    cx.simulate_keystrokes("cmd-a");
    pause(cx);
    assert_eq!(line(&desk, cx).unwrap(), "Very easy to read");
    desk.show("b.md", cx);
    assert_eq!(line(&desk, cx), None);
    show(&desk, cx, Counting::Words);
    assert_eq!(line(&desk, cx).unwrap(), "50 words");
}
