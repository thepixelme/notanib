use super::sidebar::Branch;
use super::tests::Desk;
use super::*;
use crate::config::TabStyle;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;
use std::time::SystemTime;

const NOTES: [(&str, &str, u64); 6] = [
    ("Writing/Stories/A house.md", "# A house\n\nThe garden.", 1),
    ("Writing/Stories/The ferry.md", "It left at six.", 5),
    ("Writing/Essays/On walking.md", "Slowly.", 9),
    ("Journal/Week.md", "The garden again.", 2),
    ("Journal/First day.md", "Books.", 3),
    ("Loose.md", "Nowhere.", 4),
];

/// The notes above, each changed that many days ago.
fn notebook(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text, days) in NOTES {
        let path = dir.path().join("notes").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        let then = SystemTime::now() - Duration::from_secs(days * 86400);
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(then).unwrap();
    }
    let (desk, cx) = Desk::reopen(dir, cx);
    desk.show("Writing/Stories/A house.md", cx);
    (desk, cx)
}

impl Desk {
    /// What the list shows, from the top. A folder ends in a slash when open.
    pub(super) fn rows(&self, cx: &mut VisualTestContext) -> Vec<String> {
        self.workspace.read_with(cx, |this, _| {
            let title = |ix: &usize| this.notes[*ix].title.clone();
            if this.tree.is_empty() {
                return this.listed.iter().map(title).collect();
            }
            let row = |branch: &Branch| match branch {
                Branch::Folder { path, level, open } => {
                    let root = this.root_of(path).unwrap();
                    let path = path.strip_prefix(root.parent().unwrap()).unwrap();
                    let open = if *open { "/" } else { "" };
                    format!("{}{}{open}", " ".repeat(*level), store::with_slashes(path))
                }
                Branch::Note { ix, level } => format!("{}{}", " ".repeat(*level), title(ix)),
                Branch::Away { second, .. } => format!("away {second}"),
            };
            let rows = this.tree.iter().map(row);
            if this.state.folders.len() > 1 {
                return rows.collect();
            }
            // The only folder is over everything, and goes without saying.
            let inside = rows.skip(1).map(|row| {
                let words = row.trim_start();
                let level = row.len() - words.len() - 1;
                let words = words.strip_prefix("notes/").unwrap_or(words);
                format!("{}{words}", " ".repeat(level))
            });
            inside.collect()
        })
    }

    fn state<R>(&self, cx: &mut VisualTestContext, read: impl FnOnce(&State) -> R) -> R {
        self.workspace.read_with(cx, |this, _| read(&this.state))
    }

    fn name(&self, cx: &mut VisualTestContext) -> String {
        self.workspace.read_with(cx, |this, _| {
            let path = &this.note.as_ref().unwrap().path;
            path.file_stem().unwrap().to_string_lossy().into_owned()
        })
    }
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::keys::here(keys));
    cx.run_until_parked();
}

fn act(action: impl gpui::Action, cx: &mut VisualTestContext) {
    cx.dispatch_action(action);
    cx.run_until_parked();
}

#[gpui::test]
async fn each_view_keeps_the_note_and_the_caret(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    keys("cmd-down", cx);
    let latest = [
        "A house",
        "Week",
        "First day",
        "Loose",
        "The ferry",
        "On walking",
    ];
    assert_eq!(desk.rows(cx), latest);
    act(ShowFolders, cx);
    let folders = [
        "Writing/",
        " Writing/Stories/",
        "  A house",
        "  The ferry",
        " Writing/Essays",
        "Journal",
        "Loose",
    ];
    assert_eq!(desk.rows(cx), folders);
    act(ShowBookmarks, cx);
    assert!(desk.rows(cx).is_empty());
    act(ShowTimeline, cx);
    assert_eq!(desk.rows(cx), latest);
    // The keyboard never left the page, nor the caret the end of the note.
    cx.simulate_input("!");
    desk.wait(cx);
    assert!(desk.read(NOTES[0].0).ends_with("The garden.!"));
}

/// Where a view's word is in the window, with the list at our width.
fn word(ix: usize) -> gpui::Point<gpui::Pixels> {
    gpui::point(px([64., 161., 258.][ix]), px(50. + 66. + 21.))
}

#[gpui::test]
async fn a_view_is_one_press_away(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    let none = gpui::Modifiers::none();
    for (ix, view) in [
        (1, View::Folders),
        (2, View::Bookmarks),
        (0, View::Timeline),
    ] {
        cx.simulate_click(word(ix), none);
        cx.run_until_parked();
        assert_eq!(desk.state(cx, |state| state.view), view);
    }
    // The page kept the keyboard.
    cx.simulate_input("back ");
    desk.wait(cx);
    assert!(desk.read(NOTES[0].0).contains("back "));
}

#[gpui::test]
async fn the_search_is_there_to_be_written_in(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    let none = gpui::Modifiers::none();
    let latest = desk.rows(cx);
    // The keyboard comes and goes only in the window in front.
    cx.update(|window, _| window.activate_window());
    let field = gpui::point(px(150.), px(50. + 33.));
    let searching = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, cx| {
            let typed = this.search_field.read(cx).text().to_string();
            (this.search.is_some(), typed)
        })
    };
    cx.simulate_click(field, none);
    cx.simulate_input("garden");
    cx.run_until_parked();
    assert_eq!(desk.rows(cx).len(), 2);
    // A view ends it, and the page has the keyboard again.
    cx.simulate_click(word(0), none);
    cx.run_until_parked();
    assert_eq!(desk.rows(cx), latest);
    assert_eq!(searching(cx), (false, String::new()));
    cx.simulate_input("calm ");
    desk.wait(cx);
    assert!(desk.read(NOTES[0].0).contains("calm "));
    // So does its cross.
    cx.simulate_click(field, none);
    cx.simulate_input("garden");
    cx.run_until_parked();
    cx.simulate_click(gpui::point(px(253.), px(50. + 33.)), none);
    cx.run_until_parked();
    assert_eq!(desk.rows(cx), latest);
    assert_eq!(searching(cx), (false, String::new()));
    // Left with nothing in it, there is nothing for Escape to end.
    cx.simulate_click(field, none);
    cx.run_until_parked();
    assert!(searching(cx).0);
    cx.simulate_click(gpui::point(px(700.), px(400.)), none);
    cx.run_until_parked();
    assert!(!searching(cx).0);
}

#[gpui::test]
async fn folders_open_and_close_from_the_keyboard(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    act(ShowFolders, cx);
    keys("cmd-1", cx);
    // To the folder the note is in, which closes, and then to the one above.
    keys("left left", cx);
    assert_eq!(desk.rows(cx)[1], " Writing/Stories");
    assert_eq!(desk.name(cx), "A house");
    keys("left left", cx);
    assert_eq!(desk.rows(cx), ["Writing", "Journal", "Loose"]);
    keys("down enter", cx);
    let open = ["Writing", "Journal/", " First day", " Week", "Loose"];
    assert_eq!(desk.rows(cx), open);
    keys("down", cx);
    assert_eq!(desk.name(cx), "First day");
    keys("up right", cx);
    assert_eq!(desk.rows(cx), open);
    // A new note goes into the folder the keyboard is on.
    keys("cmd-n", cx);
    cx.simulate_input("x");
    desk.wait(cx);
    assert_eq!(desk.read("Journal/Untitled.md"), "x");
}

#[gpui::test]
async fn a_bookmark_stays_with_its_note_and_out_of_its_file(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    let path = desk.path(NOTES[0].0);
    let before = fs::metadata(&path).unwrap().modified().unwrap();
    keys("cmd-d", cx);
    act(ShowBookmarks, cx);
    assert_eq!(desk.rows(cx), ["A house"]);
    desk.wait(cx);
    assert_eq!(desk.read(NOTES[0].0), NOTES[0].1);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
    // Another name.
    act(RenameNote, cx);
    cx.simulate_input("notanib test house");
    keys("enter", cx);
    assert_eq!(desk.rows(cx), ["notanib test house"]);
    // To the trash and back.
    act(TrashNote, cx);
    assert!(desk.rows(cx).is_empty());
    assert!(desk.state(cx, |state| state.bookmarks.is_empty()));
    act(PutBack, cx);
    assert_eq!(desk.rows(cx), ["notanib test house"]);
    // It is there the next time notanib opens, until it is taken away.
    let mut again = cx.cx.clone();
    let (desk, cx) = Desk::reopen(desk.dir, &mut again);
    assert_eq!(desk.rows(cx), ["notanib test house"]);
    keys("cmd-d", cx);
    assert!(desk.rows(cx).is_empty());
}

#[gpui::test]
async fn escape_brings_back_the_view_from_a_search(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    act(ShowFolders, cx);
    let folders = desk.rows(cx);
    keys("cmd-\\", cx);
    keys("cmd-shift-f", cx);
    assert!(desk.workspace.read_with(cx, |this, _| this.list_shown()));
    // Nothing typed yet, so the list is as it was.
    assert_eq!(desk.rows(cx), folders);
    cx.simulate_input("garden");
    cx.run_until_parked();
    let mut found = desk.rows(cx);
    found.sort();
    assert_eq!(found, ["A house", "Week"]);
    // The arrows go through them, and the field keeps the keyboard.
    keys("down", cx);
    cx.simulate_input("x");
    cx.run_until_parked();
    assert!(desk.rows(cx).is_empty());
    keys("escape", cx);
    assert_eq!(desk.rows(cx), folders);
    // The list was away before, and is again.
    assert!(!desk.workspace.read_with(cx, |this, _| this.list_shown()));
    for (name, text, _) in NOTES {
        assert_eq!(desk.read(name), text);
    }
}

#[gpui::test]
async fn escape_leaves_focus_as_things_were(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    act(ToggleFormatBar, cx);
    let shown = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, _| {
            (this.quiet, this.list_shown(), this.state.format_bar)
        })
    };
    assert_eq!(shown(cx), (false, true, true));
    keys("cmd-shift-e", cx);
    assert_eq!(shown(cx), (true, false, true));
    cx.simulate_input("calm ");
    // The search in the page closes first.
    keys("cmd-f escape", cx);
    assert!(shown(cx).0);
    keys("escape", cx);
    assert_eq!(shown(cx), (false, true, true));
    // With the list away, it stays away.
    keys("cmd-\\ cmd-shift-e escape", cx);
    assert_eq!(shown(cx), (false, false, true));
    // Looking for a note from Focus leads back to it.
    keys("cmd-shift-e cmd-shift-f", cx);
    assert_eq!(shown(cx), (false, true, true));
    keys("escape", cx);
    assert_eq!(shown(cx), (true, false, true));
    desk.wait(cx);
    assert!(desk.read(NOTES[0].0).contains("calm "));
}

#[test]
fn an_older_state_still_opens() {
    let old = "folder = \"/n\"\nformat-bar-hidden = true\nshown = \"all\"\n";
    let state: State = toml::from_str(old).unwrap();
    assert_eq!(state.folder.as_deref(), Some(Path::new("/n")));
    assert_eq!((state.view, state.format_bar), (View::Timeline, false));
}

#[gpui::test]
fn a_press_drops_the_ribbon_and_another_puts_it_back(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    let marked = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.state(cx, |state| state.bookmarks.len())
    };
    // Beside the list.
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    cx.run_until_parked();
    let ribbon = |down: f32| gpui::point(px(SIDEBAR_WIDTH + 24.), px(title_bar::HEIGHT + down));
    // Without a bookmark only the tail is there.
    cx.simulate_click(ribbon(50.), gpui::Modifiers::none());
    assert_eq!(marked(cx), 0);
    cx.simulate_click(ribbon(8.), gpui::Modifiers::none());
    assert_eq!(marked(cx), 1);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.simulate_click(ribbon(60.), gpui::Modifiers::none());
    assert_eq!(marked(cx), 0);
}

/// Draws frames a sixtieth of a second apart until nothing asks for another,
/// and says how many there were.
pub(super) fn come_to_rest(cx: &mut VisualTestContext) -> usize {
    for frames in 0..200 {
        cx.executor().advance_clock(Duration::from_millis(16));
        if cx.update(|window, cx| window.simulate_next_frame(cx)) == 0 {
            return frames;
        }
        cx.run_until_parked();
    }
    panic!("it never comes to rest");
}

/// Everything that moves, one after another.
fn everything(
    desk: &Desk,
    cx: &mut VisualTestContext,
    mut after: impl FnMut(&str, &mut VisualTestContext),
) {
    let mut step = |says: &str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        after(says, cx);
    };
    act(ToggleBookmark, cx);
    step("the ribbon drops", cx);
    act(ToggleBookmark, cx);
    step("the ribbon goes back", cx);
    act(ToggleSidebar, cx);
    step("the list goes", cx);
    act(ToggleSidebar, cx);
    step("the list comes", cx);
    desk.workspace.update(cx, |this, cx| {
        this.state.sidebar_width = Some(440.);
        cx.notify();
    });
    cx.run_until_parked();
    act(ResetSidebar, cx);
    step("the list goes back to our width", cx);
    act(ToggleFocus, cx);
    step("into Focus", cx);
    act(ToggleFocus, cx);
    step("out of Focus", cx);
    act(ToggleFormatBar, cx);
    step("the bar comes", cx);
    act(ToggleFormatBar, cx);
    step("the bar goes", cx);
    act(NextNote, cx);
    step("the next note", cx);
    keys("cmd-shift-f", cx);
    step("the search opens", cx);
    keys("escape", cx);
    step("the search closes", cx);
    cx.simulate_mouse_move(word(1), None, gpui::Modifiers::none());
    step("the pointer comes to a view", cx);
    let row = |y: f32| gpui::point(px(100.), px(y));
    cx.simulate_mouse_move(row(230.), None, gpui::Modifiers::none());
    step("the pointer comes", cx);
    cx.simulate_mouse_move(
        gpui::point(px(700.), px(500.)),
        None,
        gpui::Modifiers::none(),
    );
    step("the pointer goes", cx);
    act(PreviousNote, cx);
    step("the stroke goes to another note", cx);
    act(ShowFolders, cx);
    step("the folders", cx);
    act(ShowBookmarks, cx);
    step("the bookmarks", cx);
    act(ShowTimeline, cx);
    step("the timeline", cx);
    pull(word(0), word(1), cx);
    step("a tab in another place", cx);
    pull(word(1), word(0), cx);
    step("and back", cx);
    let update =
        |cx: &mut VisualTestContext,
         f: &dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)| {
            desk.workspace.update_in(cx, |this, window, cx| {
                f(this, window, cx);
                cx.notify();
            });
        };
    keys("cmd-f", cx);
    step("the find bar opens", cx);
    keys("escape", cx);
    step("the find bar closes", cx);
    keys("cmd-k", cx);
    step("the link bar opens", cx);
    keys("escape", cx);
    step("the link bar closes", cx);
    keys("cmd-p", cx);
    step("the finder opens", cx);
    keys("down", cx);
    step("the next that was found", cx);
    keys("escape", cx);
    step("the finder closes", cx);
    keys("cmd-/", cx);
    step("the page shows its marks", cx);
    keys("cmd-/", cx);
    step("the page hides them", cx);
    keys("cmd-=", cx);
    step("larger", cx);
    keys("cmd-0", cx);
    step("as large as before", cx);
    update(cx, &|this, _, _| {
        this.message = Some((About::Settings, "News".into()))
    });
    step("a message comes", cx);
    update(cx, &|this, _, _| this.message = None);
    step("a message goes", cx);
    act(OpenSettings, cx);
    step("the settings open", cx);
    update(cx, &|this, _, cx| this.open_at_login(true, cx));
    step("opening with the Mac", cx);
    update(cx, &|this, _, cx| this.open_at_login(false, cx));
    step("and not", cx);
    update(cx, &|this, window, cx| {
        this.show_kind(settings::Kind::Appearance, window, cx);
    });
    step("the settings for appearance", cx);
    update(cx, &|this, window, cx| {
        this.use_theme("original", window, cx)
    });
    step("another theme", cx);
    update(cx, &|this, window, cx| {
        this.use_appearance(Appearance::Dark, window, cx)
    });
    step("dark", cx);
    update(cx, &|this, window, cx| {
        this.use_appearance(Appearance::System, window, cx)
    });
    step("as the system is", cx);
    for style in [TabStyle::Side, TabStyle::Index] {
        update(cx, &|this, _, cx| this.use_tab_style(style, cx));
        step("the tabs in the settings", cx);
    }
    update(cx, &|this, window, cx| this.change_size(1., window, cx));
    step("the size", cx);
    type Change = fn(&mut Settings);
    let changes: [(&str, Change); 3] = [
        ("the space between lines", |it| it.line_height = 1.9),
        ("the length of lines", |it| it.line_length = 58.),
        ("the font", |it| it.font_family = "Baskerville".into()),
    ];
    for (says, change) in changes {
        update(cx, &|this, window, cx| {
            this.change_settings(window, cx, change);
        });
        step(says, cx);
    }
    update(cx, &|this, window, cx| {
        let options = this.font_options(vec!["Georgia".into(), "Zapfino".into()]);
        this.show_options(options, true, window, cx);
    });
    step("the fonts open", cx);
    keys("escape", cx);
    step("the fonts close", cx);
    update(cx, &|this, window, cx| this.turn_back(window, cx));
    step("the original settings", cx);
    update(cx, &|this, window, cx| {
        this.show_kind(settings::Kind::Editing, window, cx);
    });
    step("the settings for editing", cx);
    update(cx, &|this, window, cx| {
        this.change_settings(window, cx, |it| it.paste = it.paste.other());
    });
    step("the way to paste", cx);
    use crate::config::Statistic;
    for (says, one) in [
        ("the words", Statistic::Words),
        ("the characters", Statistic::Characters),
        ("without the words", Statistic::Words),
        ("without either", Statistic::Characters),
    ] {
        update(cx, &|this, window, cx| {
            this.change_settings(window, cx, |it| it.writing_statistics.turn(one));
        });
        step(says, cx);
    }
    keys("escape", cx);
    step("the settings close", cx);
    update(cx, &|this, _, cx| this.use_tab_style(TabStyle::Side, cx));
    step("the tabs go to the side", cx);
    act(ShowBookmarks, cx);
    step("another tab at the side", cx);
    act(ShowTimeline, cx);
    step("and the first again", cx);
    update(cx, &|this, _, cx| this.use_tab_style(TabStyle::Index, cx));
    step("the tabs go to the top", cx);
}

#[gpui::test]
fn everything_moves_and_then_nothing_is_drawn(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    cx.run_until_parked();
    come_to_rest(cx);
    everything(&desk, cx, |says, cx| {
        let frames = come_to_rest(cx);
        // From a tenth of a second to a little over half of one.
        assert!((5..=40).contains(&frames), "{says}: {frames}");
        assert_eq!(come_to_rest(cx), 0, "{says}");
    });
}

#[gpui::test]
fn nothing_moves_for_who_asked_for_less_motion(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    come_to_rest(cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    everything(&desk, cx, |says, cx| {
        assert!(come_to_rest(cx) <= 1, "{says}")
    });
}

#[gpui::test]
fn what_is_typed_never_waits_for_a_movement(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    let text = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, cx| {
            let editor = &this.note.as_ref().unwrap().editor;
            editor.read(cx).text().to_string()
        })
    };
    // No clock has run between the key and the letter after it.
    for before in ["cmd-shift-e", "cmd-d", "cmd-\\", "cmd-shift-e"] {
        cx.simulate_keystrokes(&crate::keys::here(before));
        let was = text(cx).len();
        cx.simulate_input("q");
        assert_eq!(text(cx).len(), was + 1, "{before}");
    }
    act(NextNote, cx);
    let strength = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.workspace.read_with(cx, |this, _| this.now.page)
    };
    assert!(strength(cx) < 0.5);
    cx.simulate_keystrokes("escape");
    cx.simulate_input("q");
    assert_eq!(strength(cx), 1.);
}

#[gpui::test]
fn turning_round_goes_on_from_the_same_place(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    come_to_rest(cx);
    let list = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.workspace.read_with(cx, |this, _| this.now.list)
    };
    act(ToggleSidebar, cx);
    let mut last = list(cx);
    // Pressed again and again, faster than it can get there.
    for turn in 0..30 {
        if turn % 4 == 0 {
            act(ToggleSidebar, cx);
            assert!((list(cx) - last).abs() < 0.001);
        }
        cx.executor().advance_clock(Duration::from_millis(8));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        let now = list(cx);
        assert!((now - last).abs() < 0.12, "{last} {now}");
        last = now;
    }
}

#[gpui::test]
fn the_sign_in_focus_leads_out_of_it(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    let quiet = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.workspace.read_with(cx, |workspace, _| workspace.quiet)
    };
    act(ToggleFocus, cx);
    assert!(quiet(cx));
    // Windows has its own buttons after it.
    let sign = if cfg!(windows) { 1035. } else { 1173. };
    cx.simulate_click(gpui::point(px(sign), px(25.)), gpui::Modifiers::none());
    assert!(!quiet(cx));
    act(ToggleFocus, cx);
    keys("escape", cx);
    assert!(!quiet(cx));
}

fn width(desk: &Desk, cx: &mut VisualTestContext) -> (f32, f32) {
    cx.run_until_parked();
    desk.workspace
        .read_with(cx, |this, _| (this.now.width, this.width))
}

fn drag(from: f32, to: f32, cx: &mut VisualTestContext) {
    let at = |x: f32| gpui::point(px(x), px(400.));
    let (left, none) = (gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_down(at(from), left, none);
    for step in 1..=4 {
        let x = from + (to - from) * step as f32 / 4.;
        cx.simulate_mouse_move(at(x), left, none);
    }
    cx.simulate_mouse_up(at(to), left, none);
    cx.run_until_parked();
}

#[gpui::test]
fn the_edge_of_the_list_is_dragged_and_goes_back(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    let resize = |width: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(gpui::size(px(width), px(800.)));
        cx.run_until_parked();
    };
    resize(1200., cx);
    // It is under the pointer at once, wherever that took hold of it.
    drag(SIDEBAR_WIDTH + 3., 403., cx);
    assert_eq!(width(&desk, cx), (400., 400.));
    // Nothing goes on following the pointer.
    cx.simulate_mouse_move(
        gpui::point(px(300.), px(400.)),
        None,
        gpui::Modifiers::none(),
    );
    assert_eq!(width(&desk, cx).0, 400.);
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    let saved = || State::load(&paths).sidebar_width;
    assert_eq!(saved(), Some(400.));
    drag(400., 20., cx);
    assert_eq!(width(&desk, cx).0, *SIDEBAR_WIDTHS.start());
    drag(*SIDEBAR_WIDTHS.start(), 1100., cx);
    assert_eq!(width(&desk, cx).0, *SIDEBAR_WIDTHS.end());
    // A smaller window takes from it before the list has to go, and gives back.
    resize(800., cx);
    assert_eq!(width(&desk, cx).0, 800. - ROOM_FOR_PAGE);
    resize(1200., cx);
    assert_eq!(width(&desk, cx).0, *SIDEBAR_WIDTHS.end());
    // Two presses bring back ours, and show it going there.
    come_to_rest(cx);
    let edge = gpui::point(px(*SIDEBAR_WIDTHS.end()), px(400.));
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            position: edge,
            button: gpui::MouseButton::Left,
            click_count,
            ..Default::default()
        });
        cx.simulate_mouse_up(edge, gpui::MouseButton::Left, gpui::Modifiers::none());
    }
    cx.executor().advance_clock(Duration::from_millis(16));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let (now, to) = width(&desk, cx);
    assert!(now > SIDEBAR_WIDTH && to == SIDEBAR_WIDTH, "{now} {to}");
    come_to_rest(cx);
    assert_eq!(width(&desk, cx), (SIDEBAR_WIDTH, SIDEBAR_WIDTH));
    assert_eq!(saved(), None);
}

#[gpui::test]
fn a_small_list_fits_a_small_window(cx: &mut TestAppContext) {
    let (desk, cx) = notebook(cx);
    desk.workspace
        .update(cx, |this, _| this.state.sidebar_width = Some(240.));
    cx.simulate_resize(gpui::size(px(700.), px(800.)));
    cx.run_until_parked();
    let shown = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        desk.workspace
            .read_with(cx, |this, _| (this.list_shown(), this.narrow))
    };
    assert_eq!(shown(cx), (true, false));
    // It can't be dragged so wide that it has to go.
    drag(240., 600., cx);
    assert_eq!(width(&desk, cx).0, 700. - ROOM_FOR_PAGE);
    assert_eq!(shown(cx), (true, false));
    // Ours has no room beside the page here, so it lies over it.
    act(ResetSidebar, cx);
    assert_eq!(shown(cx), (true, true));
    // And its edge can be dragged there too.
    come_to_rest(cx);
    drag(SIDEBAR_WIDTH, 300., cx);
    assert_eq!(width(&desk, cx).0, 300.);
}

/// Takes something from one place to another in a few steps.
fn pull(
    from: gpui::Point<gpui::Pixels>,
    to: gpui::Point<gpui::Pixels>,
    cx: &mut VisualTestContext,
) {
    let (left, none) = (gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_down(from, left, none);
    cx.run_until_parked();
    for step in 1..=5 {
        let at = from + (to - from) * (step as f32 / 5.);
        cx.simulate_mouse_move(at, left, none);
        cx.run_until_parked();
    }
    cx.simulate_mouse_up(to, left, none);
    cx.run_until_parked();
}

#[gpui::test]
fn a_tab_is_dragged_to_another_place(cx: &mut TestAppContext) {
    use View::{Bookmarks, Folders, Timeline};
    let (desk, cx) = notebook(cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    come_to_rest(cx);
    let now = |cx: &mut VisualTestContext| desk.state(cx, |it| (it.views(), it.view));
    // It takes its place, and the view stays as it is.
    pull(word(2), word(0), cx);
    assert_eq!(now(cx), ([Bookmarks, Timeline, Folders], Timeline));
    let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
    assert_eq!(State::load(&paths).views(), [Bookmarks, Timeline, Folders]);
    come_to_rest(cx);
    // A press that shakes a little is still a click.
    let near = word(0) + gpui::point(px(2.), px(1.));
    pull(word(0), near, cx);
    assert_eq!(now(cx), ([Bookmarks, Timeline, Folders], Bookmarks));
    // Far past the end is the end.
    pull(word(0), word(2) + gpui::point(px(600.), px(300.)), cx);
    assert_eq!(now(cx), ([Timeline, Folders, Bookmarks], Bookmarks));
    // The same order down the side.
    desk.workspace
        .update(cx, |this, cx| this.use_tab_style(TabStyle::Side, cx));
    come_to_rest(cx);
    let side = |ix: usize| gpui::point(px(20.), px(50. + 14. + 52. + 104. * ix as f32));
    pull(side(1), side(0), cx);
    assert_eq!(now(cx), ([Folders, Timeline, Bookmarks], Bookmarks));
    come_to_rest(cx);
    cx.simulate_click(side(0), gpui::Modifiers::none());
    assert_eq!(now(cx), ([Folders, Timeline, Bookmarks], Folders));
    // The page kept the keyboard all along.
    cx.simulate_input("back ");
    assert!(desk.text(cx).contains("back "));
}

#[gpui::test]
fn a_tab_is_moved_with_the_keyboard(cx: &mut TestAppContext) {
    use View::{Bookmarks, Folders, Timeline};
    let (desk, cx) = notebook(cx);
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    come_to_rest(cx);
    let views = |cx: &mut VisualTestContext| desk.state(cx, |it| it.views());
    let on_tab = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let on = window.context_stack().iter().any(|it| it.contains("Tabs"));
            if !on {
                window.focus_next(cx);
            }
            on
        })
    };
    keys("cmd-shift-f", cx);
    let steps = (0..10).take_while(|_| {
        let on = on_tab(cx);
        cx.run_until_parked();
        !on
    });
    assert!(steps.count() < 10);
    keys("alt-right", cx);
    assert_eq!(views(cx), [Folders, Timeline, Bookmarks]);
    // The keyboard goes with it, and stops at the end.
    keys("alt-right alt-right alt-down", cx);
    assert_eq!(views(cx), [Folders, Bookmarks, Timeline]);
    keys("alt-left", cx);
    assert_eq!(views(cx), [Folders, Timeline, Bookmarks]);
}
