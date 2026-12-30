use super::super::sidebar_tests::come_to_rest;
use super::super::tests::Desk;
use super::*;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

const LONG: &str = "The harbour was quiet, and so was the pen.\n\n";

fn pages(desk: &Desk, cx: &mut VisualTestContext) -> Option<usize> {
    desk.workspace.update(cx, |this, _| {
        let export = this.exporting()?;
        assert!(export.whole);
        Some(export.book.sheets.len())
    })
}

/// A button is pressed when the key comes up.
fn press_enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
}

fn message(desk: &Desk, cx: &mut VisualTestContext) -> Option<String> {
    desk.workspace.read_with(cx, |this, _| {
        this.message.as_ref().map(|(_, says)| says.to_string())
    })
}

#[gpui::test]
async fn a_note_is_saved_as_a_pdf_and_left_as_it_was(cx: &mut TestAppContext) {
    let text = format!("# Harbour\n\n{}", LONG.repeat(60));
    let (desk, cx) = Desk::open(&[("Harbour.md", &text)], cx);
    let to = desk.dir.path().join("Papers");
    fs::create_dir(&to).unwrap();
    desk.show("Harbour.md", cx);
    cx.dispatch_action(ExportPdf);
    cx.run_until_parked();
    assert!(pages(&desk, cx).unwrap() > 1);
    // What is typed isn't for the note.
    cx.simulate_input("lost");

    // Changing one's mind in the system's window changes nothing.
    press_enter(cx);
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert!(pages(&desk, cx).is_some());

    press_enter(cx);
    let chosen = to.join("Harbour");
    cx.simulate_new_path_selection(move |_| Some(chosen));
    cx.run_until_parked();
    come_to_rest(cx);
    let file = to.join("Harbour.pdf");
    assert!(fs::read(&file).unwrap().starts_with(b"%PDF-"));
    assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
    assert_eq!(
        message(&desk, cx).unwrap(),
        "Saved \u{201c}Harbour.pdf\u{201d} in Papers"
    );
    // Back on the page, and the next one goes to the same folder.
    assert_eq!(pages(&desk, cx), None);
    assert_eq!(desk.text(cx), text);
    assert_eq!(desk.read("Harbour.md"), text);
    let folder = desk
        .workspace
        .read_with(cx, |this, _| this.state.export.folder.clone());
    assert_eq!(folder, Some(to));
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(message(&desk, cx), None);
}

#[gpui::test]
async fn it_says_so_when_it_cant_be_saved(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(ExportPdf);
    cx.run_until_parked();
    press_enter(cx);
    let nowhere = desk.dir.path().join("gone/a.pdf");
    cx.simulate_new_path_selection(move |_| Some(nowhere));
    cx.run_until_parked();
    assert!(
        message(&desk, cx)
            .unwrap()
            .starts_with("Couldn't save the PDF")
    );
    // The pages are still there to try again.
    assert_eq!(pages(&desk, cx), Some(1));
}

#[gpui::test]
async fn the_paper_and_the_numbers_are_remembered(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(ExportPdf);
    cx.run_until_parked();
    let paper = |cx: &mut VisualTestContext| {
        desk.workspace
            .update(cx, |this, _| this.exporting().unwrap().book.paper)
    };
    assert_eq!(paper(cx), Paper::Letter.size());
    desk.workspace.update(cx, |this, cx| {
        this.change_export(cx, |it| {
            it.paper = Paper::A4;
            it.page_numbers = false;
        });
    });
    assert_eq!(paper(cx), Paper::A4.size());
    cx.simulate_keystrokes("escape");
    assert_eq!(pages(&desk, cx), None);
    come_to_rest(cx);
    let kept = desk
        .workspace
        .read_with(cx, |this, _| State::load(&this.paths).export);
    assert_eq!((kept.paper, kept.page_numbers), (Paper::A4, false));
    // The keyboard is the note's again.
    cx.simulate_input("b");
    assert_eq!(desk.text(cx), "ba");
}

#[gpui::test]
async fn a_note_of_the_list_needs_not_be_open(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a"), ("b.md", &LONG.repeat(80))], cx);
    desk.show("a.md", cx);
    let other = desk.path("b.md");
    desk.workspace
        .update_in(cx, |this, window, cx| this.export(other, window, cx));
    cx.run_until_parked();
    assert!(pages(&desk, cx).unwrap() > 1);
    cx.simulate_keystrokes("end escape");
    assert_eq!(desk.text(cx), "a");
}

#[gpui::test]
async fn a_note_that_is_gone_is_said_to_be(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    let gone = desk.path("gone.md");
    desk.workspace
        .update_in(cx, |this, window, cx| this.export(gone, window, cx));
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), None);
    assert!(
        message(&desk, cx)
            .unwrap()
            .starts_with("Can't read that note")
    );
}

#[gpui::test]
async fn return_in_the_palette_only_opens_the_pages(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(ShowCommands);
    cx.run_until_parked();
    cx.simulate_input("export");
    press_enter(cx);
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), Some(1));
    // The same key let go of now doesn't press Save.
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    assert!(!cx.did_prompt_for_new_path());
}
