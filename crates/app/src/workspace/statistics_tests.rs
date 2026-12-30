use super::sidebar_tests::come_to_rest;
use super::statistics::{Facts, says};
use super::tests::Desk;
use super::*;
use crate::config::Statistic::{self, Characters, ReadingLevel, Words};
use crate::config::Statistics;
use crate::formats::NumberFormat;
use gpui::{TestAppContext, VisualTestContext};
use notanib_core::count::Count;
use notanib_core::reading::Level;
use std::fs;

fn show(desk: &Desk, cx: &mut VisualTestContext, chosen: &[Statistic]) {
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_settings(window, cx, |settings| {
            settings.writing_statistics = Statistics::from(chosen.to_vec());
        });
    });
    cx.run_until_parked();
}

fn line(desk: &Desk, cx: &mut VisualTestContext) -> Option<String> {
    cx.run_until_parked();
    let line = desk.workspace.read_with(cx, |this, _| this.said());
    line.map(|line| line.to_string())
}

fn pause(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

#[test]
fn numbers_are_easy_to_read() {
    let some = |words, characters| Count { words, characters };
    let said = |chosen: &[Statistic], all, part| {
        let facts = Facts {
            count: Some((all, part)),
            level: Some(Some(Level::Easy)),
        };
        let chosen = Statistics::from(chosen.to_vec());
        says(chosen, facts, NumberFormat::default())
            .unwrap()
            .to_string()
    };
    assert_eq!(said(&[Words], some(1, 4), None), "1 word");
    assert_eq!(said(&[Words], some(0, 0), None), "0 words");
    let (all, part) = (some(1_204, 1_006_012), Some(some(1, 60)));
    let characters = said(&[Characters], all, None);
    assert_eq!(characters, "1,006,012 characters");
    assert_eq!(
        said(&[Words, Characters], all, part),
        "1 of 1,204 words, 60 of 1,006,012 characters"
    );
    // Any of them, in one order.
    assert_eq!(
        said(&[ReadingLevel, Characters, Words], all, None),
        "1,204 words, 1,006,012 characters, easy to read"
    );
    assert_eq!(said(&[ReadingLevel], all, None), "Easy to read");
    assert_eq!(
        said(&[ReadingLevel, Words], all, None),
        "1,204 words, easy to read"
    );
}

#[gpui::test]
async fn nothing_is_counted_until_it_is_asked_for(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "# One\n\n**two** three")], cx);
    desk.show("a.md", cx);
    assert_eq!(line(&desk, cx), None);
    show(&desk, cx, &[Words]);
    assert_eq!(line(&desk, cx).unwrap(), "3 words");
    show(&desk, cx, &[Characters]);
    assert_eq!(line(&desk, cx).unwrap(), "12 characters");
    show(&desk, cx, &[Words, Characters]);
    assert_eq!(line(&desk, cx).unwrap(), "3 words, 12 characters");
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    let kept = fs::read_to_string(&paths.settings).unwrap();
    assert!(
        kept.contains("writing-statistics = [\"words\", \"characters\"]"),
        "{kept}"
    );
    show(&desk, cx, &[]);
    assert_eq!(line(&desk, cx), None);
}

#[gpui::test]
async fn typing_is_counted_after_a_pause(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", ""), ("b.md", "one two")], cx);
    desk.show("a.md", cx);
    show(&desk, cx, &[Words]);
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
    for what in [&[Words][..], &[Words, Characters], &[]] {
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
    show(&desk, cx, &[Words]);
    assert_eq!(line(&desk, cx).unwrap(), "50 words");
    show(&desk, cx, &[ReadingLevel]);
    assert_eq!(line(&desk, cx).unwrap(), "Very easy to read");
    cx.simulate_keystrokes("cmd-a");
    pause(cx);
    assert_eq!(line(&desk, cx).unwrap(), "Very easy to read");
    desk.show("b.md", cx);
    assert_eq!(line(&desk, cx), None);
    show(&desk, cx, &[Words]);
    assert_eq!(line(&desk, cx).unwrap(), "50 words");
    // With the others, only what can be told is.
    show(&desk, cx, &[Words, ReadingLevel]);
    assert_eq!(line(&desk, cx).unwrap(), "50 words");
    desk.show("a.md", cx);
    assert_eq!(
        line(&desk, cx).unwrap(),
        "50 of 50 words, very easy to read"
    );
}
