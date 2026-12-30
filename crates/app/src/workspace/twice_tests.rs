//! One note on both pages, and Markdown on or off for each tab.

use super::columns_tests::{open, pages, put};
use super::sidebar_tests::come_to_rest;
use super::tests::Desk;
use super::*;
use crate::editor::{Bold, BulletedList, CodeBlock, Heading2, InsertTable, Quote};
use crate::open::{LEFT, RIGHT};
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

/// The words on a page, and where the writer is in them.
fn seen(desk: &Desk, side: usize, cx: &mut VisualTestContext) -> (String, usize) {
    desk.workspace.read_with(cx, |this, cx| {
        let editor = this.editor_on(side).unwrap().read(cx);
        (editor.text().to_string(), editor.place().0.head)
    })
}

fn formatted(desk: &Desk, cx: &mut VisualTestContext) -> [Option<bool>; 2] {
    desk.workspace.read_with(cx, |this, cx| {
        [LEFT, RIGHT].map(|side| Some(this.editor_on(side)?.read(cx).is_formatted()))
    })
}

fn close(desk: &Desk, cx: &mut VisualTestContext) {
    desk.workspace.update_in(cx, |this, window, cx| {
        this.close_tab(window, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_note_beside_itself_is_one_note(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "a.md", Spot::Beside, cx);
    assert_eq!(pages(&desk, cx), "[a] | [a]*");
    cx.simulate_keystrokes(&crate::keys::here("cmd-down"));
    cx.simulate_input(" two");
    // It is there at once, and the place on the other page stays.
    assert_eq!(seen(&desk, LEFT, cx), ("one two".into(), 0));
    assert_eq!(seen(&desk, RIGHT, cx), ("one two".into(), 7));
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-left"));
    assert_eq!(pages(&desk, cx), "[a]* | [a]");
    cx.simulate_input("X");
    assert_eq!(seen(&desk, LEFT, cx), ("Xone two".into(), 1));
    assert_eq!(seen(&desk, RIGHT, cx), ("Xone two".into(), 8));
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "Xone two");
    // One history: what was written on either page is taken back from this one.
    cx.simulate_keystrokes(&crate::keys::here("cmd-z cmd-z cmd-z"));
    assert_eq!(seen(&desk, LEFT, cx).0, "one");
    assert_eq!(seen(&desk, RIGHT, cx).0, "one");
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-right cmd-shift-z cmd-shift-z"));
    assert_eq!(seen(&desk, LEFT, cx).0, "one two");
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "one two");
    desk.workspace.read_with(cx, |this, cx| {
        assert!(this.other.is_none());
        assert!(!this.note.as_ref().unwrap().dirty(cx));
    });
}

#[gpui::test]
fn markdown_is_for_one_tab(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    assert_eq!(formatted(&desk, cx), [Some(true), None]);
    put(&desk, "a.md", Spot::Beside, cx);
    cx.dispatch_action(ToggleSource);
    assert_eq!(formatted(&desk, cx), [Some(true), Some(false)]);
    // What is made on one page is Markdown on the other.
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-left cmd-a cmd-b"));
    assert_eq!(seen(&desk, RIGHT, cx).0, "**one**");
    assert_eq!(formatted(&desk, cx), [Some(true), Some(false)]);
    // Another tab starts as this one is, and changes alone.
    put(&desk, "b.md", Spot::Tab, cx);
    assert_eq!(formatted(&desk, cx), [Some(true), Some(false)]);
    cx.dispatch_action(ToggleSource);
    assert_eq!(formatted(&desk, cx), [Some(false), Some(false)]);
    cx.simulate_keystrokes(&crate::keys::here("cmd-{"));
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), "[a]* b | [a]");
    assert_eq!(formatted(&desk, cx), [Some(true), Some(false)]);
    // The same the next time.
    desk.workspace
        .update_in(cx, |this, window, cx| this.closing(window, cx));
    cx.run_until_parked();
    let dir = desk.dir;
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), "[a]* b | [a]");
    assert_eq!(formatted(&desk, cx), [Some(true), Some(false)]);
    desk.show("b.md", cx);
    assert_eq!(formatted(&desk, cx), [Some(false), Some(false)]);
}

#[gpui::test]
fn what_was_chosen_before_there_were_tabs_stays(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    let dir = desk.dir;
    let mut state = State::load(&paths);
    state.source = true;
    state.open = Open::only(dir.path().join("notes/a.md"));
    state.save(&paths).unwrap();
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(dir, &mut again);
    assert_eq!(formatted(&desk, cx), [Some(false), None]);
}

#[gpui::test]
fn either_page_can_close_and_the_other_goes_on(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    for goes in [LEFT, RIGHT] {
        put(&desk, "a.md", Spot::Beside, cx);
        cx.simulate_keystrokes(&crate::keys::here("cmd-down"));
        let stays = 1 - goes;
        let editor = desk
            .workspace
            .read_with(cx, |this, _| this.editor_on(stays).cloned());
        desk.workspace
            .update_in(cx, |this, window, cx| this.go_to_side(goes, window, cx));
        cx.simulate_input("x");
        let place = seen(&desk, stays, cx);
        close(&desk, cx);
        assert_eq!(pages(&desk, cx), "[a]*");
        assert_eq!(seen(&desk, LEFT, cx), place);
        let now = desk
            .workspace
            .read_with(cx, |this, _| this.editor_on(LEFT).cloned());
        assert_eq!(now, editor, "the page that stays is the same one");
        come_to_rest(cx);
        // And it is written in and saved.
        cx.simulate_input("y");
        desk.wait(cx);
        assert_eq!(desk.read("a.md"), desk.text(cx));
        assert!(desk.text(cx).contains('y'));
    }
}

#[gpui::test]
fn each_tab_comes_back_to_its_own_place(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "a.md", Spot::Beside, cx);
    cx.simulate_keystrokes(&crate::keys::here("cmd-down"));
    assert_eq!(seen(&desk, RIGHT, cx).1, 3);
    // Another note on the left, and back.
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-left right"));
    put(&desk, "b.md", Spot::Tab, cx);
    assert_eq!(pages(&desk, cx), "a [b]* | [a]");
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-right"));
    cx.simulate_input("!");
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-left cmd-{"));
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), "[a]* b | [a]");
    assert_eq!(seen(&desk, LEFT, cx), ("one!".into(), 1));
    assert_eq!(seen(&desk, RIGHT, cx), ("one!".into(), 4));
    // They are one note again.
    cx.simulate_input("-");
    assert_eq!(seen(&desk, RIGHT, cx), ("o-ne!".into(), 5));
}

#[gpui::test]
fn the_disk_and_a_new_name_reach_both(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "a.md", Spot::Beside, cx);
    fs::write(desk.path("a.md"), "one, from elsewhere").unwrap();
    desk.look(cx);
    for side in [LEFT, RIGHT] {
        assert_eq!(seen(&desk, side, cx).0, "one, from elsewhere");
    }
    let (from, to) = (desk.path("a.md"), desk.path("z.md"));
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(from, Change::Title("z".into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(pages(&desk, cx), "[z] | [z]*");
    cx.simulate_input("mine ");
    desk.wait(cx);
    assert!(fs::read_to_string(&to).unwrap().starts_with("mine "));
    // Two programs wrote it: asked about once, and neither is lost.
    cx.simulate_input("more ");
    fs::write(&to, "theirs").unwrap();
    desk.look(cx);
    desk.wait(cx);
    assert_eq!(fs::read_to_string(&to).unwrap(), "theirs");
    assert_eq!(desk.trouble(cx).as_deref(), Some("Changed"));
    desk.workspace
        .update_in(cx, |this, window, cx| this.keep_both(window, cx));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&to).unwrap(), "theirs");
    assert_eq!(seen(&desk, LEFT, cx).0, seen(&desk, RIGHT, cx).0);
    assert!(seen(&desk, LEFT, cx).0.contains("more"));
    assert_eq!(desk.trouble(cx), None);
}

#[gpui::test]
fn the_note_itself_can_be_picked_for_the_other_page(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-\\"));
    come_to_rest(cx);
    cx.simulate_input("a");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    come_to_rest(cx);
    assert_eq!(pages(&desk, cx), "[a] | [a]*");
    // The keyboard is on the new page.
    cx.simulate_input("?");
    assert_eq!(seen(&desk, LEFT, cx).0, "?one");
    cx.simulate_keystrokes(&crate::keys::here("cmd-alt-\\"));
    come_to_rest(cx);
    assert_eq!(pages(&desk, cx), "[a]*");
    cx.simulate_input("!");
    assert_eq!(desk.text(cx), "?!one");
}

/// The Mac's own Trash is left out of it: this is what follows once a note is in it.
#[gpui::test]
fn a_note_that_is_gone_leaves_both_pages(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    put(&desk, "b.md", Spot::Tab, cx);
    put(&desk, "b.md", Spot::Beside, cx);
    assert_eq!(pages(&desk, cx), "a [b] | [b]*");
    let gone = desk.path("b.md");
    fs::remove_file(&gone).unwrap();
    desk.workspace.update_in(cx, |this, window, cx| {
        assert!(this.drop_note(&gone, true, window, cx));
    });
    cx.run_until_parked();
    come_to_rest(cx);
    assert_eq!(pages(&desk, cx), "[a]*");
    cx.simulate_input("still ");
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "still one");
    assert!(!gone.exists());
}

/// Whatever is done on either page, in Markdown or not, both have the same words
/// and a place to write, and all of it can be taken back from one of them.
#[gpui::test]
fn any_keys_on_either_page(cx: &mut TestAppContext) {
    for seed in 1..=12_u64 {
        let text = "# T\n\na **b c** d [e](f) `g`\n\n- h\n  - i\n\n> k\n\n```\nl\n```\n\nm\n";
        let (desk, cx) = Desk::open(&[("a.md", text)], cx);
        cx.update(|window, _| window.activate_window());
        desk.show("a.md", cx);
        put(&desk, "a.md", Spot::Beside, cx);
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut pick = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % below
        };
        let keys = [
            "left",
            "right",
            "up",
            "down",
            "backspace",
            "delete",
            "enter",
            "tab",
            "shift-left",
            "shift-down",
            "cmd-z",
            "cmd-shift-z",
            "cmd-alt-left",
            "cmd-alt-right",
            "cmd-/",
        ];
        let mut done = Vec::new();
        for _ in 0..90 {
            let what = pick(34);
            done.push(what);
            match what {
                0 => cx.dispatch_action(Bold),
                1 => cx.dispatch_action(BulletedList),
                2 => cx.dispatch_action(Quote),
                3 => cx.dispatch_action(CodeBlock),
                4 => cx.dispatch_action(Heading2),
                5 => cx.dispatch_action(InsertTable),
                6..=12 => cx.simulate_input(["x", "*", "`", "#", "-", " ", "é"][what - 6]),
                _ => cx.simulate_keystrokes(&crate::keys::here(keys[pick(keys.len())])),
            }
            desk.workspace.read_with(cx, |this, cx| {
                let [left, right] = [LEFT, RIGHT].map(|it| this.editor_on(it).unwrap().read(cx));
                let words = left.text().to_string();
                assert!(left.is_like(right), "{seed} {done:?} left {words:?}");
                assert!(right.is_like(left), "{seed} {done:?} right {words:?}");
            });
        }
        desk.wait(cx);
        assert_eq!(desk.read("a.md"), desk.text(cx));
        for _ in 0..150 {
            cx.simulate_keystrokes(&crate::keys::here("cmd-z"));
        }
        assert_eq!(seen(&desk, LEFT, cx).0, text, "{seed}");
        assert_eq!(seen(&desk, RIGHT, cx).0, text, "{seed}");
    }
}
