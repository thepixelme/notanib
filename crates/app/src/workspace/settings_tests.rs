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
    assert_eq!((settings.font_size, zoom), (20., 0));
    super::sidebar_tests::come_to_rest(cx);
    assert_eq!(cx.update(|_, cx| Typography::get(cx).size), px(20.));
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
    // Each system has typefaces that come first.
    let first = if cfg!(windows) { "Cambria" } else { "Georgia" };
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    cx.dispatch_action(OpenSettings);
    desk.workspace.update_in(cx, |this, window, cx| {
        this.show_kind(settings::Kind::Appearance, window, cx);
    });
    let open = |cx: &mut VisualTestContext| {
        desk.workspace.update_in(cx, |this, window, cx| {
            let options =
                this.font_options([first, "Baskerville", "Zapfino"].map(str::to_owned).into());
            this.show_options(options, true, window, cx);
        });
        cx.run_until_parked();
    };
    open(cx);
    cx.simulate_keystrokes("down enter");
    assert_eq!(now(&desk, cx).0.font_family, first);
    // Escape shuts the menu, and only that.
    open(cx);
    cx.simulate_keystrokes("z escape");
    assert_eq!(now(&desk, cx).0.font_family, first);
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

/// A button is pressed when the key comes up.
pub(super) fn keys(keys: &'static str, cx: &mut VisualTestContext) {
    for key in crate::keys::here(keys).leak().split(' ') {
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui::KeyUpEvent { keystroke });
        super::sidebar_tests::come_to_rest(cx);
    }
}

#[gpui::test]
async fn dates_and_numbers_are_set_from_the_keyboard(cx: &mut TestAppContext) {
    use crate::at_login::AtLogin;
    use crate::formats::{DateFormat, NumberFormat};
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(OpenSettings);
    // On a busy computer the folder answers late and is "back", and what says so
    // has a button.
    desk.workspace.update(cx, |this, _| this.message = None);
    super::sidebar_tests::come_to_rest(cx);
    let formats = |cx: &mut VisualTestContext| {
        let settings = now(&desk, cx).0;
        (settings.date_format, settings.number_format)
    };
    assert_eq!(formats(cx), (DateFormat::Month, NumberFormat::CommaThenDot));
    let login = |cx: &mut VisualTestContext| desk.workspace.read_with(cx, |it, _| it.at_login);
    // Past Done, the seven kinds of settings and the way back to the notes. A
    // switch turns with Space, and back again.
    // On Windows the button for the menus is before them.
    for _ in 0..if cfg!(windows) { 11 } else { 10 } {
        keys("tab", cx);
    }
    keys("space", cx);
    assert_eq!(login(cx), AtLogin::Opens);
    keys("space", cx);
    assert_eq!(login(cx), AtLogin::Closed);
    #[cfg(windows)]
    {
        let ready = |cx: &mut VisualTestContext| now(&desk, cx).0.keep_quick_note_ready;
        assert!(ready(cx));
        keys("tab space", cx);
        assert!(!ready(cx));
        let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
        assert!(!Settings::load(&paths).unwrap().keep_quick_note_ready);
        keys("space", cx);
        assert!(ready(cx));
    }
    // A menu opens on what is chosen. Escape shuts only the menu.
    keys("tab enter down escape", cx);
    assert!(is_open(&desk, cx));
    assert_eq!(formats(cx).0, DateFormat::Month);
    // The keyboard is on its button again.
    keys("enter down enter", cx);
    assert_eq!(formats(cx).0, DateFormat::Day);
    keys("tab space down enter", cx);
    assert_eq!(formats(cx), (DateFormat::Day, NumberFormat::DotThenComma));
    let set = cx.update(|_, cx| *cx.global::<crate::formats::Formats>());
    assert_eq!((set.dates, set.numbers), formats(cx));

    // The way back has both.
    desk.workspace
        .update_in(cx, |this, window, cx| this.turn_back(window, cx));
    assert_eq!(formats(cx), (DateFormat::Month, NumberFormat::CommaThenDot));
}

/// The way in is under the notes, or in the top row while they are away, and the
/// way out is on the same spot.
#[gpui::test]
async fn the_way_out_is_where_the_way_in_was(cx: &mut TestAppContext) {
    use gpui::{Modifiers, point, px, size};
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    // Clear of the buttons that a Mac has there, and of the menus on Windows.
    let corner = if cfg!(target_os = "macos") {
        166.
    } else if cfg!(windows) {
        137.
    } else {
        96.
    };
    for (width, away, spot) in [
        (1040., false, point(40., 700. - 25.)),
        (420., false, point(40., 700. - 25.)),
        (1040., true, point(corner, 25.)),
        (420., true, point(corner, 25.)),
    ] {
        if cfg!(windows) && width < 1000. && away {
            // There Settings is only in the menus.
            continue;
        }
        cx.simulate_resize(size(px(width), px(700.)));
        super::sidebar_tests::come_to_rest(cx);
        let list =
            |cx: &mut VisualTestContext| desk.workspace.read_with(cx, |this, _| this.list_shown());
        if list(cx) == away {
            keys("cmd-\\", cx);
        }
        super::sidebar_tests::come_to_rest(cx);
        assert_eq!(list(cx), !away);
        let spot = point(px(spot.x), px(spot.y));
        for open in [true, false] {
            cx.simulate_click(spot, Modifiers::default());
            super::sidebar_tests::come_to_rest(cx);
            assert_eq!(is_open(&desk, cx), open, "{width} {away}");
        }
        assert_eq!(list(cx), !away);
    }
    // Looking for a note leaves the settings.
    keys("cmd-,", cx);
    keys("cmd-p", cx);
    assert!(!is_open(&desk, cx));
    let looking = |this: &Workspace, _: &App| this.search.is_some();
    assert!(desk.workspace.read_with(cx, looking));
}

/// Or versions that were to stay for ever would be deleted after a year.
#[gpui::test]
async fn a_change_leaves_the_rest_when_the_file_cannot_be_read(cx: &mut TestAppContext) {
    use notanib_core::keeper::Keep;
    let (desk, cx) = Desk::open(&[], cx);
    let change = |cx: &mut VisualTestContext, change: fn(&mut Settings)| {
        desk.workspace.update_in(cx, |this, window, cx| {
            this.change_settings(window, cx, change)
        });
    };
    change(cx, |settings| settings.keep_versions = Keep::Forever);
    let file = desk
        .workspace
        .read_with(cx, |this, _| this.paths.settings.clone());
    fs::write(file, "keep = = forever").unwrap();
    change(cx, |settings| settings.font_size = 20.);
    let keeping = desk
        .workspace
        .read_with(cx, |this, _| this.settings.keeping());
    assert_eq!(keeping, Keep::Forever);
}
