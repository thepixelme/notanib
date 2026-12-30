use super::sidebar_tests::come_to_rest;
use super::tests::Desk;
use super::*;
use crate::config::Pasting;
use gpui::{Modifiers, MouseButton, MouseDownEvent, TestAppContext, VisualTestContext, point};

const NOTE: &str = "one two three\n\nfour";

fn open<'a>(text: &str, cx: &'a mut TestAppContext) -> (Desk, &'a mut VisualTestContext) {
    let (desk, cx) = Desk::open(&[("a.md", text)], cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    cx.update(|window, _| window.activate_window());
    desk.show("a.md", cx);
    come_to_rest(cx);
    (desk, cx)
}

fn right_click(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(MouseDownEvent {
        position: at,
        click_count: 1,
        button: MouseButton::Right,
        ..Default::default()
    });
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    come_to_rest(cx);
}

/// The first place, going right along the first line, where `found` holds after
/// a right-click.
fn on_first_line(desk: &Desk, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    for y in (60..200).step_by(6) {
        let at = point(px(400.), px(y as f32));
        right_click(at, cx);
        let chosen = selected(desk, cx);
        keys("escape", cx);
        if !chosen.is_empty() {
            return at;
        }
    }
    panic!("no words there");
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::keys::here(keys));
    cx.run_until_parked();
}

fn selected(desk: &Desk, cx: &mut VisualTestContext) -> String {
    desk.workspace.read_with(cx, |this, cx| {
        let editor = this.note.as_ref().unwrap().editor.read(cx);
        let range = editor.place().0.range();
        editor.text().to_string()[range].to_owned()
    })
}

fn is_open(desk: &Desk, cx: &mut VisualTestContext) -> bool {
    desk.workspace
        .read_with(cx, |this, _| this.context.now.is_some())
}

/// The names in the menu, a line as a dash.
fn names(desk: &Desk, cx: &mut VisualTestContext) -> Vec<SharedString> {
    desk.workspace.read_with(cx, |this, _| {
        let menu = this.context.now.as_ref().expect("a menu");
        menu.names()
    })
}

const FOR_WORDS: [&str; 11] = [
    "Cut",
    "Copy",
    "Paste",
    "Paste and Match Style",
    "-",
    "Format",
    "Paragraph",
    "Link\u{2026}",
    "-",
    "Change Case",
    "Find Selected Words",
];

#[gpui::test]
fn a_word_is_selected_and_has_the_menu_of_words(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    let at = on_first_line(&desk, cx);
    right_click(at, cx);
    assert!(["one", "two", "three"].contains(&&*selected(&desk, cx)));
    assert_eq!(names(&desk, cx), FOR_WORDS);

    // What is typed now isn't for the note.
    cx.simulate_input("x");
    assert_eq!(desk.text(cx), NOTE);
    keys("escape", cx);
    assert!(!is_open(&desk, cx));

    // Inside a selection it stays.
    keys("cmd-a", cx);
    right_click(at, cx);
    assert_eq!(selected(&desk, cx), NOTE);
    keys("escape", cx);

    // The other one is offered.
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_settings(window, cx, |it| it.paste = Pasting::MatchStyle);
    });
    assert_eq!(cx.update(|_, cx| Pasting::get(cx)), Pasting::MatchStyle);
    right_click(at, cx);
    assert!(names(&desk, cx).contains(&"Paste as Plain Text".into()));
}

#[gpui::test]
fn an_empty_place_has_its_own_menu(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    right_click(point(px(700.), px(700.)), cx);
    assert_eq!(selected(&desk, cx), "");
    let others = [
        "Paste",
        "Paste and Match Style",
        "Select All",
        "-",
        "Insert",
        "-",
        "Open a Note Beside\u{2026}",
        "Save as Template",
    ];
    assert_eq!(names(&desk, cx), others);
    // A press beside it only closes it.
    cx.simulate_click(point(px(1000.), px(100.)), Modifiers::none());
    assert!(!is_open(&desk, cx));
    cx.simulate_input("!");
    assert_eq!(desk.text(cx), format!("{NOTE}!"));
}

#[gpui::test]
fn the_keyboard_walks_it_and_chooses(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    let at = on_first_line(&desk, cx);
    right_click(at, cx);
    let word = selected(&desk, cx);
    // By its first letters to Change Case, and into its menu.
    keys("c c c right enter", cx);
    assert!(!is_open(&desk, cx));
    assert_eq!(desk.text(cx), NOTE.replace(&word, &word.to_uppercase()));
    // It is still selected, and typing goes to the note again.
    assert_eq!(selected(&desk, cx), word.to_uppercase());
    keys("cmd-z", cx);
    assert_eq!(desk.text(cx), NOTE);

    // Left goes out again, and up from nothing is the last.
    right_click(at, cx);
    keys("f right left down enter", cx);
    assert!(is_open(&desk, cx));
    keys("escape", cx);
    right_click(at, cx);
    keys("f enter enter", cx);
    assert_eq!(desk.text(cx), NOTE.replace(&word, &format!("**{word}**")));
}

#[gpui::test]
fn the_pointer_opens_a_second_menu_and_chooses_in_it(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    let at = on_first_line(&desk, cx);
    right_click(at, cx);
    let word = selected(&desk, cx);
    // Down to Format: four rows, a line, and half of its own.
    let row = at + point(px(60.), px(6. + 4. * 28. + 9. + 14.));
    cx.simulate_mouse_move(row, None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(80));
    come_to_rest(cx);
    // Beside it is Bold, and Italic under that.
    // The menu is wider where shortcuts are words.
    let over = if cfg!(target_os = "macos") {
        200.
    } else {
        254.
    };
    let italic = row + point(px(over), px(28. + 6.));
    cx.simulate_mouse_move(italic, None, Modifiers::none());
    come_to_rest(cx);
    cx.simulate_click(italic, Modifiers::none());
    assert_eq!(desk.text(cx), NOTE.replace(&word, &format!("*{word}*")));
    assert!(!is_open(&desk, cx));
}

#[gpui::test]
fn with_markdown_on_there_is_one_paste(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    keys("cmd-/", cx);
    come_to_rest(cx);
    let at = on_first_line(&desk, cx);
    right_click(at, cx);
    let mut one = FOR_WORDS.to_vec();
    one.remove(3);
    assert_eq!(names(&desk, cx), one);
}

#[gpui::test]
fn a_table_has_no_paragraphs(cx: &mut TestAppContext) {
    let (desk, cx) = open("word\n\n| a | b |\n| - | - |\n| c | d |\n", cx);
    let editor = desk
        .workspace
        .read_with(cx, |this, _| this.note.as_ref().unwrap().editor.clone());
    editor.update(cx, |editor, cx| {
        let cell = notanib_core::buffer::Selection { anchor: 8, head: 9 };
        let (_, scroll) = editor.place();
        editor.restore_place((cell, scroll));
        cx.notify();
    });
    desk.workspace.update_in(cx, |this, window, cx| {
        let asked = ShowContextMenu {
            editor: editor.downgrade(),
            position: point(px(500.), px(300.)),
        };
        this.show_context_menu(&asked, window, cx);
    });
    let names = names(&desk, cx);
    assert!(names.contains(&"Format".into()) && !names.contains(&"Paragraph".into()));
}

#[gpui::test]
fn a_field_has_a_small_menu_and_stays_open(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    keys("cmd-shift-f", cx);
    cx.simulate_input("four");
    come_to_rest(cx);
    let searching = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.search.is_some())
    };
    assert!(searching(cx));
    let field = desk
        .workspace
        .read_with(cx, |this, _| this.search_field.clone());
    field.update_in(cx, |field, window, cx| {
        field.press_right(point(px(60.), px(82.)), window, cx);
    });
    come_to_rest(cx);
    assert!(is_open(&desk, cx) && searching(cx));
    let names = names(&desk, cx);
    assert!(names.contains(&"Paste".into()) && !names.contains(&"Format".into()));
    assert!(!names.contains(&"Paste and Match Style".into()));
    keys("escape", cx);
    assert!(!is_open(&desk, cx) && searching(cx));
    cx.simulate_input("x");
    assert_eq!(desk.text(cx), NOTE);
}

#[gpui::test]
fn it_goes_when_something_else_opens(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    right_click(point(px(700.), px(700.)), cx);
    cx.dispatch_action(OpenSettings);
    come_to_rest(cx);
    assert!(!is_open(&desk, cx));
    keys("escape", cx);
    cx.simulate_input("!");
    assert_eq!(desk.text(cx), format!("{NOTE}!"));
}

#[gpui::test]
fn it_moves_and_then_nothing_is_drawn(cx: &mut TestAppContext) {
    let (desk, cx) = open(NOTE, cx);
    let _ = on_first_line(&desk, cx);
    come_to_rest(cx);
    let moves = |says: &str, cx: &mut VisualTestContext| {
        let frames = come_to_rest(cx);
        assert!((5..=40).contains(&frames), "{says}: {frames}");
        assert_eq!(come_to_rest(cx), 0, "{says}");
    };
    let at = point(px(700.), px(700.));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    moves("it opens", cx);
    keys("up up up", cx);
    moves("a row", cx);
    keys("right", cx);
    moves("the second menu", cx);
    keys("left", cx);
    moves("the second menu goes", cx);
    keys("escape", cx);
    moves("it closes", cx);
}
