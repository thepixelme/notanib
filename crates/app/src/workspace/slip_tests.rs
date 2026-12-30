use super::slip::Slip;
use super::tests::Desk;
use super::*;
use crate::config::QuickNoteSave;
use crate::ready;
use gpui::{AnyWindowHandle, EntityInputHandler, TestAppContext, VisualTestContext};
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
        ready::quick_note(cx);
    });
    cx.run_until_parked();
    let slips = others::<Slip>(cx);
    assert_eq!(slips.len(), 1);
    VisualTestContext::from_window(slips[0], cx)
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::keys::here(keys));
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
async fn a_quick_note_becomes_a_note(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    let slip = &mut hang(cx);
    slip.simulate_input("Buy ink");
    press("enter", slip);
    slip.simulate_input("Blue-black");
    press("cmd-enter", slip);
    assert_eq!(desk.read("Buy ink.md"), "Buy ink\nBlue-black\n");
    assert!(others::<Slip>(cx).is_empty());
    // What was being written is still there, and the new note is in the list.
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

fn add_template(desk: &Desk, text: &str, cx: &mut VisualTestContext) {
    fs::create_dir_all(desk.path("Templates")).unwrap();
    fs::write(desk.path("Templates/Call.md"), text).unwrap();
    desk.look(cx);
}

fn begin_with(desk: &Desk, key: &str, cx: &mut VisualTestContext) {
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_settings(window, cx, |settings| {
            settings.quick_note_template = key.into()
        });
    });
}

#[gpui::test]
async fn a_quick_note_can_begin_with_a_template(cx: &mut TestAppContext) {
    let text = "# Call\n\n- \n";
    let (desk, cx) = Desk::open(&[], cx);
    add_template(&desk, text, cx);
    begin_with(&desk, "Call.md", cx);
    // Nothing was written, so there is nothing to keep.
    let slip = &mut hang(cx);
    press("cmd-enter", slip);
    let slip = &mut hang(cx);
    press("escape", slip);
    assert!(others::<Slip>(cx).is_empty());
    assert!(names(&desk, "").is_empty());
    // The caret is where the first words go.
    let slip = &mut hang(cx);
    slip.simulate_input("An");
    press("escape", slip);
    let slip = &mut hang(cx);
    slip.simulate_input("h");
    press("cmd-enter", slip);
    assert_eq!(names(&desk, ""), ["Call.md"]);
    assert_eq!(desk.read("Call.md"), "# Call\n\n- Anh\n");
}

#[gpui::test]
async fn a_quick_note_is_blank_without_its_template(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    add_template(&desk, "# Call\n", cx);
    begin_with(&desk, "Call.md", cx);
    let now = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, _| {
            let kept = Settings::load(&this.paths).unwrap().quick_note_template;
            assert_eq!(kept, this.settings.quick_note_template);
            kept
        })
    };
    // With another name it is still the one.
    let path = desk.path("Templates/Call.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(path, Change::Title("Ring".into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(now(cx), "Ring.md");
    fs::remove_file(desk.path("Templates/Ring.md")).unwrap();
    desk.look(cx);
    let slip = &mut hang(cx);
    slip.simulate_input("x");
    press("cmd-enter", slip);
    assert_eq!(desk.read("x.md"), "x\n");
    // A new one by that name was never chosen.
    fs::write(desk.path("Ring.md"), "new").unwrap();
    let note = desk.path("Ring.md");
    desk.workspace
        .update(cx, |this, cx| this.save_note_as_template(note, cx));
    cx.run_until_parked();
    assert_eq!(now(cx), "blank");
}

/// What is on the paper, and the template in its top line.
fn on(cx: &mut VisualTestContext) -> (String, String) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        let slip = window.root::<Slip>().unwrap().unwrap();
        slip.read(cx).seen(cx)
    })
}

fn choose(name: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::keys::here("cmd-shift-n"));
    cx.simulate_keystrokes(&crate::keys::here(name));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
async fn a_template_is_chosen_for_one_note(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let call = "# {{title}}\n\n- \n";
    add_template(&desk, call, cx);
    fs::write(desk.path("Templates/Plan.md"), "# Plan\n\nSteps\n").unwrap();
    desk.look(cx);
    let slip = &mut hang(cx);
    let is = |text: &str, name: &str| (text.to_owned(), name.to_owned());
    assert_eq!(on(slip), is("", ""));
    // One takes the place of another while nothing is written.
    choose("c", slip);
    assert_eq!(on(slip), is("# Call\n\n- \n", "Call"));
    choose("p", slip);
    assert_eq!(on(slip), is("# Plan\n\nSteps\n", "Plan"));
    choose("b", slip);
    assert_eq!(on(slip), is("", ""));
    // Words stay, whatever is chosen.
    slip.simulate_input("Anh rang");
    choose("c", slip);
    assert_eq!(on(slip), is("Anh rang\n\n- \n", "Call"));
    choose("p", slip);
    assert_eq!(on(slip), is("Anh rang\n\nSteps\n", "Plan"));
    // Undo takes back a choice, and its name.
    slip.simulate_keystrokes(&crate::keys::here("cmd-z"));
    assert_eq!(on(slip), is("Anh rang\n\n- \n", "Call"));
    slip.simulate_input("at ten");
    choose("b", slip);
    assert_eq!(on(slip), is("Anh rang\n\n- at ten\n", ""));
    // Esc only shuts the menu, and then puts the note away.
    slip.simulate_keystrokes(&crate::keys::here("cmd-shift-n escape"));
    slip.simulate_input("!");
    press("escape", slip);
    assert!(others::<Slip>(cx).is_empty());
    let kept = desk
        .workspace
        .read_with(cx, |this, _| this.settings.quick_note_template.clone());
    assert_eq!(kept, "blank");
    let slip = &mut hang(cx);
    press("cmd-enter", slip);
    assert_eq!(names(&desk, ""), ["Anh rang.md"]);
    assert!(desk.read("Anh rang.md").contains("at ten"));
}

#[gpui::test]
async fn a_quick_note_goes_on_in_the_window(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let go_on = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let slip = window.root::<Slip>().unwrap().unwrap();
            slip.update(cx, |slip, cx| slip.go_on(window, cx));
        });
        press("", cx);
    };
    let slip = &mut hang(cx);
    slip.simulate_input("Long story");
    go_on(slip);
    assert!(others::<Slip>(cx).is_empty());
    let open = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.workspace
            .read_with(cx, |this, _| this.note.as_ref().unwrap().path.clone())
    };
    assert_eq!(open(cx), desk.path("Long story.md"));
    // Nothing waits for the next one, and a blank one is a new note.
    let slip = &mut hang(cx);
    assert_eq!(on(slip).0, "");
    go_on(slip);
    assert_ne!(open(cx), desk.path("Long story.md"));
}

fn saved_by_return(desk: &Desk, cx: &mut VisualTestContext) {
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_settings(window, cx, |settings| {
            settings.quick_note_save = QuickNoteSave::Return;
        });
    });
}

#[gpui::test]
async fn return_can_save_a_quick_note(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    saved_by_return(&desk, cx);
    let slip = &mut hang(cx);
    slip.simulate_input("Buy ink");
    press("cmd-enter", slip);
    slip.simulate_input("Blue");
    press("shift-enter", slip);
    slip.simulate_input("Black");
    assert_eq!(others::<Slip>(cx).len(), 1);
    press("enter", slip);
    assert_eq!(desk.read("Buy ink.md"), "Buy ink\nBlue\nBlack\n");
    assert!(others::<Slip>(cx).is_empty());
    // In a note, Return is a new line as ever.
    desk.show("Buy ink.md", cx);
    press("cmd-down enter", cx);
    desk.wait(cx);
    assert_eq!(desk.read("Buy ink.md"), "Buy ink\nBlue\nBlack\n\n");
}

#[gpui::test]
async fn return_that_ends_a_word_does_not_save(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    saved_by_return(&desk, cx);
    let slip = &mut hang(cx);
    let write = |marked: bool, slip: &mut VisualTestContext| {
        let window = slip.window_handle().downcast::<Slip>().unwrap();
        let editor = window
            .read_with(slip, |slip, _| slip.words_editor())
            .unwrap();
        editor.update_in(slip, |editor, window, cx| {
            if marked {
                editor.replace_and_mark_text_in_range(None, "vi\u{1ec7}t", None, window, cx);
            } else {
                editor.replace_text_in_range(None, "vi\u{1ec7}t", window, cx);
            }
            // The same press, after the input method had its turn.
            editor.is_composing()
        })
    };
    assert!(write(true, slip));
    press("enter", slip);
    assert_eq!(others::<Slip>(cx).len(), 1);
    assert!(write(false, slip));
    slip.run_until_parked();
    press("enter", slip);
    assert!(others::<Slip>(cx).is_empty());
    assert_eq!(desk.read("vi\u{1ec7}t.md"), "vi\u{1ec7}t\n");
}

/// Where the slip's words wait.
fn place(desk: &Desk, cx: &mut VisualTestContext) -> PathBuf {
    desk.workspace
        .read_with(cx, |this, _| this.paths.quick_note.clone())
}

#[gpui::test]
async fn quitting_keeps_the_words_on_the_slip(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let place = place(&desk, cx);
    let slip = &mut hang(cx);
    slip.simulate_input("half a thought");
    slip.cx.update(App::shutdown);
    let kept = fs::read_to_string(place).unwrap();
    assert!(kept.contains("half a thought"), "{kept}");
}

#[gpui::test]
async fn a_slip_stays_while_its_words_are_nowhere_else(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let place = place(&desk, cx);
    let slip = &mut hang(cx);
    // The disk refuses: a folder is where the file goes.
    fs::create_dir_all(place.join("x")).unwrap();
    slip.simulate_input("only here");
    let trouble = |slip: &mut VisualTestContext| {
        slip.update(|window, cx| window.root::<Slip>().flatten().unwrap().read(cx).trouble())
    };
    press("escape", slip);
    assert_eq!(others::<Slip>(cx).len(), 1);
    assert!(trouble(slip).unwrap().starts_with("Not saved: "));
    // Nor by the keys for a window, going elsewhere or quitting.
    slip.update(|window, _| window.activate_window());
    slip.run_until_parked();
    slip.update(|_, cx| ready::close_front(cx));
    slip.deactivate_window();
    press("escape", slip);
    assert_eq!(others::<Slip>(cx).len(), 1);
    assert!(!cx.cx.update(crate::may_quit));
    // Writing on doesn't take the warning away, for it is still so.
    slip.simulate_input("!");
    assert!(trouble(slip).is_some());
    fs::remove_dir_all(&place).unwrap();
    assert!(cx.cx.update(crate::may_quit));
    assert_eq!(trouble(slip), None);
    press("escape", slip);
    assert!(others::<Slip>(cx).is_empty());
    assert_eq!(on(&mut hang(cx)).0, "only here!");
}

#[gpui::test]
async fn a_slip_closed_like_a_window_keeps_its_words(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let place = place(&desk, cx);
    let slip = &mut hang(cx);
    slip.simulate_input("a thought");
    slip.update(|window, _| window.activate_window());
    slip.run_until_parked();
    slip.update(|_, cx| ready::close_front(cx));
    press("", cx);
    assert!(others::<Slip>(cx).is_empty());
    assert!(fs::read_to_string(place).unwrap().contains("a thought"));
}

#[gpui::test]
async fn one_window_that_can_go_does_not_answer_for_the_other(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    cx.simulate_input("only here");
    fs::write(desk.path("a.md"), "theirs").unwrap();
    let recovery = desk
        .workspace
        .read_with(cx, |this, _| this.paths.recovery.clone());
    let _ = fs::remove_dir_all(&recovery);
    fs::write(&recovery, "").unwrap();
    let slip = &mut hang(cx);
    slip.simulate_input("safe");
    assert!(!cx.cx.update(crate::may_quit));
    fs::remove_file(&recovery).unwrap();
    assert!(cx.cx.update(crate::may_quit));
}

#[gpui::test]
async fn quitting_waits_for_a_slip_that_is_being_saved(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    let place = place(&desk, cx);
    let slip = &mut hang(cx);
    slip.simulate_input("only here");
    // Neither the words that wait nor the note can be written.
    let _ = fs::remove_file(&place);
    fs::create_dir_all(place.join("x")).unwrap();
    let (folder, away) = (desk.path(""), desk.dir.path().join("away"));
    fs::rename(&folder, &away).unwrap();
    let may_go = slip.update(|window, cx| {
        let slip = window.root::<Slip>().flatten().unwrap();
        slip.update(cx, |slip, cx| {
            slip.go_on(window, cx);
            slip.may_go(cx)
        })
    });
    assert!(!may_go);
    press("", slip);
    assert_eq!(on(slip).0, "only here");
}

#[gpui::test]
async fn words_as_long_as_the_template_are_kept(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[], cx);
    add_template(&desk, "# Call\n\n- \n", cx);
    begin_with(&desk, "Call.md", cx);
    let slip = &mut hang(cx);
    slip.dispatch_action(crate::editor::SelectAll);
    slip.simulate_input("Hello there");
    press("escape", slip);
    assert_eq!(on(&mut hang(cx)).0, "Hello there");
}
