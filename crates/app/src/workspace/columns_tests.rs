//! Two notes side by side, and several tabs on each page.

use super::sidebar_tests::come_to_rest;
use super::tests::Desk;
use super::*;
use crate::open::{LEFT, RIGHT};
use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext, point,
    size,
};
use std::fs;

const FILES: [(&str, &str); 4] = [
    ("a.md", "one"),
    ("b.md", "two"),
    ("c.md", "three"),
    ("d.md", "four"),
];

pub(super) fn open(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
    let (desk, cx) = Desk::open(&FILES, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    cx.update(|window, _| window.activate_window());
    desk.show("a.md", cx);
    come_to_rest(cx);
    (desk, cx)
}

pub(super) fn put(desk: &Desk, name: &str, spot: Spot, cx: &mut VisualTestContext) {
    let path = desk.path(name);
    desk.workspace.update_in(cx, |this, window, cx| {
        this.open_at(&path, spot, true, window, cx);
    });
    cx.run_until_parked();
}

/// The tabs of each page, the one that shows in brackets, and a star on the
/// page that is written on.
pub(super) fn pages(desk: &Desk, cx: &mut VisualTestContext) -> String {
    desk.workspace.read_with(cx, |this, _| {
        let open = &this.state.open;
        for side in [LEFT, RIGHT] {
            let live = this.note_on(side).map(|note| note.path.as_path());
            assert_eq!(live, open.shown(side), "what shows is what is live");
        }
        let one = |side: usize| {
            let star = if side == open.at() { "*" } else { "" };
            let tabs = open.tabs(side).iter().enumerate().map(|(ix, note)| {
                let name = store::title(note);
                if ix == open.on(side) {
                    format!("[{name}]{star}")
                } else {
                    name.to_string()
                }
            });
            tabs.collect::<Vec<_>>().join(" ")
        };
        if open.is_two() {
            format!("{} | {}", one(LEFT), one(RIGHT))
        } else {
            one(LEFT)
        }
    })
}

fn split(desk: &Desk, cx: &mut VisualTestContext) -> f32 {
    come_to_rest(cx);
    desk.workspace.read_with(cx, |this, _| this.split_now())
}

#[gpui::test]
fn two_notes_are_open_and_the_words_go_to_the_right_one(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Beside, cx);
    assert_eq!(pages(&desk, cx), "[a] | [b]*");
    cx.simulate_input("B");
    // The first one is written in before the second is saved.
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-left"));
    assert_eq!(pages(&desk, cx), "[a]* | [b]");
    cx.simulate_input("A");
    desk.wait(cx);
    let (a, b) = (desk.read("a.md"), desk.read("b.md"));
    assert!(a.contains('A') && !a.contains('B'), "{a}");
    assert!(b.contains('B') && !b.contains('A'), "{b}");
    // Undo is each note's own.
    cx.simulate_keystrokes(&crate::keys::here("cmd-z cmd-alt-right"));
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "one");
    assert!(desk.read("b.md").contains('B'));
}

#[gpui::test]
fn a_note_is_on_a_page_once(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Beside, cx);
    // From the list it is only gone to.
    put(&desk, "a.md", Spot::Here, cx);
    assert_eq!(pages(&desk, cx), "[a]* | [b]");
    put(&desk, "b.md", Spot::Here, cx);
    assert_eq!(pages(&desk, cx), "[a] | [b]*");
    put(&desk, "c.md", Spot::Tab, cx);
    assert_eq!(pages(&desk, cx), "[a] | b [c]*");
    // On the other page it is there as well.
    put(&desk, "b.md", Spot::Side(LEFT), cx);
    assert_eq!(pages(&desk, cx), "a [b]* | b [c]");
    // A tab moves.
    let b = desk.path("b.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.arrange(
            super::pages::Step::Move(LEFT, b, Spot::Row(RIGHT, 0)),
            true,
            window,
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), "[a] | [b]* c");
}

#[gpui::test]
fn closing_goes_tab_by_tab_and_the_last_note_stays(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Tab, cx);
    put(&desk, "c.md", Spot::Beside, cx);
    cx.simulate_input("x");
    let close = |cx: &mut VisualTestContext| {
        let closed = desk
            .workspace
            .update_in(cx, |this, window, cx| this.close_tab(window, cx));
        cx.run_until_parked();
        closed
    };
    assert!(close(cx));
    assert_eq!(pages(&desk, cx), "a [b]*");
    // What was written in it is in its file.
    assert!(desk.read("c.md").contains('x'));
    assert!(close(cx));
    assert_eq!(pages(&desk, cx), "[a]*");
    // Then it is the window's turn.
    assert!(!close(cx));
    assert_eq!(pages(&desk, cx), "[a]*");
    assert!(split(&desk, cx) == 1.);
    cx.simulate_input("y");
    assert!(desk.text(cx).contains('y'));
}

#[gpui::test]
fn everything_is_there_again_the_next_time(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Tab, cx);
    put(&desk, "c.md", Spot::Beside, cx);
    put(&desk, "d.md", Spot::Tab, cx);
    cx.simulate_keystrokes(&crate::keys::here("cmd-{"));
    cx.run_until_parked();
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-left"));
    assert_eq!(pages(&desk, cx), "a [b]* | [c] d");
    desk.workspace.update(cx, |this, cx| this.flush(cx));
    cx.run_until_parked();
    // One of them went in the meantime.
    fs::remove_file(desk.path("c.md")).unwrap();
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), "a [b]* | [d]");
}

#[gpui::test]
fn another_program_changes_the_note_beside(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Beside, cx);
    fs::write(desk.path("a.md"), "one, from elsewhere").unwrap();
    desk.look(cx);
    let text = desk.workspace.read_with(cx, |this, cx| {
        let note = this.other.as_ref().unwrap();
        note.editor.read(cx).text().to_string()
    });
    assert_eq!(text, "one, from elsewhere");
    // With words of its own it asks, over its own page, and neither is lost.
    put(&desk, "a.md", Spot::Here, cx);
    cx.simulate_input("mine ");
    fs::write(desk.path("a.md"), "theirs").unwrap();
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-right"));
    desk.look(cx);
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "theirs");
    desk.workspace.read_with(cx, |this, _| {
        assert!(this.other.as_ref().unwrap().trouble.is_some());
        assert_eq!(this.notice().unwrap().side, Some(LEFT));
        assert!(this.note.as_ref().unwrap().trouble.is_none());
    });
    // The page that is fine is still saved.
    cx.simulate_input("fine ");
    desk.wait(cx);
    assert!(desk.read("b.md").contains("fine"));
}

#[gpui::test]
fn a_new_name_and_the_trash_reach_every_tab(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Tab, cx);
    put(&desk, "c.md", Spot::Beside, cx);
    let to = desk.path("e.md");
    desk.workspace.update(cx, |this, _| {
        let from = this.state.open.tabs(LEFT)[0].clone();
        this.state.open.renamed(&from, &to);
    });
    // One that went by itself takes its tab along.
    fs::remove_file(desk.path("a.md")).unwrap();
    fs::write(&to, "one").unwrap();
    desk.look(cx);
    put(&desk, "e.md", Spot::Here, cx);
    assert_eq!(pages(&desk, cx), "[e]* b | [c]");
    assert_eq!(desk.text(cx), "one");
}

#[gpui::test]
fn a_narrow_window_folds_the_other_page(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Beside, cx);
    assert!((split(&desk, cx) - 0.5).abs() < 0.01);
    // Without the list, so that its width doesn't matter here.
    cx.dispatch_action(ToggleSidebar);
    cx.simulate_resize(size(px(640.), px(700.)));
    let edge = split(&desk, cx) * 640.;
    assert!((edge - 44.).abs() < 1., "{edge}");
    // A press on the strip turns to it.
    cx.simulate_click(point(px(20.), px(400.)), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), "[a]* | [b]");
    let edge = split(&desk, cx) * 640.;
    assert!((edge - 596.).abs() < 1., "{edge}");
    // The keyboard went along.
    cx.simulate_input("z");
    assert!(desk.text(cx).contains('z'));
    cx.simulate_resize(size(px(1400.), px(700.)));
    assert!((split(&desk, cx) - 0.5).abs() < 0.01);
}

#[gpui::test]
fn the_line_between_is_dragged_and_remembered(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.dispatch_action(ToggleSidebar);
    put(&desk, "b.md", Spot::Beside, cx);
    come_to_rest(cx);
    let at = |x: f32| point(px(x), px(500.));
    let left = Some(MouseButton::Left);
    let double = |cx: &mut VisualTestContext, x: f32| {
        cx.simulate_event(MouseDownEvent {
            position: at(x),
            click_count: 2,
            button: MouseButton::Left,
            ..Default::default()
        });
        cx.simulate_event(MouseUpEvent {
            position: at(x),
            click_count: 2,
            button: MouseButton::Left,
            ..Default::default()
        });
    };
    cx.simulate_mouse_down(at(700.), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(850.), left, Modifiers::none());
    cx.simulate_mouse_up(at(850.), MouseButton::Left, Modifiers::none());
    assert!((split(&desk, cx) * 1400. - 850.).abs() < 1.);
    // No page gets too narrow to read.
    cx.simulate_mouse_down(at(850.), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(1390.), left, Modifiers::none());
    cx.simulate_mouse_up(at(1390.), MouseButton::Left, Modifiers::none());
    assert!((split(&desk, cx) * 1400. - 1040.).abs() < 1.);
    double(cx, 1040.);
    assert!((split(&desk, cx) - 0.5).abs() < 0.001);
}

#[gpui::test]
fn a_page_is_there_to_choose_the_second_note(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-\\"));
    come_to_rest(cx);
    assert!(desk.workspace.read_with(cx, |this, _| this.is_picking()));
    // Escape is the way back.
    cx.simulate_keystrokes("escape");
    come_to_rest(cx);
    assert!(!desk.workspace.read_with(cx, |this, _| this.is_picking()));
    assert_eq!(pages(&desk, cx), "[a]*");
    cx.simulate_input("!");
    assert!(desk.text(cx).contains('!'));
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-\\"));
    cx.simulate_input("c");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    come_to_rest(cx);
    assert_eq!(pages(&desk, cx), "[a] | [c]*");
    cx.simulate_input("?");
    assert!(desk.text(cx).contains('?'));
    // The same keys go back to one page, with the note that is written on.
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-\\"));
    come_to_rest(cx);
    assert_eq!(pages(&desk, cx), "[c]*");
}

#[gpui::test]
fn focus_shows_the_page_that_is_written_on(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Beside, cx);
    come_to_rest(cx);
    desk.workspace
        .update(cx, |this, cx| this.set_quiet(true, cx));
    assert_eq!(split(&desk, cx), 0.);
    cx.simulate_keystrokes("escape");
    come_to_rest(cx);
    assert!((split(&desk, cx) - 0.5).abs() < 0.01);
    assert_eq!(pages(&desk, cx), "[a] | [b]*");
}

#[gpui::test]
fn it_moves_and_then_nothing_is_drawn(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let moves = |says: &str, cx: &mut VisualTestContext| {
        let frames = come_to_rest(cx);
        assert!((4..=60).contains(&frames), "{says}: {frames}");
        assert_eq!(come_to_rest(cx), 0, "{says}");
    };
    put(&desk, "b.md", Spot::Tab, cx);
    moves("the tabs come", cx);
    put(&desk, "c.md", Spot::Beside, cx);
    moves("the page comes", cx);
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-left"));
    moves("the other page", cx);
    cx.simulate_keystrokes(&crate::keys::here("cmd-{"));
    moves("the tab before", cx);
    let turn_off = |this: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        this.close_tab(window, cx)
    };
    desk.workspace.update_in(cx, turn_off);
    cx.run_until_parked();
    moves("a tab closes", cx);
    desk.workspace.update_in(cx, turn_off);
    cx.run_until_parked();
    moves("the left page closes", cx);
    assert_eq!(pages(&desk, cx), "[c]*");
}

#[gpui::test]
fn a_note_is_dragged_from_the_list(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let none = Modifiers::none();
    let left = Some(MouseButton::Left);
    let row = |name: &str, cx: &mut VisualTestContext| {
        let path = desk.path(name);
        desk.workspace.read_with(cx, |this, _| {
            let at = this.place_in_list(&path).unwrap();
            let list = this.list.0.borrow().base_handle.bounds();
            let row = super::sidebar::height(false) * (at as f32 + 0.5);
            list.origin + point(px(60.), px(row))
        })
    };
    let from = row("c.md", cx);
    let drag = |to: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(from + point(px(8.), px(8.)), left, none);
        cx.simulate_mouse_move(to - point(px(3.), px(0.)), left, none);
        cx.simulate_mouse_move(to, left, none);
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        cx.run_until_parked();
        come_to_rest(cx);
    };
    drag(point(px(1300.), px(500.)), cx);
    assert_eq!(pages(&desk, cx), "[a] | [c]*");
    // On the other page it is there too.
    drag(point(px(500.), px(500.)), cx);
    assert_eq!(pages(&desk, cx), "a [c]* | [c]");
    // Let go over the list, nothing happens.
    drag(point(px(100.), px(700.)), cx);
    assert_eq!(pages(&desk, cx), "a [c]* | [c]");
}

#[gpui::test]
fn both_pages_are_saved_when_the_window_goes(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Beside, cx);
    put(&desk, "a.md", Spot::Here, cx);
    desk.workspace.update(cx, |this, cx| {
        this.on_each(|this| {
            let editor = this.note.as_ref().unwrap().editor.clone();
            editor.update(cx, |editor, cx| editor.put(0..0, "last ", cx));
        });
        assert!(this.flush(cx));
    });
    assert!(desk.read("a.md").starts_with("last "));
    assert!(desk.read("b.md").starts_with("last "));
}
