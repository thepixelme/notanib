use super::menu_bar::{NAMES, menu};
use super::*;
use crate::commands;
use crate::themes::Themes;

/// Every menu, and those in them, as they are for a new writer.
fn all(look: &mut impl FnMut(usize, &[context_menu::Command])) {
    let dir = tempfile::tempdir().unwrap();
    let themes = Themes::load(dir.path(), None);
    for which in 0..NAMES.len() {
        let menu = menu(which, &themes, &State::default(), Pasting::Plain);
        look(which, &menu);
        for command in &menu {
            if let context_menu::Command::Under(_, inside, _) = command {
                look(which, inside);
            }
        }
    }
}

#[test]
fn everything_in_the_menus_is_a_command_with_the_same_name() {
    use context_menu::Command::Do;
    let mut seen = 0;
    all(&mut |_, menu| {
        for command in menu {
            let Do { name, action, .. } = command else {
                continue;
            };
            seen += 1;
            let known = commands::all().find(|it| (it.action)().partial_eq(&**action));
            // A theme isn't a command of its own, and a Mac has two for the pages.
            let other = action.as_any().is::<UseTheme>()
                || cfg!(target_os = "macos") && action.as_any().is::<OtherPage>();
            assert!(known.is_some() || other, "{name}");
        }
    });
    assert!(seen > 90, "{seen}");
}

#[test]
fn what_a_mac_has_in_its_menus_is_in_these() {
    use context_menu::Command::Do;
    let mut here: Vec<Box<dyn Action>> = Vec::new();
    all(&mut |_, menu| {
        for command in menu {
            if let Do { action, .. } = command {
                here.push(action.boxed_clone());
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let themes = Themes::load(dir.path(), None);
    fn look(items: Vec<gpui::MenuItem>, here: &[Box<dyn Action>]) {
        for item in items {
            match item {
                gpui::MenuItem::Submenu(menu) => look(menu.items, here),
                gpui::MenuItem::Action { name, action, .. } => {
                    // The buttons of the window do these.
                    let own = ["Minimize", "Close Window", "Close Tab"];
                    // Only a Mac hides programs.
                    let hides = ["Hide notanib", "Hide Others", "Show All"];
                    let own = [&own[..], &hides[..]].concat();
                    let there = here.iter().any(|it| it.partial_eq(&*action));
                    // The one key goes to either page.
                    let page = name.ends_with(" Page");
                    assert!(there || page || own.contains(&&*name), "{name}");
                }
                _ => {}
            }
        }
    }
    let menus = crate::keys::menus(&themes, &State::default(), Pasting::Plain);
    for menu in menus {
        look(menu.items, &here);
    }
}

#[cfg(windows)]
mod windows {
    use super::super::sidebar_tests::come_to_rest;
    use super::super::tests::Desk;
    use super::*;
    use gpui::{Modifiers, ModifiersChangedEvent, TestAppContext, VisualTestContext, point};

    fn open(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
        let (desk, cx) = Desk::open(&[("a.md", "one two"), ("b.md", "two")], cx);
        cx.simulate_resize(gpui::size(px(1200.), px(800.)));
        cx.update(|window, _| window.activate_window());
        desk.show("a.md", cx);
        come_to_rest(cx);
        cx.executor().advance_clock(Duration::from_secs(1));
        (desk, cx)
    }

    fn alt(held_for: u64, cx: &mut VisualTestContext) {
        for modifiers in [Modifiers::alt(), Modifiers::none()] {
            cx.simulate_event(ModifiersChangedEvent {
                modifiers,
                capslock: Default::default(),
            });
            cx.executor().advance_clock(Duration::from_millis(held_for));
        }
        come_to_rest(cx);
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        come_to_rest(cx);
    }

    fn click(x: f32, cx: &mut VisualTestContext) {
        cx.simulate_click(point(px(x), px(24.)), Modifiers::none());
        come_to_rest(cx);
    }

    /// The word that is chosen, and whether its menu is open.
    fn at(desk: &Desk, cx: &mut VisualTestContext) -> Option<(usize, bool)> {
        desk.workspace.read_with(cx, |this, _| {
            let at = this.window_menus.at()?;
            Some((at, this.context.now.is_some()))
        })
    }

    fn writes(desk: &Desk, cx: &mut VisualTestContext) -> bool {
        desk.workspace.clone().update_in(cx, |this, window, cx| {
            let editor = &this.note.as_ref().unwrap().editor;
            editor.focus_handle(cx).is_focused(window)
        })
    }

    #[gpui::test]
    fn alt_alone_shows_them_and_puts_them_away(cx: &mut TestAppContext) {
        let (desk, cx) = open(cx);
        alt(80, cx);
        assert_eq!(at(&desk, cx), Some((0, false)));
        alt(80, cx);
        assert_eq!(at(&desk, cx), None);
        assert!(writes(&desk, cx));
        // GPUI's own, and one that something else was pressed with.
        alt(0, cx);
        assert_eq!(at(&desk, cx), None);
        cx.simulate_event(ModifiersChangedEvent {
            modifiers: Modifiers::alt(),
            capslock: Default::default(),
        });
        keys("alt-left", cx);
        cx.executor().advance_clock(Duration::from_millis(80));
        cx.simulate_event(ModifiersChangedEvent::default());
        assert_eq!(at(&desk, cx), None);
        // Not over the page alone.
        cx.dispatch_action(ToggleFocus);
        alt(80, cx);
        assert_eq!(at(&desk, cx), None);
    }

    #[gpui::test]
    fn the_keyboard_goes_through_them(cx: &mut TestAppContext) {
        let (desk, cx) = open(cx);
        alt(80, cx);
        keys("right right", cx);
        assert_eq!(at(&desk, cx), Some((2, false)));
        keys("left down", cx);
        assert_eq!(at(&desk, cx), Some((1, true)));
        keys("right", cx);
        assert_eq!(at(&desk, cx), Some((2, true)));
        // Into the note boxes and out again, and only then to the next.
        let inside = |cx: &mut VisualTestContext| {
            desk.workspace
                .read_with(cx, |this, _| this.context.is_inside())
        };
        keys("up up up up right", cx);
        assert!(inside(cx));
        keys("escape", cx);
        assert!(!inside(cx));
        assert_eq!(at(&desk, cx), Some((2, true)));
        keys("escape", cx);
        assert_eq!(at(&desk, cx), None);
        assert!(writes(&desk, cx));
        // Round the ends.
        alt(80, cx);
        keys("left", cx);
        assert_eq!(at(&desk, cx), Some((6, false)));
    }

    #[gpui::test]
    fn a_letter_does_what_it_is_under(cx: &mut TestAppContext) {
        let (desk, cx) = open(cx);
        keys("ctrl-a", cx);
        alt(80, cx);
        keys("o b", cx);
        assert_eq!(at(&desk, cx), None);
        assert_eq!(desk.text(cx), "**one two**");
        // At once, with Alt held.
        keys("alt-o", cx);
        assert_eq!(at(&desk, cx), Some((2, true)));
        keys("i", cx);
        assert_eq!(desk.text(cx), "***one two***");
    }

    #[gpui::test]
    fn the_mouse_opens_them_too(cx: &mut TestAppContext) {
        let (desk, cx) = open(cx);
        click(26., cx);
        assert_eq!(at(&desk, cx), Some((0, true)));
        cx.simulate_mouse_move(point(px(75.), px(24.)), None, Modifiers::none());
        come_to_rest(cx);
        assert_eq!(at(&desk, cx), Some((1, true)));
        click(75., cx);
        assert_eq!(at(&desk, cx), None);
        click(26., cx);
        cx.simulate_click(point(px(800.), px(500.)), Modifiers::none());
        come_to_rest(cx);
        assert_eq!(at(&desk, cx), None);
        assert!(writes(&desk, cx));
        // In the empty part of the row, and in Settings.
        click(26., cx);
        click(600., cx);
        assert_eq!(at(&desk, cx), None);
        cx.dispatch_action(OpenSettings);
        come_to_rest(cx);
        click(26., cx);
        assert_eq!(at(&desk, cx), Some((0, true)));
        keys("right down", cx);
        assert_eq!(at(&desk, cx), Some((1, true)));
        keys("escape", cx);
        assert_eq!(at(&desk, cx), None);
        let screen = desk
            .workspace
            .read_with(cx, |this, _| this.screen.is_some());
        assert!(screen);
    }

    #[gpui::test]
    fn all_of_them_fit_the_smallest_window(cx: &mut TestAppContext) {
        let (desk, cx) = open(cx);
        cx.simulate_resize(gpui::size(px(420.), px(320.)));
        come_to_rest(cx);
        for which in 0..NAMES.len() {
            desk.workspace.update_in(cx, |this, window, cx| {
                this.choose_word(which, true, false, window, cx);
            });
            come_to_rest(cx);
            assert_eq!(at(&desk, cx), Some((which, true)));
        }
        keys("k", cx);
        let screen = desk
            .workspace
            .read_with(cx, |this, _| this.screen.is_some());
        assert!(screen);
    }
}
