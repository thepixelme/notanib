use super::tests::Desk;
use super::*;
use crate::shortcuts::{Shortcuts, hint};
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

const MAIN: &str = if cfg!(target_os = "macos") {
    "cmd"
} else {
    "ctrl"
};

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(&keys.replace("main", MAIN));
    cx.run_until_parked();
}

fn kind(desk: &Desk, cx: &mut VisualTestContext) -> Option<settings::Kind> {
    desk.workspace
        .read_with(cx, |this, _| Some(this.screen.as_ref()?.kind))
}

fn has_finder(desk: &Desk, cx: &mut VisualTestContext) -> bool {
    desk.workspace
        .read_with(cx, |this, _| this.finder.is_some())
}

#[gpui::test]
async fn the_palette_does_what_is_chosen_and_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "word"), ("b.md", "")], cx);
    desk.show("a.md", cx);
    press(cx, "main-shift-p");
    assert!(has_finder(&desk, cx));
    cx.simulate_input("focus");
    press(cx, "enter");
    assert!(!has_finder(&desk, cx));
    assert!(desk.workspace.read_with(cx, |this, _| this.quiet));
    cx.simulate_input("a ");
    assert_eq!(desk.text(cx), "a word");

    // A command for the words, with the words still selected.
    press(cx, "main-a main-shift-p");
    cx.simulate_input("bold");
    press(cx, "enter");
    assert_eq!(desk.text(cx), "**a word**");

    // Twice is as good as Escape, and so is Escape.
    press(cx, "main-1 main-shift-p main-shift-p");
    assert!(!has_finder(&desk, cx));
    press(cx, "main-shift-p escape");
    cx.update(|window, cx| {
        let list = desk.workspace.read(cx).list_focus.clone();
        assert!(list.is_focused(window));
    });
}

#[gpui::test]
async fn the_palette_works_in_settings_and_goes_to_the_page(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    press(cx, "main-, main-shift-p");
    cx.simulate_input("keyboard");
    press(cx, "enter");
    assert_eq!(kind(&desk, cx), Some(settings::Kind::Shortcuts));
    press(cx, "main-shift-p");
    cx.simulate_input("quote");
    press(cx, "enter");
    assert_eq!(kind(&desk, cx), None);
    assert_eq!(desk.text(cx), "> ");
}

#[gpui::test]
async fn a_theme_is_seen_before_it_is_chosen(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    let look = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        desk.workspace.read_with(cx, |this, cx| {
            (this.theme(cx), this.themes.chosen_id().to_owned())
        })
    };
    let pick = |cx: &mut VisualTestContext| {
        cx.dispatch_action(SwitchTheme);
        cx.run_until_parked();
    };
    let before = look(cx);
    pick(cx);
    press(cx, "down");
    let seen = look(cx);
    assert_ne!(seen.0, before.0);
    assert_eq!(seen.1, before.1);
    press(cx, "escape");
    assert_eq!(look(cx), before);
    pick(cx);
    press(cx, "down enter");
    let chosen = look(cx);
    assert_eq!(chosen.0, seen.0);
    assert_ne!(chosen.1, before.1);
}

#[gpui::test]
async fn new_shortcuts_reach_the_three_views_and_the_bar(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    let view = |cx: &mut VisualTestContext| desk.workspace.read_with(cx, |it, _| it.state.view);
    press(cx, "main-3");
    assert!(view(cx) == View::Folders);
    press(cx, "main-4");
    assert!(view(cx) == View::Bookmarks);
    press(cx, "main-2");
    assert!(view(cx) == View::Timeline);
    let bar = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.state.format_bar)
    };
    let before = bar(cx);
    press(cx, "main-shift-b");
    assert_ne!(bar(cx), before);
}

#[gpui::test]
async fn a_shortcut_is_changed_by_pressing_another(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    press(cx, &crate::keys::here("cmd-alt-/"));
    assert_eq!(kind(&desk, cx), Some(settings::Kind::Shortcuts));
    cx.simulate_input("focus mode");
    press(cx, "enter main-j");
    let shown =
        |action: &dyn Action, cx: &mut VisualTestContext| cx.update(|_, cx| hint(action, cx));
    assert!(shown(&ToggleFocus, cx).ends_with('J'));
    let file = desk.dir.path().join("config/shortcuts.toml");
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("\ntoggle-focus = \"")
    );

    // One that is taken is asked about, and nothing changes until then.
    press(cx, "enter main-b");
    assert!(shown(&ToggleFocus, cx).ends_with('J'));
    press(cx, "escape");
    assert!(shown(&ToggleFocus, cx).ends_with('J'));
    press(cx, "enter main-b enter");
    assert!(shown(&ToggleFocus, cx).ends_with('B'));
    assert_eq!(shown(&crate::editor::Bold, cx), "");

    // Out of Settings, first what was typed and then the screen.
    press(cx, "escape");
    assert!(kind(&desk, cx).is_some());
    press(cx, "escape");
    assert_eq!(kind(&desk, cx), None);
    press(cx, "main-b");
    assert!(desk.workspace.read_with(cx, |this, _| this.quiet));
    assert_eq!(desk.text(cx), "");

    // All as they came, and back.
    press(cx, &crate::keys::here("cmd-alt-/"));
    let turn = |cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.turn_back(window, cx));
        cx.run_until_parked();
        cx.update(|_, cx| Shortcuts::get(cx).own().len())
    };
    assert_eq!(turn(cx), 0);
    assert_eq!(turn(cx), 1);
}

#[gpui::test]
async fn a_changed_file_is_in_use_when_the_window_comes_back(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    let file = desk.dir.path().join("config/shortcuts.toml");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "toggle-focus = \"cmd+j\"\nbold = \"e\"\n").unwrap();
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    press(cx, "main-j");
    desk.workspace.read_with(cx, |this, _| {
        assert!(this.quiet);
        let (_, says) = this.message.as_ref().unwrap();
        assert!(says.starts_with("Something in your shortcuts file isn't used."));
    });
    fs::write(&file, "toggle-focus = \"cmd+j\"\n").unwrap();
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    desk.workspace
        .read_with(cx, |this, _| assert!(this.message.is_none()));
}

#[gpui::test]
async fn settings_give_the_keyboard_back_to_the_list(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    press(cx, "main-1 main-, escape");
    cx.update(|window, cx| {
        let list = desk.workspace.read(cx).list_focus.clone();
        assert!(list.is_focused(window));
    });
}

#[gpui::test]
async fn the_menu_for_the_words_opens_from_the_keyboard(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "word")], cx);
    desk.show("a.md", cx);
    let menu = if cfg!(target_os = "macos") {
        "ctrl-enter"
    } else {
        "shift-f10"
    };
    press(cx, menu);
    let open = |cx: &mut VisualTestContext| {
        desk.workspace
            .read_with(cx, |this, _| this.context.now.is_some())
    };
    assert!(open(cx));
    press(cx, "escape");
    assert!(!open(cx));
    cx.simulate_input("a ");
    assert_eq!(desk.text(cx), "a word");
}

#[gpui::test]
async fn four_commands_come_without_keys(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    // Nor does a Mac's menu find any, which looks at every binding there is.
    let four: [&dyn Action; 4] = [&SwitchTheme, &TrashNote, &FindNext, &FindPrevious];
    for action in four {
        cx.update(|_, cx| {
            assert_eq!(hint(action, cx), "");
            let keymap = cx.key_bindings();
            assert_eq!(keymap.borrow().bindings_for_action(action).count(), 0);
        });
    }
}
