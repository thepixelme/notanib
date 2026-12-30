use super::tests::Desk;
use super::*;
use crate::config::TabStyle;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

fn now(desk: &Desk, cx: &mut VisualTestContext) -> (Settings, i32, String) {
    desk.workspace.read_with(cx, |this, _| {
        let theme = this.themes.chosen_id().to_owned();
        (this.settings.clone(), this.state.zoom, theme)
    })
}

fn is_open(desk: &Desk, cx: &mut VisualTestContext) -> bool {
    desk.workspace
        .read_with(cx, |this, _| this.screen.is_some())
}

fn change(desk: &Desk, cx: &mut VisualTestContext, change: impl FnOnce(&mut Settings)) {
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_settings(window, cx, change);
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn settings_open_over_the_page_and_give_it_back(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    let main = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.simulate_keystrokes(&format!("{main}-,"));
    assert!(is_open(&desk, cx));
    // What is typed now isn't for the note.
    cx.simulate_input("lost");
    cx.simulate_keystrokes(&format!("{main}-,"));
    assert!(is_open(&desk, cx));
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&desk, cx));
    cx.simulate_input("b");
    assert_eq!(desk.text(cx), "ba");

    // From Focus it goes back to Focus.
    cx.dispatch_action(ToggleFocus);
    cx.dispatch_action(OpenSettings);
    cx.simulate_keystrokes("escape");
    assert!(desk.workspace.read_with(cx, |this, _| this.quiet));
}

#[gpui::test]
async fn a_note_that_opens_late_leaves_the_settings_alone(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let path = desk.path("a.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.open_note(&path, window, cx);
        this.open_settings(&OpenSettings, window, cx);
    });
    cx.run_until_parked();
    cx.simulate_input("lost");
    assert_eq!(desk.text(cx), "a");
    cx.simulate_keystrokes("escape");
    cx.simulate_input("b");
    assert_eq!(desk.text(cx), "ba");
}

#[gpui::test]
async fn a_change_is_seen_and_kept_at_once(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    cx.dispatch_action(OpenSettings);
    cx.dispatch_action(ZoomIn);
    desk.workspace
        .update_in(cx, |this, window, cx| this.change_size(1., window, cx));
    // The two steps are one size now.
    let (settings, zoom, _) = now(&desk, cx);
    assert_eq!((settings.font_size, zoom), (22., 0));
    super::sidebar_tests::come_to_rest(cx);
    assert_eq!(cx.update(|_, cx| Typography::get(cx).size), px(22.));
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    assert_eq!(Settings::load(&paths).unwrap(), settings);
    assert_eq!(State::load(&paths).zoom, 0);

    // A change by hand that the window hasn't seen yet isn't undone.
    fs::write(&paths.settings, "font-size = 30 # big\n").unwrap();
    change(&desk, cx, |settings| settings.line_length = 60.);
    let text = fs::read_to_string(&paths.settings).unwrap();
    assert_eq!(text, "font-size = 30 # big\nline-length = 60\n");
}

#[gpui::test]
async fn the_original_settings_come_back_and_can_be_undone(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let first = now(&desk, cx);
    cx.dispatch_action(OpenSettings);
    change(&desk, cx, |settings| settings.line_height = 1.8);
    cx.dispatch_action(UseTheme {
        id: "original".into(),
    });
    cx.dispatch_action(ZoomIn);
    let mine = now(&desk, cx);
    let turn = |cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.turn_back(window, cx));
    };
    let tabs = |cx: &mut VisualTestContext| {
        let state = |this: &Workspace| (this.state.tab_style, this.state.views());
        desk.workspace.read_with(cx, |this, _| state(this))
    };
    desk.workspace.update(cx, |this, cx| {
        this.use_tab_style(TabStyle::Side, cx);
        this.state.tab_order = vec![View::Bookmarks, View::Folders];
    });
    let (_, order) = tabs(cx);
    turn(cx);
    // The order of the tabs is not a setting.
    assert_eq!(tabs(cx), (TabStyle::Index, order));
    assert_eq!(now(&desk, cx), first);
    turn(cx);
    assert_eq!(now(&desk, cx), mine);
    assert_eq!(tabs(cx), (TabStyle::Side, order));
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    assert_eq!(Settings::load(&paths).unwrap(), mine.0);
    assert_eq!(State::load(&paths).theme.as_deref(), Some("original"));
}

#[gpui::test]
async fn a_font_is_chosen_with_the_keyboard(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    cx.dispatch_action(OpenSettings);
    desk.workspace.update_in(cx, |this, window, cx| {
        this.show_kind(settings::Kind::Appearance, window, cx);
    });
    let open = |cx: &mut VisualTestContext| {
        desk.workspace.update_in(cx, |this, window, cx| {
            this.show_fonts(
                ["Georgia", "Baskerville", "Zapfino"]
                    .map(str::to_owned)
                    .into(),
                true,
                window,
                cx,
            );
        });
        cx.run_until_parked();
    };
    open(cx);
    cx.simulate_keystrokes("down enter");
    assert_eq!(now(&desk, cx).0.font_family, "Georgia");
    // Escape shuts the menu, and only that.
    open(cx);
    cx.simulate_keystrokes("z escape");
    assert_eq!(now(&desk, cx).0.font_family, "Georgia");
    assert!(is_open(&desk, cx));
    open(cx);
    cx.simulate_keystrokes("z enter");
    assert_eq!(now(&desk, cx).0.font_family, "Zapfino");
}

#[gpui::test]
async fn the_way_to_paste_is_kept(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    cx.dispatch_action(OpenSettings);
    assert_eq!(now(&desk, cx).0.paste, Pasting::Plain);
    change(&desk, cx, |settings| settings.paste = Pasting::MatchStyle);
    assert_eq!(cx.update(|_, cx| Pasting::get(cx)), Pasting::MatchStyle);
    let text = fs::read_to_string(&paths.settings).unwrap();
    assert!(text.contains("\npaste = \"match-style\"") || text.starts_with("paste = "));
    assert_eq!(Settings::load(&paths).unwrap().paste, Pasting::MatchStyle);
    desk.workspace
        .update_in(cx, |this, window, cx| this.turn_back(window, cx));
    assert_eq!(cx.update(|_, cx| Pasting::get(cx)), Pasting::Plain);
}

#[gpui::test]
fn opening_with_the_mac_is_off_until_it_is_asked_for(cx: &mut TestAppContext) {
    use crate::at_login::{AtLogin, fake};
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(OpenSettings);
    let shown = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.workspace.read_with(cx, |this, _| this.at_login)
    };
    assert_eq!((shown(cx), fake::now()), (AtLogin::Closed, AtLogin::Closed));
    let set = |opens, cx: &mut VisualTestContext| {
        desk.workspace
            .update(cx, |this, cx| this.open_at_login(opens, cx));
    };
    set(true, cx);
    assert_eq!((shown(cx), fake::now()), (AtLogin::Opens, AtLogin::Opens));
    // Original settings switch it off, and Undo on again.
    let turn = |cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.turn_back(window, cx));
    };
    turn(cx);
    assert_eq!(shown(cx), AtLogin::Closed);
    turn(cx);
    assert_eq!(shown(cx), AtLogin::Opens);
    // It was changed in the system's own settings.
    fake::elsewhere(AtLogin::Blocked);
    desk.workspace.update(cx, |this, cx| this.look_at_login(cx));
    assert_eq!(shown(cx), AtLogin::Blocked);
    // The system may say no, and then nothing else is claimed.
    fake::elsewhere(AtLogin::Closed);
    fake::refuse();
    set(true, cx);
    assert_eq!(shown(cx), AtLogin::Closed);
    assert!(
        desk.workspace
            .read_with(cx, |this, _| this.message.is_some())
    );
}
